# Changelog

All notable changes to Thyme are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.0](https://github.com/tahmidul612/thyme/releases/tag/v0.1.0) - 2026-12-19

### Features

- **plasma:** Add shared ids, bundled font and a contract mock daemon
- **lockscreen:** Add the Thyme lock-screen wallpaper package
- **plasmoid:** Add the Thyme clock plasmoid in pure QML
- **plasma:** Apply the driver's contract decisions
- **model:** Add workspace, contract types, ids, config schema and secrets
- **providers:** Add Todoist v1 sync, ICS feeds with RRULE expansion, demo data
- **rank:** Add RuleRanker with reasons and routine occurrence states
- **engine:** Add engine core, cache, views, sanitiser and lock state
- **thymed:** Serve Agenda1, LockView1 and Control1; add the thyme CLI
- **packaging:** Add install-dev.sh, systemd user unit and D-Bus activation
- **dbus:** Move thymed and the CLI to zbus 6 (#11)

### Bug fixes

- **plasmoid:** Create views once placed in their window
- **lockscreen:** Pick the screen role from the window position
- **lockscreen:** Hide briefing lines without titles and harden the tests
- **plasmoid:** Split short back-to-back timeline blocks into columns
- **engine:** Create the cache directory with mode 0700
- **engine:** Stop the scheduler spinning without logind; saturate time maths
- **engine:** Address pass-1 review findings H1-H6, M1, M2, L1, L3-L10
- **plasma:** Address pass-1 findings H1, H4, H5, L2 and L6
- **engine:** Keep retrying the Secret Service until it answers
- Declare Rust 1.95 as the minimum and satisfy newer clippy

### Documentation

- **api:** Add D-Bus contract v1 and v0.1 worker briefs
- Add license, contributing, security policy and GitHub templates

### Dependencies

- **deps:** Update the lockfile for serde_json advisories and yanked crates
- **deps:** Bump uuid from 1.26.1 to 1.29.3 in the cargo-minor-and-patch group (#6)
- **deps:** Bump rusqlite from 0.43.0 to 0.44.0 (#7)
- **deps:** Bump shlex from 1.3.0 to 2.0.1 (#9)

### Build and CI

- **lockscreen:** Add the lock-screen invariant check and its self-test
- Add CI, CodeQL, Scorecard and PR-title workflows with cargo-deny
- **ci:** Give CodeQL and Scorecard jobs read access, skip CodeQL while private (#5)
