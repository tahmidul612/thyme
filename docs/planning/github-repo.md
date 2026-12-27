# Plan: publishing Thyme on GitHub

Status: approved 2026-12-18; public since 2026-12-18; v0.1.0 released (see §8).

## 1. Decisions (settled 2026-12-18)

| # | Decision | Outcome |
| --- | --- | --- |
| D1 | GitHub owner | The owner's personal account, `tahmidul612`. All IDs are `io.github.tahmidul612.thyme…`. |
| D2 | Repository name | `tahmidul612/thyme`; crates stay `thyme-*` |
| D3 | Visibility at first push | Private until §2–§5 are done and CI is green, then public |
| D4 | History | Rewritten once to remove an injected tracking script from the mockups (all commits re-signed); otherwise kept |
| D5 | Commit author email | Unchanged |
| D6 | Merge style into `main` | Squash for single-purpose PRs, merge commit for integration branches |

## 2. Before the first push: audit

1. **Secrets, full history:** `gitleaks git --log-opts="--all"` over every commit, not only staged files. Expect zero findings; the pre-commit hook has run on every commit since setup.
2. **Tracking script:** the commit that added the mockups also carried an injected WakaTime tracker. Done: history rewritten without it (D4), and the `no-tracker-scripts` pre-commit hook blocks it from returning.
3. **Personal data:** search history for home paths, hostnames, emails and real calendar or task titles in fixtures (`git log -p --all | grep -nE …`). Fixtures must be invented data.
4. **Agent session links:** commit trailers carry `Claude-Session:` URLs. They are private links that only the owner can open; kept (D4).
5. **Internal planning docs:** decide which of `docs/planning/` (kickoff prompt, interview, briefs, reviews) is public. Recommendation: keep `interview.md` and `plan.md`; move run-specific briefs and review transcripts to an archive branch or drop them.

## 3. Repository files to add

| File | Content |
| --- | --- |
| `LICENSE` | Full GPL-3.0 text (from gnu.org). `Cargo.toml` declares `GPL-3.0-or-later`. SPDX headers in source files: later. |
| `README.md` | Add badges (CI, license, MSRV), a screenshot per surface, install steps once there is a release, and replace `<repo-url>`. Move the development section to CONTRIBUTING. |
| `CONTRIBUTING.md` | Toolchain, `pre-commit install`, commands table, Conventional Commits and Branch rules, how to run the lock-screen invariant checks, DCO sign-off. |
| `SECURITY.md` | Private reporting through GitHub's "Report a vulnerability". Scope calls out the lock-screen invariants (display-only, no unlock path, no greeter stdout) and secret handling as top priority. |
| `CODE_OF_CONDUCT.md` | Contributor Covenant 2.1. |
| `.github/CODEOWNERS` | `* @tahmidul612`; `/plasma/lockscreen/`, `/plasma/common/`, `/crates/thyme-auth/` and `/.github/` explicitly, so security-sensitive paths always need owner review. |
| `.github/ISSUE_TEMPLATE/` | Issue forms: bug (Plasma version, distro, `thyme status` output), feature, lock-screen security (links to private reporting instead of a public issue); `config.yml` disables blank issues. |
| `.github/pull_request_template.md` | Summary, test evidence, and a checklist for the CLAUDE.md security invariants when `plasma/lockscreen` or `thyme-auth` changes. |
| `CHANGELOG.md` | Generated from Conventional Commits by the release tool (§6). |
| `deny.toml` | `cargo-deny`: GPL-3.0-compatible license allow-list, RustSec advisories, banned duplicate majors. |

## 4. CI (GitHub Actions)

All workflows: `permissions: contents: read` by default, actions pinned to full commit SHAs, `concurrency` cancels superseded runs, `Swatinem/rust-cache` for builds.

- **`ci.yml`** on PRs and pushes to `main`:
  - `fmt`: `cargo fmt --all --check`.
  - `clippy`: `cargo clippy --workspace --all-targets -- -D warnings`.
  - `test`: `cargo test --workspace` on stable and on the MSRV (1.95, from `rust-version`; `oo7` sets it), with a session D-Bus (`dbus-run-session`) for the `thymed` contract tests.
  - `hooks`: `pre-commit run --all-files` (typos, gitleaks, shellcheck, conventional branch, lock-screen invariant checks and their self-test).
  - `qml`: `qmllint` over `plasma/` in a KDE Plasma 6 container.
  - `deny`: `cargo deny check`.
- **`pr-title.yml`**: the PR title must be a Conventional Commit, since it becomes the squash commit.
- **`codeql.yml`**: CodeQL for Rust and Actions, weekly and on PRs.
- **`scorecard.yml`**: OpenSSF Scorecard, results in code scanning and a README badge.

## 5. Repository settings

- **Rulesets on `main`:** require a PR, one approval (can be bypassed by the owner while solo), required checks from §4, conversation resolution, linear-or-merge per D6, no force push or deletion, signed commits.
- **Security:** private vulnerability reporting, Dependabot alerts and security updates, secret scanning with push protection, code scanning (CodeQL).
- **`.github/dependabot.yml`:** `cargo` and `github-actions`, weekly, grouped minor and patch updates.
- **General:** auto-delete head branches, allow auto-merge, squash messages default to PR title and body, wiki off, Discussions on (questions and ideas stay out of issues), topics `kde`, `plasma`, `plasmoid`, `todoist`, `calendar`, `rust`, `lock-screen`.
- **Labels:** `area/engine`, `area/plasma`, `area/lockscreen`, `area/cli`, `security`, `good first issue`, plus the Conventional Commit types.

## 6. Releases

- Changelog from Conventional Commits with git-cliff (`cliff.toml`); manual release PR and signed tag, as in CONTRIBUTING § Releasing. `release-plz` can automate the release PR later and reads the same `cliff.toml`.
- `release.yml`, on a `vX.Y.Z` tag, builds `thymed` and `thyme` for x86_64 and aarch64 Linux (no build cache), publishes `SHA256SUMS` and build provenance attestations, and attaches the Plasma packages (`.plasmoid`) as assets.
- Later: AUR package, KDE Store listing for the plasmoids, Flatpak if the lock-screen package allows it. No crates.io publishing in v0.x (`publish = false` stays).

## 7. Order of operations

1. Owner settles D1–D6.
2. Run the §2 audit on `feature/v0-1`; fix findings.
3. Replace the `OWNER` placeholder across code, packaging and docs on a `chore/` branch.
4. Add the §3 files and §4 workflows on a `chore/github` branch; merge `feature/v0-1` into `main` through a PR.
5. Create the repository (private), push `main` and the active branches, enable §5 settings, confirm CI is green.
6. Switch to public; cut `v0.1.0` with release-plz.

## 8. Progress

- [x] Decisions D1–D6.
- [x] History rewrite (D4); audit items 1–4. Item 5 (which planning docs stay public) is open.
- [x] `OWNER` replaced with `tahmidul612` (branch `chore/github`). Local installs need reinstalling: the daemon's bus name and the Plasma package IDs changed.
- [x] §3 files, §4 workflows, `deny.toml`, Dependabot; lockfile updated for three `serde_json` advisories and five yanked crates.
- [x] Repository created private, branches pushed, CI green (#1; CodeQL and Scorecard permissions fixed in #5).
- [x] `feature/v0-1` merged into `main` (#4).
- [x] Public (2026-12-18), after a full-history gitleaks scan (no leaks). Enabled then: the `main` ruleset (PR, required checks, signed commits, code-owner review; admins may merge without approval while solo), private vulnerability reporting, secret scanning with push protection, CodeQL, Scorecard. Secret-scanning validity checks and non-provider patterns need GitHub Advanced Security and stay off.
- [x] `v0.1.0` release (§6): git-cliff changelog, tag-triggered release workflow.
- [ ] Audit item 5: decide which `docs/planning/` documents stay public.
- [x] MSRV corrected to 1.95 (`oo7` needs it); it was declared as 1.88.
- Follow-ups from `cargo deny`: #2 zbus 6 (done in #11); #3 replace `chrono` pulled in by `rrule` (done: `thyme-providers` expands rules on `jiff`, and `deny.toml` has no ignores).
