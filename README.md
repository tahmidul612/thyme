# Thyme

Tend your time. Thyme keeps your day in view so you don't have to remember to check it. It reads your **Todoist** tasks, your **calendars** and your routines, decides what matters now, and shows it wherever you already look.

The first front-ends are for KDE Plasma 6:

- **Panel:** replaces the Digital Clock, with the next event and your top task.
- **Popup:** today's agenda, with complete, snooze and join.
- **Desktop:** the next few days and the week at a glance.
- **Lock screen:** Today and Ahead across your monitors. It is display-only, drifts to avoid burn-in, and can never be used to get past the lock.

The always-on engine is written in Rust for a small, steady memory footprint. A desktop planning app, a phone companion and a CLI are planned on the same engine.

> **Status:** pre-alpha, in planning. Nothing to install yet.

## Development

Prerequisites: a Rust toolchain (stable) and [pre-commit](https://pre-commit.com).

```sh
git clone <repo-url> && cd <repo>
pre-commit install          # installs pre-commit, commit-msg and pre-push hooks
cargo build
```

### Conventions

- **Commits:** [Conventional Commits](https://www.conventionalcommits.org), e.g. `feat(lockscreen): move widget every 5 min`. Enforced by the `commit-msg` hook.
- **Branches:** [Conventional Branch](https://conventional-branch.github.io), e.g. `feature/google-oauth`, `bugfix/token-refresh`. Enforced by the hooks; changes land on `main` through pull requests.
- **Hooks:** formatting, spelling, secret scanning (gitleaks) and shellcheck run on every commit; clippy and tests run on push.

## License

GPL-3.0-or-later.
