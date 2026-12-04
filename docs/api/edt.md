# Timetable

## PageEmploiDuTemps

Both spaces use tab `16`, `Onglet_EmploiDuTemps` in the mobile
declarations. The official daily page sends both the lowercase and
capitalized resource and date keys. Parent requests also select a member.

```json
{
  "ressource":{"N":"46#…","G":4},"Ressource":{"N":"46#…","G":4},
  "dateDebut":{"_T":7,"V":"21/09/2026"},"DateDebut":{"_T":7,"V":"21/09/2026"},
  "avecAbsencesEleve":false,"avecConseilDeClasse":true,"avecRetenuesEleve":true,
  "estEDTPermanence":false,"avecInfosPrefsGrille":true,"avecCoursSortiePeda":true,
  "avecAbsencesRessource":true,"avecDisponibilites":false
}
```

All flags above are booleans. The daily caller can also send an `edt`
element from `RessourceEDT`. The request class accepts an end date
`dateFin` and `DateFin`, or a domain `domaine` and `Domaine` as
typed values. The demo also accepted integer `numeroSemaine` and
`NumeroSemaine` in place of dates. The number is the school's cycle
index from its calendar. The official client also supports annual and
special-resource branches, unverified for these roles.

| Response key | JSON type | Meaning |
| --- | --- | --- |
| `ListeCours` | array | Raw lessons, with no wrapper around this array. |
| `jourCycleSelectionne` | integer | Day in the cycle. |
| `placeCourante` | optional integer | Current time slot for daily view. Absent in week response. |
| `premierePlaceHebdoDuJour`, `debutDemiPensionHebdo`, `finDemiPensionHebdo` | integers | Slot indices for first slot and lunch bounds. |
| `avecCoursAnnule` | boolean | Cancelled lessons exist. |
| `prefsGrille` | object | Grid preferences. `genreRessource` is an integer. |
| `absences` | object | Timetable attendance overlay with `joursCycle`. |
| `recreations` | typed list | Breaks with string `L` and integer `place`. |

For a `ListeCours` entry, `N` is a string reference, `G` is a
numeric kind and `P` is a numeric order. The grid uses integer
`place` and `duree` in grid slots. `DateDuCours` contains a local
date and time. `CouleurFond` is a color string. The consumer looks
up subjects, teachers and rooms in `ListeContenus.V`, with resource
kinds `16`, `3` and `17` respectively. The label is `L` and
`N` can be absent. `AvecTafPublie` and `AvecCdT` are booleans.
`cahierDeTextes` is a typed object with `N` for the linked entry.
The cancellation, group and exceptional lesson fields can vary and
were not confirmed across all variants. Sort by date and slot because
the daily response can arrive out of display order.

```json
{"ListeCours":[{"G":0,"place":6,"duree":2,"DateDuCours":{"_T":7,"V":"21/09/2026 11:00:00"},"AvecCdT":true,"AvecTafPublie":false}]}
```

[Daily fixture](../../fixtures/demo/PageEmploiDuTemps_student.json) ·
[Week fixture](../../fixtures/demo/PageEmploiDuTemps_week_student.json)

## RessourceEDT

Both spaces call on `16` before choosing a timetable. The official
client supplies no arguments. The demo accepted `{}`. The response
key `listeRessources` is a typed list. Entries have integer `G`,
string `L`, and boolean `avecRessource`. Extra choices with resource
references are unverified. A trimmed demo response is
`{"listeRessources":{"_T":24,"V":[{"G":16,"L":"Fixture text","avecRessource":false}]}}`.
[RessourceEDT fixture](../../fixtures/demo/RessourceEDT_student.json)

## PageEmploiDuTemps_DomainePresence

Both spaces use tab `16` before enabling dates in the daily selector.
Send `{"Ressource":{"N":"46#…","G":4}}`. `Ressource` is a resource
element. The response has typed strings `Domaine` with `_T:8` and
`joursPresence` with `_T:11`. The former selects cycle indices and
the latter encodes days. The consumer may display `message`, an
optional string absent from the capture. Fetch the timetable after
choosing a permitted date.
`{"Domaine":{"_T":8,"V":"[1..4,8..52]"}}` shows the cycle domain. The full
fixture also contains the encoded day domain.
[Presence domain fixture](../../fixtures/demo/PageEmploiDuTemps_DomainePresence_student.json)

## donneesContenusCDT

Both spaces can fetch lesson details. Use the active tab, `16` when
opened from the timetable and `88` or `89` when opened from homework
or the log. Tab `16` is live verified. Send
`{"cahierDeTextes":{"N":"18#…"}}`, using the log reference returned
by the timetable. The homework path may pass a course reference
instead and add boolean `pourTAF:true`. That variant is unverified.
The response `ListeCahierDeTextes` is a typed array of log records.
A trimmed example is
`{"ListeCahierDeTextes":{"_T":24,"V":[{"verrouille":false,"Date":{"_T":7,"V":"21/09/2026 11:00:00"}}]}}`.
Open `listeContenus.V` and any linked work or attachments as described
in [cahier-de-texte.md](cahier-de-texte.md).
[Detail fixture](../../fixtures/demo/donneesContenusCDT_student.json)

Pronotepy's timetable helper uses week queries and filters locally.
The mobile client also makes date-based requests. Both modes are
verified on the demo.
