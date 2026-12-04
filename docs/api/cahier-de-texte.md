# Homework and lesson log

## PageCahierDeTexte

Both mobile spaces use tab `88` for homework and `89` for the lesson
log. The mobile declarations assign both to the same interface.
Use the current cycle in the official day or week picker. A live
capture with a broad cycle range used

```json
{"date":{"_T":7,"V":"21/09/2026"},"domaine":{"_T":8,"V":"[1..7]"},"eleve":{"N":"46#…","G":4}}
```

`date` is a typed local date, `domaine` a typed cycle range and
`eleve` a resource reference. `ressource` is an optional resource
reference in the class. The mobile consumer also sends booleans
`estRequeteRP` for the pedagogical resource list and `sansRequeteRP`
to skip it. The demo accepted the example in both tabs.

| Response key | JSON type | Meaning |
| --- | --- | --- |
| `ListeTravauxAFaire` | typed list | Assignments, on tab 88 in the demo. |
| `ListeCahierDeTextes` | typed list | Lesson log, on tab 89 in the demo. |
| `ListeRessourcesPedagogiques` | typed object | `listeRessources` and `listeMatieres`. |
| `ListeRessourcesNumeriques`, `listeDS`, `listeMatieres` | optional | Consumed by the client when returned. Shape unverified. |

An assignment has `N` string, `descriptif` typed text with `_T:21`,
and `avecMiseEnForme` boolean. Its `PourLe`, `DonneLe` and
`dateCDT` are typed dates. `TAFFait`, `avecRendu` and `peuRendre`
are booleans. `genreRendu` is an integer. Official values are `0`
none, `1` paper, `2` PRONOTE upload, `3` kiosk and `4` PRONOTE
audio, with `2` and `4` confirmed on assignments that accept
submission. `duree` and `niveauDifficulte` are integers.
`Matiere`, `cahierDeTextes` and `cours` are typed references.
`CouleurFond`, `nomPublic` and `libelleCBTheme` are strings.
`listeProfesseurs`, `ListeThemes` and `ListePieceJointe` are typed
lists. The two linked references can be absent.

A log entry contains string `N`, typed `cours`, boolean `verrouille`,
typed dates `Date` and `DateFin`, typed subject `Matiere`, color
string `CouleurFond`, and typed lists `listeGroupes`,
`listeProfesseurs`, `listeContenus` and `listeElementsProgrammeCDT`.
A content row can carry `L`, `N`, typed `descriptif`, typed
`categorie`, `ListeThemes`, `libelleCBTheme`, `parcoursEducatif`
and `ListePieceJointe`. `donneesContenusCDT` reads one linked log entry.

```json
{"ListeTravauxAFaire":{"_T":24,"V":[{"TAFFait":false,"avecRendu":true,"genreRendu":2,"peuRendre":true}]}}
```

[Homework fixture](../../fixtures/demo/PageCahierDeTexte_homework_student.json) ·
[Log fixture](../../fixtures/demo/PageCahierDeTexte_lessons_student.json)

## SaisieTAFFaitEleve

The student checkbox uses this call from the current homework, log or
home page, typically `88`, `89` or `7`. The client marks the edited
element as modification before serializing it. A source-derived
example is `{"listeTAF":{"_T":24,"V":[{"N":"19#…","E":2,"TAFFait":true}]}}`.
`N` is the current assignment ID, `E` the integer edit state and
`TAFFait` a boolean. Parent write permission, the exact serialized
envelope and the response are unverified. The client refreshes or
updates the homework data after success.

## SaisieTAFARendreEleve

The student submission dialog calls on the active homework or log
tab. Upload the file first, then submit an edit list. The request
class serializes `listeFichiers` with an `idFichier` and a `TAF`
reference per edit. A source-derived payload is
`{"listeFichiers":{"_T":24,"V":[{"E":1,"idFichier":"<upload-id>","TAF":{"N":"19#…"}}]}}`.
The dialog can also mark an existing file for removal with edit state
`3`. Use the assignment's `peuRendre` and `genreRendu`. The demo
write restriction leaves the upload, file ID type, write response and
parent permissions unverified. The page refreshes its assignment on
completion.
