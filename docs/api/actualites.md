# News and surveys

## PageActualites

Both spaces use `8`, `Onglet_Informations` in the mobile
declarations. The list caller uses integer `genreRequeteActualite:0`
and a typed mode set. The mode enum is `0` received, `1` sent,
`2` draft, `3` template. Account rights determine which modes the
mobile page requests.

```json
{"genreRequeteActualite":0,"modesAffActus":{"_T":26,"V":"[0..3]"}}
```

| Response key | JSON type | Meaning |
| --- | --- | --- |
| `genreRequeteActualite` | integer | The response variant. |
| `listeNatures` | typed list | News categories with string `L` and `N` and boolean `estDefaut`. |
| `listeModesAff` | array | Integer `G` mode and typed list `listeActualites` in each entry. |
| `messagerieDesactivee` | boolean | Messaging capability signal. |
| `listeCategories` | optional typed list | Also consumed by the page. Unverified in the demo capture. |

```json
{"genreRequeteActualite":0,"listeModesAff":[{"G":0,"listeActualites":{"_T":24,"V":[]}}]}
```

The demo returned category definitions and empty item lists in all
four modes. The official detail caller uses
`{"genreRequeteActualite":1,"modeAffActu":0,"actualite":{"N":"<id>"}}`
with the actual full item object serialized into `actualite`. The
response supplies `detailsActualite`, which the page merges into
that item. The complete item and detail wire schemas are unverified.
Pronotepy leaves `genreRequeteActualite` out of its list request.
The official caller sends it explicitly.
[News fixture](../../fixtures/demo/PageActualites_student.json)

## InfosDynamiquesMarquerLu

This is the startup announcement dialog's acknowledgment, rather than
the ordinary news list. Both spaces register it. The startup dialog
calls from the active page, before or during home tab `7`. Send
`{"tab":[123]}` with the IDs of the displayed messages. `tab` is an
array. The ID type, signature used during startup, response and
nullability remain unverified. The dialog closes on acknowledgment.
This request changes read state despite its consultation class.

## Survey answers and ordinary read state

The shared news UI collects `lue` and survey answers on the item.
On the home page `SaisieAccueil` serializes `listeActualites` with
`genrePublic`, `public`, `lue`, and a typed `listeQuestions`.
The question serializer includes `reponse` and `genreReponse`.
The response-mode enum is `0` acknowledgment, `1` free text,
`2` one choice, `3` multiple choices, `4` without acknowledgment
and `5` without response. See [divers.md](divers.md) for the home
write entry point. Shared publication and notification actions also
register `SaisieActualitesNotification`, `SaisieInformations` and
survey result file functions. Recipient survey writes and populated
survey reads were unverified because the demo had no items and the
capture excluded writes.
