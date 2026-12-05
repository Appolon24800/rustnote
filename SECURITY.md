# Security

## What the app handles

- **Credentials.** The identifiant and password of a PRONOTE account, or the
  mobile token of a QR-code login, stay on the device in the Android Keystore
  protected store (`crates/rustnote/src/platform/android`). They are sent only
  to the user's own ENT and PRONOTE instance. The desktop build keeps them in
  memory and is a development tool.
- **Cache.** Server answers are cached in the app's private storage to show
  data at start and offline. Calendar tokens are kept out of it.
- **Network.** Instances are reached over HTTPS. Cleartext is permitted only
  because some instances have no HTTPS; the app shows when a connection is
  not encrypted.
- **Nothing else.** No analytics, no advertising, no third-party server. Push
  notifications are local: a background job polls the user's instance.

## Reporting a vulnerability

Use GitHub's private vulnerability reporting on the repository
(`Security` tab, `Report a vulnerability`). Do not open a public issue for a
security problem, and never include credentials or session data in a report.

Reports are answered within a few days. If a fix is warranted it lands in
`main` and the reporter is credited in the release notes unless they prefer
otherwise.
