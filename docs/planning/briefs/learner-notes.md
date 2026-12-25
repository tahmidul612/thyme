# Learned ranker: design, API and wiring

`LearnedRanker` lives in `crates/thyme-rank/src/learned.rs`. It is built and tested on its own; the engine still uses `RuleRanker` until the wiring below is done.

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

## Wiring the engine needs

1. **State:** keep a `LearnedModel` in the engine state. Load it at start from the `kv` table (for example key `learned_model`) and log the `LoadError` if there is one.
2. **Rank:** add `model: &LearnedModel` to `ViewInput` and use `LearnedRanker::new(inp.model)` in `views.rs`. Fill it for both the normal and the lock input, so the two surfaces agree on the order.
3. **Capture before, learn after:** in `complete` and `snooze`, capture the features *before* the provider call, with the same `busy` list and config the views use. Call `update` and save only once the call has succeeded. `snooze` changes the due date, so a late capture would describe the wrong task.
4. **What counts:** skip routine tasks (they are never ranked) and `catch_up`, which closes missed occurrences in bulk and isn't a choice about a task. Completions made in another app are not seen.
5. **Demo mode:** don't save the model.

**Decide where the state is stored.** The `kv` table is in the cache database under `$XDG_CACHE_HOME`. Unlike the rest of that file, a learned model can't be synced again, so clearing the cache resets it to the rules. That is safe, but `$XDG_STATE_HOME` would suit it better.

## Also changed

- **Two wrong reasons in `RuleRanker`:** a task due in a few days with no gap to fit said "No date, pick it up when free", and now says "Due Sun". A context with a negative boost could be given as the reason for a task it had lowered.
- **`thyme-rank` now depends on** `serde`, `serde_json` (with `float_roundtrip`, so a saved model reloads bit for bit) and `thiserror`. All three were already in the workspace.
