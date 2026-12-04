#!/usr/bin/env python3
"""Inspect a public ENT entry point with GET and ordinary HTTP redirects."""

import argparse
from datetime import datetime
from html.parser import HTMLParser
from http.client import HTTPException, IncompleteRead
from http.cookiejar import CookieJar, DefaultCookiePolicy
import json
from pathlib import Path
import re
import socket
import ssl
from urllib.error import URLError
from urllib.parse import urljoin, urlsplit
from urllib.request import (
    HTTPCookieProcessor,
    HTTPErrorProcessor,
    Request,
    build_opener,
)
from zoneinfo import ZoneInfo


CATALOGUE = Path(__file__).resolve().parents[2] / "docs" / "ent" / "providers.json"
REDIRECTS = {301, 302, 303, 307, 308}
MAX_REQUESTS = 9
MAX_HTML_BYTES = 512 * 1024
FIELD_NAME = re.compile(r"[A-Za-z_][\w.:\[\]-]{0,63}", re.ASCII)


class Forms(HTMLParser):
    def __init__(self):
        super().__init__()
        self.forms = []
        self.current = None

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if tag == "form":
            self.current = {
                "id": attrs.get("id") or "",
                "class": attrs.get("class") or "",
                "action": attrs.get("action") or "",
                "method": (attrs.get("method") or "get").lower(),
                "fields": set(),
                "password": False,
            }
            self.forms.append(self.current)
        if self.current is not None and tag in {"input", "select", "textarea", "button"}:
            name = attrs.get("name") or ""
            if FIELD_NAME.fullmatch(name):
                self.current["fields"].add(name)
            if (attrs.get("type") or "").lower() == "password":
                self.current["password"] = True

    def handle_endtag(self, tag):
        if tag == "form":
            self.current = None


class RawResponse(HTTPErrorProcessor):
    def http_response(self, request, response):
        return response

    https_response = http_response


def public_action(page_url, action):
    try:
        target = urlsplit(urljoin(page_url, action))
    except ValueError:
        return None
    if target.scheme not in {"https", "http"} or not target.hostname:
        return None
    # Keep the action route, never its query, fragment, userinfo, or opaque IDs.
    path = "/".join(
        "{opaque}" if len(part) >= 24 and not re.fullmatch(r"[a-zA-Z_.-]+", part) else part
        for part in target.path.split("/")
    )
    host = target.netloc.rsplit("@", 1)[-1]
    return f"{target.scheme}://{host}{path}"


def describe_html(page_url, html):
    forms = Forms()
    forms.feed(html)
    if not forms.forms:
        return {"hint": "no-form", "form": None}

    def score(form):
        fields = form["fields"]
        if form["password"]:
            return 3
        if fields & {"SAMLRequest", "SAMLResponse", "csrf_token", "_eventId_proceed"}:
            return 2
        return int(bool(fields & {"lt", "execution", "RelayState"}))

    form = max(forms.forms, key=score)
    fields = form["fields"]
    action = public_action(page_url, form["action"])
    route = urlsplit(page_url).path + (urlsplit(action).path if action else "")
    if form["id"] == "kc-form-login" or "/login-actions/" in route:
        hint = "keycloak"
    elif "/openid-connect/" in route or "/auth/openid/" in route:
        hint = "oidc"
    elif fields & {"SAMLRequest", "SAMLResponse"} or "/SAML2/" in route:
        hint = "saml"
    elif "cas__login-form" in form["class"].split() or (
        "_eventId" in fields and fields & {"lt", "execution"}
    ):
        hint = "cas"
    else:
        hint = "custom-form"
    return {
        "hint": hint,
        "form": {
            "action": action,
            "method": form["method"] if form["method"] in {"get", "post"} else None,
            "fields": sorted(fields),
        },
    }


def network_error(error):
    if isinstance(error, URLError):
        error = error.reason
    if isinstance(error, ssl.SSLError):
        return "tls-error"
    if isinstance(error, socket.gaierror):
        return "dns-error"
    if isinstance(error, TimeoutError):
        return "timeout"
    return "connection-error"


def probe(start_url):
    jar = CookieJar(DefaultCookiePolicy(strict_ns_domain=DefaultCookiePolicy.DomainStrict))
    opener = build_opener(RawResponse(), HTTPCookieProcessor(jar))
    result = {
        "checked_on": datetime.now(ZoneInfo("Europe/Paris")).date().isoformat(),
        "chain": [],
        "final_host": None,
        "hint": None,
        "form": None,
    }
    visited = set()
    url = start_url
    for _ in range(MAX_REQUESTS):
        parts = urlsplit(url)
        if parts.scheme not in {"http", "https"} or not parts.hostname or parts.username is not None:
            result["outcome"] = "unsupported-url"
            break
        url = parts._replace(fragment="").geturl()
        if url in visited:
            result["outcome"] = "redirect-loop"
            break
        visited.add(url)
        request = Request(url, method="GET", headers={"User-Agent": "Rustnote ENT catalogue probe"})
        try:
            with opener.open(request, timeout=8) as response:
                result["chain"].append({"host": parts.hostname, "status": response.code})
                result["final_host"] = parts.hostname
                location = response.headers.get("Location")
                if response.code in REDIRECTS and location:
                    try:
                        target = urljoin(url, location)
                        target_scheme = urlsplit(target).scheme
                    except ValueError:
                        result["outcome"] = "unsupported-url"
                        break
                    if parts.scheme == "https" and target_scheme != "https":
                        result["outcome"] = "redirect-not-https"
                        break
                    url = target
                    continue
                if response.headers.get_content_type() in {"text/html", "application/xhtml+xml"}:
                    charset = response.headers.get_content_charset() or "utf-8"
                    try:
                        body = response.read(MAX_HTML_BYTES)
                    except IncompleteRead as error:
                        body = error.partial
                    try:
                        html = body.decode(charset, errors="replace")
                    except LookupError:
                        html = body.decode("utf-8", errors="replace")
                    result.update(describe_html(url, html))
                result["outcome"] = "http-response"
                break
        except (HTTPException, URLError, OSError) as error:
            result["outcome"] = network_error(error)
            break
    else:
        result["outcome"] = "redirect-limit"
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("provider_id", help="canonical provider ID in providers.json")
    args = parser.parse_args()
    catalogue = json.loads(CATALOGUE.read_text(encoding="utf-8"))
    provider = next((p for p in catalogue["providers"] if p["id"] == args.provider_id), None)
    if provider is None:
        parser.error(f"unknown provider ID: {args.provider_id}")
    print(json.dumps(probe(provider["start_url"]), ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
