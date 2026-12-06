# ENT login flows

The school’s PRONOTE space decides whether to delegate login. The ENT or
identity provider authenticates the user, then returns control to the school’s
portal or PRONOTE. A login form, an ENT cookie, and an authenticated PRONOTE
session are three different results. The catalogue records anonymous page
checks and source-derived behavior. None of the flows below was exercised
with credentials for this research.

## Rustnote adapter policy

Headless form submission requires the caller to choose a catalogue route
or configure its HTTPS provider explicitly. Use `login_delegated_for` to
bind the caller's choice to the instance-issued service URL. The initial address, final
login document and POST action must belong to that provider. Every
redirect is checked before the next request. After a credential POST, the
adapter may follow a bodyless callback to the expected PRONOTE origin and
space. Other destinations and unfamiliar forms require a browser.

ÉduConnect, SAML relay, WAYF, Toutatice and oZe currently use the browser.
The adapters do not submit credentials to a second issuer or send SAML
assertions. An instance-selected redirect alone does not choose an
issuer for headless sign-in. In that case the browser starts on the
instance page. HTTP-only catalogue entries cannot start sign-in.
Completion requires a delegated access mode and both credentials in the
expected espace page. `BrowserFlow::validate_callback` checks the HTTPS
origin and exact espace path. A host must still authenticate the browser
transaction before accepting cookies or a mobile token.

The Android application offers one browser path only, the mobile
enrollment of [Browser fallback and mobile enrollment](#browser-fallback-and-mobile-enrollment):
the user signs in on the pages of the portal, and the application keeps the
mobile token that the web client of the espace exposes, never a password
and never the cookies of the portal. `ent::MobileEnrollment` names the
cookies, the page and the hand-off of that path and reads the hand-off
strictly. The headless adapters of this crate stay out of the application.

The sections below describe the observed provider flows and browser steps.

## Find the entry point

1. `GET <instance root>/InfoMobileApp.json?id=0D264427-EEFC-4810-A9E9-346942A862A4`.
   Select `espaces[].URL` for the requested role. The official shell uses
   the space’s `avecDelegation` from version 2022 and `CAS.actif` on older
   releases.
2. `GET` that space in a fresh session. Follow the instance’s delegation URL
   or the school’s published portal link. This is how the correct service,
   role and return route are selected. Use the catalogue to recognize a
   provider and interpret the returned request. Its `start_url` is also
   the literal anonymous probe URL and can lack instance-specific parameters.
3. Keep a single cookie jar through redirects and form submissions. Send
   each cookie only to the hosts and paths for which it was set, and honor
   HTTPS and browser `SameSite` rules. Resolve relative actions against
   the current document URL or its valid `base` URL. Only send credentials
   to an expected HTTPS identity provider. A changed form, CAPTCHA, MFA,
   consent or an account activation page needs a user decision in the browser.

The official `utilitaireredirection.js` keeps selected query parameters, such
as `login`, `fd`, `redirect` and `redirect_sauthm`, during navigation. Keep an
instance-issued callback intact, including its query string. In particular,
do not reconstruct a return URL using the portal hostname alone.

## CAS password form

The [CAS protocol specification](https://apereo.github.io/cas/7.2.x/protocol/CAS-Protocol-Specification.html)
defines the ticket exchange. The Skolengo pattern is in
[pronotepy’s `_cas`](../reference/pronotepy/ent/generic_func.py#L142-L187).

1. `GET https://<cas>/login?service=<encoded service>` and keep any
   provider selection (for example `selection=EDU_parent_eleve`). Encode the
   entire service URL as one query value. Use the value the school instance
   gave you. It can name an ENT endpoint such as `sg.do` rather than a
   PRONOTE page. An empty `service=` in the catalogue is deliberate for
   some probes; a fabricated service can be refused, as reported for
   [eCollège31](https://github.com/bain3/pronotepy/issues/249).
2. Follow the redirects to the login page. For `form.cas__login-form` and
   similarly structured CAS forms, read the current successful form
   controls and submit target. Keep the fresh hidden `execution`, `lt`,
   anti-CSRF value, `relayState` or `RelayState` if supplied, and the clicked
   submit control (often `_eventId=submit`). Preserve field spelling and
   values. `lt` is absent from some recent forms.
3. `POST` the form as `application/x-www-form-urlencoded` with the above
   fields and its `username` and `password`, using the same cookie jar.
   The older pronotepy helper posts to the GET’s final URL; use the live
   form action where it specifies another route. A returned login form or
   service error is not proof of success.
4. A successful CAS session can set a ticket-granting cookie, commonly
   `TGC`, for the CAS host. With a registered service, CAS redirects to
   that URL with `ticket=ST-…`. The service validates the ticket server
   to server. Rustnote follows the redirect and lets the service consume
   the ticket. If the service is an ENT portal, use its PRONOTE connector
   or reopen the school’s space in the same jar as the provider requires.
   Do not send the CAS cookie to the PRONOTE host.
5. On PRONOTE, retain the returned instance cookies and continue from
   the response that contains `Start(...)`. A redirect via
   `?identifiant=…` before the final space HTML was reported for Agora 06.
   Do not reuse the CAS ticket.

## CAS or Shibboleth with ÉduConnect

`cas-educonnect`, `saml-educonnect`, `open-ent-ng-educonnect` and
`wayf-educonnect` share the identity provider. An anonymous GET returned an
initial SAML form for Agora 06 and several Skolengo sites. A contributor’s
[Agora 06 parent trace](https://github.com/bain3/pronotepy/issues/341) documents
the later steps. The historical [pronotepy helper](../reference/pronotepy/ent/generic_func.py#L18-L138)
posts credentials one step too early for that trace.

1. `GET` the ENT/CAS start or the school’s redirect. For a Shibboleth
   discovery route, send `entityID`, `returnX`, `returnIDParam`, `action`
   and `origin` if the provider uses them. For the unsolicited Open ENT
   NG route, `GET https://educonnect.education.gouv.fr/idp/profile/SAML2/Unsolicited/SSO?providerId=<encoded entity ID>`.
   Use the configured URN or metadata URL in the catalogue. It identifies
   the target service provider and is not interchangeable between ENTs.
2. A SAML Redirect binding sends the browser directly to the IdP, for
   example `/idp/profile/SAML2/Redirect/SSO`. With the POST binding,
   the CAS/ENT host returns HTML. `POST` its hidden `SAMLRequest` and optional
   `RelayState` to the form action (Agora 06 uses
   `https://educonnect.education.gouv.fr/idp/profile/SAML2/POST/SSO`).
   Do not decode, edit or synthesize the SAML message. At Agora 06 the
   first `GET /login` redirects via `/delegate/redirect/EDU` and `/clientredirect`
   before this form.
3. Follow the redirect into the IdP conversation. An initial page such as
   `?execution=e1s1` asks for a form `POST` with `csrf_token`,
   `_eventId_proceed` and the `shib_idp_ls_*` fields. It has no password
   field. See [the JavaScript and storage step](#javascript-and-storage).
4. A subsequent page, `?execution=e1s2` in the Agora trace, asks for the
   profile and credentials. Use the current action and CSRF field.
   `POST` `j_username`, `j_password`, `_eventId_proceed`, and
   `typeUser=eleve` for a student or `typeUser=responsable` for a legal
   guardian, plus the other current form fields. The student value is
   source-reported; the trace documents a parent. Do not hard-code
   the execution suffixes. FranceConnect, account activation
   and MFA can lead to different interactive pages.
5. `POST` the returned `SAMLResponse` and optional `RelayState` to the
   assertion consumer specified in the HTML. Agora 06 uses
   `/saml/SAMLAssertionConsumer` on its CAS host. Open ENT NG can use
   `/auth/saml/acs` (see [the HDF trace](https://github.com/bain3/pronotepy/issues/297)).
   Follow the next redirect and keep the cookies in the same jar. If
   the service is PRONOTE, consume its CAS callback as in step 4 of
   [CAS password form](#cas-password-form); otherwise finish at the
   school’s PRONOTE connector.

The [national ÉduConnect homepage](https://educonnect.education.gouv.fr/)
is a public entry and does not establish a SAML conversation for a
particular school. Keep an instance-provided SAML transaction even if
the provider’s separate homepage answers.

## OpenID Connect

Athéna Web in Val-d’Oise is a documented example of an ENT using an
authorization code flow backed by Keycloak. The
[school’s link](https://clg-vinci-bouffemont.ac-versailles.fr/spip.php?site2)
documents its configuration and the anonymous probe reached the realm
host. That shows OIDC on the ENT side; the school’s PRONOTE handoff
has not been verified. See [OpenID Connect Core](https://openid.net/specs/openid-connect-core-1_0.html#CodeFlowAuth)
and [Édifice’s OIDC API](https://edificeio.github.io/edifice-api-doc?urls.primaryName=Auth)
for the general protocol.

1. `GET` the school’s relying-party entry (Athéna:
   `https://athena.moncollege-valdoise.fr/`). It establishes a transaction
   and redirects the user agent to the authorization endpoint. When
   configuring a registered integration, discover the issuer’s
   `authorization_endpoint` and `token_endpoint` using `GET
   <issuer>/.well-known/openid-configuration`.
2. `GET` the issued authorization URL. For Athéna the realm is `CD95`,
   the path is `/realms/CD95/protocol/openid-connect/auth`, the query
   includes `response_type=code`, `client_id=ed-valdoise`,
   `scope=openid profile email roles`, and the registered
   `redirect_uri=https://athena.moncollege-valdoise.fr/auth/connect-check/keycloak`.
   Carry the exact, fresh `state` and any `nonce`, `code_challenge`
   and `code_challenge_method` provided. Never reuse the `state` in a
   published example link.
3. The IdP serves its login page, which can use the Keycloak forms below,
   or sends the user to another IdP. Complete its user interaction in
   the same browser session.
4. Typically the IdP redirects to the registered callback with `code`
   and `state`; `response_mode=form_post` uses a form `POST` instead.
   The relying party verifies the transaction, then posts
   `grant_type=authorization_code`, `code`, the same `redirect_uri`,
   and any required `code_verifier` and client authentication to its
   token endpoint. The relying party validates the returned ID token
   and creates its own portal session cookie. When the client belongs
   to the school, Rustnote follows the callback and the portal uses its
   own credentials and verifier. Rustnote should not redeem the code.
5. Open the school’s PRONOTE connector if the callback lands in the ENT.
   The OIDC token authenticates a session with its registered client
   and does not supply PRONOTE’s `Start.e` or `Start.f`.

The proprietary `utilitaireoauth2.js` reviewed here is a separate
PRONOTE feature. The already-running client calls `OAuth2Attente`, opens
`urlAuthorize` and waits for a `tokenOAuth2` notification associated with
cloud authorization. This module is not evidence that PRONOTE delegates
school-space login through OIDC on every instance.

## Keycloak forms

1. Open the portal or its current authorization redirect. Use the
   `/auth/realms/<realm>` or `/realms/<realm>` prefix issued by that
   deployment. A Keycloak-hosted login can also broker SAML.
2. If the login page contains `#kc-form-login`, `POST` the form with its
   fresh action, commonly under `.../login-actions/authenticate`. Keep
   any action query fields (`session_code`, `execution`, `client_id`,
   `tab_id`, and `client_data` if present), hidden fields and cookies.
   `username` and `password` are common; a realm can split the steps.
   Province Sud’s first form contained only `username`, `rememberMe`
   and `login`. The password step was not checked.
3. Follow the IdP’s redirect or form to the registered portal callback.
   A selected identity broker, account action or challenge can replace
   the password form. The [Keycloak server guide](https://www.keycloak.org/docs/latest/server_admin/#_authentication-flows)
   describes the configurable steps; the catalogue cannot infer a
   realm’s authenticated stages from its first page.

The disabled [oZe adapter](../reference/pronotepy/ent/generic_func.py#L349-L438)
for ENC Hauts-de-Seine describes an older continuation. It appends
`@<ENT host>` to an unqualified username. Once signed in, `GET
https://api-<ENT host>/v1/users/me` and read `currentProfil.codeProfil`
and `currentProfil.uai`. `GET /v1/ozapps?ctx_profil=…&ctx_etab=…` on
that API host, select `code=pronote` and `GET` its `externalRoute`
resolved against the ENT. The adapter falls back to `GET
/v1/config/Pronote` with the same context, then `GET
<ENT>/cas/proxySSO/<autorisationId>?uai=…&projet=…&fonction=ELV` if the
configuration supplies both identifiers. The anonymous ENC lookup had
no HTML login form; the oZe path remains historical.

## Form-then-redirect portals

1. `GET` the account’s portal entry. Locate the provider’s login form,
   preserve its hidden fields, and use its current HTTPS action and
   cookie jar. `POST` the URL-encoded credentials or, for a profile
   selection form, only the profile fields. Follow its redirects and
   any explicit SAML POST forms. Use the browser for an unfamiliar form.
2. The [Open ENT NG helper](../reference/pronotepy/ent/generic_func.py#L190-L280)
   posts `email` and `password` to `/auth/login`. The
   [older Node variant](https://github.com/Merlode11/pronote-api/blob/e610c191a8831d74f320fe4e10fe6dec754ed2be/src/cas/generics/openent.js)
   gets the PRONOTE space first and also posts a `callback` such as
   `/cas/login?service=<encoded service>`. The credential key is named
   `email` even if the portal uses a school username. ENT77 still
   advertised these two input names after its host redirect. Several
   related `/auth/login` endpoints returned script-driven pages instead.
3. For [laclasse.com](https://github.com/Merlode11/pronote-api/blob/e610c191a8831d74f320fe4e10fe6dec754ed2be/src/cas/laclasse.js),
   `GET /sso/login?service=…`, then `POST /sso/login` with the issued
   `state`, the service, `username` and `password`. The current GET also
   exposed `device_uuid`, `keepconnected` and `ticket`; their necessity
   was not measured. `/sso/educonnect` uses the IdP flow instead.
4. For [Toutatice](../reference/pronotepy/ent/complex_ent.py), `GET
   /portail/auth/MonEspace`, then `POST entityID`, `return` and
   `_saml_idp` to the live `/wayf/Ctrl` action. The 2026 GET pointed to
   `ent.toutatice.fr`; pronotepy used `www.toutatice.fr`. After the
   ÉduConnect flow, the historical adapter does the following:
   - `GET /idp/Authn/RemoteUser?conversation=<execution from the IdP login URL>&redirectToLoaderRemoteUser=0&sessionid=<IDP_JSESSIONID cookie>`.
   - Read the returned XML. `erreurFonctionnelle` and `erreurTechnique`
     denote errors. On success use the XML `conversation` and
     `uidInSession` for another `GET /idp/Authn/RemoteUser` with those two
     parameters and `sessionid`. Keep provider cookies and continue to
     PRONOTE. Neither `RemoteUser` GET was exercised.
5. The modern e-lyco page also exposes a `POST /wayf/Ctrl` with
   `entityID`, `return` and `_saml_idp`. The shared initial form shape
   does not establish a matching Toutatice continuation. Use the
   school’s e-lyco link and the observed profile chooser. Other
    portal forms are recorded in the catalogue without a generic
    post-login URL.

The Somme extranet returned an HTTP action with `login` and `password`.
The historical helper uses `username`. There is no verified HTTPS
credential route for this entry; refer the user to the school's current ENT.

## JavaScript and storage

- **SAML POST relay:** The ordinary auto-submit script posts the
  issued `SAMLRequest` or `SAMLResponse` and optional `RelayState`.
  This relay needs no cryptographic transform in the user agent.
  An HTTP client can represent the form submission directly.
- **ÉduConnect client storage:** Before the credential form, the
  Shibboleth client checks storage availability and reads the IdP’s
  origin-local values `shib_idp_session_ss` and `shib_idp_persistent_ss`.
  The anonymous forms advertised `shib_idp_ls_supported` and
  per-key `shib_idp_ls_value.*`, `shib_idp_ls_success.*` and
  `shib_idp_ls_exception.*`. The value is from client storage and the
  latter fields report success or failure of the read. The page posts
  this state before credentials. Shibboleth can also write values to
  client storage after authentication and use cookies as a fallback.
  There is no client-side RSA step in the documented storage read. A
  contributor reported success posting the current hidden defaults
  from a fresh session on Agora 06. Preserve the real browser storage
  when it is available; behavior when it is disabled varies by deployment.
  See [Shibboleth’s storage configuration](https://shibboleth.atlassian.net/wiki/spaces/IDP5/pages/3199509576/StorageConfiguration).
- **Legacy ATEN:** The [legacy Node adapter](https://github.com/Merlode11/pronote-api/blob/e610c191a8831d74f320fe4e10fe6dec754ed2be/src/cas/generics/aten.js)
  opens the ATEN login document and exposes JSEncrypt to its JavaScript.
  The document’s own `creerCookie` function runs with the filled `user`
  and `password` inputs before the login form is sent. The adapter keeps
  those cookies, posts the resulting login form (relative actions were
  under `/login/`), then posts the next returned form in the same jar.
  The bundled `JSEncrypt.encrypt` operation is RSAES-PKCS1-v1_5 with
  randomized type-2 padding and returns Base64 ciphertext. The adapter
  supplies no key: the provider page or one of its scripts must
  supply the key to JSEncrypt. The surviving sources do not identify
  the key field or URL, the exact plaintext, or the names, values and
  order of cookies produced inside `creerCookie`. The anonymous ATEN
  starts did not expose a credential form. Use the provider’s browser
  script on deployments that still serve it.
- **Atrium:** `GET /connexion/login` on `www.atrium-sud.fr` returned a CAS
  POST form with `execution`, `_eventId`, `username`, `password`,
  `submitBtn`, `deviceFingerprint` and `geolocation`. The older Node
  client sent `lt` when present and did not model the last two fields.
  Their computation and whether they are required remain unverified.
  The browser is the fallback. See the [reported regression](https://github.com/bain3/pronotepy/issues/336).

## PRONOTE’s delegated session

1. When a CAS ticket or a portal connector returns to the school’s
   `espace` page, keep the same cookie jar. The PRONOTE request gets
   cookies valid for the instance origin and path. A domain-scoped
   IdP cookie goes only to that IdP on subsequent redirects. Send
   browser-managed or server-issued instance cookies on the following
   transport requests as well.
2. Parse the returned `Start({...})` without evaluating the HTML.
   The official web client maps `e` to `numeroJeton`, `f` to `cleJeton`,
   and `g` to access mode. `g=3` and `g=4` are CAS ticket modes and
   `g=5` is cookie login in the reviewed bundle. Treat `e` and `f` as
   opaque, session-specific credentials. `e` becomes the `identifiant`;
   `f` is the secret for the challenge. The official access class uses
   `@direct` if a delegated mode supplies no secret. Pronotepy expects
   both fields, so the sentinel branch still needs a live trace.
3. Send `FonctionParametres` as described in [transport.md](../api/transport.md).
   Send `Identification` with `pourENT: true` and `identifiant: e` in
   the requested space. This flag selects delegated authentication.
   Do not fill `identifiant` with the original ENT username.
4. For the [pronotepy ENT implementation](../reference/pronotepy/clients.py#L282-L356),
   `login_key = MD5(ASCII(uppercase_hex(SHA256(UTF8(f)))))`. The
   official engine also omits the login prefix and the case-folding
   flags for ENT; its shared secret routine hashes `alea` from
   `Identification` (empty when absent) followed by UTF-8 of `trim(f)`.
   The sources agree for an unsalted `f` without leading or trailing
   whitespace. Verify salted and sentinel cases against a delegated
   instance before treating them as supported.
5. Encrypt the literal server `challenge` with AES-128-CBC and PKCS#7,
   using `login_key` and the session IV. Submit the ciphertext as hex in
   `Authentification`, then process `cle` and advance to the authenticated
   transport key as in [authentication.md](../api/authentication.md).
   Check for a successful response and the expected space. A mere
   redirect back to PRONOTE is insufficient.

## Browser fallback and mobile enrollment

The browser owns the sign-in interaction. Run it in an isolated profile
for this account, with JavaScript, cookies, and any required popups.
For unknown or legacy flows start with the school’s public portal or
the PRONOTE instance; let the service select its IdP. The user completes
MFA, consent and activation in their respective pages.

1. The official app’s first-time delegated profile path opens
   `InfoMobileApp.json` under the PRONOTE instance in the browser.
   It reads `CAS.jetonCAS`, expires `appliMobile`, then sets
   `validationAppliMobile=<jetonCAS>` and `uuidAppliMobile=<device UUID>`
   with five-minute expiries. It sets `ielang=<LCID>` for one year
   (`1036` French, `1040` Italian, `1033` English, `3082` Spanish).
   These writes occur on the instance origin and use the document’s
   default cookie path. The app opens the selected espace with `?fd=1`;
   that request starts the configured delegation and carries the
   enrollment cookies. The token must come from the instance response.
2. After the user signs in and navigation returns to PRONOTE, the
   official web client uses `Identification.demandeConnexionAppliMobile`
   in validation mode. The successful web session exposes `window.loginState`
   with `status: 0`, `login`, and `mdp` containing the
   `Authentification.jetonConnexionAppliMobile` value, plus `libelle`.
   If `validationAppliMobile` was present, the web client expires it
   and sets `appliMobile=1`. For subsequent non-direct delegated
   launches the official shell sets `appliMobile=1` and `ielang` on
   the instance before opening the mobile space. `appliMobile` is a
   mode marker; it is not an ENT cookie or a credential.
3. Use a typed handoff at the trusted instance origin and selected
   space. Accept the issuer’s successful mobile token with its
   login and device UUID, or return an in-memory PRONOTE space response
   and cookie jar if the platform permits a cookie handoff. A
   `cookies-only` route has no separate Rustnote credential form. If
   the browser hands over cookies before the final space response,
   place them in the jar before `GET <instance espace>` and follow its
   configured redirects with that jar. Transfer only cookies needed
   for the expected instance and any known in-progress redirect in
   that same profile. Never flatten them across domains. Do not bridge
   messages from ENT or IdP pages.
   An external browser generally cannot export its cookie jar to a
   native client; if no trusted callback is available, use the
   PRONOTE mobile QR import described in [authentication.md](../api/authentication.md).
4. Treat `loginState.status: 1`, incomplete accounts, timeouts and
   cancellation as distinct outcomes. Keep passwords, tickets,
   cookies, codes and tokens out of logs. Store a returned mobile token
   only in per-account credential storage. Keep its device UUID stable
   for a subsequent token login.
5. `login=true` requests direct PRONOTE login where [the school permits
   it](https://help.edifice.io/hc/fr/articles/14546071161116-%C3%89tape-2-Param%C3%A9trage-du-serveur-Pronote-net).
   The shell appends it for a delegated space only when the user
   selects direct login. QR/token paths differ by instance; the official
   shell deliberately omits it on some token paths so the school
   configuration can route the session. Leave it off when establishing
   an ENT session. It does not authenticate a user or make the school
   accept an ENT password as a PRONOTE password.

The enrollment sequence is from `InterfaceProfil.js`, `ObjetMoteurProfil.js`,
`ObjetCommMessage.js` and `objetmoteurconnexion.js`, described in
[official-app.md](../research/official-app.md). [Papillon’s browser
implementation](https://github.com/PapillonApp/Papillon/blob/3d983b338b8218286099db300f2cb4d61482c2e0/app/%28onboarding%29/services/pronote/browser.tsx)
also consumes the mobile token after the browser returns. Confirm the
student and parent paths separately; the local demo has delegation
disabled and did not issue this handoff during the research.

### What the application implements

Rustnote on Android signs in to a delegated espace with the enrollment
above and with nothing else. Headless ENT stays out of the application:
Rust never receives, stores or sends the password of the portal.

1. When the user picks an espace, the provider reads `InfoMobileApp.json`
   again. An espace is offered through the portal when it carries
   `avecDelegation` and the instance publishes `CAS.jetonCAS`, whatever
   `CAS.actif` says, as the official shell reads it. Without the token the
   espace is not offered through the portal, and the screen says to use a
   QR code. An espace that takes a password is offered as before.
2. `Services::open_portal` gives the in-app browser one transaction. Rust
   checks it first; the platform would refuse anything else. The browser
   removes every cookie of its profile, clears its storage and cache, sets
   `validationAppliMobile`, `uuidAppliMobile` for five minutes and
   `ielang` for a year on the instance root, then opens the espace with
   `fd=1`.
3. The hand-off is read with `evaluateJavascript` only while the address of
   the WebView is the espace: HTTPS, the same origin and the exact path,
   whatever the query is. The script checks the address of its own page a
   second time. Nothing is exposed to the page. The browser closes itself
   when the enrollment window and twenty seconds more have passed, and
   empties its profile again before it reports.
4. Rust trusts nothing of the report on its word. The platform checks that
   the page is the callback of the transaction; the provider checks the
   hand-off against the espace it computed, with
   `MobileEnrollment::handoff`. A page that is not the espace, `status: 1`
   and a hand-off without a login or without a token are three outcomes of
   their own, and none stores an account.
5. The application signs in with `Credentials::MobileToken`, under the
   login of the page, with the identifier of the application the cookies
   named. The account keeps the token and that identifier as a QR account
   does, and opens again with the flag of a direct sign-in, without the
   browser. The cookies of the callback page are reported for the probes
   and are not used.
6. A browser the user closed is a neutral line on the portal screen, not an
   error. A timeout, a refusal, a page that is not the espace, a missing
   token and a browser that is missing or could not run the transaction
   each have their message. The reason of a failure goes to the log alone,
   and no token, cookie or hand-off reaches a log, an error or a `Debug`
   output.

`docs/BUILD-ANDROID.md` describes `BrowserActivity` and the probe
`portal=`.

Nothing of this path ran against an instance that delegates its login: no
ENT account was available. The replays of the provider cover the student
and the parent espace, every outcome, and the reopening of the account by
token, over the captured pages of the demonstration instance. Three points
need an authorized test:

- That the espace opened with the cookies ends, after the portal returns
  to it, with the web client in validation mode and `window.loginState`
  set, for each kind of portal, with MFA and with a redirect chain.
- That the instance accepts the token of the page for this application,
  which sends `uuidAppliMobile` again with the token, for a student and
  for a parent.
- That the account opens again by token on an instance that delegates its
  login. This client opens the page of a token account with `login=true`,
  as pronotepy does. The official shell opens it with the cookie
  `appliMobile=1` and without `login=true` unless the user chose a direct
  sign-in, and says in a comment that a server not configured for
  `login=true` then refuses the mobile token. If a school refuses it, the
  session stops on a redirect and the account cannot reopen.
