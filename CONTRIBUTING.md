# Contributing to Thyme

Thanks for helping. Thyme is pre-alpha, so open an issue or a discussion before starting anything large: the design may already have an answer.

## Setup

Prerequisites: a stable Rust toolchain (minimum version in `Cargo.toml`, `rust-version`), [pre-commit](https://pre-commit.com), and for the Plasma front-ends KDE Plasma 6 with Qt 6 (`qmltestrunner`, `kpackagetool6`).

```sh
git clone https://github.com/tahmidul612/thyme.git && cd thyme
pre-commit install          # installs the pre-commit, commit-msg and pre-push hooks
cargo build
```

## Commands

| Task | Command |
| --- | --- |
| Build | `cargo build` |
| Test (Rust) | `cargo test --workspace` |
| Test (QML and lock-screen checks) | `plasma/tests/run.sh` |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings` |
| Format | `cargo fmt --all` |
| Dependency policy | `cargo deny check` |
| All hooks | `pre-commit run --all-files` (add `--hook-stage pre-push` for clippy and tests) |
| Install locally | `scripts/install-dev.sh`, `scripts/install-plasma-dev.sh` |

## Conventions

- **Commits:** [Conventional Commits](https://www.conventionalcommits.org), `type(scope): summary`, e.g. `fix(engine): retry the keyring`. The `commit-msg` hook enforces this. Pull requests are usually squashed, so the **PR title** must follow the same format; CI checks it.
- **Branches:** [Conventional Branch](https://conventional-branch.github.io): `feature/…`, `bugfix/…`, `hotfix/…`, `chore/…`, `release/…`, lowercase kebab-case.
- **Signed commits:** `main` accepts only signed commits. Set up [SSH or GPG signing](https://docs.github.com/en/authentication/managing-commit-signature-verification).
- **Tests:** a bug fix comes with a test that fails without it. Keep fixtures invented: no real names, calendars, tokens, emails or home paths.

## Security-sensitive areas

Changes under `plasma/lockscreen/`, `plasma/common/` and `crates/thyme-auth/` need extra care and owner review (see `.github/CODEOWNERS`). Read [`AGENTS.md`](AGENTS.md) § Security Invariants first. In short, the lock-screen package is pure QML, display-only, and must never be able to end the lock. `scripts/check-lockscreen.sh` enforces the mechanical parts.

Found a vulnerability? Follow [SECURITY.md](SECURITY.md) instead of opening an issue.

## Releasing

Maintainers only. Versions follow [SemVer](https://semver.org); the changelog is generated from Conventional Commits by [git-cliff](https://git-cliff.org) (`cliff.toml`).

1. On a `release/vX.Y.Z` branch, set `version` in `Cargo.toml` and `"Version"` in `plasma/plasmoid/metadata.json` and `plasma/lockscreen/metadata.json`.
2. Regenerate the changelog: `git cliff --tag vX.Y.Z -o CHANGELOG.md`.
3. Open a PR titled `chore(release): vX.Y.Z` and merge it once CI passes.
4. Tag the merge on `main` with a signed tag and push it: `git tag -s vX.Y.Z -m "Thyme X.Y.Z" && git push origin vX.Y.Z`.

The tag starts `.github/workflows/release.yml`. It builds `thymed` and `thyme` for x86_64 and aarch64, packs them with the Plasma packages and the install scripts, zips both Plasma packages on their own too, writes `SHA256SUMS` and build-provenance attestations, and publishes the GitHub release with that version's changelog section.

## License

By contributing you agree that your contribution is licensed under the [GPL-3.0-or-later](LICENSE), the project's license.
