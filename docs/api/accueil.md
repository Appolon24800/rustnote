# Home and notifications

`PageAccueil` uses tab `7` in both mobile spaces. Send
`{"avecConseilDeClasse":true}` and, in the parent space, the selected
child's `Signature.membre`. The following map combines the
[student](../../fixtures/demo/PageAccueil_student.json) and
[second child](../../fixtures/demo/PageAccueil_parent_child2.json)
responses. The server may omit a widget, send `{}`, or send its empty
list. Keep those cases distinct when decoding and hide widgets whose
contents are unavailable.

The official mobile request can also carry `dateGrille` (typed date
or null), `EDT:{date:...}` (typed date or null), or `widgets` (array
of integer widget IDs). At initial display the student and parent
caller initializes both dates to null. The partial-read contract
is static. The relevant IDs in `enumere_widget.js` are
`0` discussions, `1` inbox, `4` class council, `5` menus, `6` school life,
`7` homework, `8` agenda, `9` news, `10` grades, `11` QCM, `12` timetable,
`14` kiosk, `16` exams, `18` competencies, `20` memo, `27` links, `28`
CDI, `40` elections, `42` remote learning, `57` election officer, `58`
voter and `60` signatures.

Here **list** and **element** mean typed `_T:24` wrapping an array and
object respectively. **Date** is `_T:7`, **grade** `_T:10`,
**HTML** `_T:21` in these records, **set** `_T:26`, and **photo** `_T:25`.
Element `N` is an opaque string, `L` a label, `G` an integer kind, `P`
an integer position; they need not all be present. The bullets call
out plain arrays separately.

## Timetable and connection hours

| Key | Type and use |
| --- | --- |
| `dateSelectionnee`, `jourCycleSelectionne` | Date and integer day in the active cycle. |
| `premierePlaceHebdoDuJour`, `debutDemiPensionHebdo`, `finDemiPensionHebdo` | Integer indices for the first daily slot and lunch interval. |
| `avecCoursAnnule`, `prefsGrille` | Boolean cancellation indicator and object with integer `genreRessource` for resolving grid preferences. The observed wire key begins with lowercase `a`; `objetrequetepageaccueil.js` looks up the uppercase form. |
| `ListeCours` | Plain array of timetable rows. Sort by date and slot. |
| `recreations` | List of breaks, each with string `L` and integer `place`. |
| `absences.joursCycle` | List of overlays. Each has integer `jourCycle` and `numeroSemaine` and a `DP` meal attendance object. Its observed `midi` object has string `hint` and `icone` with string `text` and optional boolean `check` or `delete`. |
| `estDansUnePeriodeDeDeconnexion` | Boolean marking the active disconnection interval. |
| `infosDroitDeconnexion.notes` | Integers `heurePublicationNote` and `nombreJoursDecalagePublicationNote`: publication hour and delay in days. |
| `infosDroitDeconnexion.taf` | Integers `heureDebutDesactivationPublication` and `heureFinDesactivationPublication`: homework publication blackout hours. |
| `infosDroitDeconnexion.messagerie` | Integers `heureAvantDeconnexion`, `heureApresDeconnexion`, boolean `avecJourFerieDeconnexion`, plain arrays of strings `listeJoursOuvresDeconnexion`, `listeJoursNonOuvresDeconnexion`. |

A `ListeCours` row has `N`, `G`, `P`, integer `place` and `duree`
in grid slots, date `DateDuCours`, color string `CouleurFond`, and
booleans `AvecCdT` and `AvecTafPublie`. `ListeContenus` is a list of
`{G,L,N?}` entries for subjects (`16`), teachers (`3`), rooms (`17`)
and other course labels. `cahierDeTextes` is an element with `N` and
list `originesCategorie`; use that current reference to open the
lesson log. [Full timetable contract](edt.md).

## School life and homework

`vieScolaire.L` is a heading string. `vieScolaire.listeAbsences` is
the list of school-life events. Use `G` to select the record variant:

| Variant | Fields beyond `N`, `G` |
| --- | --- |
| Absence (`13`) | `dateDebut`, `dateFin` dates; `ouverte`, `reglee`, `estMotifNonEncoreConnu`, `justifie`, `aJustifierParParents`, optional `avecSaisie` booleans; `etatJustification` integer; `NbrHeures` duration string, `NbrJours` number, `justification` string when present. `listeMotifs` is a list of `{L,N}`; `documents` is a list, empty in the home sample. |
| Delay (`14`) | `date` and integer `duree`, the justification flags, `justification` and `listeMotifs`. |
| Sanction (`42`), protective measure (`71`) | Dates `dateDemande`, `dateDebut`, `dateFin`; numeric `duree`; flags `estLieAUnIncident`, `estUneExclusion`; strings `commentaire`, `circonstances`; elements `nature`, `decideur`, `demandeur`; lists `documentsCirconstances`, `listeMotifs`; `interditAcces` set on the protective measure. `decideur` and `demandeur` can have a nested `fonction` element. |

`page` on an event has integer `Onglet`, an element `membre` with
`L/N/P`, integer `Absence` as event navigation context, and string
`message`. Use the child's resource and its known `G` when making the
next request. See [attendance](vie-scolaire.md) for the full page.

`travailAFaire.listeTAF` is a list with `N`, `G`, subject element
`matiere`, HTML `descriptif`, integer `ordre`, dates `pourLe` and
`donneLe`, strings `CouleurFond` and `couleurTexte`, numeric `duree`,
integer `niveauDifficulte`, and list `listeDocumentJoint`. Booleans
`TAFFait`, `avecRendu`, `peuRendre` and integer `genreRendu` govern
the done state and submission UI. The parent second child has an empty
list. The homework page uses different capitalization for its dates
and its attachment list. [Homework contract](cahier-de-texte.md).

## Grades, competencies and events

| Widget | Lists and fields |
| --- | --- |
| `notes` | Booleans `avecDetailDevoir`, `avecDetailService`. List `listeDevoirs`: `N/G`, date `date`, grades `note`, `bareme`, `baremeParDefaut`, elements `service` (`N/L/G/couleur`) and `periode` (`N/L`), and list `ListeThemes`. Use `page.periode` if present to open the matching period on tab `198`. |
| `competences` | List `listeEvaluations`, with `N/L/G`, date `date`, string `descriptif`, numeric `coefficient`, elements `individu`, `periode`, `matiere`, lists `ListeThemes`, `listePaliers`, `listeNiveauxDAcquisitions`. `matiere` includes `couleur`, `ordre` and `serviceConcerne` in these records. Each acquisition has `N/L/G`, string `abbreviation`, integer `ordre`, numeric `coefficient`, and elements `domaine`, `item`, `pilier`; `pilier` can have `ordre` and `strPrefixes`. `page.periode` points to the full tab `201` evaluation period. |
| `agenda` | `listeEvenements` is a plain array. Each has `N/L/G`, dates `DateDebut`, `DateFin`, `datePublication`, strings `Commentaire`, `CouleurCellule`, booleans `estConseilClasse`, `estPeriodique`, `journeeEntiere`, and list `listeFichiers`. `listeEleves` is a plain array of strings on some parent events. Full agenda is tab `9`. |
| `devoirSurveille` | `listeDS` is a list of tests with `N/L/G`, subject element `matiere`, string `couleur`, dates `dateDebut` and `dateFin`, and list `listeSalles` (`N/L`). |
| `QCM` | Student widget. `listeExecutionsQCM` and `listeDevoirs` are plain arrays, empty in the capture. The first is for quiz attempts, the second is for kiosk work. See [quiz fields](formes-vides.md#quizzes). |

## Other widgets

| Widget | Lists and fields |
| --- | --- |
| `enseignementADistance` | Boolean `actif` and list `jours`. A day has integer `G`, `date`, boolean `enEtablissement`, `aDistance`, `jourEntier`, sets `setOfDJCours` and `setOfDJTravaille` for half-days, and list `listeVisios` for video links (empty in the capture). |
| `autorisationKiosque`, `kiosque` | Student capability boolean and object with list `listeRessources`. An item has `N`, strings `titre`, `editeur`, HTML `description`, photo `logo`, booleans `avecLien`, `responsive`, set `apiSupport`, and lists `listeRessourcesAtomiques` and `listeMatieres`. Parent second child has an empty resource list. |
| `lienUtile` | String `titre` and list `listeLiens` with strings `L`, `commentaire`, `url`. An SSO link can instead use the partner action. |
| `partenaireCDI` | `{}` in the fixtures. The static consumer looks for `listeCDI`, a list with link `url` and boolean `avecDelegationAuth`. |
| `documentsASigner` | Integer `nombreDocumentsDocumentsSignatures`, the count of pending signatures. Opens the document inbox on tab `148`. |
| `elections` | List `listeElections`; empty both times. |
| `voteElecMembreBureau`, `voteElecElecteur` | Parent-only observed widgets with list `listeOperationsEP`; both empty. |
| `penseBete` | `{}` in the student response. The memo widget consumes string `libelle` when present. |

Other role-dependent sections in the client include
`actualites.listeModesAff`, `discussions.listeMessagerie`,
`menuDeLaCantine.listeRepas`, `conseilDeClasse.listeClasses` and
`casier.listeDocuments`. None appears in these two captures.

## CentraleNotifications

The mobile notification button can open on the active tab. Both roles
accepted `CentraleNotifications` on tab `7` with `{}` in the demo; the
official list caller omits data. `nbNotifs` is the integer badge count.
The list `liste` contains sections with string `L` and `ident` and a
nested list `liste` of entries:

| Entry key | Type and use |
| --- | --- |
| `id`, `compteur` | String action target and optional integer counter. |
| `type` | Integer: `0` orphan, `1` individual, `2` counter, `3` rolling item. The demo parent discussion entry has `2`. |
| `action` | Integer: `0` mark read, `1` close, `2` link, `3` no action. |
| `titre`, `message` | Typed HTML text. |
| `modalites` | Set: `0` zone, `1` history, `2` modal, `3` popup. |

The list and mutations share a name. The latter are static; see
[notification writes](ecritures.md#news-and-home). The
[student list](../../fixtures/demo/CentraleNotifications_student.json)
was empty and the [parent list](../../fixtures/demo/CentraleNotifications_parent.json)
contained a discussion counter.

## Home acknowledgments

`SaisieAccueil` on tab `7` saves edited news acknowledgments and survey
answers, absence read/receipt/justification fields, or incident receipt.
The homework checkbox uses `SaisieTAFFaitEleve`. The mobile home page
reloads its data after the acknowledgment write.
See [the exact write fields](ecritures.md#news-and-home).
