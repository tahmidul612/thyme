# Agent Instructions

**Thyme** (working name): a personal day system. A Rust engine (sync, ranking, routines, nudges) exposes a local API. KDE Plasma 6 front-ends (panel, popup, desktop, lock screen) come first; a desktop app, a phone companion and a CLI come later on the same engine.

- Identifiers: daemon binary `thymed`, CLI `thyme`, crates `thyme-*`. The bare crate name `thyme` is taken on crates.io. D-Bus names and plugin IDs use `io.github.tahmidul612.thyme…` (the repo is `tahmidul612/thyme` on GitHub).

## Status

- v0.1.0 is released; the project is pre-alpha. Architecture and milestones: `docs/plan.md` (progress in § 9).
- Product decisions (features, MVP cut, defaults) live in `docs/planning/interview.md`. Follow them unless the user changes them.

## Commands

| Task | Command |
| --- | --- |
| Build | `cargo build` |
| Test (Rust) | `cargo test --workspace` |
| Test (QML, lock-screen checks) | `plasma/tests/run.sh` |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings` |
| Format | `cargo fmt --all` |
| All hooks | `pre-commit run --all-files` (add `--hook-stage pre-push` for clippy + tests) |
| Everything before a merge | `scripts/check` |

New checks go in `scripts/check`, not in GitHub Actions (`CONTRIBUTING.md`, "Where checks run"). Run it before merging.

## External References

| Need | File |
| --- | --- |
| KDE lock screen, plasmoids, greeter security | `docs/research/kde-integration.md` |
| Todoist / Google APIs, OAuth, crates | `docs/research/accounts-and-apis.md` |
| D-Bus contract between the daemon and its clients | `docs/api/dbus.md` |
| How the engine and the Plasma parts work, and why | `docs/planning/briefs/*-notes.md` |

## Security Invariants

- The lock-screen surface is **display-only**: it takes no input and exposes no write or command path.
- Nothing on the lock screen can bypass, weaken or end the lock.
- Credentials (OAuth client secrets, tokens, ICS URLs) never enter the repo, logs or committed fixtures.
- **The greeter runs only our pure QML.** The greeter process unlocks on exit code 0, on a stdout line `Unlocked`, or when it fails to start. So the lock-screen package ships no compiled plugin, writes nothing to stdout, reads no files, and takes no focus. Evidence: `docs/research/kde-integration.md` § Security model.
- **Lock-screen failures degrade to the fallback.** The root QML imports only `QtQuick` and `org.kde.plasma.plasmoid` and draws the gradient and clock; a broken root crashes the greeter. Everything else loads behind a `Loader`, so any error shows a blank or stale view.
- **The lock screen reads one sanitized, read-only snapshot** over D-Bus and makes no network calls. The daemon does all filtering, privacy exclusions and length caps. The QML renders text as `Text.PlainText`, because event titles come from untrusted senders.
- **Lock-screen control verbs change only what is displayed** (on, off, night mode, schedule). The state reaches the greeter as a field of the snapshot; the greeter registers no D-Bus object.
- **Secrets live in the Secret Service keyring.** When it is missing, they go to an encrypted file, never plaintext. *v0.1 exception:* the encrypted-file fallback is a stub that refuses to store (clear error) until an unlock step with a user passphrase exists (M1b); a machine-derived key would be plaintext in disguise. See `docs/planning/briefs/engine-notes.md`.
- **A rotated refresh token is persisted atomically before it is used.** Todoist revokes every token on a replay after 60 s.

## Git

- Conventional Commits: `type(scope): summary`. The `commit-msg` hook enforces this.
- Conventional Branch names: `feature/…`, `bugfix/…`, `hotfix/…`, `release/…`, `chore/…`. `main` is protected by convention; changes after the initial setup land through branches and PRs.
- Stage explicit paths.
- Committed text is public: use placeholders for names, emails, hosts, IPs and home paths.
- AI commits MUST end with the agent's `Co-Authored-By:` attribution line (and session link if one is provided).
