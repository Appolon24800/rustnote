# PRONOTE API notes

These notes describe how a client talks to a PRONOTE instance. They come from
three sources, checked against each other:

1. The client scripts that instances serve (PRONOTE 2026.2.9 on the
   demonstration instance). The list of functions is in
   [request-catalogue.md](request-catalogue.md).
2. The open-source pronotepy notes in `docs/reference/pronotepy`.
3. Live requests against `https://demo.index-education.net/pronote/`.

## Documents

| Document | Content | State |
| --- | --- | --- |
| [request-catalogue.md](request-catalogue.md) | Every function the mobile élève and parent clients register | generated |
| `transport.md` | Session creation, request numbering, compression, encryption, errors | to write |
| `authentication.md` | Identification, challenge, QR code, mobile token, PIN, 2FA, ENT | to write |
| `tabs.md` | Tab numbers and which requests each page sends | to write |
| `edt.md` | Timetable | to write |
| `cahier-de-texte.md` | Homework, lesson content, done state | to write |
| `notes.md` | Grades, averages, reports | to write |
| `competences.md` | Evaluations | to write |
| `vie-scolaire.md` | Absences, delays, punishments, convoyings | to write |
| `messagerie.md` | Discussions, messages | to write |
| `actualites.md` | News and surveys | to write |
| `divers.md` | Menus, staff list, home page, notifications, personal information | to write |

## Summary of what is verified

Verified on 2026-12-04 with `scripts/dev/probe_demo.py` against the
demonstration instance:

- `GET mobile.eleve.html?fd=1&bydlg=A6ABB224-12DD-4E31-AD3E-8A39A1C2C335`
  answers `Start({"h":<session>,"d":true,"a":6})`.
- The first order number is `3fa959b13967e0ef176069e01e23c8d7`: AES-128-CBC of
  `"1"` with key `md5("")` and a zero IV.
- `FonctionParametres` with `{"Uuid": base64(iv), "identifiantNav": null}`
  succeeds. On this instance `dataSec` is plain JSON: no compression and no
  encryption are announced on the mobile page.
- `Identification` returns `alea`, `modeCompLog`, `modeCompMdp` and
  `challenge`.
- `Authentification` succeeds when the challenge is sent as
  `AES(md5(identifiant + upper(hex(sha256(alea + password)))), iv, challenge)`
  in hex. The server decrypts and drops alternate characters itself. The
  pronotepy prose says the client must do that; its code does not.
- `ParametresUtilisateur` returns `ressource` and `listeOnglets`.

Not verified: encryption and compression when an instance asks for them,
plain-HTTP instances with the RSA-protected IV, QR-code and token logins,
2FA, ENT logins.

## Request etiquette

PRONOTE suspends an IP address after several failed logins. Clients keep one
session, send `Navigation` on tab 7 to keep it alive, and log in again only
when the server reports an expired session.
