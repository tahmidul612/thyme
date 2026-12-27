# Review pass 2, engine half: robustness and performance

Scope items 1, 2 and 4 of [`BRIEF-pass-2.md`](BRIEF-pass-2.md), on `bugfix/pass-2-engine` from `1f749ad`. Unlike the brief says, findings were also fixed. Item 3 (QML) is not covered here.

Everything ran on private buses (`scripts/test-bus.conf`) with a temporary home directory each, invented data and local fixture servers. Every finding was reproduced first. "Test" names the regression test, which fails on `1f749ad` unless a row says otherwise.

**Counts:** 0 critical, 6 high, 13 medium, 10 low. All are fixed: 25 on this branch, and 4 in `thyme-providers` by the commits named in their rows. One product question is listed separately.

## High

| # | Finding | Evidence | Fix and test |
| --- | --- | --- | --- |
| H1 | A corrupt cache stops the daemon for good. `Restart=on-failure` with `RestartSec=5` then loops without end | `Error: starting the engine … file is not a database`, exit 1; the same for a damaged page behind a valid header | The file is renamed to `cache.sqlite.bad` and a new one started; a full disk or read-only home falls back to memory. `a_corrupt_cache_is_set_aside_not_fatal`, `a_corrupt_cache_does_not_stop_the_daemon` |
| H2 | The daemon read secrets before it claimed its bus name. With a keyring prompt left open, clients get nothing and systemd's start timeout applies | A Secret Service that never answers: after 5 s `thyme status` still said `ServiceUnknown` | It serves cached data first and connects accounts afterwards. `a_silent_secret_service_does_not_keep_the_daemon_off_the_bus` |
| H3 | A keyring that is running but locked at start was never asked again; every account stayed `secrets_locked` until a manual refresh | Unlocking the store and syncing changed nothing | Before each sync the engine asks whether the store is unlocked, without prompting. A store whose session broke is reopened. `a_keyring_unlocked_later_is_picked_up_on_the_next_sync` |
| H4 | After the clock is set back (NTP after a wrong hardware clock), syncing stops until the old time comes round again | Clock back 5 h: no request | Syncs are timed from the last one, and a last sync in the future counts as due. `syncs_go_on_after_the_clock_jumps_back` |
| H5 | Privacy: a routine task in a hidden project showed on the lock screen as done, once it had left Todoist (the last occurrence of a series) | Snapshot contained the title | With hidden projects set, a done record whose task is unknown stays off the lock screen, as does one from a removed account. `a_hidden_routine_task_that_leaves_todoist_stays_off_the_lock_screen` |
| H6 | **Fixed in 8daaf69, `thyme-providers`:** an ICS address that answers 200 with HTML (a Wi-Fi login page) reads as an empty calendar. Every event goes, from the cache too, and the state is `ok` | `Ok(Delta { events: Some([]) })` for `<html>…` | Refuse a body without `BEGIN:VCALENDAR`. The engine keeps its data on any error (`a_failed_sync_keeps_the_last_good_data_and_says_so`) |

## Medium

| # | Finding | Evidence | Fix and test |
| --- | --- | --- | --- |
| M1 | A typo in the config at start gave "No accounts yet: run `thyme account add`" and deleted the cached tasks and events | Cached tasks after start: 0 | The message names the line and the problem; the cache is kept but not shown, because the lock-screen exclusions are unknown. `a_config_that_is_invalid_at_start_keeps_the_cache_and_says_why` (needs the new option, so it does not build on the old code; the old behaviour was reproduced with the binary) |
| M2 | A typo while running was only logged | `sync.message` was `null` | The previous settings stay and `sync.message` says so. `a_typo_in_a_running_config_is_reported_and_clears` |
| M3 | Every sync rewrote the whole cache | 1.5 MB per sync with 2,000 events, about 1 GB a day at the 2 min interval | Written only on a change: 17 to 33 KB per sync, for account health. `an_unchanged_sync_does_not_rewrite_the_cache` |
| M4 | One slow feed held up everything: `Complete` waited for it, and a scheduled `lockscreen off` did not fire | Feed delayed 4 s: `Complete` took 3.98 s (the timeout is 30 s per account) | One lock per account; syncs run beside the timers. `a_slow_calendar_does_not_hold_up_a_task_action`, `the_lock_schedule_fires_during_a_slow_sync` |
| M5 | A cache with another schema was used as it was, so no sync ever reached it; one unreadable row dropped all rows | `no such column: account`; empty views | The schema is checked at start, and bad rows are skipped one by one. `a_cache_with_an_older_schema_is_replaced`, `one_unreadable_cache_row_does_not_drop_the_rest` |
| M6 | A disabled account's tasks kept showing | Task still ranked | `disabling_an_account_hides_its_tasks` |
| M7 | A changed time zone left Todoist's floating times at the old instants, and a changed system zone (travel) was not noticed at all | A 15:00 task showed at 16:00 | The system zone is re-read (jiff caches it for 5 min) and dues are fetched again. `a_new_time_zone_moves_floating_todoist_times`, `a_moving_laptop_follows_the_system_time_zone` (new option, does not build on the old code) |
| M8 | `thyme` printed titles raw, so an invitation could send escape sequences to the terminal | `ESC [2J` in a title reached the output | Control and bidi characters are removed. `untrusted_titles_cannot_drive_the_terminal` |
| M9 | A replaced token was not used after a refresh when the account list had not changed | Still `needs_signin` | A refused account reads its secret again on refresh. `a_replaced_token_is_used_after_a_refresh` |
| M10 | Without its bus the daemon stayed and kept syncing, next to the one a new session starts | Alive after the bus was killed | It exits. `the_daemon_exits_when_its_bus_goes_away` |
| M11 | Installer: `--enable` did not enable a daemon that D-Bus had already started, and there was no way to uninstall | Stub log: `restart` only | Always enables; `install-dev.sh --uninstall`. `enable_also_enables_a_daemon_that_is_already_running`, `install_dev_is_idempotent_and_uninstalls_cleanly` |
| M12 | **Fixed in 118b91d, `thyme-providers`:** a Todoist 400 for a stale `sync_token` repeats until a restart | `Err(Http(400))` on every later sync | Retry once with `*` |
| M13 | **Fixed in 4dc5deb, `thyme-providers`:** a feed of tiny lines under the 8 MB cap needs 155 MB, past the unit's 64 MB limit | `VmHWM` 17 MB before, 172 MB after | Borrow lines instead of copying each |

## Low

| # | Finding | Fix and test |
| --- | --- | --- |
| L1 | Unlocking did not shorten a 10 min locked wait | `unlocking_brings_the_next_sync_forward` |
| L2 | A configured interval over 15 min always read as stale | `a_long_sync_interval_is_not_reported_as_stale` |
| L3 | In the repeated hour in autumn the timeline sorted by wall time | Sorted by instant. `a_repeated_hour_stays_in_order` |
| L4 | A title of only invisible characters or a link left a blank block on the lock screen | It shows its kind. `rtl_bidi_emoji_and_empty_titles` |
| L5 | A 300,000-character title went into every payload; a huge number in the config (`active_min = 4294967295`) killed the scheduler with an overflow | Titles are capped at 500 characters; the arithmetic saturates. `a_huge_title_does_not_reach_the_payloads`, `extreme_config_numbers_do_not_panic` |
| L6 | `hidden_projects` ignored case only for ASCII, a 404 calendar read as "Offline", and server errors did too | `hidden_projects_match_any_case_in_any_script`, `a_calendar_address_that_is_gone_asks_for_a_new_one`, `a_failed_sync_keeps_the_last_good_data_and_says_so` |
| L7 | CLI: `thyme today \| head` aborted; `account add` stored the secret before it found the config invalid, and replaced a symlinked config with a file; `account remove` hid that the keyring was unavailable | `demo_daemon_serves_the_done_criteria_commands`, `writing_through_a_symlink_keeps_the_symlink`. The `account` order and message have no test, as they need a keyring |
| L8 | logind was asked only once, too early at some logins; adding an account made the others sync in full; the routine log was pruned only at start | `a_logind_session_that_appears_late_is_found`, `adding_an_account_keeps_the_others_sync_token`, `the_routine_log_is_pruned_while_running` |
| L9 | `install-plasma-dev.sh` could take an installed package for a missing one (`grep -q` with `pipefail`), and any mistyped option installed | `install_plasma_is_idempotent_and_refuses_unknown_options` |
| L10 | **Fixed in 91a3321, `thyme-providers`:** one odd Todoist item (`"labels": null`, a negative duration) fails the whole sync | Skip the item |

**Product question, not changed:** `next` is the running event that started first, so a three-day timed event hides every meeting inside it. Reproduced: ten minutes before a 15:00 appointment, `next` was still the conference that began the day before. The contract allows it, so it is a question for the owner. *Decided 2026-12-25:* a coming event takes over 30 min before it starts, see `docs/api/dbus.md`.

## Checked, no finding

- Every quarter hour for four days around both Toronto changes, Santiago's skipped midnight and Apia: coherent views, no panic (`dst_changes_and_midnights_give_coherent_views`).
- No accounts, and an empty day.
- 2,000 events with 500 tasks: the snapshot is 6.2 KB of the 16 KB allowed.
- The daemon killed and restarted under a polling client: calls fail only while it is down.
- A feed over the 8 MB cap is refused.

## Budget

Release build, `scripts/bench/resources.sh`: the engine and D-Bus surface of `thymed`, with 2,000 events and 500 tasks unless noted. "Before" is `1f749ad`. The 30 min runs made 180 forced syncs each, one every 10 s, with a `Today` and a `Snapshot` call after each. The final build differs from the measured one only in how a failed sync is labelled.

| Metric | Budget | Before | After | Result |
| --- | --- | --- | --- | --- |
| RSS over 30 min | ≤ 25 MB | 15.1–17.2 MB, peak 19.7 | 12.2–15.9 MB, peak 18.9 | Pass |
| RSS, `thymed --demo`, 45 s idle | ≤ 25 MB | not measured | 11.5 MB | Pass |
| Peak with a 7.9 MB feed | 64 MB hard cap | not measured | 54.5 MB, back to 25.5 | Pass, little room; see M13 |
| Growth | < 1 MB in 72 h | none seen in 30 min | none seen in 30 min | Not proven, see below |
| Open files, threads | stable | 17, 1 | 17, 1 | Pass |
| CPU, one sync and two calls | < 0.1 % average | 60 ms, or 0.05 % at one per 2 min | 52 ms, or 0.04 % | Pass |
| Idle wakeups, 60 events and 60 tasks, 2 min syncs | ≤ 120 per hour | about 320 | about 300 | **Over**, see below |
| Disk writes | none set | 1.5 MB per sync, about 1 GB a day | 33 KB per sync, about 23 MB a day | |
| `Today`, `Ahead`, `Snapshot` | none set | 8, 10, 11 ms | 8, 8, 13 ms | |

- **Growth:** the peak did not move after the first five minutes in either run. The machine was busy and pushed idle memory out (RSS fell to 2.6 MB in the last idle minute of both runs), so a falling RSS could hide a small leak. Swap was not recorded. This rules out fast growth only; the 72 h soak is still needed.
- **Wakeups:** these are voluntary context switches from `/proc`, 21 in 250 s, extrapolated; `perf` was not used. Between syncs there are next to none (1 in 60 s), so the cost is the syncs: about 30 an hour at roughly 10 switches each for two accounts. Meeting the budget means fewer or cheaper syncs, or a budget that counts timer wakeups. Not changed. The locked state (≤ 60 per hour) was not measured.
- **Not measured:** a real network with TLS, the logind watcher, and the plasmoid.
