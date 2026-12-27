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
| Everything before a merge | `scripts/check` |
| Install locally | `scripts/install-dev.sh`, `scripts/install-plasma-dev.sh` |

## Where checks run

`scripts/check` runs everything on your machine: the commit hooks, clippy, the Rust tests, the QML and lock-screen tests, and the dependency policy. It needs [`cargo-deny`](https://github.com/EmbarkStudios/cargo-deny), `dbus-run-session` and the Plasma prerequisites above. Maintainers bring the branch up to date with `main` and run it before every merge, Dependabot's pull requests included.

GitHub Actions runs less, so a green tick does not mean everything passed:

- **On a pull request:** the hooks, clippy and the Rust tests on stable, a secret scan of the commits, and the title check. If you don't have Plasma 6, this is enough; a maintainer runs the rest.
- **Weekly, on `main`:** the Rust tests on the minimum supported version, the dependency policy, CodeQL and OpenSSF Scorecard. `gh workflow run weekly.yml --ref <branch>` runs the first two on a branch.
- **On a release tag:** the Rust, QML and lock-screen tests. The release is not published if they fail.

Nothing runs on `main` after a merge. Add a new check to `scripts/check`, not to `.github/workflows/`.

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
3. Open a PR titled `chore(release): vX.Y.Z` and merge it once CI and `scripts/check` pass.
4. Tag the merge on `main` with a signed tag and push it: `git tag -s vX.Y.Z -m "Thyme X.Y.Z" && git push origin vX.Y.Z`.

The tag starts `.github/workflows/release.yml`. It builds `thymed` and `thyme` for x86_64 and aarch64, packs them with the Plasma packages and the install scripts, zips both Plasma packages on their own too, writes `SHA256SUMS` and build-provenance attestations, and publishes the GitHub release with that version's changelog section.

It also runs the Rust, QML and lock-screen tests on the tagged commit, and publishes nothing if one fails.

## License

By contributing you agree that your contribution is licensed under the [GPL-3.0-or-later](LICENSE), the project's license.
