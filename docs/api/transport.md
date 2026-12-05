# Transport

## HTTP policy

The transport defaults to HTTPS and validates every redirect target. Protocol
POSTs do not follow redirects. The espace page follows redirects within its
origin. Automatic referrers and HTTP retries are disabled. The default connect
deadline is 20 seconds, and the 60-second request deadline covers all redirect
hops and the response body. The default redirect limit is 10.

`SessionOptions::allow_insecure_http` is an unsafe opt-in for a specific
cleartext instance. It allows a network observer to read or change credentials
and session data. HTTPS redirects cannot downgrade to HTTP.

The HTTP transport reads in chunks with an 8 MiB limit after HTTP
decompression, or 64 MiB for file downloads. Protocol DEFLATE has separate
4 MiB compressed and 16 MiB inflated limits. Downloads and their redirects
stay on the instance origin. External links can be handed to the browser
without using the authenticated transport.

## Open a session

1. Keep one HTTP cookie jar per account and ENT transaction. The jar accepts
   host-only cookies and scopes them to the exact origin and path. It rejects
   Domain attributes, caps cookie size and count, and honors expiry. The official shell discovers spaces
   through `GET InfoMobileApp.json?id=0D264427-EEFC-4810-A9E9-346942A862A4`.
   Use the returned URL relative to the instance root. The demo exposes
   `mobile.eleve.html` for students and `mobile.parent.html` for parents.
2. Open that page with
   `?fd=1&bydlg=A6ABB224-12DD-4E31-AD3E-8A39A1C2C335`. Parse the argument
   to `Start(...)` as a JavaScript object literal without running the page.
   `h` is the session number, `a` is the space number, and optional `d`
   marks a demo. The demo sends `a:6` for student and `a:7` for parent.
3. Start with AES-128-CBC and PKCS#7 padding. The initial key is the 16 raw
   bytes of MD5 of an empty string. The initial IV is 16 zero bytes. Pick
   16 random bytes for the next IV.
4. Send `FonctionParametres` in either space. Omit `Signature`. The
   request data is `{"Uuid":"<base64>","identifiantNav":null}`.
   `Uuid` is base64 of the random bytes over HTTPS. The official client
   reuses the saved browser identifier in `identifiantNav` if present.
5. The first request encrypts order `1` with the initial IV. Switch to
   the 16 raw bytes of MD5 of the random bytes before decoding the first
   response. The key stays the same through the authentication response.
   See [authentication.md](authentication.md) for the key change.

The clear response data contains `identifiantNav` and `URLEspace` as
strings, `avecMembre` as a boolean, `tableauVersion` as an array, and
`General` as an object. `General.versionPN` is a string.
`General.PremiereDate`, `DerniereDate` and `JourOuvre` are typed dates.
The demo returned `PremiereDate.V = "31/08/2026"` and
`versionPN = "2026.2.9"`. `DateServeurHttp` and `DateDemo` are typed
dates on the demo. These fields were present and non-null in the observed
response. The full response schema and other server configurations are unverified.

## Envelope and order numbers

POST UTF-8 JSON with `Content-Type: application/json` to
`appelfonction/<a>/<h>/<no>`, relative to the instance root.

```json
{"session":1234567,"no":"3fa959b13967e0ef176069e01e23c8d7","id":"FonctionParametres","dataSec":{"data":{"Uuid":"AAECAwQFBgcICQoLDA0ODw==","identifiantNav":null}}}
```

| Key | JSON type | Meaning |
| --- | --- | --- |
| `session` | integer | Numeric form of `Start.h`. |
| `no` | string | Lowercase hex of AES over the decimal order string. It also appears in the URL. |
| `id` | string | Case-sensitive function name. |
| `dataSec` | object or string | Clear payload, or encoded payload when the server asks for it. |
| `dataSec.Signature` | optional object | `onglet` is an integer. In the parent space `membre` is a child element such as `{"N":"46#…","G":4}`. |
| `dataSec.data` | optional JSON value | Request arguments or response data. A call without arguments can omit it. |

The client sends odd orders `1, 3, 5, …` in sequence. A successful response
carries the same session and uses the next even order. The official client
validates both. Rustnote checks the final request URL, function ID, session
and order before using a numbered reply. An envelope containing only
`Erreur` is accepted as an unnumbered server error and invalidates the wire
state. Serialize calls on each session. Only functions known to be
read-only can be replayed after signing in again. Custom functions and writes
go out once. If a write's reply is lost or unreadable, the outcome is unknown.
Read the affected state before deciding whether to send another write.
Automatic re-login never registers a device. A caller can authorize device
registration with `LoginOptions::register_device` and read the current
mobile token and UUID through `Session::mobile_token` for account storage. The authentication response
uses the pre-login transport key for the envelope and the password-derived
key for its `cle` field. The next request uses the new transport key.

On the demo, successful responses carry `session`, `id`, `no` and
`dataSec`. The latter contains `nom` and `data`, and can include
`Signature`. `dataNonSec` is a separate envelope key defined in
`typesrequetejson.js`, with use unverified. An HTTP success can carry a
top-level `Erreur` object with integer `G` and optional text such as
`Titre`. The parent demo rejected a child page without `membre` with
`G=3`. Pronotepy identifies `10` as session expiry, `22` as an object
reference from another session and `25` as an authorization limit. These
three codes were not exercised. Authentication failures can also appear in
`data.Acces`. A successful call can return `{}`.

Both spaces accept `Navigation` on tab `7` with
`{"onglet":7,"ongletPrec":7}`, including the selected member in the parent
signature. The demo returns `{}`. Close with `SaisieDeconnexion` without
a signature or data, also returning `{}` in the student demo. The official
client also has an unload beacon at `appeldeconnexion/<no>/<epoch-ms>`
carrying `{"ns":1234567,"no":"<hex>"}`. The beacon is unverified.

## Optional encoding

The official 2026.2.9 client reads positive flags `CrA` for encryption
and `CoA` for compression. It never uses the negative flags `sCrA` and
`sCoA` described in the pronotepy prose. Both flags were absent on the
demo. The following branches are from the client source and unverified live.

- With `CrA`, serialize the inner object as UTF-8 JSON and encrypt it
  with the current AES key and IV. Put uppercase ciphertext hex in
  `dataSec`. The outer envelope stays JSON.
- When the official client sends with both `CrA` and `CoA`, hex-encode
  the UTF-8 JSON bytes first. Apply raw DEFLATE at level 6 to that ASCII
  text, then encrypt the compressed bytes. On receive, its decompressor
  inflates and treats the result as UTF-8 text. The client therefore
  expects different formats for its compressed requests and replies.
  Pronotepy's code follows that distinction. Its prose omits the request
  hex step and describes a compression-only request mode. The official
  client gates outgoing compression on `CrA`.
- With the `http` flag, the official client uses RSA PKCS#1 v1.5 to
  protect the same random 16-byte IV before base64 encoding. The public
  exponent is `65537` and the hexadecimal 1024-bit modulus is below.

```text
B99B77A3D72D3A29B4271FC7B7300E2F791EB8948174BE7B8024667E915446D4E
EA0C2424B8D1EBF7E2DDFF94691C6E994E839225C627D140A8F1146D1B0B5F18
A09BBD3D8F421CA1E3E4796B301EEBCCF80D81A32A1580121B8294433C3837708
3C5517D5921E8A078CDC019B15775292EFDA2C30251B1CCABE812386C893E5
```

## Common JSON values

| Shape | Meaning |
| --- | --- |
| `{"_T":7,"V":"21/09/2026"}` | Local date, sometimes with a space and `HH:mm:ss`. |
| `{"_T":8,"V":"[1..7]"}` | School cycle domain. The string can encode singletons and inclusive ranges. |
| `{"_T":10,"V":"15,5"}` | Grade string. A leading pipe denotes a special grade code such as `|1`. |
| `{"_T":11,"V":"[0..4]"}` | Day or slot domain in the timetable response. |
| `{"_T":24,"V":{"N":"…","L":"…"}}` | Typed element reference or object. |
| `{"_T":24,"V":[{"G":4,"N":"46#…","L":"…"}]}` | Typed element list. `G` is the field-specific kind, `N` is an opaque reference, and `L` is its label. Each key can be absent, depending on context. |
| `{"_T":25,"V":0}` | Photo field as observed in the demo. The photo data variant is unverified. |
| `{"_T":26,"V":"[0..3]"}` | Enum set. |
| `{"_T":27,"V":"<p>…</p>"}` | HTML value, observed in average calculation responses. |

Read time labels such as `08h30` independently of timestamps. The
instance uses local school time. A school cycle index and an ISO week of
the year are different values. IDs such as `46#…` change on a new login.
Use current response IDs in follow-up calls. After automatic re-login,
rebuild reference-bearing requests and select a child from the new session.
Pass the generation captured when reading those references to
`Session::call_detailed_in_generation`. Across the feature documents
a field listed as observed was present and non-null in the cited fixture
unless the field map says otherwise. Optional and unverified fields can
be absent. An empty wrapper retains its `_T` and array `V`.
