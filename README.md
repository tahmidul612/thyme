# Thyme

[![Weekly checks](https://github.com/tahmidul612/thyme/actions/workflows/weekly.yml/badge.svg)](https://github.com/tahmidul612/thyme/actions/workflows/weekly.yml)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg)](LICENSE)
[![MSRV 1.95](https://img.shields.io/badge/rust-1.95%2B-orange.svg)](Cargo.toml)

Tend your time. Thyme keeps your day in view so you don't have to remember to check it. It reads your **Todoist** tasks, your **calendars** and your routines, decides what matters now, and shows it wherever you already look.

The first front-ends are for KDE Plasma 6:

- **Panel:** replaces the Digital Clock, with the next event and your top task.
- **Popup:** today's agenda, with complete, snooze and join.
- **Desktop:** the next few days and the week at a glance.
- **Lock screen:** Today and Ahead across your monitors. It is display-only, drifts to avoid burn-in, and can never be used to get past the lock.

The always-on engine is written in Rust for a small, steady memory footprint. A desktop planning app, a phone companion and a CLI are planned on the same engine.

> **Status:** pre-alpha. Expect rough edges and breaking changes between versions.

## Install

Thyme needs KDE Plasma 6 and a Secret Service provider (KWallet or GNOME Keyring).

- **From a release:** download the tarball and the two `.plasmoid` files from [Releases](https://github.com/tahmidul612/thyme/releases); the release notes have the commands.
- **From source:** `scripts/install-dev.sh --enable` builds and installs the engine and CLI; `scripts/install-plasma-dev.sh` installs the Plasma packages.

Then add accounts with `thyme account add todoist` or `thyme account add ics "<name>"` and check `thyme today`.

## Contributing

Bug reports, ideas and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) covers setup, commands and conventions (Conventional Commits and branches, signed commits, pre-commit hooks). Please follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Security

Thyme draws on your lock screen, so security reports get priority. Report them privately as described in [SECURITY.md](SECURITY.md), never in a public issue.

## License

[GPL-3.0-or-later](LICENSE).
