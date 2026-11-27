//! `HH:MM` wall-clock times as used in the contract and the config.

use std::fmt;
use std::str::FromStr;

use jiff::civil::Time;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A wall-clock time with minute precision, written `"HH:MM"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClockTime(pub Time);

/// Error for a string that is not `HH:MM`.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("invalid time {0:?}, expected HH:MM")]
pub struct ClockTimeError(pub String);

impl ClockTime {
    /// Build from hour and minute.
    ///
    /// # Errors
    /// Fails when the hour or minute is out of range.
    pub fn new(hour: i8, minute: i8) -> Result<Self, ClockTimeError> {
        Time::new(hour, minute, 0, 0)
            .map(Self)
            .map_err(|_| ClockTimeError(format!("{hour}:{minute}")))
    }

    /// The inner civil time.
    pub fn time(self) -> Time {
        self.0
    }
}

impl fmt::Display for ClockTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}", self.0.hour(), self.0.minute())
    }
}

impl FromStr for ClockTime {
    type Err = ClockTimeError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let err = || ClockTimeError(s.to_owned());
        let (h, m) = s.trim().split_once(':').ok_or_else(err)?;
        if h.is_empty() || h.len() > 2 || m.len() != 2 {
            return Err(err());
        }
        let h: i8 = h.parse().map_err(|_| err())?;
        let m: i8 = m.parse().map_err(|_| err())?;
        Time::new(h, m, 0, 0).map(Self).map_err(|_| err())
    }
}

impl Serialize for ClockTime {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for ClockTime {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

/// `ts + d`, saturating at jiff's range. Event and task times come from
/// untrusted feeds, and the `+` operator panics on overflow.
pub fn plus(ts: jiff::Timestamp, d: jiff::SignedDuration) -> jiff::Timestamp {
    ts.saturating_add(d).unwrap_or(ts)
}

/// `ts - d`, saturating at jiff's range.
pub fn minus(ts: jiff::Timestamp, d: jiff::SignedDuration) -> jiff::Timestamp {
    ts.saturating_sub(d).unwrap_or(ts)
}

/// Format a civil time as `HH:MM`.
pub fn hhmm(t: Time) -> String {
    ClockTime(t).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_formats_round_trip() {
        let t: ClockTime = "06:45".parse().unwrap();
        assert_eq!(t.to_string(), "06:45");
    }

    #[test]
    fn accepts_single_digit_hour() {
        assert_eq!("7:05".parse::<ClockTime>().unwrap().to_string(), "07:05");
    }

    #[test]
    fn rejects_out_of_range() {
        assert!("24:00".parse::<ClockTime>().is_err());
        assert!("12:60".parse::<ClockTime>().is_err());
        assert!("noon".parse::<ClockTime>().is_err());
        assert!("12:5".parse::<ClockTime>().is_err());
    }

    #[test]
    fn saturating_helpers_never_panic_at_the_edges() {
        let d = jiff::SignedDuration::from_hours(1);
        assert_eq!(minus(jiff::Timestamp::MIN, d), jiff::Timestamp::MIN);
        assert_eq!(plus(jiff::Timestamp::MAX, d), jiff::Timestamp::MAX);
    }

    proptest::proptest! {
        #[test]
        fn any_valid_time_round_trips(h in 0i8..24, m in 0i8..60) {
            let t = ClockTime::new(h, m).unwrap();
            proptest::prop_assert_eq!(t.to_string().parse::<ClockTime>().unwrap(), t);
        }
    }
}
