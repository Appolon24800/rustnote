# Empty and conditional responses

The tables distinguish demo observations from the 2026.2.9 mobile
consumers' static contracts. A field in a static branch may be absent.
Here **element** and **list** refer to `_T:24` with object and array
`V`, except where marked plain. Dates use `_T:7`; rich text uses `_T:21`
on the examples in this document. `N` is an opaque string, `G` an integer
kind unless specified, `L` a string label.

## News and surveys

The [news list probes](actualites.md#pageactualites) populated modes and
categories on tab `8`, with no news rows. The following item and detail
fields are **static** from `moteurinfosondage.js`,
`interfacepageinfosondagepn.js` and `interfaceconsultinfosondage.js`.

| Branch | Fields and use |
| --- | --- |
| List (`genreRequeteActualite:0`) | `listeModesAff` plain array. Each row has integer `G` and `listeActualites` list. Row IDs and label use `N/L`. The consumer reads booleans `estInformation`, `estSondage`, `estAuteur`, `estPartage`, `publie`, `lue`, `estVerrouille`, `reponseAnonyme`; date `dateDebut`, `dateFin`; elements `nature`, `elmauteur`, `public`; and `informationListeContenu` for the item preview. `pourcentRepondu` and `nbIndividusSansReponses` are numeric. |
| Detail (`genreRequeteActualite:1`) | Send integer `modeAffActu` and `actualite` as the selected full row object. Merge returned `detailsActualite` object into that row. It can supply `listeQuestions`, `listeModalitesParPublic`, `listePublicEntite` and `listePublicIndividu`. |
| `listeQuestions` rows | String `titre` and `texte` (may contain rich text), integer `rang`, `indice`, `genreReponse`, `tailleReponse`, `nombreReponsesMax`; booleans `avecAR` and `avecMaximum`; lists `listeChoix`, `listePiecesJointes`; `reponse` with `avecReponse` and `valeurReponse`. |
| Answers | Integer `genreReponse`: `0` receipt, `1` free text, `2` single choice, `3` multiple choice, `4` information without receipt, `5` unanswered variant. Choice items have ordered labels; the interface uses the question's `listeChoix` to display and validate selections. The nonempty wire shape of `valeurReponse` for choice sets was not captured. |

Use the active mode to resolve a target before requesting details. The
published result attachment and acknowledgment operations are in
[writes](ecritures.md#news-and-home).

`PageActualitesResultats` on `8` is a static author-side read. Send
`actualite` and boolean `avecCumulClasses`. The response `listeQuestions`
joins to the source questions by `N`, and each result question supplies
typed `listeRepondant`. The client builds the respondent tree from
boolean `estCumul` and numeric `NumeroArticleLigne`, `NumeroArticlePere`
and `niveauCumul`. The UI restricts expansion for anonymous results.

## Message details

**Demo verified, parent tab `131`.** Fetch `ListeMessagerie` with
`{"avecMessage":true,"avecLu":true}` under the selected child and keep
the current response's `listePossessionsMessages.V` in its original
order. Use the same child and session for `ListeMessages`:

```json
{
  "message":{"N":0},
  "marquerCommeLu":false,
  "nbMessagesVus":20,
  "estNonPossede":false,
  "listePossessionsMessages":[{"N":"108#…"},{"N":"108#…"}]
}
```

In the fixture list, the parent discussion placeholder is `"0"`;
the official element deserializer converts it to numeric `0` before
re-serializing it. The message field is the selected row's element
identity (`N`, plus `G/L` if present). The request uses a plain
possession array. Add `estSousDiscussion:true` only for a discussion
with positive `profondeur`. Five parent threads, including two nested
ones, returned messages with these arguments. The earlier stale
response contained empty `listeMessages` and
`messageErreurActualisation`; reload the thread list on that error.
Keep `marquerCommeLu:false` for a read-only fetch.

| Response key | Shape and use |
| --- | --- |
| `listeMessages` | Typed list. Entries identify `N`, `messageSource` and `possessionMessage` elements. |
| `listeMessages[].contenu`, `estHTML` | String or `_T:21` HTML, and boolean describing which render path to use. |
| `listeMessages[].date`, `libelleDate` | Date and formatted timestamp string. |
| `listeMessages[].emetteur`, `estUnAparte`, `estNonPossede` | Booleans for sent by account, aside, and non-owned message. |
| `listeMessages[].public_gauche`, `public_droite`, `hint_gauche`, `hint_droite`, `nbPublic` | Participant labels/tooltips (strings) and available participant count (integer). |
| `messagePourReponse`, `listeBoutons` | Reply context element (`N/G` and integer `nbDestinataires` if present) and reply button list (`G/L`). |
| `nbPossessionsMessage` | Integer total for the conversation/pagination UI. |
| `nbMarquerLu`, `messageErreurActualisation` | Optional integer read-count delta or string stale-selection error. `nbMarquerLu` is read by the static client; the read-only request did not exercise it. |
| `listeMessages[].listeDocumentsJoints` | Static; list of message attachments when present. |

[Same-session list](../../fixtures/demo/ListeMessagerie_parent_pass2.json) ·
[Root thread](../../fixtures/demo/ListeMessages_parent_thread1.json) ·
[Nested thread](../../fixtures/demo/ListeMessages_parent_thread2.json)

## Agenda and appointments

`PageAgenda` on `9` returned events in both spaces. [Live agenda
fixture](../../fixtures/demo/PageAgenda_student.json). Keep
`ListeEvenements` as a plain array in the wire decoder. Entries use
dates `DateDebut`, `DateFin`, `datePublication`, strings `L`, `N`,
`CouleurCellule`, `Commentaire`, integer `G`, booleans `estConseilClasse`,
`estPeriodique`, optional `journeeEntiere`, attachment list `listeFichiers`,
and optional array `listeEleves` of strings. The response includes typed
lists `listeFamilles` (`G/L` category), `listeJourDansMois` (month days)
and typed `dateDebutPrevisionnel`, `dateFinPrevisionnel`.
Static optional fields: `lieux` location list, `ListeClassesGroupes`
class/group list (items may carry `niveau` and `EPeda`), boolean
`AvecExportiCal`, and `ParametreExportiCal` calendar options. The client
normalizes location/room choices and sorts events into days.

`RDV` on `284` takes `{"type":"rdvcr_RDV","avecRdvPasses":false}` in
the official caller. The earlier [parent capture](../../fixtures/demo/RDV_parent.json)
with numeric `type:0` has empty typed `listeRDV`, typed `lieux` (`N/L/G/P`)
and telephone strings `telephone`, `indTelephone`. Nonempty appointment
shapes below are **static**, from `moteurrdv.js`, `interfacerdv.js` and
`fenetreeditionrdv.js`.

| Object | Fields consumed |
| --- | --- |
| `listeRDV` item | `N/L/G`, appointment `etat`, boolean `estRdvDeSerie`, `estRdvSessionSerie`, `estResponsableRDV`, typed `session` and optional selected `creneau`, `eleveConcerne`, lists `listeParticipantRDV`, `listePJ`, strings `motifRefusAnnulation`, `telephone`, `indTelephone`. Series may have integer `nbTotalRdvDeSession` and participant arrays by slot status. |
| `session` | `N/L`, `natureRDV`, strings `sujet`, `description`, numeric `duree`, boolean `avecPresenceEleve`, element `responsableRDV`, list `listeCreneauxProposes` and optional `listePJ`. |
| `creneau` | Reference plus date `debut`, meeting `modalite`, `etat`, optional place element `lieu`, and boolean `estSupprimable`. |

The shared read class also handles `rdvcr_Disponibilites` and
`rdvcr_VerifierCreneaux`. The caller sends organiser, attendee/child
references, duration and candidate slots before saving. Neither
alternate response was captured. [Booking writes](ecritures.md#appointments-and-internships)
describe how the selected session and slot are serialized.

## Internship

Both spaces declare `288` for searching, `42` for the stage record
and `101` for offers.

| Function | Request and reply |
| --- | --- |
| `ListeRechercheDeStage`, `288` | Initial no-data read **verified** in [student fixture](../../fixtures/demo/ListeRechercheDeStage_student_pass2.json): `listeSessionsStages` items have `N/L`, boolean `avecSaisie`, list `listeNaturesDemarche`. The consumer also expects `listeEtatsAvancement`, optional `listeClassesGroupes`, and each class/group's `listeSessionsPourRessource` in other roles. |
| `ListeRechercheDeStage`, session view | **Static:** data `session` and optional `ressource` elements. `listeDemarches` is a list of records with hierarchy (`estCumul` bool, `pere` reference), `etatsAvancement` list, `entreprise` element, `avecSaisie` and `estUneDiscussion` bool, `listePossessionsMessages` list. Reply also consumes numeric `tailleMaxCommentaire`, booleans `existeStageTrouve`, `existeStageEnBase`, `listeEntreprisesSaisie` and `referent`. |
| `ListeEtapesDemarcheRechercheDeStage`, `288` | **Static:** send `action` and `session` elements from the selected search. `listeEtapes` rows extend the selected action with event details and attachment `listePJ`; the action editor consumes `listeStatutsEtape` and status/notes in the tracked steps. |
| `ListeOffresStages`, `101` | No-data read **verified** in [student fixture](../../fixtures/demo/ListeOffresStages_student_pass2.json). `listeEntreprises` items have `N/L/G`, strings `nomCommercial`, `adresse1` to `adresse4`, `codePostal`, `ville`, `commentairePublie`, `numeroMobile`, `indMobile`, `numeroFixe`, `indFixe`, `numeroFax`, `indFax`, `email`, typed raw string `siteInternet`, booleans `estSiegeSocial` and `estPublie`, list `listeMetiers`, element `activite` and list `listeOffresStages`. Offer fields: `N/G`, `sujet` element, strings `sujetDetaille`, `commentaire`, `duree`, `siteWeb`, integers `dureeEnJours`, `nbPropose`, `nbPourvus`, date `date`, list `periodes`. |
| `PageStage.General`, stage context | **Static:** sends `Eleve:{N:…}` plus optional boolean `avecUniquementStagiaire`. Reply lists `Stages`, `Evenements` (optional `couleur`), `Lieux`, optional `Sujets`, and `dateFinSaisieSuivi`. |
| `PageAppreciationFinDeStage`, `42` | **Static:** sends `eleve` and `stage` elements. Reply `stage` has lists `maitreDeStage`, `referents`, `listeResponsables`, `suiviStage`. Contact rows can have boolean `avecEditionAppreciation` and `appreciation`. Tracking rows are sorted by date then label/reference. `listeDJEleve` is the attachments list that the mobile caller receives as `listePJEleve`. The client also uses `periode` and `periodeDebutFin` for display. |

## Forum

**Demo verified:** `ForumPedagogique` on `275` with
`{"type":"fpcr_Sujets"}` returned [one list row](../../fixtures/demo/ForumPedagogique_student_pass2.json).
`listeSujets` is typed; rows contain string `N`, `strAuteur`, `titre`,
`genreModeration`, `etatPub`; element `matiere` (`N/L/couleur`); list
`listeThemes` (`N/L`); typed dates `heureAvant`, `heureApres`,
`dateTri`; set `roles`; integers `nbNonLu` and `nbMembres`. The two
hour fields used the date sentinel `30/12/1899` in this response;
render the time portion for disconnection hours.

**Static:** request `type:"fpcr_Posts"` with `sujet` element and
booleans `avecSujet`, `modeVisuMembre`, `uniquementModeration`.
The request can add `postMarqueur` element and string `marqueur`
(`before`, `after`, `current` for paging). Reply fields are `sujet`,
`listePosts`, booleans `before`/`after`, and elements `loaderPostBefore`
and `loaderPostAfter`. Posts contain `N`, strings `contenu`, `strAuteur`,
`strDate`, optional reply quotation strings `contenuSource` and
`strAuteurSource`, booleans `nonLu`, `estAuteur`, `estImportant`,
and moderation header `etatHeader` and `actions` set. `fpcr_DetailSujet`
returns a `sujet` for the editor; `fpcr_ExclusSujet` returns typed lists
`listeMembres` and `listeExclus`. On rejection the posts caller
refreshes the topics. [Forum writes](ecritures.md#quizzes-and-forum).

## Quizzes

These shapes are **static** from `interfacepageqcm.js`,
`objetvisueleveqcm.js`, `objetrequeteqcmquestions.js` and the
`SaisieQCMReponses` serializer. Use the QCM execution reference from
the home/lesson/assignment entry. Quiz reply and review run in the
current quiz context (`87`, `Onglet_QCM_Reponse`, for execution).

| Function | Reply |
| --- | --- |
| `ListeQCMQuestions` | Review path taking the current `param` object (`action:"get"`, integer `indiceQuestion`, `numeroExecution`, `element` reference and boolean `pourInitialisation`). String `message` can replace `QCM`. `QCM` is an object containing plain `listeQuestions`. Question items carry identity/index (`N/G`, integer `position`), `enonce`, optional `image`, `mp3`, `mp3name`, `url`, `qualif`, integer `longueurReponseEpellation`, and plain array `listeReponses`. Choice/matching rows can include `associationA` and `associationB`. During review the UI also reads `reponsesRepondant`, `note`, `noteEleve`, `estAnnotee`. Media and answer properties depend on question kind. |
| `listeQCMCumuls` | `listeQCM` plain array with parent pointers `positionPere` (integer) and element positions `P`. QCM leaf fields include objects `proprietaire`, `matiere`, `niveau`; the consumer synthesizes expandable grouping nodes. Optional string `message`. This shared selector was not verified on either mobile role. |
| `SaisieQCMReponses` | Reply can include `etatCloture`, plain array `listeQuestions` with the same nested `listeReponses`, integers `nbQuestRepondues`, `nbQuestBonnes`, `nbQuestFausses`, `nbQuestPartielles`, `indiceProchaineQuestion` and array `indicesARefaire`. The client uses these to advance/retry or display the attempt summary. It creates list wrappers locally. |

## Kiosk, textbooks and media centre

| Function | Demo and consumer |
| --- | --- |
| `ManuelsNumeriques`, `250` | No-data entry point. **Verified** `kiosque.listeRessources` in the [student fixture](../../fixtures/demo/ManuelsNumeriques_student_pass2.json). Uses the same resource rows as the [home kiosk](accueil.md#other-widgets), sorted by title. |
| `listeRessourceKiosque`, current tab | **Verified empty object** on `7` with `{genresApi:{_T:26,V:"[]"}}`. The static basket dialog consumes `listeRessourceKiosque` as a typed list, with `ressource` element, `commentaire` string and grouping `pere`/deployment fields. Shared dialog context can supply a nonempty `genresApi` enum set. |
| `listeManuelsRessourcesGranulaires`, current tab | **Verified empty object** on `250` with the same empty enum set. The consumer passes `listeRessources` (typed list) to the manual-link picker. `genresApi` filters supported actions (`0` basket, `1` homework file, `2` grade, `3` lesson content, `4` assigned work). |
| `MediaCentre`, student `289` | **Verified empty object** in the [student fixture](../../fixtures/demo/MediaCentre_student_pass2.json). The static consumer expects `liste`, a typed resource list, and groups by each row's `typePresentation` element, with `code` and display label. |

Partner URLs and basket changes are in [writes](ecritures.md#kiosk-and-partners).

## Document inbox and signatures

`Casier` on `148` with `{"genreRequeteCasier":0}` is **demo verified**.
The [student response](../../fixtures/demo/Casier_student_pass2.json)
echoes integer `genreRequeteCasier` and contains:

| Key | Shape and origin |
| --- | --- |
| `categories` | List of `N/L/couleur` shelving categories. |
| `listeBulletins`, `listeBilansPeriodiques` | Lists of report rows with `L`, `periode` and `classe` elements, boolean `estNonLu` and integer `genreDocumentConsultable` (observed `2` and `3`). |
| `diplome` | Element with `L`, booleans `estNonLu`, `estUnCFG` and integer `genreDocumentConsultable:1`. |
| `listeNaturesDocumentsAFournir` | Items have `N/L`, integer `genreDestinataireCollecte`, booleans `docDeposableALaDate`, `estDocADeposer`, `docConsultable`, `docEditable`, and attachment list `listePJ`. |
| `listeDocuments`, `listeDocumentsMembre`, `listeDocumentsCasier`, `listeDocumentsCasierEleve`, `listeDocumentsSignatureElecASigner` | Typed lists, empty in the response. The client adds local grouping/type metadata for school files, member files, inbox entries, student deposits and pending signatures respectively. |
| `listeProjetsAcc`, `listeBulletinsBIA` | Other typed collections from the shared static deserializer. Absent in this response. |

For static pending-signature rows, `utilitairedocumentsignaturecp.js`
reads `archive` and `demandeur` elements, date `dateEnvoi`, state
`etatDocument`, boolean `avecMultipleSignatures`, integers `nombreSigne`,
`nombreTotal`, and `signataires` list. Choose the active user's signer
reference. `URLSignataire` sends `{"typeAction":0,"signataire":{"N":"…"}}`
to sign, or `{"typeAction":1,"document":{"N":"…"}}` to view, on `148` or
from the stage document view. The consumer displays `message` in error
cases or opens returned `url`. Neither URL response was captured.

Other `Casier` variants `1` and `2` are shared collection views; `3`
queries categories; `4` queries criteria and categories. They are static
outside the inbox fixture. `SaisieCasier` and
`SaisieConsultationDocument` update inbox read state;
`SaisieAccuseReceptionDocument` is the separate report receipt action.
The latter sends `periode` and the generic write result is all the
consumer checks. See [document writes](ecritures.md#documents-and-rules).
