# PRONOTE API notes

These notes use the official student and parent mobile bundles served by
PRONOTE 2026.2.9 on the public demonstration instance. They cite demo
captures and cross-check the open-source pronotepy notes and code
under `docs/reference/pronotepy`. The official client and the live
response take precedence where the sources differ.

## Documents

| Document | Content | State |
| --- | --- | --- |
| [request-catalogue.md](request-catalogue.md) | Registered functions and Rustnote priorities | indexed |
| [transport.md](transport.md) | Session opening, order validation, encoding and errors | demo transport verified |
| [authentication.md](authentication.md) | Password login, QR, tokens, account security and ENT | password login verified |
| [tabs.md](tabs.md) | Tab tree, account resources and parent child selection | demo verified |
| [edt.md](edt.md) | Daily and weekly timetables, presence dates and lesson links | demo reads verified |
| [cahier-de-texte.md](cahier-de-texte.md) | Lesson log and homework reads | demo reads verified |
| [notes.md](notes.md) | Recent grades, averages, report cards and PDF generation | grade and report reads verified in part |
| [competences.md](competences.md) | Recent evaluations, report rows and domain selectors | recent and report reads verified |
| [vie-scolaire.md](vie-scolaire.md) | Attendance, delays, exemptions, discipline and convocations | year and period reads verified in part |
| [messagerie.md](messagerie.md) | Thread lists and preferences | lists and parent preferences live verified |
| [actualites.md](actualites.md) | News modes, startup acknowledgment and survey response types | empty lists verified |
| [divers.md](divers.md) | Menus, staff, account, agenda and appointments | selected reads verified |
| [accueil.md](accueil.md) | Full home response, widgets and notification centre | student and parent field map verified |
| [ecritures.md](ecritures.md) | Writes and action payloads | static; homework attempted with no state change |
| [formes-vides.md](formes-vides.md) | Message details, agenda, stage, forum, kiosk, quizzes and document inbox | populated fixtures and static maps |
| [fichiers.md](fichiers.md) | Attachments, HTML images, PDF and iCalendar | attachment and two PDF downloads verified |

Use the four second-pass documents for updated wire shapes and live
status where the feature notes describe an earlier capture.

## Summary of what is verified

- On 2026-12-04 the HTTPS demo served `Start` with spaces `6` and
  `7`. The first order is `3fa959b13967e0ef176069e01e23c8d7`, the AES
  result for `"1"` with key MD5 of an empty string and a zero IV.
- `FonctionParametres` accepted `Uuid` and a null
  `identifiantNav`. The demo uses plain object `dataSec`. The
  response order uses the exchanged IV. The next requests and replies
  use odd and even numbers.
- `Identification` returned `alea`, `modeCompLog`, `modeCompMdp`
  and `challenge`. The demo accepted encryption of the literal
  challenge string and issued `cle`. The post-login key worked in
  both mobile spaces.
- `ParametresUtilisateur` returned `ressource` and `listeOnglets`.
  Parent child pages worked with `Signature.membre` set to the
  selected `{N,G}` resource. Both children returned home data on
  one session.
- The demo returned populated timetables, lesson logs, assignments,
  grades, evaluation and report cards, attendance, menus, staff,
  account data and agenda entries. The parent notification centre was
  populated. The news list, appointment list and some shared selectors
  returned empty results.
- `ListeMessages` returned five populated parent discussions, including
  nested threads, using fresh possession IDs from `ListeMessagerie`,
  the same selected child, and `marquerCommeLu:false`.
- After `ParametresUtilisateur`, the student demo returned populated
  `ManuelsNumeriques`, `ForumPedagogique` (topics), `ListeRechercheDeStage`
  (sessions), `ListeOffresStages` and `Casier`. `MediaCentre`,
  `listeRessourceKiosque` and `listeManuelsRessourcesGranulaires`
  returned empty objects in the probed contexts.
- An attachment from the lesson log downloaded without a cookie jar.
  `GenerationPDF` returned downloadable report and timetable URLs.
  All three downloads began with `%PDF`. The iCalendar article
  and parameters were present; no calendar GET was sent.
- The only write exercised was a `SaisieTAFFaitEleve` done/undo pair
  for one assignment. Both return bodies were `{}` and all three
  independent `PageCahierDeTexte` reads showed `TAFFait:false`.
  The demo did not demonstrate a persisted transition.

The [request manifest](../../fixtures/requests.jsonl) indexes the
[redacted response fixtures](../../fixtures/demo), including the exact
second-pass calls. Download metadata records the HTTP verification
without retaining file bodies or usable URLs.

Optional encryption, compression, the plain-HTTP RSA exchange,
QR and token login, account two-factor prompts, and ENT were not
tested against a live instance. The per-request notes identify
other empty and untested branches.

## Second-pass fixtures

| Area | Added JSON fixtures in `fixtures/demo` |
| --- | --- |
| Homework write attempt | `SaisieTAFFaitEleve_done_student`, `SaisieTAFFaitEleve_undone_student` and `PageCahierDeTexte_toggle_before`, `PageCahierDeTexte_toggle_done`, `PageCahierDeTexte_toggle_undone`. The read snapshots retain the tested assignment. |
| Messaging | `ListeMessagerie_parent_pass2` and `ListeMessages_parent_thread1` through `ListeMessages_parent_thread5`. The list and details share the same redacted member and possession references. |
| Files | `FichiersExternes_attachment_student` (download metadata), `GenerationPDF_bulletin_student`, `GenerationPDF_edt_student` (response data; HTTP metadata in the manifest). |
| Forum and internships | `ForumPedagogique_student_pass2`, `ListeRechercheDeStage_student_pass2`, `ListeOffresStages_student_pass2`. |
| Kiosk, textbooks and media centre | `ManuelsNumeriques_student_pass2`, `MediaCentre_student_pass2`, `listeRessourceKiosque_student_pass2`, `listeManuelsRessourcesGranulaires_student_pass2`. |
| Documents | `Casier_student_pass2`. |

## Differences from pronotepy

- The prose challenge answer uses alternate characters from a
  decrypted challenge. The official client and pronotepy code encrypt
  the literal challenge. The prose calls the AES algorithm 256-bit
  while the MD5-based operations use 128-bit keys.
- The prose describes negative flags `sCrA` and `sCoA`. The mobile
  client uses positive `CrA` and `CoA`. Its outgoing compression
  requires `CrA` and deflates hex-encoded UTF-8 bytes. Pronotepy code
  applies the hex step and can enable compression on its own.
- The official daily timetable can request a date directly.
  Pronotepy's helper asks for weeks and then filters locally.
- The mobile iCalendar screen fetches `PageInfosPerso` on tab `49`
  and constructs the URL from the calendar article. Pronotepy's
  export helper posts on tab `16`, fixes the filename and always
  appends the supplemental parameter.
- The mobile `PageActualites` list call explicitly sends
  `genreRequeteActualite:0`. Pronotepy omits the variant field.
- The official homework done action sends a plain array with the edit
  marker `E:2`. Pronotepy omits the edit marker. The demo accepted the
  official payload but the fresh read did not show a changed state.

## Request etiquette

Reuse the authenticated session. The demo accepts `Navigation`
on tab `7` for keepalive and a separate logout call. Log in
again only after session expiry. The server may temporarily suspend
an IP after repeated failed logins.
