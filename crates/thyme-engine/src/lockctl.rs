//! Lock display state (plan §2). Precedence, highest first:
//! `off` > `morning` > `night` > `day`.
//!
//! The control verbs change only what the lock screen displays. The state
//! is persisted, so a restart does not light the lock screen at night.

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use thyme_model::ClockTime;
use thyme_model::config::LockConfig;
use thyme_model::views::{LockState, PendingLock};

/// Target of a control verb.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Switch {
    /// Show the lock view.
    On,
    /// Dim clock only.
    Off,
}

impl Switch {
    /// Parse `on` or `off`.
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "on" => Some(Self::On),
            "off" => Some(Self::Off),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Off => "off",
        }
    }
}

/// A pending one-shot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pending {
    /// What happens.
    pub state: Switch,
    /// When.
    pub at: Timestamp,
}

/// Persisted lock control.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct LockControl {
    /// Turned off by `lockscreen off`.
    pub off: bool,
    /// Morning briefing until this instant.
    pub morning_until: Option<Timestamp>,
    /// One-shots, at most one per state.
    pub pending: Vec<Pending>,
}

/// Next instant at wall time `at` strictly after `now`.
pub fn next_occurrence(now: Timestamp, at: ClockTime, tz: &TimeZone) -> Option<Timestamp> {
    let z = now.to_zoned_datetime(tz.clone());
    let mut date: Date = z.date();
    for _ in 0..3 {
        if let Ok(t) = date.to_datetime(at.time()).to_zoned_datetime(tz.clone()) {
            let ts = t.timestamp();
            if ts > now {
                return Some(ts);
            }
        }
        date = date.tomorrow().ok()?;
    }
    None
}

fn in_night(now: Timestamp, cfg: &LockConfig, tz: &TimeZone) -> bool {
    let (Some(start), Some(end)) = (cfg.night_start, cfg.night_end) else {
        return false;
    };
    let t = ClockTime(now.to_zoned_datetime(tz.clone()).time());
    let t = ClockTime::new(t.0.hour(), t.0.minute()).unwrap_or(t);
    if start <= end {
        t >= start && t < end
    } else {
        t >= start || t < end
    }
}

impl LockControl {
    /// `lockscreen on|off` now.
    pub fn set(&mut self, state: Switch) {
        match state {
            Switch::On => self.off = false,
            Switch::Off => {
                self.off = true;
                self.morning_until = None;
            }
        }
    }

    /// `lockscreen on|off --at HH:MM`: replaces any pending one-shot for that state.
    pub fn set_at(&mut self, state: Switch, at: Timestamp) {
        self.pending.retain(|p| p.state != state);
        self.pending.push(Pending { state, at });
        self.pending.sort_by_key(|p| p.at);
    }

    /// Fire due one-shots. Returns whether anything changed.
    pub fn fire(&mut self, now: Timestamp, morning_min: u32) -> bool {
        let due: Vec<Pending> = self
            .pending
            .iter()
            .copied()
            .filter(|p| p.at <= now)
            .collect();
        if due.is_empty() {
            return false;
        }
        self.pending.retain(|p| p.at > now);
        for p in due {
            match p.state {
                Switch::On => {
                    self.off = false;
                    self.morning_until = Some(thyme_model::clock::plus(
                        p.at,
                        SignedDuration::from_mins(i64::from(morning_min)),
                    ));
                }
                Switch::Off => self.set(Switch::Off),
            }
        }
        true
    }

    /// The user unlocked: the morning briefing ends.
    pub fn unlocked(&mut self) -> bool {
        self.morning_until.take().is_some()
    }

    /// The display state at `now`.
    pub fn state(&self, now: Timestamp, cfg: &LockConfig, tz: &TimeZone) -> LockState {
        if self.off {
            LockState::Off
        } else if self.morning_until.is_some_and(|m| now < m) {
            LockState::Morning
        } else if in_night(now, cfg, tz) {
            LockState::Night
        } else {
            LockState::Day
        }
    }

    /// Instants at which the state may change.
    pub fn boundaries(&self, now: Timestamp, cfg: &LockConfig, tz: &TimeZone) -> Vec<Timestamp> {
        let mut out: Vec<Timestamp> = self.pending.iter().map(|p| p.at).collect();
        out.extend(self.morning_until.filter(|m| *m > now));
        for t in [cfg.night_start, cfg.night_end].into_iter().flatten() {
            out.extend(next_occurrence(now, t, tz));
        }
        out
    }

    /// Pending one-shots for `Status()`.
    pub fn pending_view(&self, tz: &TimeZone) -> Vec<PendingLock> {
        self.pending
            .iter()
            .map(|p| PendingLock {
                state: p.state.as_str().to_owned(),
                at: ClockTime(p.at.to_zoned_datetime(tz.clone()).time()).to_string(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tz() -> TimeZone {
        TimeZone::get("Europe/London").unwrap()
    }

    fn ts(s: &str) -> Timestamp {
        s.parse().unwrap()
    }

    fn night_cfg() -> LockConfig {
        LockConfig {
            night_start: Some("22:30".parse().unwrap()),
            night_end: Some("06:30".parse().unwrap()),
            ..LockConfig::default()
        }
    }

    #[test]
    fn precedence_off_over_morning_over_night() {
        let cfg = night_cfg();
        let mut c = LockControl::default();
        let late = ts("2026-11-27T23:00:00Z");
        assert_eq!(c.state(late, &cfg, &tz()), LockState::Night);
        c.morning_until = Some(ts("2026-11-28T00:00:00Z"));
        assert_eq!(c.state(late, &cfg, &tz()), LockState::Morning);
        c.off = true;
        assert_eq!(c.state(late, &cfg, &tz()), LockState::Off);
    }

    #[test]
    fn night_is_off_until_configured() {
        let c = LockControl::default();
        assert_eq!(
            c.state(ts("2026-11-27T23:00:00Z"), &LockConfig::default(), &tz()),
            LockState::Day
        );
    }

    #[test]
    fn scheduled_on_starts_morning_and_unlock_ends_it() {
        let mut c = LockControl::default();
        c.set(Switch::Off);
        let at =
            next_occurrence(ts("2026-11-27T23:00:00Z"), "06:45".parse().unwrap(), &tz()).unwrap();
        assert_eq!(at, ts("2026-11-28T06:45:00Z"));
        c.set_at(Switch::On, at);
        assert!(!c.fire(ts("2026-11-28T06:44:00Z"), 30));
        assert!(c.fire(ts("2026-11-28T06:45:30Z"), 30));
        assert!(c.pending.is_empty());
        assert_eq!(
            c.state(ts("2026-11-28T07:00:00Z"), &LockConfig::default(), &tz()),
            LockState::Morning
        );
        assert_eq!(
            c.state(ts("2026-11-28T07:16:00Z"), &LockConfig::default(), &tz()),
            LockState::Day
        );
        c.morning_until = Some(ts("2026-11-28T07:15:00Z"));
        assert!(c.unlocked());
        assert_eq!(
            c.state(ts("2026-11-28T07:00:00Z"), &LockConfig::default(), &tz()),
            LockState::Day
        );
    }

    #[test]
    fn set_at_replaces_pending_for_same_state() {
        let mut c = LockControl::default();
        c.set_at(Switch::On, ts("2026-11-28T06:45:00Z"));
        c.set_at(Switch::On, ts("2026-11-28T07:00:00Z"));
        c.set_at(Switch::Off, ts("2026-11-28T23:00:00Z"));
        assert_eq!(c.pending.len(), 2);
        assert_eq!(c.pending_view(&tz())[0].at, "07:00");
    }

    #[test]
    fn next_occurrence_is_strictly_later() {
        let now = ts("2026-11-27T06:45:00Z");
        assert_eq!(
            next_occurrence(now, "06:45".parse().unwrap(), &tz()),
            Some(ts("2026-11-28T06:45:00Z"))
        );
    }
}
