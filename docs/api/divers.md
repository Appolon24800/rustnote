# Home, notifications and other pages

## PageAccueil

Both spaces use `7`, `Onglet_Accueil` in the mobile declarations.
The request supplies boolean `avecConseilDeClasse` by default. The
mobile caller can include typed date `dateGrille`, an `EDT` object
with date or cycle context, and `widgets` to refresh selected parts.
That partial fetch and its exact wire types are unverified.

```json
{"avecConseilDeClasse":true}
```

| Response key | JSON type | Meaning |
| --- | --- | --- |
| `dateSelectionnee`, `jourCycleSelectionne` | typed date, integer | Timetable date and day. |
| `ListeCours`, `prefsGrille`, `avecCoursAnnule`, `absences`, `recreations` | array, object, boolean, object, typed list | Daily timetable data from the same consumer as [edt.md](edt.md). |
| `premierePlaceHebdoDuJour`, `debutDemiPensionHebdo`, `finDemiPensionHebdo` | integers | Timetable slot indices. |
| `estDansUnePeriodeDeDeconnexion`, `infosDroitDeconnexion` | boolean, object | Whether account disconnection limits apply and which pages are affected. |
| `vieScolaire` | object | String `L`, typed `listeAbsences`. |
| `travailAFaire`, `agenda` | objects | `listeTAF` and `listeEvenements` respectively. |
| `notes`, `competences` | objects | Typed `listeDevoirs` and `listeEvaluations` respectively, both with a `page` target. |
| `devoirSurveille`, `elections`, `documentsASigner` | objects | Exams, elections and document signature count. |
| `enseignementADistance`, `kiosque`, `lienUtile`, `partenaireCDI` | objects | Remote classes, resource kiosk, links and CDI partner. |
| `autorisationKiosque`, `penseBete`, `QCM` | boolean, objects | Student-only observed widget fields. |
| `voteElecMembreBureau`, `voteElecElecteur` | objects | Parent-only election widgets observed. |
| `actualites`, `discussions`, `menuDeLaCantine`, `conseilDeClasse`, `prochaineDate` | optional, unverified | Other widgets and next date, read by the consumer when present. |

```json
{"dateSelectionnee":{"_T":7,"V":"21/09/2026"},"jourCycleSelectionne":0,"avecCoursAnnule":true}
```

The home response can omit entire widgets. Follow `page.Onglet`
and the child's member reference to open the full page. Parent home
fixtures include both children in separate calls on one session.
[Student fixture](../../fixtures/demo/PageAccueil_student.json) ·
[Second child fixture](../../fixtures/demo/PageAccueil_parent_child2.json)

## SaisieAccueil

Both spaces register the home widget write on `7). The request
class sends edited `listeActualites`, `listeAbsences` or
`incidents` as typed lists. The absence serializer copies
`estLue`, `justification`, `motifParent` and
`parentAAccuseDeReception`. It can include typed list `documents`
with string `idFichier` and `url` per item. The incident
serializer includes boolean `estVise`. The news branch is
described in [actualites.md](actualites.md).

```json
{"incidents":{"_T":24,"V":[{"N":"<event-id>","estVise":true}]}}
```

The example shows the source-derived list shape. Effective student
and parent edit rights depend on the widget and the school. The
exact response and write payload variants remain unverified. Reload
`PageAccueil` after an accepted write.

## CentraleNotifications

Both spaces accepted `{}` on tab `7`. The official notification
button can open from the active tab and calls without data to list
notifications. The response has integer `nbNotifs` and typed
`liste`. Sections contain string `L` and `ident` and a typed
`liste` of entries. Entries can have integer `type`, `action`
and `compteur`, string `id`, typed text `titre` and `message`,
and typed enum set `modalites`. One parent entry had
`type:2, action:2` and `id:"insh_IdDiscussions"`. Other action
enums and mutation responses remain unverified. The request class
also handles actions that change state, so use the empty request
when polling.

```json
{"liste":{"_T":24,"V":[]},"nbNotifs":0}
```

[Student fixture](../../fixtures/demo/CentraleNotifications_student.json) ·
[Parent fixture](../../fixtures/demo/CentraleNotifications_parent.json)

## PageMenus

Both spaces use `10`, `Onglet_Menus`. Send a typed local date,
`{"date":{"_T":7,"V":"21/09/2026"}}`. The request class returns
`AvecRepasMidi` and `AvecRepasSoir` booleans, typed cycle
`DomaineDePresence`, and typed lists `ListeAllergenes`,
`Listelabels` and `ListeJours`. A day has typed `Date` and
typed `ListeRepas`. A meal has integer `G`, string `N` and
typed `ListePlats`. A course has integer `G` and typed
`ListeAliments`. The picker follows `DomaineDePresence`.
The response shape for days outside the calendar is unverified.

```json
{"ListeJours":{"_T":24,"V":[{"Date":{"_T":7,"V":"21/09/2026"}}]}}
```

[Menu fixture](../../fixtures/demo/PageMenus_student.json)

## PageEquipePedagogique

Both spaces use `37`, `Onglet_EquipePedagogique`. The demo
accepted `{"eleve":{"N":"46#…","G":4},"classe":{"N":"23#…"}}`.
The official page supplies the student context. The response's
`liste` is a typed list of staff with string `L` and `N`,
integer `G` and `P`, nullable string `email` and typed
`matieres`. Each subject has string `L`, `N` and can have
`volumeHoraire` such as `"3h00"`. The consumer can also
display role or staff category. The contact action uses messaging
when permissions allow.

```json
{"liste":{"_T":24,"V":[{"email":null,"matieres":{"_T":24,"V":[{"volumeHoraire":"3h00"}]}}]}}
```

[Staff fixture](../../fixtures/demo/PageEquipePedagogique_student.json)

## PageInfosPerso and iCalendar

Both spaces use `49`, `Onglet_InfosPerso`, with no data.
`Informations` is an object with string fields `adresse1` through
`adresse4`, `codePostal`, `ville`, `province`, `pays`, `eMail`,
`telephonePortable` and `indicatifTel`. The student response can
include string `numeroINE`. The parent includes
`nom`, `prenoms` and `civilite`. Parent-only keys observed
include `Autorisations` as an object and `envoiMailActif` as
a boolean. The request class also reads optional
`messagerieActualiteSignature`, unverified on the demo.

`iCal` contains booleans `avecLienPerso`, `avecAgenda`,
`avecUniquementMesEvenementsAgenda`, `avecEDT` and typed list
`liste`. An entry carries integer `G` and `P` and string
`L`, `paramICal` and `paramSuppl`. Parent entries can have
`N`. Student entries can have booleans `exportAgenda` and
`exportEDT`. The calendar URL uses
`ical/<nom>.ics?icalsecurise=<paramICal>&version=<versionPN>`,
adding `&param=<paramSuppl>` when available. Resolve against the
instance root. The URL generation helper uses the selected
calendar article's `nom`. The student article is
`mesinformations`. The URL fetch was not tested.

```json
{"iCal":{"avecLienPerso":true,"avecAgenda":false,"avecUniquementMesEvenementsAgenda":false,"avecEDT":true}}
```

The official page requests account information on `49`.
Pronotepy's iCal helper calls on `16`, targets
`mesinformations` and always adds `param`. The official
helper chooses the article name and conditionally adds `param`.
[Student fixture](../../fixtures/demo/PageInfosPerso_student.json) ·
[Parent fixture](../../fixtures/demo/PageInfosPerso_parent.json)

`SaisieParametresiCal` is the save call for the active account
or agenda tab, `49` or `9`, available when the export options
permit edits. The request class forwards booleans `exportEDT`,
`exportAgenda` and `exportUniquementMesEvenementsAgenda`, each
omitted if the corresponding option is unavailable. For example,
`{"exportEDT":true}`. The consumer can show a string `message`
from the write report. The live write payload and response remain
unverified.

## FicheEleve and PageMesEnfants

`FicheEleve` belongs to the shared student record component.
The demo returned `{}` in both spaces on `19` for data
`{"eleve":{"N":"46#…","G":4}}`. The caller consumes
`Identite`, `Scolarite`, `Responsables`, `listeTypesProjets`,
`listeMotifsProjets`, `listeAttestations` and
`listeMemosEleves` in spaces with access. The mobile tab
binding, field types and availability remain unverified.

`PageMesEnfants` is the parent tab `22`. Call with no data
and the selected child in the signature. The demo returned
`mangeALaCantine`, `allergiesModifiables` and
`regimesAlimentairesModifiables` as booleans and `numeroINE`
as a string. `droitImage`, `informationsCompte`,
`infosMedicales`, `allergies`, `autorisationSortie`,
`listeProjets` and `restrictionsAlimentaires` are objects.
Use the settings and rights when displaying account information.
[Child account fixture](../../fixtures/demo/PageMesEnfants_parent.json)

## PageAgenda

Both spaces use `9`, `Onglet_Agenda`. `NumeroSemaine` is an
integer school cycle. The four flags in the example are booleans.
`listeFamillesFiltre` is a typed filter or null.

```json
{"NumeroSemaine":4,"avecEventsPasses":true,"uniquementMesEvenements":false,"avecRdvPartages":true,"AvecListeClasses":true,"listeFamillesFiltre":null}
```

`ListeEvenements` is a plain array. Each event can have string
`L`, `N` and `CouleurCellule`, integer `G`, typed
`DateDebut`, `DateFin`, `datePublication`, typed
`Commentaire`, lists `listeFichiers` and `listeEleves`, and
boolean `estConseilClasse` and `estPeriodique`.
`listeFamilles` and `listeJourDansMois` are typed lists.
`dateDebutPrevisionnel` and `dateFinPrevisionnel` are typed
dates. `AvecExportiCal`, `ParametreExportiCal` and
`ListeClassesGroupes` are optional consumer fields, unverified
in these captures. To show event details, read the selected event and
its attachment list. [Agenda fixture](../../fixtures/demo/PageAgenda_student.json)

## RDV

Both spaces use tab `284`, `Onglet_RDV`. The mobile list
request sends string `type` and boolean `avecRdvPasses`.

```json
{"type":"rdvcr_RDV","avecRdvPasses":false}
```

The demo returned typed lists `listeRDV` and `lieux`.
`listeRDV.V` was empty. Location entries have `L`, `N`,
`G` and `P`. The parent response adds string `telephone`
and `indTelephone`. Requests for availability, booking and
changes, and populated appointment fields remain unverified.
[Appointment fixture](../../fixtures/demo/RDV_parent.json)

## SaisieParametresUtilisateur

The shared preference manager sends `{"parametres":{}}`, with
the changed settings object, in the active tab in either space.
The empty object shows the outer request shape. Start from the
`parametresUtilisateur` object supplied by
`ParametresUtilisateur`. The response handler only signals
success. Exact editable fields, tab constraints and the response
payload remain unverified. The demo capture excluded preference
writes.

## Other mobile pages

These mappings come from the mobile declarations and request
catalogue. Their live payloads and permissions are unverified.

| Area | Tabs and functions |
| --- | --- |
| Internships | `288` search process, `42` end-of-internship record, `101` offers. Includes `ListeRechercheDeStage`, `ListeEtapesDemarcheRechercheDeStage` and `ListeOffresStages`. |
| Educational forum and quizzes | `275` uses `ForumPedagogique`. Quiz links can come from lessons, evaluations and home. Shared requests include `ListeQCMQuestions` and `listeQCMCumuls`. |
| Kiosk, textbooks and media centre | The home kiosk uses `listeRessourceKiosque`. Tab `250` uses `ManuelsNumeriques` and `listeManuelsRessourcesGranulaires`. `MediaCentre` is registered only in the student bundle. |
| Documents and signature | Tab `148` is the document inbox. The home widget can notify about pending signatures. The catalogue registers `URLSignataire`, `SaisieConsultationDocument`, `SaisieAccuseReceptionDocument` and shared PDF generation. |
