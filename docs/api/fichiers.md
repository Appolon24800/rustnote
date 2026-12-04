# Files and calendars

Paths are relative to the instance root, including its `/pronote/` prefix.
Keep opaque identifiers and generated URLs out of durable caches and logs.

## Attachments

The lesson and homework payloads use `ListePieceJointe`; the home homework
widget uses `listeDocumentJoint`, and messages use `listeDocumentsJoints`.
These are typed lists. A regular `PieceJointe` has string `N` (the current
session's reference), string `L` (display name and filename), and integer
`G` (`0` URL, `1` file, `2` cloud, `3` kiosk, `4` video link). A file can
also have boolean `estUnLienInterne`. A record may carry `url` or `libelleLien`
in link-specific paths; a stored URL attachment still goes through `link`
below. Cloud, kiosk and video links have their own handlers. The regular
file record has no MIME field. Prefer the download's `Content-Type`, with
extension detection as a fallback. Upload selection fields such as
`nomFichier` are separate from the published file's `L`.

The mobile helper (`objetchaine.js`, `communicationproduit.js`) builds:

```text
GET FichiersExternes/<AES hex>/<encoded filename>?Session=<session number>
```

1. Make compact UTF-8 JSON `{"N":"<attachment N>","Actif":true}`. For a known
   special file kind include `G` after `N`; that `G` is a string such as
   `"TAFRenduEleve"` or `"EvaluationSujet"`, not the attachment's numeric `G`.
2. Encrypt that JSON with the active session AES key and IV using CBC and
   PKCS#7. This uses the same primitive as order encryption but has no order
   number and does not advance the RPC counter.
3. Decode HTML entities in the file label and percent-encode it as one
   path segment. For a stored URL use the literal segment `link`. The
   thumbnail variant adds `miniature` to the encrypted object and as a
   query parameter.

**Demo verified:** a file from `PageCahierDeTexte` on tab `89` returned
`application/pdf`, 147,489 bytes starting with `%PDF`, using a fresh
HTTP opener without a cookie jar. This establishes that this demo file
needed the active session URL parameters but no cookie. Keep the instance
cookie jar for ordinary use, especially behind an ENT. The URL attachment,
thumbnail and special-kind branches are static.

### Images in HTML

Display HTML values after unwrapping their string `V`. Embedded images
use their existing `<img src>` from the HTML. Resolve relative sources
against the web client document URL under the instance root; fetch same-origin
HTTP images with the session context. Inline `data:` image URIs supply the
bytes directly. The QCM renderer also constructs an inline
`data:image/png;base64,` URI from the question or response's `image`
field after stripping line breaks. Images need not have a separate
`PieceJointe` row. Image fetching was not tested live.

### Uploads

The client uses a multipart upload at `uploadfilesession/<space>/<session>`
before committing an attachment edit. The form associates the file with
`u_no` (encrypted live order), `u_ns` (session), `u_idR` (owning RPC
function), `u_idF` (client file ID), and `u_md5` when used by the upload
handler. The subsequent RPC references the same file ID. This is static;
the demo batch did not upload any files.

## GenerationPDF

The client sends `GenerationPDF` and then opens the returned URL. A
successful demo response had `url:{"_T":23,"V":"UrlUnique/<file>.pdf?S=<session>&ID=<opaque>"}`.
The client deserializes `_T:23` to a string. Resolve `V` against the instance
root and GET it before logging out. Both tested downloads used the session
cookie jar and returned `application/pdf`; whether those URLs require cookies
was not tested. No PDF bytes are present in the RPC response.

The consumer displays `message` if present and treats a missing `url`
as a failure. `OAuth2` diverts to the cloud error branch. The client can
authenticate through `idOAuth2`, then retry for that cloud service.
Normal downloads omit `cloudcible`; the mobile timetable caller can send
it as `null`. The Android shell's link bridge passes the URL through to
the native opener; there is no separate Android PDF API in the page logic.

| Output | Active tab | `data` fields |
| --- | --- | --- |
| Report card | `13` | Integer `genreGenerationPDF:2`, selected period element `periode`, boolean `avecCodeCompetences`, object `options`. Use the period from the resource's tab `13` period list. |
| Timetable | `16` | Integer `genreGenerationPDF:0`, `indiceJour:0`, typed cycle `domaine`, selected element `ressource` and plain array `ressources`. The mobile default sends booleans `estPlanning`, `estPlanningParRessource`, `estPlanningOngletParJour`, `estPlanningParJour`, `grilleInverse` as false, `avecCoursAnnules:true`, `prefsGrille` and `options` objects. |
| Competency report | `100` | Static: `genreGenerationPDF:17` with report context. |

`prefsGrille` is the resolved print grid, not just the `genreRessource`
selector from the timetable read. The default has integers `placeDebut`,
`placeFin`, `nbPas`, and a typed `joursOuvres` set (`_T:26` for
`TypeEnsembleNombre` in the client). The demo accepted the specific
request in the manifest, which used `_T:11` for this set. Use the
institution's grid when known.

The exact demo requests, including all boolean and numeric print options,
are in the [request manifest](../../fixtures/requests.jsonl). The separate
redacted responses are [report card](../../fixtures/demo/GenerationPDF_bulletin_student.json)
and [timetable](../../fixtures/demo/GenerationPDF_edt_student.json). The
report card returned 50,075 bytes and the timetable 13,231 bytes; both started
with `%PDF`. These checks establish file format; layout and selected dates
inside the PDFs were not checked.

## iCalendar

Read `PageInfosPerso` on tab `49`, with no data, and the parent child
signature where applicable. Use the `iCal.liste.V` entry for the selected
article, not the pupil's raw resource ID. Each entry supplies `G` (kind),
`L` (name), `paramICal` and `paramSuppl` (strings). Parent timetable entries
also carry the child's `N`; select the matching entry before building the URL.

The article filename is derived by `moteurparametresical.js`. For `G:2`
(personal), HTML-decode `L`, trim, lowercase, normalize accents and
remove characters outside `[a-z0-9]`. The student personal label yields
`mesinformations.ics`. For `G:0` (timetable), prepend `Edt_` to the
same normalized label. For `G:1` (agenda), use `Agenda.ics`.

```text
ical/<article name>.ics?icalsecurise=<paramICal>&version=<General.versionPN>
```

Add `&param=<paramSuppl>` only if `paramSuppl` is nonempty. Pass its exact
value from the selected article; it is not the tab, member ID or `G`.
The student demo returned 96 characters for `paramICal` and 32 for
`paramSuppl`. Both values are redacted in the fixtures. The captures
verify article discovery; calendar GET and `SaisieParametresiCal` are
static. See [settings writes](ecritures.md#settings) for export options.
