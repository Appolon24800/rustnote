# Demo fixtures

The first 71 JSON files in [demo](demo) come from read-only calls against
`https://demo.index-education.net/pronote/`, version 2026.2.9, on
2026-12-04. They contain `dataSec.data` only. The batches used the
published demonstration account in the mobile student and parent
spaces. The parent batches chose a child before submitting scoped
calls. One batch switched to the second child on the same session.

The files retain field spelling, JSON types, wrappers, enum numbers,
dates, grades and null values. Large lists keep representative
records. Fixture IDs replace current-session IDs consistently
within each capture. Contact data, URLs, calendar credentials and
free text use replacement values. The files are input for parsers.
They do not contain reusable session values or download links.

[requests.jsonl](requests.jsonl) records the function, tab, data and
parent member per fixture. A missing `data` key means the probe
omitted it. Any member or resource ID in that file is a placeholder
after redaction. Time-sensitive data and available demo features
can change. An empty object records the response to that call in
that role and tab. The docs describe where consumers expect a
nonempty result or a different context.

The [22 second-pass captures](../docs/api/README.md#second-pass-fixtures)
include read, homework-toggle and PDF-generation replies, plus an
attachment download metadata record. PDF download metadata is in
[requests.jsonl](requests.jsonl).

## Capture a read-only batch

Use Python 3 and `cryptography`. Each batch opens one session, logs
in once, and sends the lines in order before closing. For a minimal
student batch, save these lines to `calls.jsonl`.

```jsonl
{"function":"ParametresUtilisateur","onglet":null,"tag":"student"}
{"function":"PageAccueil","onglet":7,"data":{"avecConseilDeClasse":true},"tag":"student"}
```

```sh
python3 scripts/dev/pronote_probe.py calls.jsonl --output /tmp/pronote-capture
```

With `--space parent`, set `"member":0` on a child-scoped
line to select the first child, or `"member":1` for the second
one. The probe resolves child indices through
`ParametresUtilisateur` after login.

For requests referencing other returned records, use the reusable
`DemoSession` methods in
[pronote_probe.py](../scripts/dev/pronote_probe.py). Use
`DemoSession.open("parent")`, `login()`, and
`call("ParametresUtilisateur")` in the same process, then pass the
current `ressource.listeRessources[index].N` as `member` to
`call`. Fetch periods and other references in that session too.
Finish with `logout()`.

Keep captures below the demo rate limits. The probe does not retry
logins. Redact fresh raw captures before committing them.
