# plasma-agenda (working title)

> The final name will be chosen during the planning interview, and the repository renamed to match.

A calm, animated clock and agenda for KDE Plasma 6. It shows your **Todoist** tasks and **calendar** events in three places:

- **Panel:** replaces the stock Digital Clock widget.
- **Desktop:** a widget that sits on top of your wallpaper.
- **Lock screen / screensaver:** a display-only view. It moves to a new spot at set intervals so static pixels don't burn into LCD or OLED panels, and it can never be used to get past the lock.

The always-on core is written in Rust for a small, steady memory footprint.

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

To be decided.
