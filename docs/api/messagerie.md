# Messaging

Messaging uses tab `131`, `Onglet_Messagerie` in both mobile
declarations. The parent requests in the fixtures include the selected
child in the signature. Availability depends on the messaging rights
in `ParametresUtilisateur`.

## ListeMessagerie

The mobile page starts with `{"avecMessage":true,"avecLu":true}`.
Both keys are booleans. It can filter by
`possessionMessageDiscussionUnique`, a possession reference, when
refreshing a thread. Other shared list filters are unverified on mobile.

| Response key | JSON type | Meaning |
| --- | --- | --- |
| `listeEtiquettes` | typed list | Labels with string `N` and `L` and integer `G`. |
| `listeMessagerie` | typed list | Flattened thread and message references. |
| `messagerieDesactivee` | boolean | Messaging disabled for the space or account. |

Thread records can contain `estUneDiscussion`, `avecReponse`,
`messagePourParticipants`, `estNonPossede` and `lu` booleans,
`nombreMessages`, `nbPublic` and `profondeur` integers, and
`objet` and `libelleDate` strings. `initiateur`,
`dernierPossessionMessage` and `messageFenetre` are typed objects.
`listePossessionsMessages` is a typed list of possession references.
`listeEtiquettes` can occur on a message. Some of these fields are
absent on child rows or nonowned threads. The student list was empty.
Parent threads can share placeholder `N:"0"`. Keep their
possessions and depth for identity. `profondeur:0` is a root.

```json
{"listeMessagerie":{"_T":24,"V":[{"N":"0","estUneDiscussion":true,"lu":true,"profondeur":0,"nombreMessages":2}]},"messagerieDesactivee":false}
```

[Parent fixture](../../fixtures/demo/ListeMessagerie_parent.json)

## ListeMessages

Both mobile pages use `131` when opening a discussion. The
request class copies the selected message, serializes its
`listePossessionsMessages`, sets boolean `marquerCommeLu` and
`estNonPossede`, and adds `estSousDiscussion:true` for a nested
discussion. The caller can supply numeric `nbMessagesVus`.

```json
{"message":{"N":"0"},"listePossessionsMessages":{"_T":24,"V":[{"N":"108#…"}]},"estNonPossede":false,"marquerCommeLu":false}
```

The parent fixture returned `listeMessages:{"_T":24,"V":[]}` and
`messageErreurActualisation` as a string that reports a stale or
missing discussion. The consumer also reads typed list
`listeBoutons` for reply actions and integer `nbMarquerLu` to
decrement the notification count. A successful populated message
list is unverified. Refresh `ListeMessagerie` on a stale
discussion. Keep `marquerCommeLu:false` for read-only access.
[Message response fixture](../../fixtures/demo/ListeMessages_parent.json)

## SaisieMessage

The mobile compose, reply and thread action handlers invoke this from
`131` when permitted, in both spaces. The request class includes
string `commande` for a specific action. The compose branch takes
string `objet` and plain or typed HTML `contenu`, a recipient list
`listeDestinataires`, optional `messagePourReponse` and `bouton`
references, optional `listeEtiquettes`, and optional
`listeFichiers` with `idFichier`, `nomFichier` and `url`.
The actual serialization of a reply and the send response are unverified.

An explicit read-state action uses the same function and selected
possessions. The source-derived example is

```json
{"commande":"pourLu","lu":true,"listePossessionsMessages":{"_T":24,"V":[{"N":"108#…"}]}}
```

`lu` is boolean. The same class branches on `archive`,
`pourOuvrirFermer`, `corbeille`, `brouillon` and other command
strings. The client refreshes affected discussions and looks for
a write report with `messageToast`, `messageRefusDest` or
`listeMessagesDesactivation`. The wire fields and nullability of
that report remain unverified. The demo was queried read-only.

## SaisieEtiquetteMessage

Both spaces register the request. The messaging UI invokes it from
`131` where permissions allow. Creation has string `commande`,
`libelle`, `abr` and `couleur`, such as
`{"commande":"creation","libelle":"School","abr":"S","couleur":"#336699"}`.
`modifier` also sends an `etiquette` reference and `suppression`
takes the reference. `modifierEtiquettesMessages` sends the typed
`listePossessionsMessages`, `listeEtiquettesPlus` and
`listeEtiquettesMoins`. Refresh the list after an edit. The write
results, nullability and effective permissions are unverified.

## PreferenceMessagerie

The preference dialog calls with no data. Both spaces accepted
`{}` on `131`. The student response was `{}`. The parent
response contained these non-null fields.

| Response key | JSON type | Meaning |
| --- | --- | --- |
| `uniquementParentEleve` | boolean | Limit contacts to the parent or student scope. |
| `heureAvant`, `heureApres` | integers | Messaging time thresholds. The unit is unverified. |
| `listeJoursOuvres`, `listeJoursNonOuvres` | arrays | Day preferences, each with integer `jour` and boolean `actif`. |
| `messageAuto` | string | Automatic reply text. |

The save path uses `SaisiePreferenceMessagerie` and remains
unverified. [Parent preference fixture](../../fixtures/demo/PreferenceMessagerie_parent.json)
