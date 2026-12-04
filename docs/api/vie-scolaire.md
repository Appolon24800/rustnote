# Attendance and school life

## PagePresence

Both mobile spaces call on tab `19`, the attendance summary. The
request class takes either a period reference from the `19` period
map or typed `DateDebut` and `DateFin`. Both shapes worked on the demo.

```json
{"DateDebut":{"_T":7,"V":"01/09/2026"},"DateFin":{"_T":7,"V":"30/06/2027"}}
```

| Response key | JSON type | Meaning |
| --- | --- | --- |
| `nbMaxJoursDeclarationAbsence` | integer | Limit for an absence declaration if allowed. |
| `autorisations` | object | Visibility and edit permissions for event types. |
| `listeAbsences` | typed list | Mixed events, including absences, delays, exemptions and discipline. |
| `Matieres` | typed list | Subjects used by the summary. |
| `listeRecapitulatifs` | typed list | Aggregates by `G`, with numbers `NombreTotal` and `NombreNonJustifie` and duration string `NbrHeures`. |
| `listeSanctionUtilisateur` | typed list | Discipline metadata. The captured list was empty. |
| `message` | optional string | Error or unavailable message consumed by the page. Unverified live. |

Use the event `G` for its shape. `N` is always the observed event
reference. `page`, when sent, can hold a target tab in `Onglet`
and a typed `membre` for the event.

| Kind | Observed event fields |
| --- | --- |
| `13` absence | Typed `dateDebut` and `dateFin`. Booleans `ouverte`, `reglee`, `estMotifNonEncoreConnu`, `justifie`, `aJustifierParParents`. Integer `etatJustification`. Duration string `NbrHeures`, numeric `NbrJours`, typed list `listeMotifs`. |
| `14` delay | Typed `date`, numeric `duree`, string `justification`, and the same justification flags and reasons, except `ouverte`. |
| `40` exemption | Typed subject `matiere` and dates `dateDebut`, `dateFin`. String `strGenreDispense` and boolean `justifie`. |
| `42` sanction, `71` protective measure | Typed `nature`, `decideur`, `demandeur` and date fields `dateDebut`, `dateFin`, `dateDemande`. Numeric `duree`. Booleans `estLieAUnIncident`, `estUneExclusion`. Strings `commentaire`, `circonstances`. Typed lists `listeMotifs`, `documentsCirconstances`. The protective measure can add typed `interditAcces`. |
| `15` exclusion, `41` punishment | Official resource kinds. The capture has no event with either code, so these two event shapes are unverified. |

Durations like `166h30` can exceed a clock day. Preserve both
`reglee` and `justifie`. They represent different states.

```json
{"listeAbsences":{"_T":24,"V":[{"G":13,"dateDebut":{"_T":7,"V":"08/09/2026 08:00:00"},"justifie":true,"NbrHeures":"25h00"}]}}
```

[Year fixture](../../fixtures/demo/PagePresence_annee_student.json) ·
[Parent period fixture](../../fixtures/demo/PagePresence_parent.json)

## ListeConvocationsEleve

The shared student record component calls with a student reference,
`{"eleve":{"N":"46#…","G":4}}`. The attendance context uses tab
`19` as probed in both spaces. Both demo queries returned `{}`.
The component expects optional typed list `listeConvocations`.
Nonempty records and student or parent rights outside the demo remain
unverified. The associated write request is
`SaisieConvocationVieScolaire`, unverified for mobile account use.
