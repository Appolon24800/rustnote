# The official PRONOTE mobile app: structure and flows

Observed on 2026-12-04 from PRONOTE 2.0.17 (versionCode 217, package
`com.IndexEducation.Pronote`) and from the scripts the public demonstration
instance (PRONOTE 2026.2.9) serves. This note records behaviour. The material
it describes is proprietary and is not part of this repository.

## Authenticity of the analysed build

The build was obtained from two independent mirrors, APKPure (2.0.17) and
Aptoide (0.1.38). Both are signed by `CN=Pronote Mobile, OU=.Net, O=Index
Education, L=Marseille, ST=PACA, C=FR`, SHA-256
`b8e70774b700beb047cbf06d4b9e9dc99c52ddc04e4cd43b6735b15a7ff9056b`.

## Package facts

| Item | Value |
| --- | --- |
| minSdk / targetSdk | 26 / 36 |
| Entry activity | `com.IndexEducation.Pronote.MainActivity`, portrait, singleTop |
| URL scheme | `pronote://` (VIEW, DEFAULT, BROWSABLE) |
| Permissions | Internet, camera, location, microphone, notifications, badges, FCM |
| Native library | only `libdatastore_shared_counter.so` (AndroidX) |

## Architecture

The app is a Cordova hybrid. All product logic is JavaScript:

- `assets/www/communApp/js/` is the shell shared by Index Éducation's mobile
  apps (PRONOTE, EDT, Hyperplanning): profiles, connection, parameters, help.
- `assets/www/js/` has the PRONOTE product definition and the shell's strings.
- `assets/www/sitejs/override.js` is injected into the PRONOTE web client.
- `assets/html-<lang>/` holds static help and legal pages in 14 languages.
- `res/xml/network_security_config.xml`: system CAs everywhere, cleartext
  allowed, user CAs trusted for four domains.

The shell does not implement the data protocol. It opens the instance's own
mobile web client in an in-app browser and hands over the credentials.

## Interface languages

`assets/www/js/ObjetTraductions.js` has strings for four languages and maps
them to the LCID sent to the server in the `ielang` cookie:

| Language | LCID |
| --- | --- |
| fr | 1036 |
| it | 1040 |
| en | 1033 |
| es | 3082 |

## Adding an account

The profile screen (`InterfaceProfil.js`) offers three ways:

1. **QR code.** The scanner returns a URL or a JSON object
   `{url, login, jeton, avecPageConnexion?}`. The user then types the
   4-digit code chosen when the QR code was generated.
2. **Geolocation.** `POST https://www.index-education.com/swie/geoloc.php`
   with form field `data={"nomFonction":"geoLoc","lat":..,"long":..}`. The
   answer lists `{nomEtab, url, cp, lat, long}`. The app sorts by distance
   computed locally.
3. **URL** typed by the user.

In every case the app then loads `<url>/InfoMobileApp.json?id=0D264427-EEFC-4810-A9E9-346942A862A4`
in a browser and reads the page text as JSON:

```json
{
  "version": [2026, 2, 9],
  "nomEtab": "SITE DE DEMONSTRATION",
  "CAS": {"actif": false, "casURL": ""},
  "espaces": [
    {"nom": "Espace Élèves", "URL": "mobile.eleve.html", "genreEspace": 6},
    {"nom": "Espace Parents", "URL": "mobile.parent.html", "genreEspace": 7}
  ],
  "collectivite": {"L": "Collectivite", "genreCollectivite": 0}
}
```

The user picks a space. From version 2022 on, each space may carry
`avecDelegation`, which marks logins delegated to an ENT. An optional
`&profil=<identifiantMobile>` is appended when a mobile identifier is known.

## Space numbers

From `assets/www/js/enumere/Enumere_EspaceSco.js`: élève 6, parent 7,
professeur 8, vie scolaire 14, direction 17, accompagnant 26, entreprise 39,
plus primary-school variants. Desktop pages use other numbers: `eleve.html`
answers `a: 3`.

## Profile

A profile stores `serverUrl`, `espaceUrl`, `nomEtab`, `login`, `mdp`, `libelle`,
`estCAS`, `bypassCAS`, `modeJeton`, `genreEspace`, `version`,
`identifiantMobile`, `jeton`, `collectivite` and `estParDefaut`. `mdp` holds
the password or, after a QR login, the mobile token. Profiles are kept in
native storage.

## Connecting

`ObjetCommMessage.js`:

1. Opens `<serverUrl><espaceUrl>?fd=1&bydlg=A6ABB224-12DD-4E31-AD3E-8A39A1C2C335`
   in the in-app browser. `&login=true` is appended for CAS spaces when the
   CAS is bypassed.
2. Loads `<serverUrl>InfoMobileApp.json?...` once in a hidden browser to set
   cookies: `ielang=<lcid>` always, `appliMobile=1` for CAS spaces.
3. Once loaded, injects `sitejs/override.js` and calls the client's
   `GApplication.initApp({estAppliMobile: true, avecExitApp: true, login, mdp,
   uuid: device.uuid, profils, darkMode, darkModeSysteme})`.
4. Receives messages from the client and acts on them:

| Message | Shell action |
| --- | --- |
| `load` | inject override, call `initApp` |
| `show`, `surAuth` | show the browser; `surAuth` carries the new token, saved as `mdp` |
| `surNonAuth`, `erreurAuth`, `finSession` | close, report, clear `mdp` on `surNonAuth` |
| `exitApp`, `changerProfil`, `editerProfil` | leave the browser |
| `openLink` | system browser; `data:` images go to the document viewer |
| `calendarEvent` | create a calendar event |
| `TTS`, `stopTTS` | speech synthesis |
| `darkMode` | switch theme |
| `infoCollectivite`, `infoApresAuthentificationReussite` | store space and version |

After a login the shell calls the client's
`GApplication.postToken(platform, uuid, token, suppr)` to register the push
token (Firebase on Google devices, HMS on Huawei).

## Web client

The instance serves per space: `mobile<espace>.js` (core, about 2.3 MB),
`mobile<espace>_defer.js` (pages, about 5 MB), `traductions.js`, and optional
bundles (`tiny`, `jspdf`, `zoomist`, `pep_poly`, `fenetrerecupmdp`). Scripts
are TypeScript output wrapped in `IE.fModule` with original module names.

Core protocol modules in `mobileeleve.js`: `typesrequetejson.js`,
`objetrequetejson.js`, `communicationproduit.js`, `objetcryptageaes.js`,
`objetcryptagersa.js`, `enumere_erreuracces.js`, `objetrequeteidentification.js`,
`objetrequeteauthentificationpn.js`, `objetmoteurconnexion.js`,
`objetrequetesecurisationcompte.js`, `objetrequetesaisietokenpush.js`.

Requests are classes extending `ObjetRequeteConsultation` or
`ObjetRequeteSaisie`, registered by function name. The complete list is in
[request-catalogue.md](../api/request-catalogue.md).

## Tab tree of the demonstration student account

`ParametresUtilisateur.listeOnglets` on 2026-12-04:

```
7 accueil · 16 emploi du temps
61 travail à faire: 89 cahier de textes, 88 travail à faire, 275, 250
5 vie scolaire: 37 équipe pédagogique, 19 absences
3 notes: 198 notes, 12, 13 bulletins, 41, 227
55 compétences: 201 évaluations, 100, 228
52: 288, 42, 101
2 communication: 131 messagerie, 8 actualités, 284, 9, 10 menus
6: 49 informations personnelles, 148
```

Names for the unlabelled numbers come from the client's
`DeclarationOngletsPNMobileEleve` module in `mobileeleve_defer.js`.

## Push

Firebase Cloud Messaging and Huawei Push Kit, both with automatic
initialisation disabled in the manifest (`firebase_messaging_auto_init_enabled`
and `push_kit_auto_init_enabled` are false). The server pushes to a token
registered through `SaisieTokenPush`
(`{token, genreToken: android 0, ios 1, web 2, huawei 3, uuid, suppr}`).
