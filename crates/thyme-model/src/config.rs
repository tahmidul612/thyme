//! Config schema for `$XDG_CONFIG_HOME/thyme/config.toml`.
//!
//! Secrets (tokens, ICS URLs) never live here; they go to the keyring under
//! the account id.

use jiff::civil::Weekday;
use serde::{Deserialize, Serialize};

use crate::{CalendarRef, ClockTime};

/// Top-level config. Every section is optional.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// General settings.
    pub general: General,
    /// Sync cadence.
    pub sync: SyncConfig,
    /// Lock screen.
    pub lock: LockConfig,
    /// Ranking.
    pub ranking: RankingConfig,
    /// Routine detection.
    pub routine: RoutineConfig,
    /// Notifications.
    pub nudges: NudgesConfig,
    /// Weekly review.
    pub review: ReviewConfig,
    /// Accounts.
    pub accounts: Vec<AccountConfig>,
}

/// Error parsing the config.
#[derive(Debug, thiserror::Error)]
#[error("invalid config: {0}")]
pub struct ConfigError(#[from] toml::de::Error);

impl ConfigError {
    /// One line for a status message, such as ``line 4: unknown field `name` ``.
    /// `text` is the config that failed to parse. It goes to the log and to
    /// clients, so it names keys but never repeats a value: a secret may have
    /// been pasted into the wrong place. `Display` quotes the whole line.
    pub fn summary(&self, text: &str) -> String {
        let what = self.0.message().lines().next().unwrap_or("not valid TOML");
        // Without the list of everything that would have been valid.
        let what = what.split(", expected ").next().unwrap_or(what);
        // Values are in double quotes, or in backticks for numbers and a fixed
        // set. Keys are in backticks too, and an address can be one by mistake.
        let what = if what.starts_with("unknown variant") {
            "unknown value"
        } else if what.starts_with("invalid") || what.contains("://") {
            what.split(['"', '`']).next().unwrap_or(what).trim_end()
        } else {
            what.split('"').next().unwrap_or(what).trim_end()
        };
        match self.0.span().and_then(|s| text.get(..s.start)) {
            Some(before) => format!("line {}: {what}", before.matches('\n').count() + 1),
            None => what.to_owned(),
        }
    }
}

impl Config {
    /// Parse TOML text.
    ///
    /// # Errors
    /// Fails on invalid TOML or unknown keys.
    pub fn from_toml(text: &str) -> Result<Self, ConfigError> {
        Ok(toml::from_str(text)?)
    }

    /// Find an account by id.
    pub fn account(&self, id: &str) -> Option<&AccountConfig> {
        self.accounts.iter().find(|a| a.id == id)
    }
}

/// General settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct General {
    /// IANA time zone; the system zone when unset.
    pub timezone: Option<String>,
    /// Also show tasks that are assigned to someone else in a shared project.
    pub show_others_tasks: bool,
}

/// Sync cadence in minutes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SyncConfig {
    /// While the screen is unlocked.
    pub active_min: u32,
    /// While the screen is locked.
    pub locked_min: u32,
    /// When the lock state is unknown (no logind).
    pub fallback_min: u32,
}

impl Default for SyncConfig {
    fn default() -> Self {
        Self {
            active_min: 2,
            locked_min: 10,
            fallback_min: 5,
        }
    }
}

/// Lock-screen settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LockConfig {
    /// Show titles (otherwise each title becomes its kind).
    pub titles: bool,
    /// Night hours start; night mode is off unless both ends are set.
    pub night_start: Option<ClockTime>,
    /// Night hours end.
    pub night_end: Option<ClockTime>,
    /// Layout drift interval, 30–900 s.
    pub drift_every_s: u32,
    /// Monitor swap interval.
    pub swap_every_s: u32,
    /// `glide` or `fade`.
    pub move_style: String,
    /// Reduce motion.
    pub reduce_motion: bool,
    /// Todoist project names never shown on the lock screen.
    pub hidden_projects: Vec<String>,
    /// Morning briefing length after `lockscreen on --at` fires.
    pub morning_min: u32,
}

impl Default for LockConfig {
    fn default() -> Self {
        Self {
            titles: true,
            night_start: None,
            night_end: None,
            drift_every_s: 120,
            swap_every_s: 3600,
            move_style: "glide".to_owned(),
            reduce_motion: false,
            hidden_projects: Vec::new(),
            morning_min: 30,
        }
    }
}

/// A time-of-day context that boosts matching tasks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContextConfig {
    /// Name used in reasons, e.g. "work hours".
    pub name: String,
    /// Weekdays it applies to; all days when empty.
    #[serde(default)]
    pub days: Vec<Dow>,
    /// Start of the window.
    pub start: ClockTime,
    /// End of the window.
    pub end: ClockTime,
    /// Project names to boost.
    #[serde(default)]
    pub projects: Vec<String>,
    /// Label names to boost.
    #[serde(default)]
    pub labels: Vec<String>,
    /// Score added to a match.
    #[serde(default = "default_boost")]
    pub boost: f64,
    /// Turned off, but kept.
    #[serde(default)]
    pub disabled: bool,
}

fn default_boost() -> f64 {
    3.0
}

/// Ranking settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RankingConfig {
    /// How many tasks are shown before folding.
    pub top_n: u32,
    /// Look-ahead window in days for candidate tasks.
    pub horizon_days: u32,
    /// Default duration for tasks without one.
    pub default_duration_min: u32,
    /// Learn from completed and snoozed tasks. When off, the plain rules
    /// rank, and what was learned is kept but not used or added to.
    pub learn: bool,
    /// Time-of-day contexts.
    pub contexts: Vec<ContextConfig>,
}

impl Default for RankingConfig {
    fn default() -> Self {
        Self {
            top_n: 5,
            horizon_days: 3,
            default_duration_min: 30,
            learn: true,
            contexts: Vec::new(),
        }
    }
}

/// Routine detection settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RoutineConfig {
    /// Treat recurring Todoist tasks with a time as routine.
    pub todoist_recurring_with_time: bool,
    /// Projects whose dated tasks are routine.
    pub projects: Vec<String>,
    /// Labels whose dated tasks are routine.
    pub labels: Vec<String>,
    /// Calendars (account names or ids) whose recurring events are routine.
    pub calendars: Vec<String>,
    /// Minutes after its time before an unchecked item is missed.
    pub grace_min: u32,
}

impl Default for RoutineConfig {
    fn default() -> Self {
        Self {
            todoist_recurring_with_time: true,
            projects: Vec::new(),
            labels: Vec::new(),
            calendars: Vec::new(),
            grace_min: 15,
        }
    }
}

/// Desktop notifications. Each kind is off until the user turns it on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one independent switch per kind of nudge"
)]
pub struct NudgesConfig {
    /// A briefing on the first unlock of the day.
    pub briefing: bool,
    /// Earliest briefing; an unlock before it belongs to the night before.
    pub briefing_from: ClockTime,
    /// Latest briefing.
    pub briefing_until: ClockTime,
    /// An alert when a routine or P1 item with a time is left unchecked for
    /// `routine.grace_min` minutes.
    pub drift: bool,
    /// A heads-up before an event.
    pub heads_up: bool,
    /// Minutes before the start, 1–120.
    pub heads_up_min: u32,
    /// An end-of-day summary.
    pub summary: bool,
    /// When the summary is sent.
    pub summary_at: ClockTime,
    /// Do Not Disturb while an event with a meeting link is running.
    pub dnd: bool,
}

impl Default for NudgesConfig {
    fn default() -> Self {
        let at = |h| ClockTime(jiff::civil::time(h, 0, 0, 0));
        Self {
            briefing: false,
            briefing_from: at(5),
            briefing_until: at(12),
            drift: false,
            heads_up: false,
            heads_up_min: 10,
            summary: false,
            summary_at: at(21),
            dnd: false,
        }
    }
}

impl NudgesConfig {
    /// Whether anything is turned on.
    pub fn any(&self) -> bool {
        self.briefing || self.drift || self.heads_up || self.summary || self.dnd
    }
}

/// Weekly review settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ReviewConfig {
    /// The day the Ahead view shows the weekly review.
    pub day: Dow,
}

impl Default for ReviewConfig {
    fn default() -> Self {
        Self { day: Dow::Sun }
    }
}

/// Provider kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountKind {
    /// Todoist, personal API token.
    Todoist,
    /// An ICS calendar URL.
    Ics,
    /// A CalDAV server with any number of calendars, read-only.
    Caldav,
}

impl AccountKind {
    /// Lower-case name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Todoist => "todoist",
            Self::Ics => "ics",
            Self::Caldav => "caldav",
        }
    }
}

/// One account. Its secret lives in the keyring under `id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccountConfig {
    /// Unique id, e.g. `todoist` or `ics-personal`.
    pub id: String,
    /// Provider kind.
    pub kind: AccountKind,
    /// Display name (calendar name for ICS).
    pub name: String,
    /// Account email, used for Google Meet `authuser`.
    #[serde(default)]
    pub email: Option<String>,
    /// Command template to open links; `{url}` becomes one argument.
    #[serde(default)]
    pub open_with: Option<String>,
    /// Calendar colour `#rrggbb`.
    #[serde(default)]
    pub calendar_color: Option<String>,
    /// Never show this account's items on the lock screen.
    #[serde(default)]
    pub lock_hidden: bool,
    /// This calendar mirrors Todoist tasks; skip it.
    #[serde(default)]
    pub mirror_of_todoist: bool,
    /// Account disabled.
    #[serde(default)]
    pub disabled: bool,
    /// Server address (CalDAV only). `https`, without a user or password.
    #[serde(default)]
    pub url: Option<String>,
    /// User name on the server (CalDAV only).
    #[serde(default)]
    pub username: Option<String>,
    /// Settings for single calendars (CalDAV only). Calendars without an
    /// entry are synced with the defaults.
    #[serde(default)]
    pub calendars: Vec<CalendarConfig>,
}

/// Settings for one calendar of an account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalendarConfig {
    /// Calendar id, as `thyme account calendars` shows it.
    pub id: String,
    /// Name to show instead of the server's.
    #[serde(default)]
    pub name: Option<String>,
    /// Colour `#rrggbb` instead of the server's.
    #[serde(default)]
    pub calendar_color: Option<String>,
    /// Whether to keep it off the lock screen. By default only the user's
    /// own calendars show there.
    #[serde(default)]
    pub lock_hidden: Option<bool>,
    /// Don't sync this calendar.
    #[serde(default)]
    pub disabled: bool,
}

impl AccountConfig {
    /// The settings of one calendar, if it has any.
    pub fn calendar(&self, id: &str) -> Option<&CalendarConfig> {
        self.calendars.iter().find(|c| c.id == id)
    }

    /// Whether events of a calendar stay off the lock screen. The account's
    /// own `lock_hidden` wins, then the calendar's. Without either, a
    /// calendar shows only when it is known to be the user's own.
    pub fn hides_on_lock(&self, calendar: Option<&CalendarRef>) -> bool {
        if self.lock_hidden {
            return true;
        }
        match calendar {
            None => self.kind == AccountKind::Caldav,
            Some(c) => self
                .calendar(&c.id)
                .and_then(|s| s.lock_hidden)
                .unwrap_or(!c.own),
        }
    }
}

/// Day of week in the config (`mon` … `sun`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[allow(missing_docs)]
pub enum Dow {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

impl Dow {
    /// Matches a jiff weekday.
    pub fn matches(self, w: Weekday) -> bool {
        matches!(
            (self, w),
            (Self::Mon, Weekday::Monday)
                | (Self::Tue, Weekday::Tuesday)
                | (Self::Wed, Weekday::Wednesday)
                | (Self::Thu, Weekday::Thursday)
                | (Self::Fri, Weekday::Friday)
                | (Self::Sat, Weekday::Saturday)
                | (Self::Sun, Weekday::Sunday)
        )
    }
}

/// Default command template for links.
pub const DEFAULT_OPEN_WITH: &str = "xdg-open {url}";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_config_uses_defaults() {
        let c = Config::from_toml("").unwrap();
        assert_eq!(c.sync.active_min, 2);
        assert!(c.lock.titles);
        assert!(c.ranking.learn);
        assert_eq!(c.review.day, Dow::Sun);
        assert_eq!(c.accounts, []);
    }

    #[test]
    fn full_config_parses() {
        let c = Config::from_toml(
            r##"
[lock]
titles = false
night_start = "22:30"
night_end = "06:30"
hidden_projects = ["Health"]

[routine]
labels = ["routine"]
calendars = ["Habits"]

[ranking]
learn = false

[[ranking.contexts]]
name = "work hours"
days = ["mon", "tue"]
start = "09:00"
end = "17:00"
projects = ["Work"]

[[accounts]]
id = "todoist"
kind = "todoist"
name = "Todoist"

[[accounts]]
id = "ics-family"
kind = "ics"
name = "Family"
calendar_color = "#87b188"
lock_hidden = true
email = "someone@example.com"
"##,
        )
        .unwrap();
        assert_eq!(c.accounts.len(), 2);
        assert_eq!(c.ranking.contexts[0].days.len(), 2);
        assert!(!c.ranking.learn);
        assert!(c.account("ics-family").unwrap().lock_hidden);
    }

    #[test]
    fn a_summary_never_repeats_a_value() {
        // Someone may paste a secret into the wrong place.
        let secret = "https://calendar.example/private-abc123/basic.ics";
        for (config, says) in [
            (
                format!("[lock]\ntitles = \"{secret}\"\n"),
                "line 2: invalid type",
            ),
            (format!("[lock]\nnight_start = \"{secret}\"\n"), "line 2: "),
            (
                format!("[review]\nday = \"{secret}\"\n"),
                "line 2: unknown value",
            ),
            (
                format!("[[accounts]]\nid = \"a\"\nname = \"A\"\nkind = \"{secret}\"\n"),
                "line 4: unknown value",
            ),
            (
                format!("[lock]\nurl = \"{secret}\"\n"),
                "line 2: unknown field `url`",
            ),
            (format!("[lock]\ntitles = {secret}\n"), "line 2: "),
            // As a key, by mistake.
            (
                format!("[lock]\n\"{secret}\" = 1\n"),
                "line 2: unknown field",
            ),
        ] {
            let e = Config::from_toml(&config).unwrap_err().summary(&config);
            assert!(e.starts_with(says), "{e}");
            assert!(!e.contains("example") && !e.contains("abc123"), "{e}");
        }
    }

    #[test]
    fn nudges_are_opt_in() {
        assert!(!Config::from_toml("").unwrap().nudges.any());
        // Setting a time does not turn anything on.
        let c = Config::from_toml("[nudges]\nsummary_at = \"20:30\"\nheads_up_min = 5\n").unwrap();
        assert!(!c.nudges.any());
        assert_eq!(c.nudges.summary_at.to_string(), "20:30");
        assert_eq!(c.nudges.briefing_from.to_string(), "05:00");
        let c = Config::from_toml("[nudges]\ndrift = true\n").unwrap();
        assert!(c.nudges.any() && c.nudges.drift && !c.nudges.heads_up);
    }

    #[test]
    fn only_own_calendars_show_on_the_lock_screen_by_default() {
        let c = Config::from_toml(
            r#"
[[accounts]]
id = "cloud"
kind = "caldav"
name = "Cloud"
url = "https://dav.example.com/"
username = "someone"

[[accounts.calendars]]
id = "team"
lock_hidden = false

[[accounts.calendars]]
id = "diary"
lock_hidden = true
"#,
        )
        .unwrap();
        let mut a = c.accounts[0].clone();
        let cal = |id: &str, own| {
            Some(CalendarRef {
                id: id.to_owned(),
                own,
            })
        };
        assert!(!a.hides_on_lock(cal("personal", true).as_ref()));
        assert!(a.hides_on_lock(cal("shared", false).as_ref()));
        assert!(!a.hides_on_lock(cal("team", false).as_ref()));
        assert!(a.hides_on_lock(cal("diary", true).as_ref()));
        assert!(a.hides_on_lock(None), "unknown calendar");
        a.lock_hidden = true;
        assert!(a.hides_on_lock(cal("team", false).as_ref()));
        a.kind = AccountKind::Ics;
        a.lock_hidden = false;
        assert!(!a.hides_on_lock(None));
    }

    #[test]
    fn unknown_key_is_rejected() {
        let text = "[lock]\nheadings = true\n";
        let e = Config::from_toml(text).unwrap_err();
        assert_eq!(e.summary(text), "line 2: unknown field `headings`");
        let text = "[lock]\ntitles = \"https://example.com/private.ics\"\n";
        let e = Config::from_toml(text).unwrap_err();
        assert_eq!(e.summary(text), "line 2: invalid type: string");
    }
}
