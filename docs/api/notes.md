# Grades and report cards

## DernieresNotes

Both mobile spaces call on `198` from the recent grades declaration.
Use the selected entry for `G:198` in the resource's period map.
The key is capitalized, unlike recent evaluations.

```json
{"Periode":{"N":"105#…","G":2}}
```

| Response key | JSON type | Meaning |
| --- | --- | --- |
| `listeDevoirs` | typed list | Graded assignments. The interface sorts by descending `date`. |
| `listeServices` | typed list | Subject services. The client joins each assignment's `service.V.N` to an entry. |
| `moyGenerale`, `moyGeneraleClasse` | typed grades | Student and class overall averages. The UI shows the pair when both values are present and nonempty. |
| `baremeMoyGenerale`, `baremeMoyGeneraleParDefaut` | typed grades | Actual and default overall scales. |
| `avecDetailDevoir`, `avecDetailService` | booleans | Whether the interface permits switching to assignment and service details. |

An assignment record has string `N`, integer `G`, date `date`,
reference objects `service` and `periode`, list `ListeThemes`,
and string `commentaire`. The typed grades are `note`, `bareme`,
`baremeParDefaut`, `moyenne`, `noteMax` and `noteMin`.
`coefficient` is numeric. `estEnGroupe`, `estFacultatif`, `estBonus`
and `estRamenerSur20` are booleans. A service has `L`, `N`, `G`,
`ordre`, `couleur`, boolean `estServiceEnGroupe` and typed grades
`moyEleve`, `baremeMoyEleve`, `baremeMoyEleveParDefaut`,
`moyClasse`, `moyMin` and `moyMax`.

```json
{"listeDevoirs":{"_T":24,"V":[{"note":{"_T":10,"V":"19"},"bareme":{"_T":10,"V":"20"},"coefficient":1.0}]}}
```

Parse decimal commas. The capture has plain numeric strings. The
protocol also carries pipe-prefixed numeric codes such as `|1`. The `V` string
can be empty or nonnumeric. Keep it losslessly before interpreting the
grade. Nullability outside the demo records is unverified.
[Grades fixture](../../fixtures/demo/DernieresNotes_student.json)

## ListePeriodes, ListeServices and ListeAppreciations

The shared list requests are registered in the deferred student and
parent bundles. Registration alone does not grant access. The mobile
grade and report selectors use the resource period map from
`ParametresUtilisateur`. These fallback calls returned `{}` in both
spaces on the tabs below. Their nonempty response contracts remain
unverified for the two mobile roles.

| Function | Tab used in probe | Example request data | Source consumer |
| --- | --- | --- | --- |
| `ListePeriodes` | `198` | `{"eleve":{"N":"46#…","G":4},"classe":{"N":"23#…"}}` | The shared selector gets the filtered periods. The list class also accepts period and framework context from navigation. |
| `ListeServices` | `198` | `{"Ressource":{"N":"23#…"},"Eleve":{"N":"46#…","G":4},"Periode":{"N":"105#…","G":2}}` | Optional element keys `Professeur` and `Pilier`. The class expects `services` as a list and recurses into nested `services`. Missing `classe` and `groupe` are filled client-side. |
| `ListeAppreciations` | `13` | `{}` | Shared list class. The mobile report gets published text from `PageBulletins`. |

## MethodeCalculMoyenne

Both spaces accepted tab `198`. The mobile grade details open this
call in the active grade or report tab. Send element references for
`eleve`, `classe`, `service` and `periode`. The server chooses between
`periode` and `calendrier`, with the inactive one set to null. The
calculation flags are booleans. `genreNotation` is numeric and `module`
is optional in the request class, with its mobile wire type unverified.

```json
{"eleve":{"N":"46#…","G":4},"classe":{"N":"23#…"},"service":{"N":"131#…","G":1},"periode":{"N":"105#…","G":2},"calendrier":null,"pourMoyenneNette":false,"ordreChronologique":false,"moyenneTrimestrielle":true,"avecCorrection":false,"avecCorrectionAnnuelle":false,"genreNotation":1}
```

`FormuleHTML`, `FormuleLegende` and `FormuleWAI` are all typed HTML
objects with `_T:27` and string `V`. The optional title keys
`titreFormule` and `titreFenetre` are used by the desktop UI and were
absent on mobile.
`{"FormuleHTML":{"_T":27,"V":"<p>Fixture text</p>"}}` shows the shape.
[MethodeCalculMoyenne fixture](../../fixtures/demo/MethodeCalculMoyenne_student.json)

## PageBulletins

Both spaces use `13` for report cards. Tab `41` uses the same class
for class council and is unverified live. Select `periode` from the
period list for that tab. The mobile page can call with the period
selected and let the request class supply default empty student and
class elements. The demo accepted explicit values.

```json
{"eleve":{"N":"46#…","G":4},"classe":{"N":"23#…"},"periode":{"N":"105#…","G":2}}
```

| Response key | JSON type | Meaning |
| --- | --- | --- |
| `Classe`, `eleve` | typed objects | Class and student identities. |
| `ParametresAffichages` | typed object | Column, period and report display settings. |
| `ListeServices`, `ListeSurMatieres` | typed lists | Subject and summary rows. |
| `General` | typed object | Overall `MoyenneEleve` and `MoyenneClasse`. |
| `ListeAbsences` | typed object | String summaries `strAbsences`, `strRetards`, `strPunitions`, `strSanctions`. |
| `Orientation`, `ParcoursEducatif`, `ObjetListeAppreciations` | typed objects | Orientation rubrics, educational pathways and general comments. |
| `ListeAttestations`, `listeAttestationsEleve`, `ListeStages`, `listeEngagements`, `listeMentions`, `listePiliers` | typed lists | Certifications, placements, commitments, mentions and competency domains. |
| `Editable`, `existeServiceAvecNotes`, `existeServiceSansNotes`, `afficherScoreBilanFinDeCycle` | booleans | Edit, grading and end-of-cycle report flags. |
| `TypePositionnementClasse`, `nbAppreciationsRemplies` | integers | Positioning mode and comment count. |
| `graphe` | string | Graph data, empty in the fixture. |
| `baremeParDefaut` | typed grade | Default scale. |
| `Message`, `strInfoDatePublication` | optional strings | Unavailable report and publication notice branches. Unverified. |
| `listeAnnotations`, `listeAccusesReception`, `NoteBareme` | optional | Annotation, acknowledgment and scale variants. Unverified. |

The subject row consumer reads `Matiere`, `ListeProfesseurs`,
`ListeAppreciations`, `ElementsProgrammeBulletin` and grade fields
`MoyenneEleve`, `MoyenneClasse` and `Coefficient`. The records use
capitalized keys here and lowercase keys in `DernieresNotes`.

```json
{"Editable":false,"existeServiceAvecNotes":true,"baremeParDefaut":{"_T":10,"V":"20"}}
```

[Report card fixture](../../fixtures/demo/PageBulletins_student.json)

## PageReleve

The mobile grade report tab `12` calls `PageReleve` in both spaces.
It chooses the period from the resource's `12` entry. The request
class sends references as in
`{"eleve":{"N":"46#…"},"periode":{"N":"105#…","G":2}}`.
It adds optional `classe` if a class was supplied. The consumer reads
`Message`, `Classe`, `strInfoDatePublication`,
`ParametresAffichages`, `ListePeriodes`, `ListeSurMatieres`,
`ListeServices`, `Editable`, `NbrMaxDevoirs`, `General` and
`listeAccusesReception`. This tab was not probed, so its live response
shape and nullability remain unverified.

## Report PDF download

The official print action on `13` or `100` calls `GenerationPDF`.
Access depends on the report's print permission. The mobile client
passes integer `genreGenerationPDF` of `2` for a report or `17` for
a competency report. `periode` is a reference. `avecCodeCompetences`
is boolean. `options` is an object built by the reporter, and the
request can add optional `cloudcible` for export.

```json
{"genreGenerationPDF":2,"periode":{"N":"105#…","G":2},"avecCodeCompetences":false,"options":{"adapterHauteurService":false,"portrait":true,"taillePolice":6.5,"taillePoliceMin":5,"taillePolicePied":6.5,"taillePolicePiedMin":5,"hauteurServiceMin":10,"hauteurServiceMax":15,"piedMonobloc":true,"gererRectoVerso":false,"desEleves":false}}
```

An empty `options` object is refused: on 2026-12-05 the demonstration
instance answered it with `Erreur: true` inside the signature block and no
data, and answered the options above with the URL of a PDF of 50,148 bytes.
`pronote_protocol::api::report_options` holds them.

The client opens returned string `url` relative to the instance if
needed. The response can instead include string `message`. The cloud
flow uses `OAuth2` and `idOAuth2`. The client does not calculate the
report file URL locally. Generation, exact mobile print options and
URL response were not tested.
