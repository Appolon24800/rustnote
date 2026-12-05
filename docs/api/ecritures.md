# Writes and action requests

These are the request data shapes in the student and parent mobile clients
for 2026.2.9. Send them under `dataSec.data`, on the tab described below.
Use [the member signature](tabs.md#parametresutilisateur) for child-scoped
parent actions. Registration of a shared request does not establish an
account's permission to call it.

**Static** applies throughout unless a live observation is specified.
In the payload maps, an element is a plain object with `N` (opaque string
for a saved record), optional `G` (integer) and `L` (string).
Some new rows have a numeric temporary `N`. Edited elements may have `E:1`
(create), `E:2` (modify), `E:3` (delete) or `E:4` (child changed).
The official outgoing element lists serialize to plain arrays; returned
lists usually use `_T:24`. Omit undefined optional keys. Date and HTML
values can still be typed on send.

All writes inherit transport errors and signature errors. `ObjetRequeteSaisie`
can refuse before sending in exclusive mode. The shared write handler reads
`dataSec.RapportSaisie` alongside `dataSec.data` and `Signature`. A report
with `_erreurSaisie_` or `_messagesErreur_` (array of strings), or a signature
with `Erreur` / `MessageErreur`, can produce an error or cancellation.
`titre_Messages_Erreur` can override the title. A write without a specific
reply check below uses that shared check and its completion callback.
Treat a fresh read as the check of persisted state when the reply is empty.

## Homework

**`SaisieTAFFaitEleve`** uses tab `88` (work), `89` (lesson log), or `7`
(home), from a student checkbox when allowed. `listeTAF` is an edit array
with the current assignment reference, `E:2`, and boolean `TAFFait`.

```json
{"listeTAF":[{"N":"147#…","E":2,"TAFFait":true}]}
```

Send `false` to uncheck. The completion callback refreshes or redraws
homework; it does not inspect a custom field. The student UI disables
the checkbox for some rendered submissions and QCM assignments.

**Live attempted:** on tab `88` both writes on the same assignment
returned `{}`. Independent reads before, after `true`, and after `false`
all returned `TAFFait:false`. The demo acknowledged the calls without
demonstrating the transition to done. The selected assignment had
`genreRendu:2` (PRONOTE file submission). The mobile homework UI
does not offer its manual done switch for that submission kind.
See the [request sequence](../../fixtures/requests.jsonl)
and [initial](../../fixtures/demo/PageCahierDeTexte_toggle_before.json),
[after done](../../fixtures/demo/PageCahierDeTexte_toggle_done.json) and
[after undo](../../fixtures/demo/PageCahierDeTexte_toggle_undone.json)
responses. Parent write permission remains unverified.

**Live repeated on 2026-12-05:** the opt-in test of the protocol crate
(`crates/pronote-protocol/tests/demo.rs`) made the same three calls on
tab `88` for an assignment with no rendition asked for (`avecRendu`
and `peuRendre` unset, `genreRendu` absent or `0`). Both writes were
acknowledged and `TAFFait` read back `false` after each, so nothing
needed putting back. No assignment of the demonstration instance is
known to change state from the student space. Which assignments accept
the done state there, and under what conditions, remains open.

**`SaisieTAFARendreEleve`** uses the active homework/log tab (`88`/`89`).
After upload, send `{"listeFichiers":[{"N":-1001,"E":1,"idFichier":"<upload-id>","TAF":{"N":"147#…"}}]}`.
The negative `N` is a temporary creation ID, and the upload helper generates
string `idFichier`. The serializer forwards its type unchanged. Removing a submission sends a
row with `E:3` and the `TAF` reference, without `idFichier` in the
delete caller. The callback refreshes the assignment. The button depends
on `peuRendre`, `genreRendu` and the existing submission; upload and
validation can fail separately.

## News and home

| Function and tab | Exact data fields and use | Reply and special cases |
| --- | --- | --- |
| `InfosDynamiquesMarquerLu`, startup/current tab | `{"tab":[...]}`. Array of `id` values from the startup messages, sent only if the user checks the read box. The consumer forwards IDs without conversion; their wire subtype is unknown. | No custom reply check. |
| `SaisieAccueil`, `7` | Sends `listeActualites`, `listeAbsences` and/or `incidents` as edit arrays. See rows below. | On completion reloads home data. Errors use the common write report. |
| `SaisieActualites`, `8` | The ordinary recipient page uses integer `genreSaisie:0`, boolean `saisieActualite:false` and array `listeActualites`. Recipient rows serialize `genrePublic`, `public`, `lue`, `estPublic`, `supprimee`, `marqueLueSeulement`, `validationDirecte`, `saisieActualite`, `listeQuestions`. The shared author editor can also transmit `listeDocuments`, `punition`, `incident`. `genreSaisie:1` retrieves a deactivation message. | The handler receives write result and report; invalid/stale state causes the page to reload. |
| `SaisieActualitesNotification`, `8` | Author/reminder path. `saisieActualite` passes author mode through; `listeActualites` is an array of elements ignoring edit state. Optional `avecNotificationParticipant:true` targets all, `avecNotificationParticipantSelection:true` adds element array `participantSelectionne`. | No custom reply field in the request class. This is a recipient reminder action, separate from a recipient setting `lue`. |
| `CentraleNotifications`, active tab including `7` | `{"estSaisie":true,"idNotif":"<id>","onBtnClick":true}` for an action button; use `onNotifClick:true` instead for clicking an entry. | Boolean `ok` commits the simulated deletion; the failure branch restores the counter. Redirect/link handling follows the button's action. The no-data list call is live verified. |

`SaisieAccueil.listeActualites[]`: integer `genrePublic`, `public` as
the recipient reference supplied by the item, boolean `lue`, edit array
`listeQuestions`. Each question has integer `genreReponse`, plus object
`reponse` with the response element fields, boolean `avecReponse` and
`valeurReponse` when `genreReponse>0` and a response is present. The
answer value can be text or a question-type-specific selection.
Deployment/group heading rows are excluded.

`SaisieAccueil.listeAbsences[]`: booleans `estLue` and
`parentAAccuseDeReception`, string `justification`, optional element
`motifParent` and array `documents`. A document edit carries string
`idFichier` when available (converted to text) and optional string `url`.
`SaisieAccueil.incidents[]` carries boolean `estVise` with the edit
reference. Each branch includes only edited records.

### Survey results and file actions

`SaisieActualitesResultatsSondage` does not appear as a registered
function in either inspected mobile bundle. `PageActualitesResultats`
reads results and the shared author flow on tab `8` uses
`GenererFichiersResultatsSondage` with `sondage` element and
boolean `nominatif`. It requires no `messageErreur` and a nonempty
`RapportSaisie.listeFichiersResultats` before opening the draft news item.
The author publishes that item through `SaisieActualites`.
`SaisieFichierResultatsSondage` cleans up abandoned draft results with
`{"listePJASupprimer":[...]}` (file elements marked for deletion);
the cleanup caller does not read a specific reply key. These are shared
author paths. Mobile recipient permissions to use them were not found.

## Messaging

`SaisieMessage` uses tab `131` or the originating tab for a contextual
compose action. `commande` is optional string. A new message or reply
can send `objet` string, `contenu` plain text or typed HTML, array
`listeDestinataires`, optional element `messagePourReponse`, `bouton`,
`brouillon`, and array `listeEtiquettes`. The nested recipient and
reply references come from the corresponding selectors and
`ListeMessages`. `listeFichiers` is an edit array with optional strings
`idFichier` (coerced), `nomFichier`, and `url`. Context branches add
integer `genreDiscussion` plus booleans
`estCreationCarnetLiaison`, `estCreationDossierDecrochage`,
`estCreationRechercheDeStage`; when set they include the matching
`eleveCarnetLiaison`, `dossier` or `rechercheDeStage` element.
An alert can also carry `modeleAlerte` and boolean `estExercice`.

| `commande` | Additional data |
| --- | --- |
| `pourLu` | Boolean `lu` and array `listePossessionsMessages`. |
| `archive` | Boolean `archiver` and array `listePossessionsMessages`. |
| `pourOuvrirFermer` | Boolean `ouvrir` and array `listePossessionsMessages`. |
| `corbeille`, `suppression`, `restauration`, `signalementSuppression` | Array `listePossessionsMessages`. |
| `viderCorbeille`, `recupererMessageDesactivation` | No extra fields. |
| `signalement`, `supprimerMessageGraphe` | `message` element. |
| `purger` | Optional element array `listeMessagesPurge` and integer `nbMaxMessages`. |
| `entrerSortirConversation`, `entrerSortirDiscussion` | `possessionMessage` element, plus boolean `entrer` or `estSorti`, respectively. |
| `modificationObjetDiscussion` | `possessionMessage` element and string `objet`. |
| `brouillon`, `transfert` | Composition fields and optional `listeMessagesTransfert` array; draft also sends `brouillon` and optional boolean `ignorerPJBrouillon`. |

Copy possession references in the order received. Example:

```json
{"commande":"archive","archiver":true,"listePossessionsMessages":[{"N":"108#…"}]}
```

The client refreshes affected discussions and checks `RapportSaisie` for
string `messageToast` and `EDTMessage`, array `listeMessagesDesactivation`
and object `messageRefusDest`. The latter two contain notices with
`titre` and `message`. Opening a thread with `ListeMessages` and
`marquerCommeLu:true` is also a write; `nbMarquerLu` updates the
notification count. The [live message-detail capture](formes-vides.md#message-details)
used `false`.

**`SaisieEtiquetteMessage`** on tab `131`: `{"commande":"creation","libelle":"School","abr":"S","couleur":"#336699"}`.
`modifier` adds an `etiquette` element; `suppression` only needs
`commande` and `etiquette`. `modifierEtiquettesMessages` supplies arrays
`listePossessionsMessages`, `listeEtiquettesPlus`, `listeEtiquettesMoins`.
The shared news label branch can send `internetActualite` as a full
element object. The caller refreshes labels/threads after the common result.

**`SaisieContactVieScolaire`**, active tab: `{"pourContactVS":true}` for
school life, `{"pourContactVS":false}` for instant messaging. The latter
also has a shared alert branch with booleans `pourAlerte` and
`avecListeModelesAlerte`. Its school selector sends
`pourAlerte:true`, `pourEtablissement:true` and `etablissement` element.
Checks common success before opening chat.
For contact mode `RapportSaisie.listeDestinataires` is an eligible
recipient list and `data.listeContacts` a contact list. The client
shows the unavailable message when there are no eligible recipients.

**`PreferenceMessagerie`** is a read, live on tab `131`; it sent no
data in the official dialog and `{}` in the demo. Parent returns boolean
`uniquementParentEleve`, integer hour-of-day thresholds `heureAvant`
and `heureApres`, arrays `listeJoursOuvres` and `listeJoursNonOuvres`,
and string `messageAuto`. The student dialog displays school hours
without requesting editable preferences.

**`SaisiePreferenceMessagerie`**, preference dialog over the active tab,
sends `{"genre":"<key>","val":...}`. `val` is a boolean for
`uniquementParentEleve`, integer hour for `heureAvant`/`heureApres`,
object `{jour:int,actif:bool}` for `jour` or a holiday object with boolean
`estJourFerie` and `actif` for `jourFerie`, and string for `messageAuto`
(empty disables it). `data.infosDroitDeconnexion` updates in-memory
connection-hours settings when present.

## Settings

| Function and tab | Data | Reply and special cases |
| --- | --- | --- |
| `SaisieParametresUtilisateur`, active tab | `{"parametres":{...}}`, the current settings object with the edit applied. Field types depend on the preference path; start from `ParametresUtilisateur.parametresUtilisateur`. | Consultation class with an empty completion callback. |
| `SaisieParametresUtilisateurBase`, shared lesson-log settings | Sends the base settings object directly, including integer `optionPublicationCDT` and boolean `partagePJAutorisee` when set. The identified caller is for shared author settings; no student/parent editor was found. | Common write reply. |
| `SaisieParametresiCal`, `49` or `9` | Any supported boolean keys among `exportEDT`, `exportAgenda`, `exportUniquementMesEvenementsAgenda`. | `RapportSaisie.message` shows an error toast and restores the previous choice. |

## Account security

`SecurisationCompteDoubleAuth` runs in the authentication flow before
normal navigation. `SecurisationComptePreference` runs from the account
security dialog on the active account tab. Both are consultation classes
with branches that modify account state. The tab/signature used during
the startup prompt was not confirmed live. Credentials marked **AES**
below are strings encrypted separately with the active key and IV.

| Function | Integer `action` and remaining fields |
| --- | --- |
| `SecurisationCompteDoubleAuth` | `0`: `codePin` AES (verify). `1`: `nouveauMDP` AES (verify). `2`: string `libelle` (look up known source labels). `3`: integer `mode`, boolean `avecIdentification`, string `strIdentification`, optional AES `nouveauMDP` and `codePin`; if confirming reset, `reinitPIN_OK:true` and AES `codePINVerifReinit`. `10`: request PIN reset, no extra fields. `11`: `codePin` AES (verify reset code). |
| `SecurisationComptePreference` | `0`: `codePin` AES (verify). `4`: integer `mode` and optional AES `ancienCodePin`. `5`: `codePin` and optional `ancienCodePin`, both AES. `6`: `identifiantSysteme`, integer `genreSource`, string `libelleSaisi`. `7`: same source reference without label (forget source). `8`: `ancienMDP` and `nouveauMDP`, both AES. `9`: `ancienMDP` and `identifiant`, both AES. |
| `AccesSecurisePageProfil` | Opens the secure profile from mobile account navigation; no data. No persistent edit identified in the client. |

The PIN consumer checks boolean `result`. On false it clears the entry
and counts a failure; the retry limit causes logout. The reset request
checks boolean `ok` before asking for
the reset code. `mode` enumerates `0` not chosen, `1` off, `2` notification
only, `3` PIN. Branches can return a new
`jetonConnexionAppliMobile` which goes to the shell's `surAuth` bridge.
For secure profile access the caller displays `titre` and `message`,
opens `url` if present, or closes the waiting UI if neither arrives.
See [authentication](authentication.md#account-security-and-ent).

## Documents and rules

| Function | Tab and data | Reply or error check |
| --- | --- | --- |
| `SaisieAccepterReglement` | Current tab from the school information panel (can open over home). `{"etablissement":{"N":"…"},"accepterReglement":true}`; boolean and current school element. | Uses the common write result; the control disables while refreshing. |
| `SaisieAccuseReceptionDocument` | Report/recent report action on `13`, `12`, or competency report `100` where offered. `{"periode":{"N":"105#…","G":2}}`. Even when the UI passes `aPrisConnaissance`, the serializer sends only `periode`. | The UI disables receipt when already acknowledged. No specific response field. |
| `SaisieConsultationDocument` | Inbox `148`. `{"document":{"genreDocumentConsultable":2,"estLu":true,"periode":{"N":"105#…","G":2}}}` for a report. A boolean `estLu` sets or clears read state. Variants select element `periode` (kinds `2`/`3`/`4`), `relationEleveAttestation` (`0`), `N/L/G` (plan `5`, signature `6`, template `7`), or only the flags (diploma `1`). | The inbox refreshes count and rows. If the required variant reference is absent the UI skips the call. |
| `SaisieCasier` | Inbox `148`: integer `genreSaisie`, `1` read / `2` unread with `document` element. Recipient delete uses `0`, integer `typeConsultation:1` and `listeLignes` with `E:3`. For an assigned document submission use `4`, with array `listeNaturesDocumentsAFournir`, and each item's integer `genreDestinataireCollecte` and `listePJ` edits containing `idFichier`. Another `4` branch takes `documentsEleve` edits with optional `collecte`, `cible`, `idFichier` omitted on deletion. `6` sends `casier` to record consultation. | Common report and inbox reload. Upload errors are separate. See [inbox response](formes-vides.md#document-inbox-and-signatures) for row references. |
| `URLSignataire` | `148` or internship `42`. See [signature requests](formes-vides.md#document-inbox-and-signatures). | May open a signing URL; the signing service completes the signature. |

## Quizzes and forum

**`SaisieQCMReponses`** uses the active quiz context, including the
execution page `87`. Launch points include home `7`, homework `88`
and lesson log `89`. Send element `executionQCM`, optional
integer `indiceQuestion`, array `reponse`, numeric `ressenti`, and
boolean `pourInitialisation`, `pourCloture` or `rejouer` as appropriate.
Choice answers are 1-based integers; short, numeric and cloze inputs
are strings; matching sends the option hashes. Initialization calls
the same function with `pourInitialisation:true` in execution mode.
Cloture only needs the attempt reference and its flag. On replay the
UI sends `indiceQuestion:-1`.
Checks `etatCloture`, next question and scores, as described in
[quiz responses](formes-vides.md#quizzes).

**`SaisieForumPedagogique`** uses tab `275`. The `type` is a string.
The shared editor uses `fpcs_CreerModifierSujet` with `sujet` as a full
element object, `htmlPost` as typed HTML, optional arrays `listeThemes`,
`listeMembres`, `listeModerateurs` and `listeFichiers`. File rows augment
the edit fields with `idFichier` (string), `nomFichier` and `url`.
Post and topic state actions use the appropriate command string and
the current topic/post values:

| `type` | Other fields |
| --- | --- |
| `fpcs_Post_Creer` | `sujet` element, string `contenu`, `post` element for a reply or null. |
| `fpcs_Post_Editer` | `post`, `sujet:null`, string `contenu`. |
| `fpcs_Post_ModifierLu` | `post` and `sujet` elements. |
| `fpcs_Post_Action` | `post` element and `action` from that post's allowed action set. |
| `fpcs_ModifierConsigneVisibleSujet` | `sujet` and boolean `consigneVisible`. |

Creation reads `RapportSaisie.sujet`;
moderation can return `confirmDebloquerSuspension` and `sujet` to
prompt for confirmation. The UI refreshes the subject/posts and checks
role and consultation rights before exposing those actions.

## Appointments and internships

**`SaisieRdv`** is the exact ID (lowercase `dv`); use tab `284`.
The caller supplies string `type` and object `rdv`. The serializer
preserves appointment identity/edit state and shapes `rdv` by command:

| `type` | Fields added to the `rdv` element |
| --- | --- |
| `rdvcs_CreerDemandeRdv` | `session` object, singleton `listeParticipantRDV` with current user, `telephone` and `indTelephone` strings. |
| `rdvcs_ValiderCreneauRdv` | Chosen `creneau` element. Requires a pending proposal and selected slot. |
| `rdvcs_ModifierTelCible` | Strings `telephone`, `indTelephone`. |
| `rdvcs_AnnulerRdv`, `rdvcs_RefuserRdv` | String `motifRefusAnnulation`. |
| `rdvcs_CreerPropositionRdv`, `rdvcs_CreerRdvCreneauImpose`, `rdvcs_EditerRdv`, `rdvcs_AccepterDemandeRdv`, `rdvcs_SupprimerRdv` | As permitted by the UI: `session`, optional active `creneau`, array `listePJ` with string `idFichier`, and participant references when creating. |
| `rdvcs_CreerRdvSerieAvecEleves`, `rdvcs_CreerRdvSerieAvecParents`, `rdvcs_EditerSessionRdv` | Shared organiser paths; `session`, optional participant arrays or family groups, depending on appointment kind. |

`session` carries element fields, optional numeric `duree`, string
`sujet` and `description`, element `responsableRDV`, and proposed slots
when applicable. `creneau` holds the returned slot identity and, for
an editable slot, date `debut`, meeting `modalite`, and the `lieu`
element for an in-person meeting. Uploads can precede
the write. `RapportSaisie.rdvCree` or `sessionCree` becomes the selected
record. Missing required slot/session/organiser context prevents the
serializer sending; after writes the UI refreshes available appointments.

**`SaisieRechercheDeStage`**, tab `288`: required element `session`;
optional `eleve` element and full edit objects `action`, `evenement`,
`recherche`, `entreprise` to create/change a lead, event or company.
`recherche.entreprise` is a full element object; each of the first
three edit objects can send array `listePJ` with `idFichier` on file
edits. `RapportSaisie.demarche` is used to reselect the saved row; on
failure the generic report applies. The mobile UI exposes creation in
the student space according to the stage session.

**`SaisieFicheStage`**, active stage record tab such as `42`: sends
`eleve`, selected `stage` and `listeFichiers` edit array. Files carry
`idFichier` and full element object `genreDocJoint`. The caller uploads
creations first and reloads the record when done. A deleted file has
`E:3`; file editing depends on the stage/attachment rights.

## Kiosk and partners

| Function | Tab and request | Response or error |
| --- | --- | --- |
| `SaisiePanierRessourceKiosque` | Kiosk dialog over active tab or textbook browser `250`. `{"ressources":[...]}` edit elements; the edit serializer adds string `commentaire`. Delete uses `E:3`. | Reloads `listeRessourceKiosque`; no custom reply field. |
| `SaisieURLPartenaire` | Widget tab `7` or active partner page. Send the selected partner/link argument directly; useful-links pass their element reference. Some partner widgets pass their data object. | `RapportSaisie.urlSSO` string opens in the link handler; missing URL dismisses the wait UI. |
| `SaisieURLPartenaireCDI` | `7`; passes the selected CDI element when `avecDelegationAuth` is true. Otherwise opens its existing `url` directly. | Checks `RapportSaisie.urlSSO` as above. |

The two `SaisieURLPartenaire*` requests issue SSO links. The source
does not show a persistent catalogue write.

## Attendance and other mobile actions

| Function | Active tab and data | Reply and failure branch |
| --- | --- | --- |
| `SaisieVieScolaire` | Parent `19`, array `listeAbsences` and optional boolean `estControle`. Same read/receipt/justification fields as home; adds boolean `estUneCreationParent` and `debut`/`fin` objects with date and `heure` (element plus integer `place`). File rows also carry `nomFichier`. | Checks `RapportSaisie.absence` and `servicesPeriscolairePourAbsence` to offer follow-up service notifications. |
| `SaisieServicesPeriscolairePourAbsence` | Parent `19`, `{liste:[...],debut:...,fin:...,eleve:{N:...}}`. `liste` is the selected service element array, ignoring edit state; `debut`/`fin` reuse the service prompt's boundaries. | Returns to home if requested, after completion. No extra response keys. |
| `SaisieMotifs` | Shared reason editor, typically attendance `19`. `{"avecAucunMotif":false,"motifs":[...]}`; edits may include `sousCategorieDossier` element. | Checks `data.motifs` and `RapportSaisie.motifsCree`; maps newly created IDs via `nrOrigin`. Creation is rights-gated; student/parent reason selection is different from editing the institution's reason catalogue. |
| `SaisiePenseBete` | Student `7`, `{"penseBete":"…"}` on leaving the memo field. | Common write result. |
| `SaisieInformations` | Account `49`, edited information object, optional full `dossierMedical` and `signature:{estSupprimee:boolean,autoriser:boolean,listeFichiers:[...]}`. | Reads `RapportSaisie.messagerieActualiteSignature` when returned. |
| `SaisieCompteEnfant` | Parent `22`, changed fields from the account form. May include full `informationsMedicales`, array `listeAllergenes` with boolean `Actif`, boolean `autoriseConsultationAllergies`, and object `restrictionsAlimentaires`. | Common write result. |
| `SaisieMotDePasseEleve` | Parent `22`, string `motDePasse` as active AES ciphertext. | Tests shared `reponseEnErreur()` and supplies reply data to the form. |
| `SaisieAppliMobile`, `SaisieTokenPush` | Account/connection context. Device revoke: string `uuid`. Push register/remove: `token` string, integer `genreToken`, `uuid` string, boolean `suppr`. | Device revoke replaces `data.listeAppareilsMobile_VisibleDebug` if returned. Push disables shared error popups. |
| `SaisieOrientations` | Parent `15`, array `Voeux`, `eleve` element, or `donneesAR` object with optional boolean `estAccuse`, `reponseStagePasserelle` and `decisionRetenue`; language options under `rubriqueLV` (`LV1`, `LV2`, `LVAutres`). | Common write result; page reloads orientation. |
| `SaisieRencontreDesiderata`, `SaisieRencontreIndisponibilites` | Parent `90`: `session` element and `listeRencontres` edit array (numeric `duree` and `voeu`, boolean `validationvoeu`) or `indisponibilites` (typed `_T:26` slot set), respectively. | Common write result. |
| `SaisieRencontreAEuLieu` | Meeting planner `90`. `rencontre` full element and optional full `visio` element when the meeting has a video link. | Passes the write result through to the planner callback. |
| `SaisieElectionVotant` | Election widget on `7`; `election` full element with array `vote`. | Common write result; reload elections. |
| `SaisieURLSSOVoteElec` | Election widget `7`; `operationEP` element and integer `genreSso` (`0` voter, `1` election officer). Issues voting link. | Opens `RapportSaisie.urlSSO` when present. |
| `SaisieStatutConnexion` | Current messaging/chat tab. `{"statut":…}` uses the selected numeric instant-messaging status. | No custom response field. |

**`SaisieAgenda`**, tab `9`, is a shared editor behind the
`AvecSaisieAgenda` permission, which defaults to false. It sends
`listeEvenements` edits and optional `listePiecesJointes` edits.
Events carry dates `dateDebut`, `dateFin`, `datePublication`, string
`commentaire`, booleans `publie`, `journeeEntiere`, `estPeriodique`,
elements `famille`, `lieu`, optional arrays `listeDocumentsJoints`,
`listePublicEntite` and `listePublicIndividu`, and shared audience
flags. Recurrence adds `DateDebutP`, `DateFinP`, `DateEvenement`,
`heureDebut`, `heureFin`, `journeeEntiereP`, `avecJourOuvres`,
`estEvtPerso`, `indexJour`, `jourDansSemaine`, `intervalle`, `jourDuMois`,
`joursDeLaSemaine`, `type`. File edits include string `idFichier`,
`nomFichier`, and `url`. The reply can present `RapportSaisie.messageTitre`
and `messageCorps`. No edit rights were confirmed in either demo role.

`SaisieVisio` and `SaisieAppreciationFinDeStage` are shared
virtual-class and stage-annex editors. The student/parent pages can
consult those resources; no mobile student/parent editing path was
established for those classes.
`SaisiePublicMessage` resolves recipients for a thread, with `message`
element, boolean `estPublicParticipant` and `estDestinatairesReponse`;
it returns `listeDest` in `data` or `RapportSaisie`. The source shows
no thread mutation in that action. `SaisieDeconnexion` is the no-data,
no-tab session shutdown, verified in the demo; see [transport](transport.md).

The request catalogue also contains shared staff/author classes for
grading, moderation, editing assignments, class administration and
institutional directories. Registration in the mobile bundles alone gives
no evidence that these roles can call them. Tab context and sidebar
permissions come from the account metadata and each page's action guards.
