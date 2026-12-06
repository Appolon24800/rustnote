# Authentication

## Direct password login

Open the mobile session as described in [transport.md](transport.md).
Student space is `6`, parent space is `7`. Send `Identification` and
`Authentification` with no tab or member signature. The demo accepted
both flows with the public demonstration account.

### Identification

```json
{
  "genreConnexion":0,"genreEspace":6,"identifiant":"demonstration",
  "pourENT":false,"enConnexionAuto":false,"demandeConnexionAuto":false,
  "demandeConnexionAppliMobile":false,"demandeConnexionAppliMobileJeton":false,
  "enConnexionAppliMobile":false,"uuidAppliMobile":"","loginTokenSAV":""
}
```

`genreConnexion` and `genreEspace` are integers. The enum in
`enumere_connexion.js` defines normal `0` and lightweight `1`. The
identifiers and UUID are strings, and all other fields in the example are
booleans. The official caller may include an `informationsAppareil`
object. Its shape is unverified live.

| Response key | JSON type | Meaning |
| --- | --- | --- |
| `alea` | string | Password salt, possibly absent. Treat absence as an empty string. |
| `modeCompLog`, `modeCompMdp` | integer | Nonzero asks the client to lowercase the login or password respectively. |
| `challenge` | string | Challenge as issued. Keep its exact spelling. |
| `login`, `utilisateur` | string, object | Optional canonical login and resource in the client. Unverified on the demo. |

### Authentification

For the verified salted password path, normalize login and password as
instructed, then compute

```text
credential = uppercase_hex(SHA256(UTF8(alea + password)))
login_key  = MD5(UTF8(login + credential))
challenge  = hex(AES_128_CBC_PKCS7(login_key, session_iv, UTF8(server_challenge)))
```

The client encrypts the challenge string exactly as received. The
pronotepy prose says the client hex-decodes it, decrypts it, and selects
alternate characters. The official `getNouveauChallenge` and
pronotepy's executable code encrypt the literal string. The live demo
accepted that algorithm. MD5 supplies 16 key bytes. The prose's 256-bit
label does not match the AES calls. The official client has an unsalted
password branch when `alea` is empty, unverified live.

Send `{"connexion":0,"challenge":"<hex>","espace":6}`. The two space
and connection fields are integers. `challenge` is a string.

| Response key | JSON type | Meaning |
| --- | --- | --- |
| `cle` | string | AES ciphertext hex, with the key handoff below. |
| `libelleUtil` | string | Account label. |
| `derniereConnexion` | object | Typed date of last login. |
| `modeSecurisationParDefaut` | integer | Default account security mode. |
| `reglesSaisieMDP` | object | Password rules. |
| `codePINFixe` | boolean | Fixed PIN indicator. |
| `Acces`, `AccesMessage` | integer, optional string | Error branch in the client. Unverified live. |
| `jetonConnexionAppliMobile`, `jetonConnexionAuto` | optional string | Mobile and browser automatic-login tokens. Unverified live. |

Decode `cle` from hex. Decrypt it with `login_key` and the same session
IV. Parse the plaintext as comma-separated decimal bytes. Keep their order
and hash the corresponding bytes with MD5 to get the transport key for
subsequent requests. Continue the order counter. Fetch
`ParametresUtilisateur` without a signature or data and choose the
parent member before requesting child data. See [tabs.md](tabs.md).

## QR code and mobile tokens

The Android shell accepts an instance URL or a QR JSON object with string
`url`, `login`, `jeton` and optional boolean `avecPageConnexion`. It
asks for the four-digit code from QR generation. The client cross-check
with pronotepy uses AES-128-CBC with PKCS#7, key MD5 of the UTF-8 code
including leading zeros, and zero IV to decrypt hex `login` and `jeton`.
Keep the mobile UUID stable. The official identification flags distinguish
requesting mobile enrollment, requesting a mobile login token and using a
stored token. The APK shell stores `Authentification.jetonConnexionAppliMobile`
from its `surAuth` callback. QR decryption, lifetime, flag combinations
and token refresh are unverified live. [official-app.md](../research/official-app.md)

### Mobile enrollment of a delegated espace

`CAS.jetonCAS` of `InfoMobileApp.json`, read as `InstanceInfo::cas_token`
whenever the instance publishes one, is what a delegated espace expects in
the cookie `validationAppliMobile`. `ent::MobileEnrollment::new` prepares
the enrollment of an espace from that token, the identifier of the
application and the LCID of the interface. It names the cookies the browser
sets on the instance root, `validationAppliMobile` and `uuidAppliMobile`
for five minutes and `ielang` for a year, the page it opens, the espace
with `fd=1`, and reads the hand-off of the web client, `window.loginState`,
from that espace only: same HTTPS origin and exact path. A hand-off with
`status: 0` gives a login and the mobile token (`Handoff`), `status: 1` is
a refusal (`HandoffError::Refused`), anything else gives no token
(`HandoffError::NoToken`), and a hand-off from another page is refused
before it is read (`HandoffError::NotTheEspace`). The session then
authenticates with `Credentials::MobileToken` under that login. The module
talks to no network and to no browser. The demonstration instance has CAS
disabled and publishes no token: none of this is verified live.
[ent/flows.md](../ent/flows.md) describes the exchange and what the
application does with it.

## Account security and ENT

Account security is handled after authentication by
`ObjetRequeteSecurisationCompte` and the associated security dialog.
Treat `modeSecurisationParDefaut` and `codePINFixe` as signals from the
server. A mobile enrollment PIN and an account security PIN belong to
different steps. Browser identification persists the server-issued
`identifiantNav` for later sessions.

The official account security class sends `SecurisationCompteDoubleAuth`.
Action `0` verifies an existing PIN. In both spaces the request data
is `{"action":0,"codePin":"<hex>"}`. Encrypt the user-entered PIN as a
string with the active transport key and IV. The caller treats boolean
`result` as the verification result. Action `3` stores the user's
security choice and can include `mode`, boolean `avecIdentification`,
string `strIdentification` and an encrypted `codePin`. The two-factor
signature, accepted modes, nullable response fields and retry outcomes
are unverified live.

The shell reads `InfoMobileApp.json.CAS` and optional
`espaces[].avecDelegation` to decide if an instance delegates login.
It sets `appliMobile=1` for CAS and uses `login=true` when the user
chooses direct PRONOTE login. The web client sets `pourENT` for delegated
login and leaves the login prefix out of its credential key in that
branch. Preserve instance cookies across the redirect and handshake.
The demo has CAS disabled. The redirect pages, ENT token exchange and
ENT challenge branches are unverified.
