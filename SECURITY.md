# Security policy

## Reporting a vulnerability

Report vulnerabilities privately through GitHub: on the repository's **Security** tab, choose **Report a vulnerability**. Please do not open a public issue, discussion or pull request for a security problem.

Include what you found, how to reproduce it, the affected version or commit, and your Plasma version and distribution. You should get a first reply within 7 days. A fix and an advisory follow once the problem is confirmed; you are credited unless you ask not to be.

## Supported versions

Thyme is pre-1.0. Only the latest release and `main` receive security fixes.

## What matters most

Thyme draws on the lock screen, so these are the most serious classes of bug. Each one breaks a rule in [`AGENTS.md`](AGENTS.md) § Security Invariants:

- **Anything that weakens the lock.** The lock-screen package must never unlock, bypass or end the lock, take input or focus, write to the greeter's stdout, load a compiled plugin or read files. A way to make the greeter exit, crash in a way that unlocks, or print `Unlocked` is critical.
- **Leaking private data on the lock screen** past the user's privacy settings (excluded calendars, hidden accounts, title limits), or rendering event text as anything but plain text.
- **Credential exposure:** OAuth tokens, client secrets or calendar (ICS) URLs reaching logs, the cache, the D-Bus API, crash output or the repository. Secrets belong in the Secret Service keyring only.
- **Token handling:** a rotated refresh token that is used before it is stored, or any path that can revoke a user's Todoist session.

Same-user processes are inside the trust boundary: a program running as you can already read your keyring and talk to the daemon. Reports that need such access are still welcome, but they are usually hardening, not vulnerabilities.
