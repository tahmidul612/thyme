# Brief: engine worker (v0.1)

You build the Rust side of Thyme v0.1. Work in this worktree on branch `feature/engine`, and commit there often (Conventional Commits, AI attribution trailer). **Don't push.** A driver session (tmux window `claude`) coordinates the run, because the owner is away. Send questions to the driver (`SendMessage` to the name `ListAgents` shows for it), never to the owner. A question that needs the owner's decision: pick the conservative default, note it in `docs/planning/briefs/engine-notes.md`, and carry on.

## Read first

- `AGENTS.md`: the security invariants are binding.
- `docs/plan.md`: §2 architecture, §3 crates, §4 threats, §5 budget, §7 ranking, §8 testing, §9 v0.1.
- `docs/api/dbus.md`: **the contract.** Implement it exactly.
- `docs/research/accounts-and-apis.md`: the Todoist v1 and ICS details.

## Scope (v0.1)

1. **Cargo workspace** replacing the stub. Crates: `thyme-model` (with an `ids` module holding every identifier), `thyme-auth` (SecretStore over `oo7` Secret Service; the encrypted-file fallback is OK to stub with a clear error for v0.1), `thyme-providers` (`todoist` with a personal token on `/api/v1`; `ics` with RRULE expansion via the `rrule` crate, timezone-aware with `jiff`), `thyme-routine`, `thyme-rank` (RuleRanker with reasons, plan §7), `thyme-engine` (scheduler: 2 min active / 10 min when the screen is locked, using logind's `LockedHint` via `zbus` if easy, else a fixed 5 min; SQLite cache with `rusqlite` bundled; snapshot builder; **sanitiser**; lock display-state precedence from plan §2), `thymed` (zbus 5 server for `Agenda1`, `LockView1`, `Control1`; config TOML at `$XDG_CONFIG_HOME/thyme/config.toml`; a `--demo` flag that serves realistic fixture data with **invented** titles), `thyme-cli` (binary `thyme`).
2. **CLI:**
   - `thyme today`, `thyme ahead [N]`, `thyme done <id|#rank>`, `thyme snooze <id|#rank> <preset>`, `thyme catchup`;
   - `thyme lockscreen on|off [--at HH:MM]`, `thyme status`;
   - `thyme account add todoist` (reads the token from stdin without echo, stores it in the keyring);
   - `thyme account add ics <name>` (the URL from stdin goes to the keyring; `--calendar-color`, `--lock-hidden` options);
   - `thyme account list|remove`.
3. **Routine detection (v0.1):** recurring Todoist tasks with a time plus recurring calendar events, configurable by project, label and calendar names in config. A missed occurrence collapses to `missed`, never "overdue by N days". `CatchUp` reschedules to the next occurrence. In Todoist, use `update` with the recurrence's next date, or close the occurrence, whichever the API supports cleanly. Document it.
4. **Dedupe:** skip calendars whose events mirror Todoist tasks (configurable `mirror_of_todoist = true`, plus a heuristic). Merge identical events across sources (same start, end and title).
5. **Join:** open via `xdg-open` with a per-account template from config (`open_with = "xdg-open {url}"`). For Google Meet URLs append `authuser=<account email>` when the source account email is known.
6. **`scripts/install-dev.sh`** (user-local, idempotent): `cargo build --release`, copy binaries to `~/.local/bin`, install `~/.config/systemd/user/thymed.service` and the D-Bus activation file, `systemctl --user daemon-reload`. Never `enable --now` without the `--enable` flag; leave enabling to the owner.

## Rules

- **Security:** follow `AGENTS.md` and plan §4.
  - Secrets live only in the keyring; a `Secret` type with a redacting Debug.
  - Atomic write, fsync and rename for any token state.
  - Nothing secret in logs, fixtures or tests.
  - Fixtures are hand-written JSON/ICS with invented data. **Never call the real Todoist or Google APIs with real credentials**; there are none on this machine for you, and you must not look for any.
- **Quality:**
  - `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` stay green;
  - `thiserror` in libraries, `anyhow` in binaries, no `unwrap` or `expect` outside tests;
  - unit, property (`proptest` for time and drift) and `wiremock` integration tests per plan §8;
  - D-Bus contract tests on a private `dbus-daemon`.
- **Budget:** RSS ≤ 25 MB steady (check `ps -o rss` on `thymed --demo` after 2 min), no busy loops, one scheduler.
- **Ownership:** you own `Cargo.*`, `crates/`, `scripts/install-dev.sh`, `packaging/systemd/`, `packaging/dbus/` and `docs/planning/briefs/engine-notes.md`. Don't edit `plasma/` or other docs, except `docs/api/dbus.md`. You may edit that only to fix a genuine contract bug, and you must message the driver when you do.
- Load the `rust-skills`, `rust-best-practices` and `rust-testing` skills before writing code.

## Done means

- `thymed --demo` serves all three interfaces per the contract, and `thyme today`, `thyme ahead` and `thyme lockscreen off --at 06:45` work against it.
- Tests and clippy are green.
- A short `docs/planning/briefs/engine-notes.md` covers decisions, gaps and how to run.
- Then message the driver "engine ready" with the commit hash.
