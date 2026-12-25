## Summary

<!-- What changes and why. Link the issue: "Fixes #123". -->

## Testing

<!-- Commands run and what they showed. A bug fix needs a test that fails without it. -->

## Checklist

- [ ] The PR title is a Conventional Commit (`type(scope): summary`); it becomes the squash commit.
- [ ] `cargo fmt`, `clippy -D warnings`, `cargo test --workspace` and `pre-commit run --all-files` pass. With Plasma 6 installed, `scripts/check` runs these and the rest.
- [ ] No real personal data, tokens, calendar URLs or home paths in code, fixtures, logs or screenshots.

<!-- Delete this section if nothing under plasma/lockscreen, plasma/common or crates/thyme-auth changed. -->
### Security invariants (lock screen and secrets)

- [ ] The lock-screen package stays pure QML: no compiled plugin, no file reads, no stdout, no input or focus.
- [ ] Nothing new can end, bypass or weaken the lock; failures still fall back to the clock view.
- [ ] Untrusted text renders as `Text.PlainText`.
- [ ] Secrets stay in the keyring and never reach logs, the cache or D-Bus.
