#!/usr/bin/env python3
"""Capture JSON responses from the public PRONOTE demo in one mobile session."""

import argparse
import base64
import hashlib
import html
import http.cookiejar
import json
import os
from pathlib import Path
import re
import sys
import urllib.parse
import urllib.request

from cryptography.hazmat.primitives import padding
from cryptography.hazmat.primitives.ciphers import Cipher, algorithms, modes


BASE = "https://demo.index-education.net/pronote/"
MOBILE_QUERY = "fd=1&bydlg=A6ABB224-12DD-4E31-AD3E-8A39A1C2C335"
USER = "demonstration"
PASSWORD = "pronotevs"
SPACES = {"student": ("mobile.eleve.html", 6), "parent": ("mobile.parent.html", 7)}
# A request class named Consultation can still write data. Allow known reads only.
READS = frozenset("""
BulletinCompetences Casier CentraleNotifications DernieresEvaluations DernieresNotes
DetailEvaluationsCompetences donneesContenusCDT FicheEleve ForumPedagogique
ListeConvocationsEleve listeManuelsRessourcesGranulaires
ListeMatieres ListeMessages ListeMessagerie ListeOffresStages ListePeriodes ListePaliers
ListeRechercheDeStage listeRessourceKiosque ManuelsNumeriques MediaCentre
ListeServices ListeTousLesThemes ListeTousPiliersDeCompetence ListeAppreciations
MethodeCalculMoyenne Navigation PageAccueil PageActualites PageAgenda PageBulletins
PageCahierDeTexte PageEmploiDuTemps PageEmploiDuTemps_DomainePresence
PageEquipePedagogique PageInfosPerso PageMenus PageMesEnfants PageReleve
PagePresence ParametresUtilisateur PreferenceMessagerie RDV RessourceEDT
""".split())
MISSING = object()


class ProbeError(Exception):
    """Report a protocol or batch input error without printing account data."""


class RejectedCall(ProbeError):
    """Report a server response that has no fixture to save."""


def encrypt(key, iv, data):
    padder = padding.PKCS7(128).padder()
    padded = padder.update(data) + padder.finalize()
    cipher = Cipher(algorithms.AES(key), modes.CBC(iv)).encryptor()
    return (cipher.update(padded) + cipher.finalize()).hex()


def decrypt(key, iv, data):
    cipher = Cipher(algorithms.AES(key), modes.CBC(iv)).decryptor()
    padded = cipher.update(bytes.fromhex(data)) + cipher.finalize()
    unpadder = padding.PKCS7(128).unpadder()
    return unpadder.update(padded) + unpadder.finalize()


class DemoSession:
    """Track order numbers and key changes for one demo session."""

    def __init__(self):
        jar = http.cookiejar.CookieJar()
        self.http = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(jar))
        self.key = hashlib.md5(b"").digest()
        self.iv = bytes(16)
        self.order = 1

    def request(self, path, body=None):
        headers = {"Accept-Language": "fr-FR,fr;q=0.9"}
        if body is not None:
            headers["Content-Type"] = "application/json"
            body = json.dumps(body, separators=(",", ":"), ensure_ascii=False).encode()
        request = urllib.request.Request(urllib.parse.urljoin(BASE, path), body, headers)
        with self.http.open(request, timeout=40) as response:
            return response.read().decode("utf-8")

    @classmethod
    def open(cls, space):
        """Open the mobile page and exchange the session IV."""
        session = cls()
        page, session.space = SPACES[space]
        html = session.request(f"{page}?{MOBILE_QUERY}")
        match = re.search(r"\bStart\s*\(\s*(\{[^}]*\})\s*\)", html)
        if match is None:
            raise ProbeError("Mobile page did not return Start parameters")
        attrs = json.loads(re.sub(r'(\{|,)\s*([A-Za-z][A-Za-z0-9]*)\s*:', r'\1"\2":', match[1]))
        session.number = int(attrs["h"])
        if attrs["a"] != session.space:
            raise ProbeError("Mobile page returned another space")
        raw_iv = os.urandom(16)
        session.call("FonctionParametres", {
            "Uuid": base64.b64encode(raw_iv).decode(),
            "identifiantNav": None,
        }, response_iv=hashlib.md5(raw_iv).digest())
        return session

    def login(self):
        """Authenticate once with the published demonstration account."""
        identification = self.call("Identification", {
            "genreConnexion": 0, "genreEspace": self.space, "identifiant": USER,
            "pourENT": False, "enConnexionAuto": False, "demandeConnexionAuto": False,
            "demandeConnexionAppliMobile": False, "demandeConnexionAppliMobileJeton": False,
            "enConnexionAppliMobile": False, "uuidAppliMobile": "", "loginTokenSAV": "",
        })
        if not isinstance(identification, dict) or "challenge" not in identification:
            raise ProbeError("Identification did not return a password challenge")
        user = USER.lower() if identification.get("modeCompLog") else USER
        password = PASSWORD.lower() if identification.get("modeCompMdp") else PASSWORD
        digest = hashlib.sha256((identification.get("alea", "") + password).encode())
        login_key = hashlib.md5((user + digest.hexdigest().upper()).encode()).digest()
        authentication = self.call("Authentification", {
            "connexion": 0, "espace": self.space,
            "challenge": encrypt(login_key, self.iv, identification["challenge"].encode()),
        })
        if not isinstance(authentication, dict) or not authentication.get("cle"):
            raise ProbeError("Authentication did not return a session key")
        key_bytes = decrypt(login_key, self.iv, authentication["cle"]).decode()
        self.key = hashlib.md5(bytes(int(part) for part in key_bytes.split(","))).digest()

    def call(self, function, data=MISSING, onglet=None, member=None, *, response_iv=None,
             with_envelope=False):
        """Return dataSec.data, or dataSec itself to inspect a write report."""
        body = {}
        if onglet is not None:
            body["Signature"] = {"onglet": onglet}
            if member is not None:
                body["Signature"]["membre"] = {"N": member, "G": 4}
        if data is not MISSING:
            body["data"] = data
        order = self.order
        number = encrypt(self.key, self.iv, str(order).encode())
        path = f"appelfonction/{self.space}/{self.number}/{number}"
        response = json.loads(self.request(path, {
            "session": self.number, "no": number, "id": function, "dataSec": body,
        }))
        if not isinstance(response, dict):
            raise ProbeError(f"{function}: expected a JSON response object")
        payload = response.get("dataSec")
        error = response.get("Erreur")
        if isinstance(payload, dict):
            error = error or payload.get("Erreur")
        if error is not None:
            code = error.get("G") if isinstance(error, dict) else error
            self.order += 2
            raise RejectedCall(f"{function}: server error {code!r}")
        if response.get("session") != self.number:
            raise ProbeError(f"{function}: mismatched session in response")
        if response_iv is not None:
            self.iv = response_iv
        if decrypt(self.key, self.iv, response["no"]) != str(order + 1).encode():
            raise ProbeError(f"{function}: mismatched order in response")
        self.order += 2
        if not isinstance(payload, dict):
            raise ProbeError(f"{function}: expected a plain JSON dataSec object")
        if with_envelope:
            return payload
        return payload.get("data", MISSING)

    def discussion(self, message, member, *, nb_messages=20):
        """Return the read-only request data and reply for a live parent thread."""
        def element_ref(item):
            reference = {"N": 0 if item["N"] == "0" else item["N"]}
            reference.update({key: item[key] for key in ("G", "L") if key in item})
            return reference

        data = {
            "message": element_ref(message),
            "marquerCommeLu": False,
            "nbMessagesVus": nb_messages,
            "estNonPossede": message["estNonPossede"],
            "listePossessionsMessages": [
                element_ref(item) for item in message["listePossessionsMessages"]["V"]
            ],
        }
        if message.get("estUneDiscussion") and message.get("profondeur", 0) > 0:
            data["estSousDiscussion"] = True
        return data, self.call("ListeMessages", data, 131, member)

    def attachment_path(self, attachment, *, resource_kind=None):
        """Build the same-session path for a published document or URL attachment."""
        if attachment["G"] not in (0, 1):
            raise ProbeError("Expected a web link or file attachment")
        file_ref = {"N": attachment["N"]}
        if resource_kind is not None:
            file_ref["G"] = resource_kind
        file_ref["Actif"] = True
        token = encrypt(self.key, self.iv, json.dumps(
            file_ref, ensure_ascii=False, separators=(",", ":")
        ).encode())
        name = "link" if attachment["G"] == 0 else html.unescape(attachment["L"])
        name = urllib.parse.quote(name, safe="")
        return f"FichiersExternes/{token}/{name}?Session={self.number}"

    def download(self, path, *, with_cookies=True):
        """Fetch file bytes and HTTP metadata from the demo instance."""
        if isinstance(path, dict) and path.get("_T") in (17, 23):
            path = path.get("V")
        if not isinstance(path, str) or not path:
            raise ProbeError("Download requires a nonempty URL")
        url = urllib.parse.urljoin(BASE, path)
        if not url.startswith(BASE):
            raise ProbeError("Download URL is outside the demo instance")
        opener = self.http if with_cookies else urllib.request.build_opener()
        with opener.open(url, timeout=40) as response:
            return response.read(), response.headers

    def logout(self):
        """End the authenticated session without modifying demo data."""
        self.call("SaisieDeconnexion")


def read_calls(path, space):
    """Validate all batch input before opening a session."""
    calls = []
    destinations = set()
    for line_number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if not line.strip():
            continue
        try:
            call = json.loads(line)
            required = {"function", "onglet"}
            optional = {"data", "member", "tag"}
            if not isinstance(call, dict) or not required <= call.keys() <= required | optional:
                raise ValueError("expected function, onglet and optional data, member and tag")
            function = call["function"]
            if not isinstance(function, str) or function not in READS:
                raise ValueError("function is outside the read-only demo list")
            if call["onglet"] is not None and type(call["onglet"]) is not int:
                raise ValueError("onglet must be an integer or null")
            if call.get("data") is not None and not isinstance(call["data"], dict):
                raise ValueError("data must be an object or null")
            data = call.get("data") or {}
            if function == "RDV" and data.get("type") != "rdvcr_RDV":
                raise ValueError("RDV only supports the appointment list")
            if function == "CentraleNotifications" and data:
                raise ValueError("CentraleNotifications only supports reading the list")
            if function == "ListeMessages" and data.get("marquerCommeLu") is not False:
                raise ValueError("ListeMessages requires marquerCommeLu=false")
            if function == "ForumPedagogique" and data != {"type": "fpcr_Sujets"}:
                raise ValueError("ForumPedagogique only supports reading the topic list")
            if function == "Casier" and data != {"genreRequeteCasier": 0}:
                raise ValueError("Casier only supports reading the inbox")
            member = call.get("member")
            if member is not None:
                if space != "parent" or call["onglet"] is None:
                    raise ValueError("member requires the parent space and an onglet")
                if not isinstance(member, str) and not (type(member) is int and member >= 0):
                    raise ValueError("member must be an ID string or a zero-based child index")
            tag = call.get("tag")
            if tag is not None and (not isinstance(tag, str) or not re.fullmatch(r"[A-Za-z0-9_-]+", tag)):
                raise ValueError("tag must contain only letters, digits, underscores or hyphens")
            filename = function + (f"_{tag}" if tag else "") + ".json"
            if filename in destinations:
                raise ValueError(f"duplicate output filename {filename}")
            destinations.add(filename)
            calls.append((filename, call))
        except ValueError as error:
            raise ProbeError(f"{path}:{line_number}: {error}") from error
    if not calls:
        raise ProbeError("Batch has no calls")
    return calls


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("calls", type=Path, help="JSON-lines file of function, onglet, data, optional member and tag")
    parser.add_argument("--space", choices=SPACES, default="student")
    parser.add_argument("--output", type=Path, default=Path("fixtures/demo"))
    args = parser.parse_args()
    failed = False
    try:
        calls = read_calls(args.calls, args.space)
        args.output.mkdir(parents=True, exist_ok=True)
        session = DemoSession.open(args.space)
        session.login()
        try:
            if any(type(call.get("member")) is int for _, call in calls):
                settings = session.call("ParametresUtilisateur")
                children = settings["ressource"]["listeRessources"]
                for _, call in calls:
                    member = call.get("member")
                    if type(member) is int:
                        if member >= len(children):
                            raise ProbeError(f"No demo child at index {member}")
                        call["member"] = children[member]["N"]
            for filename, call in calls:
                try:
                    data = session.call(call["function"], call.get("data", MISSING),
                                        call["onglet"], call.get("member"))
                    if data is MISSING:
                        raise RejectedCall(f"{call['function']}: response omitted dataSec.data")
                    path = args.output / filename
                    path.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n",
                                    encoding="utf-8")
                    print(path)
                except RejectedCall as error:
                    failed = True
                    print(error, file=sys.stderr)
        finally:
            session.logout()
    except (OSError, ValueError, KeyError, ProbeError) as error:
        print(error, file=sys.stderr)
        return 1
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
