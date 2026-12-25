# Review pass 1: correctness and security

You are a read-only reviewer for Thyme v0.1 on branch `feature/v0-1` (this worktree). Don't edit code, commit or push. Write your findings to `docs/planning/reviews/pass-1.md` only. The driver session (tmux window `claude`) routes the fixes. The owner is away; send questions to the driver via SendMessage.

## Scope

- **Invariants:** `AGENTS.md` § Security Invariants and `docs/plan.md` §2/§4 (the lock data path, the sanitiser, display-state precedence, secrets handling, the atomic token store, no secrets in logs or fixtures).
- **The contract:** `docs/api/dbus.md` against the implementation (`crates/thymed`, `crates/thyme-engine`) and the QML clients (`plasma/`). Look for field mismatches, missing optional handling, and the error paths.
- **Correctness:**
  - time maths: DST, all-day, multi-day, midnight rollover, time zones, untimed items;
  - recurrence (ICS RRULE, Todoist recurring);
  - routine states (known bug: a routine at 18:00 shows as **missed** at 10:42 in `thymed --demo`; find the root cause);
  - ranking reasons;
  - snooze and catch-up semantics;
  - dedupe;
  - Join URL handling (`authuser`, command template injection: `open_with` must never pass through a shell).
- **The lock QML:** the invariant check script's coverage, and any way the greeter could crash, exit or receive input.

## Method

Read the code and run the tests (`cargo test --workspace`, `bash plasma/tests/run.sh`). Run `thymed --demo` on a **private** dbus-daemon (see `crates/thymed/tests` for the pattern) and poke the interfaces with `gdbus`. Never use real credentials or call the real APIs.

## Output: `pass-1.md`

Rank the findings by severity: **critical** (a security invariant broken), **high** (a wrong result the user would see), **medium**, **low**.

For each finding give:
- the file and line;
- the failure scenario;
- the owner (engine or plasma);
- a suggested fix.

Verify each finding before you list it, and drop anything speculative. Then message the driver "pass 1 review ready" with the counts by severity.
