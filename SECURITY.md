# Security policy

## Supported versions

We only fix security problems in the latest release. The app updates itself, so most users are on it.

## Reporting a vulnerability

Please report problems privately through
[GitHub private vulnerability reporting](https://github.com/ttcturbo/x-client/security/advisories/new).
Do not open a public issue.

Include the X Client version, the steps to reproduce, and what an attacker could do with it.
You should get a reply within a week.

In scope:
- Account tokens leaking (logs, IPC, overlays, crash dumps)
- Remote code execution through downloads, mod or pack imports, or the self-updater
- Problems in the cape, presence or update service (`site/xclient-worker`)
- Ways around Electron's sandbox or context isolation
