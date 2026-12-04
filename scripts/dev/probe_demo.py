"""Handshake and login against the public PRONOTE demonstration instance.

Development tool and executable documentation of the login sequence. Run it
before changing anything in `crates/pronote-protocol`:

    python3 scripts/dev/probe_demo.py                 # mobile élève space
    python3 scripts/dev/probe_demo.py mobile.parent.html

The demonstration account is the one published in pronotepy's test suite.
Keep to a handful of runs per hour: the server suspends IP addresses after
repeated failed logins.
"""

import base64
import hashlib
import http.cookiejar
import json
import os
import random
import re
import sys
import urllib.parse
import urllib.request
import zlib

from cryptography.hazmat.primitives.ciphers import Cipher, algorithms, modes

UA = ("Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 "
      "(KHTML, like Gecko) Chrome/126.0.0.0 Mobile Safari/537.36")

BASE = "https://demo.index-education.net/pronote/"
PAGE = sys.argv[1] if len(sys.argv) > 1 else "mobile.eleve.html"
USER = "demonstration"
PASSWORD = "pronotevs"


def aes(key: bytes, iv: bytes, data: bytes, encrypt: bool) -> bytes:
    if encrypt:
        pad = 16 - len(data) % 16
        data += bytes([pad]) * pad
    c = Cipher(algorithms.AES(key), modes.CBC(iv))
    e = c.encryptor() if encrypt else c.decryptor()
    out = e.update(data) + e.finalize()
    if not encrypt:
        out = out[: -out[-1]]
    return out


jar = http.cookiejar.CookieJar()
opener = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(jar))


def http(url, data=None, headers=None):
    h = {"User-Agent": UA, "Accept-Language": "fr-FR,fr;q=0.9"}
    h.update(headers or {})
    req = urllib.request.Request(url, data=data, headers=h)
    with opener.open(req, timeout=40) as r:
        return r.status, r.read().decode("utf-8", "replace"), dict(r.headers)


def post_json(url, obj):
    body = json.dumps(obj, separators=(",", ":")).encode()
    st, txt, hd = http(url, body, {"Content-Type": "application/json"})
    try:
        return st, json.loads(txt), hd
    except Exception:
        return st, txt, hd


st, html, _ = http(BASE + PAGE + "?fd=1&bydlg=A6ABB224-12DD-4E31-AD3E-8A39A1C2C335")
m = re.search(r"Start\s*\((\{[^}]*\})\)", html)
raw = m.group(1)
print("html", st, "Start:", raw)
attrs = {}
for part in raw.strip("{}").split(","):
    k, v = part.split(":", 1)
    k, v = k.strip().strip("\"'"), v.strip().strip("\"'")
    attrs[k] = v
h_sess, espace = int(attrs["h"]), int(attrs["a"])
print("attrs:", attrs, "| cookies:", [c.name for c in jar])

key = hashlib.md5(b"").digest()
iv = bytes(16)
iv_temp = os.urandom(16)
order = aes(key, iv, b"1", True).hex()
print("first ordre:", order, "(expect 3fa959b13967e0ef176069e01e23c8d7)")

uuid = base64.b64encode(iv_temp).decode()
payload = {"session": h_sess, "no": order, "id": "FonctionParametres",
           "dataSec": {"data": {"Uuid": uuid, "identifiantNav": None}}}
url = f"{BASE}appelfonction/{espace}/{h_sess}/{order}"
st, resp, _ = post_json(url, payload)
ds = resp.get("dataSec") if isinstance(resp, dict) else resp
print("FonctionParametres:", st, "top keys:", list(resp.keys()) if isinstance(resp, dict) else type(resp),
      "| dataSec type:", type(ds).__name__)
if isinstance(ds, str):
    print("dataSec is a string -> encrypted/compressed; head:", ds[:48])

iv = hashlib.md5(iv_temp).digest()
n = 3


def call(nom, data, onglet=None):
    global n
    body = {}
    if onglet is not None:
        body["Signature"] = {"onglet": onglet}
    if data is not None:
        body["data"] = data
    no = aes(key, iv, str(n).encode(), True).hex()
    n += 2
    st, r, _ = post_json(f"{BASE}appelfonction/{espace}/{h_sess}/{no}",
                         {"session": h_sess, "no": no, "id": nom, "dataSec": body})
    return st, r


st, r = call("Identification", {
    "genreConnexion": 0, "genreEspace": espace, "identifiant": USER, "pourENT": False,
    "enConnexionAuto": False, "demandeConnexionAuto": False,
    "demandeConnexionAppliMobile": False, "demandeConnexionAppliMobileJeton": False,
    "enConnexionAppliMobile": False, "uuidAppliMobile": "", "loginTokenSAV": ""})
d = r["dataSec"]["data"]
print("Identification:", st, json.dumps(d)[:300])
alea = d.get("alea", "")
challenge = d["challenge"]
user = USER.lower() if d.get("modeCompLog") else USER
pw = PASSWORD.lower() if d.get("modeCompMdp") else PASSWORD
mtp = hashlib.sha256((alea + pw).encode()).hexdigest().upper()
k = hashlib.md5((user + mtp).encode()).digest()
# pronotepy's code (not its prose doc) sends AES(challenge_hex_string_bytes); the server
# decrypts twice and drops alternate characters itself.
solved = aes(k, iv, challenge.encode(), True).hex()
st, r = call("Authentification", {"connexion": 0, "challenge": solved, "espace": espace})
d = r["dataSec"]["data"]
print("Authentification:", st, "keys:", sorted(d.keys())[:40])
if "cle" in d:
    work = aes(k, iv, bytes.fromhex(d["cle"]), False).decode()
    key = hashlib.md5(bytes(int(x) for x in work.split(","))).digest()
    print("logged in as:", d.get("libelleUtil"), "| last:", (d.get("derniereConnexion") or {}).get("V"),
          "| token present:", bool(d.get("jetonConnexionAppliMobile")))
    st, r = call("ParametresUtilisateur", None)
    pu = r["dataSec"]["data"]
    print("ParametresUtilisateur keys:", sorted(pu.keys())[:60])
    print("ressource:", json.dumps(pu.get("ressource"))[:400])
    print("listeOnglets:", json.dumps(r["dataSec"]["data"].get("listeOnglets"))[:600])
else:
    print("login FAILED:", json.dumps(r)[:500])
