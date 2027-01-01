//! `LearnedRanker`: the rules, with each term scaled by what the user does.
//!
//! An online logistic regression predicts whether a task is completed or
//! snoozed from the points each rule term gave it. Its weights start at the
//! rule weights and are kept as multipliers of them (1 is the plain rule),
//! so an untrained model is `RuleRanker`. The learned part fades in from
//! event [`BLEND_START`] to [`BLEND_FULL`].
//!
//! Only numbers enter the model: no title, project, label or task id.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use thyme_model::Task;

use crate::{
    DayContext, Multipliers, Ranker, Ranking, SIGNALS, Signal, free_gap, quarter_clock, rank_with,
    terms,
};

/// Bump when the meaning of the state changes; an old state is then dropped.
const VERSION: u32 = 1;

/// Up to this many events the order is exactly the rules'.
const BLEND_START: u32 = 50;
/// From this many events the learned multipliers apply in full.
const BLEND_FULL: u32 = 100;

/// A rule term is never switched off or inverted, only scaled within this
/// range. A term that adds points therefore always still adds points, which
/// keeps its reason true, and an overdue task keeps its urgency however
/// often it is snoozed.
const MIN_MULTIPLIER: f64 = 0.25;
const MAX_MULTIPLIER: f64 = 3.0;

/// Points per unit of log-odds.
const TEMPERATURE: f64 = 4.0;
/// Most points one event can move a weight by.
const STEP: f64 = 0.15;
/// Step and bound of the intercept (how often this user completes at all).
const BIAS_STEP: f64 = 0.15;
const MAX_BIAS: f64 = 4.0;
/// Share of the learned deviation dropped at each event, so noise averages
/// out instead of accumulating.
const SHRINK: f64 = 0.01;
/// Unused habits fade back to the rules with this half-life.
const HALF_LIFE_DAYS: f64 = 90.0;
/// The feature averages follow roughly this many recent events.
const MEAN_WINDOW: u32 = 50;

/// What the user did with a task.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Completed it.
    Completed,
    /// Snoozed or rescheduled it.
    Snoozed,
}

/// The points each rule term gave a task at one moment. Numbers only.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TaskFeatures([f64; SIGNALS]);

impl TaskFeatures {
    /// Capture `task` as the ranker scored it. Call this **before** the
    /// action changes the task. `task` need not be in `day.tasks`.
    pub fn capture(task: &Task, day: &DayContext<'_>) -> Self {
        let today = day.now.to_zoned_datetime(day.tz.clone()).date();
        let (quarter, cursor) = quarter_clock(day.now);
        let gap = free_gap(cursor, day.busy, day.tz);
        let mut points = [0.0; SIGNALS];
        for term in terms(task, day, quarter, today, gap).0 {
            points[term.signal.index()] += term.score;
        }
        Self(points)
    }

    /// Each term as a share of its rule weight, in `0..=1`.
    fn shares(&self) -> [f64; SIGNALS] {
        Signal::ALL.map(|s| {
            let share = self.0[s.index()] / s.points();
            // A context boost comes from the config and can be anything.
            if share.is_finite() {
                share.clamp(0.0, 1.0)
            } else {
                0.0
            }
        })
    }
}

/// One thing the user did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Event {
    /// The task at that moment.
    pub features: TaskFeatures,
    /// What happened to it.
    pub action: Action,
    /// When.
    pub at: Timestamp,
}

/// Why a saved model was not used.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    /// Written by another version of the model.
    #[error("learned model has version {0}, expected {VERSION}")]
    Version(u32),
    /// Not a model, or numbers outside the allowed ranges.
    #[error("learned model is corrupt: {0}")]
    Corrupt(String),
}

/// The learner's state: a fixed handful of numbers.
///
/// `Default` is the untrained model, which ranks like the rules.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LearnedModel {
    version: u32,
    events: u32,
    last_event: Option<Timestamp>,
    bias: f64,
    /// Multiplier of each rule weight, in `Signal` order.
    multipliers: [f64; SIGNALS],
    /// Running average of each feature.
    means: [f64; SIGNALS],
}

impl Default for LearnedModel {
    fn default() -> Self {
        Self {
            version: VERSION,
            events: 0,
            last_event: None,
            bias: 0.0,
            multipliers: Multipliers::RULES.0,
            means: [0.0; SIGNALS],
        }
    }
}

impl LearnedModel {
    /// Restore a saved model. Without a usable one this returns the
    /// untrained model, and the error says what was wrong with the saved
    /// state (`None` when there was none).
    pub fn load(saved: Option<&str>) -> (Self, Option<LoadError>) {
        match saved.map(Self::parse) {
            None => (Self::default(), None),
            Some(Ok(model)) => (model, None),
            Some(Err(e)) => (Self::default(), Some(e)),
        }
    }

    fn parse(json: &str) -> Result<Self, LoadError> {
        #[derive(Deserialize)]
        struct Versioned {
            version: u32,
        }
        let corrupt = |e: serde_json::Error| LoadError::Corrupt(e.to_string());
        // The version first: another version may have other fields.
        let Versioned { version } = serde_json::from_str(json).map_err(corrupt)?;
        if version != VERSION {
            return Err(LoadError::Version(version));
        }
        let model: Self = serde_json::from_str(json).map_err(corrupt)?;
        if model.in_bounds() {
            Ok(model)
        } else {
            Err(LoadError::Corrupt("number out of range".to_owned()))
        }
    }

    /// The state to save, as JSON for [`LearnedModel::load`].
    pub fn to_json(&self) -> String {
        // A struct of numbers always serialises. If that ever changed, an
        // empty string loads as a corrupt state, that is, as the rules.
        serde_json::to_string(self).unwrap_or_default()
    }

    /// How many events it has seen.
    pub fn events(&self) -> u32 {
        self.events
    }

    /// Whether the order can differ from the rules yet.
    pub fn is_active(&self) -> bool {
        self.events > BLEND_START
    }

    /// Learn from one event. Deterministic: the same events in the same
    /// order give the same model.
    pub fn update(&mut self, event: &Event) {
        self.events = self.events.saturating_add(1);
        let keep = (1.0 - SHRINK) * self.fade(event.at);

        let shares = event.features.shares();
        let rate = 1.0 / f64::from(self.events.min(MEAN_WINDOW));
        for (mean, share) in self.means.iter_mut().zip(shares) {
            *mean = (*mean + rate * (share - *mean)).clamp(0.0, 1.0);
        }
        // Against the user's average task, so that a user who completes
        // everything teaches only the intercept.
        let centred: [f64; SIGNALS] = std::array::from_fn(|i| shares[i] - self.means[i]);

        let logit = self.bias
            + Signal::ALL
                .iter()
                .map(|s| self.multipliers[s.index()] * s.points() * centred[s.index()])
                .sum::<f64>()
                / TEMPERATURE;
        let label = match event.action {
            Action::Completed => 1.0,
            Action::Snoozed => 0.0,
        };
        let error = label - 1.0 / (1.0 + (-logit).exp());

        self.bias = (self.bias + BIAS_STEP * error).clamp(-MAX_BIAS, MAX_BIAS);
        for s in Signal::ALL {
            // Recurring tasks can't be snoozed, so completing one says
            // nothing about how much recurrence matters.
            if s == Signal::Recurrence {
                continue;
            }
            let i = s.index();
            let m = &mut self.multipliers[i];
            *m = (1.0 + (*m - 1.0) * keep + STEP * error * centred[i] / s.points())
                .clamp(MIN_MULTIPLIER, MAX_MULTIPLIER);
        }
    }

    /// Share of the deviation left after the time since the last event. A
    /// clock that went backwards counts as no time.
    fn fade(&mut self, at: Timestamp) -> f64 {
        let last = self.last_event.map_or(at, |l| l.max(at));
        let days = self
            .last_event
            .map_or(0.0, |l| last.duration_since(l).as_secs_f64() / 86_400.0);
        self.last_event = Some(last);
        0.5_f64.powf(days / HALF_LIFE_DAYS)
    }

    /// How much of the learned part applies, `0..=1`, with no step at
    /// either end.
    fn blend(&self) -> f64 {
        let past = self.events.clamp(BLEND_START, BLEND_FULL) - BLEND_START;
        let t = f64::from(past) / f64::from(BLEND_FULL - BLEND_START);
        t * t * (3.0 - 2.0 * t)
    }

    /// The multipliers in use now. Scaling the deviation is the same as
    /// mixing the rule score with the learned score.
    fn effective(&self) -> Multipliers {
        let blend = self.blend();
        Multipliers(self.multipliers.map(|m| 1.0 + blend * (m - 1.0)))
    }

    fn in_bounds(&self) -> bool {
        // `contains` is false for NaN.
        (-MAX_BIAS..=MAX_BIAS).contains(&self.bias)
            && self
                .multipliers
                .iter()
                .all(|m| (MIN_MULTIPLIER..=MAX_MULTIPLIER).contains(m))
            && self.means.iter().all(|m| (0.0..=1.0).contains(m))
    }
}

/// Ranks with the rules as adjusted by a [`LearnedModel`].
#[derive(Debug, Clone, Copy)]
pub struct LearnedRanker<'a> {
    model: &'a LearnedModel,
}

impl<'a> LearnedRanker<'a> {
    /// Rank with this model.
    pub fn new(model: &'a LearnedModel) -> Self {
        Self { model }
    }
}

impl Ranker for LearnedRanker<'_> {
    fn rank(&self, day: &DayContext<'_>) -> Ranking {
        rank_with(day, &self.model.effective())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RuleRanker;
    use jiff::civil::{Date, date};
    use jiff::tz::TimeZone;
    use jiff::{SignedDuration, ToSpan};
    use proptest::prelude::*;
    use thyme_model::Due;
    use thyme_model::config::{ContextConfig, RankingConfig};

    const D: Date = date(2026, 11, 27); // Friday

    fn now() -> Timestamp {
        "2026-11-27T10:00:00Z".parse().unwrap()
    }

    fn task(id: &str, due_in: Option<i64>, duration_min: u32, priority: u8) -> Task {
        Task {
            id: id.into(),
            account: "a".into(),
            native_id: id.into(),
            title: format!("Title of {id}"),
            project: None,
            labels: vec![],
            priority,
            due: due_in.map(|d| Due::Date(D.checked_add(d.days()).unwrap())),
            deadline: None,
            duration_min: Some(duration_min),
            recurring: false,
            recurrence: None,
            due_zone: None,
            project_id: None,
            assigned_to_other: false,
        }
    }

    fn config() -> RankingConfig {
        RankingConfig {
            top_n: 50,
            contexts: vec![ContextConfig {
                name: "work hours".into(),
                days: vec![],
                start: "09:00".parse().unwrap(),
                end: "17:00".parse().unwrap(),
                projects: vec!["Work".into()],
                labels: vec![],
                boost: 3.0,
                disabled: false,
            }],
            ..RankingConfig::default()
        }
    }

    fn with_day<R>(tasks: &[Task], cfg: &RankingConfig, f: impl FnOnce(&DayContext<'_>) -> R) -> R {
        f(&DayContext {
            tasks,
            now: now(),
            tz: &TimeZone::UTC,
            busy: &[],
            cfg,
        })
    }

    fn learned(model: &LearnedModel, tasks: &[Task]) -> Ranking {
        with_day(tasks, &config(), |d| LearnedRanker::new(model).rank(d))
    }

    fn rules(tasks: &[Task]) -> Ranking {
        with_day(tasks, &config(), |d| RuleRanker.rank(d))
    }

    fn order(r: &Ranking) -> Vec<&str> {
        r.ranked.iter().map(|r| r.task_id.as_str()).collect()
    }

    /// `SplitMix64`: a fixed pseudo-random sequence per seed.
    struct Rng(u64);

    impl Rng {
        fn below(&mut self, n: u64) -> u64 {
            self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            (z ^ (z >> 31)) % n
        }

        /// A varied task: due -4..=3 days or undated, any priority, 10 to 60 min.
        fn task(&mut self) -> Task {
            let due = i64::try_from(self.below(9)).unwrap() - 4;
            let priority = u8::try_from(1 + self.below(4)).unwrap();
            let duration = [10, 30, 60][usize::try_from(self.below(3)).unwrap()];
            let mut t = task("sim", (due < 4).then_some(due), duration, priority);
            if self.below(3) == 0 {
                t.project = Some("Work".into());
            }
            t
        }
    }

    /// A user acting on `n` random tasks, three hours apart.
    fn simulate(seed: u64, n: u32, mut act: impl FnMut(&Task, &mut Rng) -> Action) -> LearnedModel {
        let mut rng = Rng(seed);
        let mut model = LearnedModel::default();
        for i in 0..n {
            let t = rng.task();
            let action = act(&t, &mut rng);
            model.update(&event(&t, action, i));
        }
        model
    }

    fn event(t: &Task, action: Action, i: u32) -> Event {
        Event {
            features: with_day(&[], &config(), |d| TaskFeatures::capture(t, d)),
            action,
            at: now() + SignedDuration::from_hours(3 * i64::from(i)),
        }
    }

    fn done_if(yes: bool) -> Action {
        if yes {
            Action::Completed
        } else {
            Action::Snoozed
        }
    }

    fn quick_first(t: &Task, _: &mut Rng) -> Action {
        done_if(t.duration_min == Some(10))
    }

    fn mult(m: &LearnedModel, s: Signal) -> f64 {
        m.multipliers[s.index()]
    }

    /// Tasks the rules put in this order, each clearly ahead of the next.
    fn ladder() -> Vec<Task> {
        vec![
            task("overdue-p1", Some(-3), 30, 1),
            task("today-p2", Some(0), 30, 2),
            task("today", Some(0), 30, 4),
            task("undated-p2", None, 30, 2),
        ]
    }

    #[test]
    fn up_to_the_blend_the_order_is_exactly_the_rules() {
        let mut rng = Rng(7);
        let tasks: Vec<Task> = (0..40)
            .map(|i| Task {
                id: format!("t{i}"),
                ..rng.task()
            })
            .collect();
        for n in [0, 1, BLEND_START] {
            let model = simulate(1, n, quick_first);
            assert!(!model.is_active());
            assert_eq!(learned(&model, &tasks), rules(&tasks), "{n} events");
        }
        assert_ne!(
            learned(&simulate(1, 60, quick_first), &tasks),
            rules(&tasks)
        );
    }

    #[test]
    fn learns_a_quick_tasks_first_habit() {
        // The rules prefer the older task; this user would not.
        let tasks = [task("old", Some(-3), 30, 4), task("quick", Some(0), 10, 4)];
        assert_eq!(order(&rules(&tasks)), ["old", "quick"]);
        for seed in 0..50 {
            let model = simulate(seed, 150, quick_first);
            assert_eq!(
                order(&learned(&model, &tasks)),
                ["quick", "old"],
                "seed {seed}: {model:?}"
            );
        }
    }

    #[test]
    fn learns_which_signals_the_user_ignores_or_follows() {
        for seed in 0..50 {
            // Snoozes whatever carries a high priority.
            let m = simulate(seed, 200, |t, _| done_if(t.priority > 2));
            assert!(mult(&m, Signal::Priority) < 0.8, "seed {seed}: {m:?}");
            // Does work in work hours and puts off the rest.
            let m = simulate(seed, 200, |t, _| done_if(t.project.is_some()));
            assert!(mult(&m, Signal::Context) > 1.4, "seed {seed}: {m:?}");
        }
    }

    #[test]
    fn learns_a_habit_that_holds_only_most_of_the_time() {
        for seed in 0..50 {
            let m = simulate(seed, 300, |t, rng| {
                done_if((t.duration_min == Some(10)) == (rng.below(10) < 8))
            });
            assert!(mult(&m, Signal::Quick) > 1.3, "seed {seed}: {m:?}");
        }
    }

    #[test]
    fn noise_does_not_wreck_the_order() {
        let tasks = ladder();
        let expected = ["overdue-p1", "today-p2", "today", "undated-p2"];
        assert_eq!(order(&rules(&tasks)), expected);
        for seed in 0..100 {
            let coin = simulate(seed, 1000, |_, rng| done_if(rng.below(2) == 0));
            assert_eq!(order(&learned(&coin, &tasks)), expected, "{coin:?}");
        }
    }

    #[test]
    fn only_ever_completing_changes_little() {
        for seed in 0..50 {
            let m = simulate(seed, 1000, |_, _| Action::Completed);
            for s in Signal::ALL {
                assert!((mult(&m, s) - 1.0).abs() < 0.25, "seed {seed}: {m:?}");
            }
        }
    }

    #[test]
    fn scores_move_smoothly_through_the_blend() {
        let tasks = ladder();
        let mut rng = Rng(3);
        let mut model = LearnedModel::default();
        let mut before = rules(&tasks);
        for i in 0..200 {
            let t = rng.task();
            let action = quick_first(&t, &mut rng);
            model.update(&event(&t, action, i));
            let after = learned(&model, &tasks);
            for a in &after.ranked {
                let b = before
                    .ranked
                    .iter()
                    .find(|b| b.task_id == a.task_id)
                    .unwrap();
                assert!(
                    (a.score - b.score).abs() < 0.25,
                    "event {i}: {} went from {} to {}",
                    a.task_id,
                    b.score,
                    a.score
                );
            }
            before = after;
        }
    }

    #[test]
    fn the_reason_follows_what_raised_the_task() {
        // Undated P3, 10 min: priority 1.8, gap 2, quick 1.
        let mut model = LearnedModel {
            events: BLEND_FULL,
            ..LearnedModel::default()
        };
        let tasks = [task("t", None, 10, 3)];
        assert!(
            learned(&model, &tasks).ranked[0]
                .reason
                .starts_with("Fits your free slot")
        );
        model.multipliers[Signal::Quick.index()] = 3.0;
        assert_eq!(learned(&model, &tasks).ranked[0].reason, "Quick 10 min");
        model.multipliers[Signal::Priority.index()] = 2.0;
        assert_eq!(learned(&model, &tasks).ranked[0].reason, "Priority 3");
    }

    #[test]
    fn unused_habits_fade_and_a_clock_jump_back_is_harmless() {
        let model = simulate(1, 300, quick_first);
        let quick = mult(&model, Signal::Quick);
        let later = |days: i64| {
            let mut m = model.clone();
            let mut e = event(&task("t", Some(0), 30, 4), Action::Completed, 300);
            e.at += SignedDuration::from_hours(24 * days);
            m.update(&e);
            m
        };
        assert!(mult(&later(0), Signal::Quick) > 0.9 * quick);
        assert!((mult(&later(1000), Signal::Quick) - 1.0).abs() < 0.1);
        let back = later(-1000);
        assert!(mult(&back, Signal::Quick) > 0.9 * quick);
        assert_eq!(back.last_event, model.last_event);
    }

    #[test]
    fn recurrence_is_not_learned() {
        let m = simulate(1, 200, |t, _| done_if(t.priority > 2));
        assert!((mult(&m, Signal::Recurrence) - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn a_bad_saved_state_falls_back_to_the_rules() {
        let (m, e) = LearnedModel::load(None);
        assert_eq!(m, LearnedModel::default());
        assert!(e.is_none());

        let good = simulate(1, 80, quick_first);
        let json = good.to_json();
        let (m, e) = LearnedModel::load(Some(&json));
        assert_eq!(m, good);
        assert!(e.is_none());

        let edit = |key: &str, value: serde_json::Value| {
            let mut v: serde_json::Value = serde_json::from_str(&json).unwrap();
            v[key] = value;
            v.to_string()
        };
        let mut huge = vec![1.0; SIGNALS];
        huge[0] = 1e300;
        let corrupt = [
            String::new(),
            "null".to_owned(),
            json[..json.len() / 2].to_owned(),
            edit("multipliers", serde_json::json!(huge)),
            edit("multipliers", serde_json::json!([1.0, 1.0])),
            edit("means", serde_json::json!(vec![-1.0; SIGNALS])),
            edit("bias", serde_json::json!(null)),
            edit("bias", serde_json::json!(5.0)),
        ];
        for bad in corrupt {
            let (m, e) = LearnedModel::load(Some(&bad));
            assert_eq!(m, LearnedModel::default(), "{bad}");
            assert!(matches!(e, Some(LoadError::Corrupt(_))), "{bad}");
        }
        // Another version, whatever else it holds.
        for other in [
            edit("version", 2.into()),
            r#"{"version":2,"x":[]}"#.to_owned(),
        ] {
            let (m, e) = LearnedModel::load(Some(&other));
            assert_eq!(m, LearnedModel::default());
            assert!(matches!(e, Some(LoadError::Version(2))), "{other}");
        }
    }

    #[test]
    fn the_saved_state_holds_no_text_from_tasks() {
        let mut t = task("secret-id", Some(0), 10, 1);
        t.title = "Private title".into();
        t.project = Some("Work".into());
        t.labels = vec!["private-label".into()];
        let mut m = LearnedModel::default();
        m.update(&event(&t, Action::Completed, 0));
        let json = m.to_json();
        for text in ["secret-id", "Private", "Work", "private-label"] {
            assert!(!json.contains(text), "{json}");
        }
    }

    /// Any f64, including NaN and the infinities.
    fn any_event() -> impl Strategy<Value = Event> {
        (
            prop::array::uniform8(any::<f64>()),
            any::<bool>(),
            any::<i64>(),
        )
            .prop_map(|(f, done, secs)| Event {
                features: TaskFeatures(f),
                action: done_if(done),
                at: Timestamp::from_second(secs % 200_000_000_000).unwrap(),
            })
    }

    /// Ordinary features, so that weights can move steadily to a bound.
    fn plain_event() -> impl Strategy<Value = Event> {
        (prop::array::uniform8(0.0..12.0f64), any::<bool>()).prop_map(|(f, done)| Event {
            features: TaskFeatures(f),
            action: done_if(done),
            at: now(),
        })
    }

    proptest! {
        #[test]
        fn any_events_keep_the_state_bounded_and_the_scores_finite(
            events in prop::collection::vec(prop_oneof![any_event(), plain_event()], 0..300),
        ) {
            let mut m = LearnedModel::default();
            for e in &events {
                m.update(e);
                prop_assert!(m.in_bounds(), "{:?}", m);
            }
            let mut again = LearnedModel::default();
            for e in &events {
                again.update(e);
            }
            prop_assert_eq!(&again, &m);

            let (restored, err) = LearnedModel::load(Some(&m.to_json()));
            prop_assert!(err.is_none());
            prop_assert_eq!(&restored, &m);

            let r = learned(&m, &ladder());
            prop_assert_eq!(r.ranked.len(), 4);
            prop_assert!(r.ranked.iter().all(|r| r.score.is_finite() && r.score > 0.0));
        }

        #[test]
        fn the_same_event_forever_stays_bounded(e in any_event(), n in 1u32..5000) {
            let mut m = LearnedModel { events: u32::MAX - 1, ..LearnedModel::default() };
            for _ in 0..n {
                m.update(&e);
            }
            prop_assert!(m.in_bounds(), "{:?}", m);
            prop_assert_eq!(m.events(), u32::MAX);
        }

        #[test]
        fn one_event_moves_a_weight_by_at_most_a_step(
            events in prop::collection::vec(plain_event(), 1..150),
        ) {
            let mut m = LearnedModel::default();
            for e in &events {
                let before = m.clone();
                m.update(e);
                for s in Signal::ALL {
                    let moved = (mult(&m, s) - mult(&before, s)).abs();
                    let limit = STEP / s.points() + SHRINK * (MAX_MULTIPLIER - 1.0);
                    prop_assert!(moved <= limit + 1e-12, "{:?} moved {}", s, moved);
                }
            }
        }
    }
}
