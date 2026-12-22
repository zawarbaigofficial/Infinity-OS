# Security policy

Infinity OS is in beta and ships privileged components (a setuid power
helper, a disk installer, and narrowly scoped passwordless-sudo rules for
Infinity Settings), so security reports are taken seriously.

## Reporting a vulnerability

Please do **not** open a public issue for a security problem.

Use GitHub's private vulnerability reporting for this repository
(**Security → Report a vulnerability**) so the report stays private until a
fix is published. If that option is not available, open an issue that only
says you have a security report and asks for a private contact — do not
include exploit details in the public issue.

A useful report includes:

- The affected component (for example `infinity-power`, the installer,
  Infinity Settings, the live session, or the ISO build workflow).
- The ISO/release you tested (the rolling `v1.0.0-beta` release) and whether
  it was the live system or an installed system.
- Steps to reproduce, and what an attacker gains (for example root from an
  unprivileged desktop account).
- Whether the issue needs physical access, a local account, or only network
  access.

## Supported versions

Only the latest rolling beta release (`v1.0.0-beta`) is supported. Older
releases and tags are removed when a new beta is published, so please test
against the current release before reporting.

## Scope notes

- The **live** system intentionally gives the `live` user passwordless sudo
  and a known password (`infinity`) so the USB session is usable without an
  account setup step. That is a documented live-session trade-off, not a
  vulnerability by itself; reports about the **installed** system escaping
  its password/sudo boundary are in scope.
- The setuid `infinity-power` helper intentionally lets the local desktop
  user power off or reboot. Reports that it can be made to run other code or
  commands as root are in scope.
