# Review pass 2: robustness and performance

You are a reviewer for Thyme v0.1 on branch `feature/v0-1` (this worktree). Pass 1 fixes are merged (see `pass-1.md`). Don't edit product code, commit or push. Write your findings to `docs/planning/reviews/pass-2.md`. You may add measurement scripts under `scripts/bench/`, and the driver commits them. The owner is away; send questions to the driver via SendMessage.

## Scope

1. **Edge cases**, run on a private dbus-daemon against `thymed --demo` plus crafted fixtures:
   - DST transitions (the America/Toronto spring/fall days), all-day and multi-day events, an empty day, 0 accounts;
   - sync states: offline, stale, `secrets_locked`, `needs_signin` (simulate them with wiremock or a bad URL; never use real APIs);
   - the daemon stopped or restarted while clients poll;
   - a huge calendar (2,000 events, 500 tasks), checking the snapshot cap of ≤ 16 KiB;
   - Unicode, RTL and bidi titles, very long titles, emoji.
2. **Resource budget** (plan §5):
   - a 30-min RSS sample (`/proc/<pid>/status` every 30 s) on demo data with forced syncs;
   - wakeups (`perf stat -e sched:sched_wakeup` or `/proc/<pid>/sched` nr_switches over 10 min, idle);
   - FD count stability; no busy loops (`pidstat`).
   - Write the numbers and pass/fail against the budget table.
3. **QML robustness:**
   - run the plasmoid (`plasmawindowed io.github.tahmidul612.thyme.clock`) and the lock tests against a daemon that stops mid-session, and against malformed JSON from a mock;
   - check the journal for QML warnings (`journalctl --user -t plasmawindowed -t kscreenlocker_greet`).
   - Don't touch the owner's panel or lock settings.
4. **Install scripts:** `scripts/install-dev.sh` and `install-plasma-dev.sh` under a temporary HOME. Idempotent? Is uninstall documented?

## Output: `pass-2.md`

Rank the findings critical, high, medium, low. For each give the evidence (numbers, a log excerpt), the owner (engine or plasma) and the fix. Include a **budget table** with measured values. Then message the driver "pass 2 review ready" with the counts.
