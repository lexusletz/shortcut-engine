# Security Policy

## Supported Versions

`shortcut-engine` is pre-1.0 software. Only the latest patch release of the
current `0.1.x` line receives fixes; older versions are not backported.

| Version | Supported          |
| ------- | ------------------ |
| 0.1.x   | Yes (latest patch) |
| < 0.1   | No                 |

## Reporting a Vulnerability

Please report security issues **privately** using GitHub Security Advisories:

<https://github.com/OWNER/shortcut-engine/security/advisories/new>

Replace `OWNER` with the repository owner. Do not open a public issue for a
vulnerability or include sensitive details in a PR. Useful information
includes the affected version, reproduction steps, impact, and any suggested
fix. Reports are reviewed on a best-effort basis; this project has no
guaranteed response SLA.

## Scope and privacy note

This crate installs a **global keyboard listener**. Even though the event tap is
listen-only (events are passed through unchanged), any process granted **Input
Monitoring** for the specific executable or host app can observe sensitive
input such as passwords, tokens, and private messages on macOS 10.15+. This
crate's tap does **not** require Accessibility; Accessibility is only relevant
if you add event filtering or posting yourself, and it is equally powerful.

- The built-in CLI logger prints only matched shortcuts by default; setting
  `log_all_keys = true` also prints raw key events and modifier changes.
- Custom `Engine::on_event` handlers receive **all** key events regardless of
  `log_all_keys`. Review what your handler logs, stores, or sends elsewhere.
- Only grant Input Monitoring (or Accessibility for your own filtering/posting
  features) to binaries you trust, and revoke it when removing the tool. Keep
  config files and logs out of shared locations.

Security fixes will be announced in the GitHub advisory and recorded in
`CHANGELOG.md` once a patched release is available.
