# Learned ranker: design, API and wiring

`LearnedRanker` lives in `crates/thyme-rank/src/learned.rs`. The engine side is `crates/thyme-engine/src/learning.rs`, which holds the model and its file.

## Design

- **Same terms, learned weights.** `RuleRanker` and `LearnedRanker` share one scoring function. Each of the 8 terms (due, deadline, slack, gap, context, recurrence, priority, quick) is scaled by a multiplier. All ones is the plain rules, so an untrained model gives exactly the rule order, scores and reasons.
- **The model** is an online logistic regression: will this task be completed (1) or snoozed (0)? Its inputs are the points each term gave the task, measured against this user's average task. Someone who completes everything therefore moves only the intercept.
- **Blend:** the first 50 events change nothing. The learned part then fades in along a smooth curve and applies in full from event 100. In the simulated run, no single event moved a task by 0.25 points or more (a task due today scores about 9).
- **Bounds:** a multiplier stays within 0.25 to 3, so a rule is never switched off or inverted. An overdue task keeps some urgency however often it is snoozed. One event moves a weight by at most 0.15 points, plus a 1 % pull back towards the rules.
- **Fading:** learned habits also fade back to the rules with a 90-day half-life. A clock that goes backwards counts as no time.
- **Recurrence is not learned.** The engine refuses to snooze recurring tasks, so their completions say nothing about how much recurrence matters.
- **Reasons:** the reason is the term that added the most points *after* scaling, and only a term that added points can be one.
- **Privacy:** events and state hold numbers only. No title, project, label or task id.

The constants at the top of `learned.rs` are tuned on simulated users, not on real use.

### Limits

- **It learns mostly from snoozes.** A user who never snoozes gives it nothing to compare, and the order stays close to the rules. Learning from the tasks that were passed over at each completion would need the whole list in each event.
- **The model has no time-of-day or per-project features of its own.** Those habits are learned only through `ranking.contexts`, with one multiplier for all contexts. With no contexts configured, that signal is always zero.
- **It can't undo an event.** Its weight fades instead.

## API

| Item | Use |
| --- | --- |
| `LearnedModel::load(Option<&str>) -> (LearnedModel, Option<LoadError>)` | Restore saved JSON. Missing, corrupt, out of range or another version all give the untrained model; the error is for the log and is `None` when nothing was saved |
| `LearnedModel::to_json() -> String` | State to save, a few hundred bytes |
| `TaskFeatures::capture(&Task, &DayContext)` | The task's points at this moment. `day.tasks` is not used and can be empty |
| `Event { features, action, at }` | `action` is `Action::Completed` or `Action::Snoozed` |
| `LearnedModel::update(&Event)` | Learn from one event; cheap and deterministic |
| `LearnedRanker::new(&model)` | A `Ranker`, used like `RuleRanker` |
| `events()`, `is_active()` | For a status line: events seen, and whether the order can differ from the rules yet |

`thyme_rank::{Action, Event}` share their names with engine types, so import them qualified.

## In the engine

- **State:** `$XDG_STATE_HOME/thyme/learned-ranking.json` (default `~/.local/state/thyme/`), mode 0600, written atomically after each lesson. It is not in the cache, because a learned model can't be synced again.
- **File trouble never reaches the user.** A missing, unreadable or corrupt file means the plain rules. A failed write is logged, and the model carries on in memory.
- **Lessons:** `complete` and `snooze` capture the task's features before the provider call, because a snooze changes the due date. They learn only once the call has succeeded.
- **What doesn't count:** routine tasks (never ranked), `catch_up` (it moves missed occurrences in bulk) and completions made in another app.
- **One order everywhere:** the lock-screen views use the same model as `Today()`.
- **Off switch:** `learn = false` under `[ranking]` ranks by the plain rules and records nothing. What was learned stays in the file, for when it is turned on again.
- **Reset:** `thyme learning reset` (`Agenda1.ResetLearning`) deletes the file. If that fails it returns `false`, because the old model would be back after a restart.
- **Status:** `thyme status` shows whether the learned ranking is active and how many events it has seen.
- **Demo mode** learns in memory only, and neither reads nor writes the file.

## Also changed

- **Two wrong reasons in `RuleRanker`:** a task due in a few days with no gap to fit said "No date, pick it up when free", and now says "Due Sun". A context with a negative boost could be given as the reason for a task it had lowered.
- **`thyme-rank` now depends on** `serde`, `serde_json` (with `float_roundtrip`, so a saved model reloads bit for bit) and `thiserror`. All three were already in the workspace.
