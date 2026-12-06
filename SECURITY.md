# Security

## What the app handles

- **Credentials.** The identifiant and password of a PRONOTE account, or the
  mobile token of a QR-code login, stay on the device in the Android Keystore
  protected store (`crates/rustnote/src/platform/android`). They are sent only
  to the user's own ENT and PRONOTE instance. The desktop build keeps them in
  memory and is a development tool.
- **Cache.** Server answers are cached in the app's private storage to show
  data at start and offline. Calendar tokens are kept out of it.
- **Network.** Instances are reached over HTTPS only. An instance without
  encryption is refused.
- **The portal of a school.** When an instance delegates its sign-in to the
  portal of the school, that sign-in runs in the in-app browser of the app.
  The password of the portal goes to the pages of the portal and never
  reaches the application, which keeps only the mobile token the instance
  issues on its own espace. The browser profile is emptied before and after
  the sign-in, the page gets no permission and no file access, and nothing
  loads over plain HTTP.
- **Nothing else.** No analytics, no advertising, no third-party server. Push
  notifications are local: a background job polls the user's instance.

## Reporting a vulnerability

Use GitHub's private vulnerability reporting on the repository
(`Security` tab, `Report a vulnerability`). Do not open a public issue for a
security problem, and never include credentials or session data in a report.

Reports are answered within a few days. If a fix is warranted it lands in
`main` and the reporter is credited in the release notes unless they prefer
otherwise.
