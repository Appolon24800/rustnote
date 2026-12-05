# ENT provider catalogue

[providers.json](../../crates/pronote-protocol/data/providers.json) lists
public login entry points for school portals that can lead to PRONOTE.
The file lives in the protocol crate, which embeds it at compile time
(`crates/pronote-protocol/src/ent/catalogue.rs`), so a change reaches the
client with the next build. [flows.md](flows.md) describes the HTTP
exchanges and the handoff to PRONOTE. The school’s configuration controls
which entry, role and PRONOTE connector apply.

## Use the catalogue

1. Select the requested PRONOTE space from the school’s `InfoMobileApp.json`.
   Check its delegation flag and follow its login redirect. If the school
   publishes a portal instead, start there and use its PRONOTE tile.
2. Select a row by the redirect’s host, path and role parameters. The `id`
   identifies a route. A portal can have separate rows for legacy, current
   or account-specific routes. Names in `pronotepy_names` and `other_names`
   are source identifiers, not additional entry points.
3. Use `flow` and `variant` to find the corresponding section in
   [flows.md](flows.md). `parameters` holds the known query and form fields,
   registered callback information or portal navigation steps. `null`
   means the field is unknown. Use fresh values for tickets, cookies, CSRF,
   `state`, `execution` and other per-transaction parameters.
4. Prefer a browser for entries marked `required` or `unknown`, and keep the
   browser option for source-only flows. `pronote-protocol` applies this rule
   as it is: a `source-only` route gets the headless exchange of its variant,
   and every `required` or `unknown` route opens the browser step, whatever
   its variant. The `cookies-only` kind has no credential form: the browser
   session hands its cookies over. Use the same cookie jar through the
   provider, the school portal and PRONOTE. Apply cookie domain and path rules.

| Field | How to interpret it |
| --- | --- |
| `kind` | `academie` for an academic or national service, `collectivite` for a regional, city or departmental portal, `etablissement` for a school-specific route, `prive` for a vendor or private school network. This describes the route owner rather than its software supplier. |
| `start_url` | The literal public URL used for the anonymous GET. An appended `service`, for example, may be needed for a real transaction. Use the school-supplied service or callback. |
| `flow` | The main interaction: `cas`, `oidc`, `keycloak`, `form-then-redirect`, `cookies-only` or `browser`. The same transaction can use more than one protocol. |
| `headless` | `source-only`: the cited source describes an HTTP sequence, and Rustnote has not verified it. `required`: the documented route calls for page JavaScript or the available description is an interactive browser procedure. `unknown`: evidence is insufficient to say whether a headless client can complete the route. |
| `provenance` | Source IDs in the top-level `sources` map. Each source records its URL, repository if applicable, licence when established, and research date. An issue report does not inherit the enclosing code repository’s licence. |
| `verification.flow_evidence` | `source-derived`: the sequence is documented from code. `third-party-trace`: an external contributor described an authenticated trace for at least one path. `public-docs-only`: the entry is based on public documentation, with no authenticated exchange from the research. |
| `verification.end_to_end` | `unverified-by-rustnote` for every entry in this pass. |
| `verification.start_url_check` | The one-shot GET result. `chain` records the responding host and status at each hop. `final_host` is the latest responding host, if any. `hint` describes an HTML marker, not a confirmed login protocol. `form` describes one selected form. |

## Verify without credentials

Run the probe with Python 3.9 or newer and one catalogue ID:

```sh
python3 scripts/dev/ent_probe.py agora-06
```

The probe makes one GET to the entry point, then follows distinct HTTP
redirects up to nine requests in total. It uses a fresh cookie jar per run,
keeps TLS verification on, and stops before an HTTPS downgrade. It parses
up to 512 KiB of HTML and reports the most likely login or relay form, with
field names and the action URL stripped of query and fragment. It does not
run scripts, fetch assets, submit forms, print input or cookie values, or
retry. A `no-form` result can mean a public portal, a JavaScript page or an
error. A `200` with a SAML form has only reached the point where a browser
would submit it.

On 2026-12-04 the probe received HTTP responses from 87 of 97 entry points.
72 ended at HTTP `200`; eight ended at `403` (1), `404` (3), `500` (1),
`503` (2) or `530` (1). Six chains looped and one redirected to HTTP.
Ten entries returned no HTTP response: five TLS errors, four DNS errors
and one timeout. These are measurements from one machine and instant.
The demonstration server was not used for the catalogue probe.

## Add or update a provider

1. Find the school, operator or maintained client’s public entry point.
   Record its name, stable kebab-case ID, kind and source. If an old route
   still appears in another client, keep it under its own ID with a
   replacement pointer. Add an alias if the URL and flow are identical.
2. Record `start_url`, `flow`, `variant`, the required parameters and
   known pitfalls. Note which parameters come from the school redirect
   or a fresh page. For an OIDC route also record the issuer, realm if
   applicable, client ID, registered callback and scopes when published.
   Treat undocumented details as unknown and use the browser.
3. Run the one-shot probe and store its result. A redirect, form, error, or
   unavailable host is evidence about the start only. Leave
   `end_to_end` as `unverified-by-rustnote` unless an authorized test
   reached the expected PRONOTE space and completed its protocol
   authentication. Use a sanitized trace for any such test.
4. Keep rows sorted by `id`. Cite the exact source URL and its licence
   when known. Do not commit credentials, session values, cookies,
   assertions or captured page bodies.
5. Run `cargo test -p pronote-protocol`. The crate reads every entry, and
   its tests reject an unknown `flow`, `variant` or `headless` value and a
   start URL that is not an http(s) address. A new variant also needs its
   exchange in `crates/pronote-protocol/src/ent/catalogue.rs`.

## Source coverage

The catalogue includes every active name in the vendored
[pronotepy registry](../reference/pronotepy/ent/ent.py), its commented-out
oZe entry, and its separate Rennes adapter. Pronotepy is MIT, but its
maintainer [stopped maintaining the ENT adapters](https://github.com/bain3/pronotepy/issues/335).
[Merlode11’s `pronote-api` fork](https://github.com/Merlode11/pronote-api)
is MIT and supplies older ATEN and CAS paths. It is a historical source.
[Cozy Pronote](https://github.com/konnectors/pronote) is AGPL-3.0 and maps
historic redirect hosts to adapters from that fork.
[Papillon](https://github.com/PapillonApp/Papillon) is GPL-3.0 and supplies
a maintained browser handoff example. The proprietary official client
was used as a behavior reference.

[Index Éducation’s interconnection list](https://www.index-education.com/fr/pronote-info1351-ent.php)
also includes names without enough public evidence to identify a distinct
login route, such as Liberscol and the historical Olympe 83. The
catalogue is not an institution directory. Per-school endpoints, migrated
tenants, and unlisted private providers still need the school’s access
link and a separate verification.
