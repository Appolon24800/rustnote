# Competency evaluations and reports

## DernieresEvaluations

Both spaces call on `201` from the recent evaluations page. Use the
selected `G:201` period in `ParametresUtilisateur`. Send a lowercase
`periode` reference as in `{"periode":{"N":"105#…","G":2}}`.

The response `listeEvaluations` is a typed list. Its records include
string `L`, `N` and `descriptif`, integer `G`, number
`coefficient`, typed date `date`, and typed references `matiere`,
`individu` and `periode`. `ListeThemes`, `listePaliers` and
`listeNiveauxDAcquisitions` are typed lists. The interface sorts
levels by `ordre`. A level can have string `L`, `N`, `abbreviation`,
integer `G` and `ordre`, number `coefficient` and typed
`pilier`, `domaine` and `item` references. Acquisition level IDs
and labels come from the server. An observed item had `G:2` and
`ordre:2`. Treat policy-specific values as data.

```json
{"listeEvaluations":{"_T":24,"V":[{"date":{"_T":7,"V":"20/01/2027"},"coefficient":1,"listeNiveauxDAcquisitions":{"_T":24,"V":[{"G":2,"abbreviation":"A","ordre":2}]}}]}}
```

[Evaluation fixture](../../fixtures/demo/DernieresEvaluations_student.json)

## BulletinCompetences

Both spaces use tab `100` from the competency report declaration.
The period comes from the resource's `100` entry. If the returned
`maquette.listeBulletins` offers more than one layout, the client can
also send `bulletin` as a selected element reference.

```json
{"classe":{"N":"23#…"},"eleve":{"N":"46#…","G":4},"periode":{"N":"105#…","G":2}}
```

| Response keys | JSON type | Meaning |
| --- | --- | --- |
| `maquette` | object | Report layout, including `genreJauge`, `listeBulletins` and flags for levels and totals. |
| `listeColonnes`, `listeLignes` | typed lists | Display column definitions and report rows. |
| `positionnementClasse`, `positionnementSansNote` | integers | Positioning display modes. |
| `avecAppreciationsSurRegroupement`, `afficherScoreBilanFinDeCycle` | booleans | Group comments and end-of-cycle score flags. |
| `ListeAbsences`, `Orientation`, `eleve`, `ObjetListeAppreciations`, `ParcoursEducatif` | typed objects | Attendance, orientation, learner identity, comments and pathways. |
| `ListeAttestations`, `listeAttestationsEleve`, `listeEngagements`, `listeMentions`, `listePiliers` | typed lists | Certifications, commitments, mentions and domain summaries. |
| `nbAppreciationsRemplies` | integer | Comment count. |

Report rows use `L`, `N`, `G`, `P`, boolean `imprimable` and
`estDansRegroupement`. Subject rows have typed `service`.
Competency rows have `elementCompetence` and string
`strElmtCompetence`. `relationsESI` is an array.
`listeNiveaux` is a typed list. `hintNiveaux` is typed HTML.
The consumer also resolves acquisition level objects from the rows.
The availability and nullability of branch-specific row fields vary.
The print path is in [notes.md](notes.md).

```json
{"listeColonnes":{"_T":24,"V":[{"G":0,"L":"Fixture text"}]},"listeLignes":{"_T":24,"V":[{"imprimable":true,"estDansRegroupement":false}]}}
```

[Competency report fixture](../../fixtures/demo/BulletinCompetences_student.json)

## DetailEvaluationsCompetences

Both spaces accepted the following on `100`. The official report
uses the current period and the selected row context. The request
class accepts element references `eleve`, `pilier` and `periode`,
`relationsESI` from a report row, and boolean
`resultatSansLigneDeCumul` and `avecEdition`. The example without
row relations produced an empty result. The layout and semantics of
populated detail rows are unverified.

```json
{"eleve":{"N":"46#…","G":4},"pilier":{"N":"107#…","G":23},"periode":{"N":"105#…","G":2},"resultatSansLigneDeCumul":false,"avecEdition":false}
```

The fixture has `listeLignes` as `{"_T":24,"V":[]}` and
`titreColonneEvaluation` as a string.
[Detail fixture](../../fixtures/demo/DetailEvaluationsCompetences_student.json)

## ListePaliers, ListeTousPiliersDeCompetence and ListeTousLesThemes

All are registered for both mobile bundles. The mobile account metadata
supplies frameworks and domains. The scoped probes below all returned
`{}` on `100`. The actual tab contexts and nonempty responses for
these requests in the student and parent spaces remain unverified.

| Function | Request data sent | Role in the client |
| --- | --- | --- |
| `ListePaliers` | `{"eleve":{"N":"46#…","G":4},"classe":{"N":"23#…"}}` | Shared framework selector. |
| `ListeTousPiliersDeCompetence` | `{"eleve":{"N":"46#…","G":4},"classe":{"N":"23#…"},"palier":{"N":"100#…","G":27}}` | Shared selector scoped to a framework reference. |
| `ListeTousLesThemes` | `{}` | Shared theme catalogue. Referenced values appear as `ListeThemes` in evaluations. |
