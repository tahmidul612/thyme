<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/design/brand/banners/readme-header-dark.png">
  <img alt="Thyme. Tend your time. Your tasks, calendars and routines, in view on KDE Plasma 6." src="docs/design/brand/banners/readme-header-light.png">
</picture>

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

- **From a release:** download the tarball for your computer from [Releases](https://github.com/tahmidul612/thyme/releases); the release notes have the commands, for a first install and for upgrades.
- **From source:** `scripts/install-dev.sh --enable` builds and installs the engine and CLI; `scripts/install-plasma-dev.sh` installs the Plasma packages.

Then add accounts with `thyme account add todoist`, `thyme account add ics "<name>"` or `thyme account add caldav "<name>" --url … --username …` (read-only, not yet tested against real servers) and check `thyme today`.

Notifications (briefing, drift alerts, heads-ups, summary, Do Not Disturb) are off until you turn them on: see [Configuration](docs/configuration.md).

### Uninstall

First pick another wallpaper type under System Settings → Screen Locking → Appearance, if the lock screen uses Thyme, and remove the widget from your panel or desktop.

- **Plasma packages, icons and notification settings entry:** `scripts/install-plasma-dev.sh --uninstall`, in a source checkout or the unpacked release. If you installed only the `.plasmoid` files:

  ```sh
  kpackagetool6 -t Plasma/Applet -r io.github.tahmidul612.thyme.clock
  kpackagetool6 -t Plasma/Wallpaper -r io.github.tahmidul612.thyme.lock
  ```

- **Engine and CLI:** `scripts/install-dev.sh --uninstall`. To delete stored tokens too, run `thyme account remove <id>` for each account first.

Your settings (`~/.config/thyme`), cache (`~/.cache/thyme`) and what the ranking learned (`~/.local/state/thyme`) stay until you delete them.

## Contributing

Bug reports, ideas and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) covers setup, commands and conventions (Conventional Commits and branches, signed commits, pre-commit hooks). Please follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Security

Thyme draws on your lock screen, so security reports get priority. Report them privately as described in [SECURITY.md](SECURITY.md), never in a public issue.

## License

[GPL-3.0-or-later](LICENSE).
