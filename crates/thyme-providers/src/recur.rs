//! RFC 5545 recurrence rules (`RRULE`) on `jiff`.
//!
//! This covers what calendar feeds use: every frequency from `HOURLY` to
//! `YEARLY` and every rule part of RFC 5545. [`Rule::parse`] refuses
//! `MINUTELY`, `SECONDLY` and extensions such as `RSCALE`, and the caller
//! keeps one occurrence.
//!
//! Rules expand in local wall time and each result is then placed in the
//! series' zone, so a 09:00 series stays at 09:00 across DST. A time inside a
//! DST gap moves forward by the gap, and an ambiguous time is its first
//! occurrence (RFC 5545 §3.3.5).
//!
//! `HOURLY` counts wall-clock hours too, so every 8 hours from 06:00 is
//! 06:00, 14:00 and 22:00 all year. When the clocks go forward, an hour that
//! doesn't exist falls on the next one and shows once. When they go back,
//! the repeated hour shows once.
//!
//! Rules are untrusted. Work is counted in [`Budget`] steps, one per day (or
//! hour, for `HOURLY`) looked at, so a rule that never matches still ends.

use jiff::civil::{Date, DateTime, Time, Weekday};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};

/// Most steps one series may use: about 270 years of days or 11 of hours.
/// Only a rule with `COUNT` has to walk from its start.
const MAX_STEPS_PER_SERIES: u32 = 100_000;
/// Most times per day from `BYHOUR` × `BYMINUTE` × `BYSECOND`, or per hour
/// for `HOURLY`.
const MAX_TIMES: usize = 48;

/// Steps left for a whole feed.
#[derive(Debug)]
pub(crate) struct Budget(u32);

impl Budget {
    pub(crate) fn new(steps: u32) -> Self {
        Self(steps)
    }
}

/// Why a rule was refused. Never holds feed text, so it is safe to log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum RuleError {
    #[error("malformed rule part")]
    Malformed,
    #[error("{0} is out of range")]
    Range(&'static str),
    #[error("unsupported frequency")]
    Frequency,
    #[error("unsupported or repeated rule part")]
    Part,
    #[error("{0} is not allowed with this frequency")]
    NotWithFrequency(&'static str),
    #[error("too many times per day or hour")]
    TooManyTimes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Freq {
    Hourly,
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

/// `UNTIL` as written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Until {
    Date(Date),
    Local(DateTime),
    Utc(DateTime),
}

impl Until {
    fn date(self) -> Date {
        match self {
            Self::Date(d) => d,
            Self::Local(at) | Self::Utc(at) => at.date(),
        }
    }
}

/// The start of a series, as wall time.
#[derive(Debug, Clone)]
pub(crate) struct Series {
    /// `DTSTART` as written, midnight for all-day series.
    pub start: DateTime,
    /// Zone of `DTSTART`, UTC for all-day series.
    pub zone: TimeZone,
    /// Whether `DTSTART` is a date.
    pub all_day: bool,
}

impl Series {
    fn resolve(&self, at: DateTime) -> Option<Timestamp> {
        let z = at.to_zoned_datetime(self.zone.clone()).ok()?;
        Some(z.timestamp())
    }
}

/// Occurrences found by [`Rule::expand`].
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Expansion {
    /// Starts, in order.
    pub times: Vec<Timestamp>,
    /// A step limit stopped the search early.
    pub exhausted: bool,
}

/// Bits for signed positions: bit `n` for `n`, counted from the start or end.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Positions {
    from_start: u64,
    from_end: u64,
}

impl Positions {
    /// `n` must be in `-63..=63`.
    fn insert(&mut self, n: i16) {
        let bit = 1 << n.unsigned_abs();
        if n > 0 {
            self.from_start |= bit;
        } else {
            self.from_end |= bit;
        }
    }

    fn is_empty(self) -> bool {
        self.from_start | self.from_end == 0
    }

    /// Whether the item `before` places after the first and `after` places
    /// before the last is selected.
    fn contains(self, before: i16, after: i16) -> bool {
        (self.from_start >> (before + 1)) & 1 == 1 || (self.from_end >> (after + 1)) & 1 == 1
    }
}

/// A parsed `RRULE`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Rule {
    freq: Freq,
    interval: u32,
    count: Option<u32>,
    until: Option<Until>,
    week_start: Weekday,
    /// Bit `n` for month `n`; zero for any.
    months: u16,
    month_days: Positions,
    /// Days of the year, sorted; negative from the end.
    year_days: Vec<i16>,
    /// Week numbers, for weeks that start on `week_start`.
    weeks: Positions,
    /// Weekdays without an ordinal, bit 0 for Monday.
    weekdays: u8,
    /// Weekdays with an ordinal (`2MO`, `-1FR`), Monday first.
    nth_weekdays: [Positions; 7],
    hours: Vec<i8>,
    minutes: Vec<i8>,
    seconds: Vec<i8>,
    set_pos: Vec<i16>,
}

fn weekday_index(w: Weekday) -> usize {
    usize::from(w.to_monday_zero_offset().unsigned_abs())
}

fn parse_weekday(s: &str) -> Result<Weekday, RuleError> {
    Ok(match s {
        "MO" => Weekday::Monday,
        "TU" => Weekday::Tuesday,
        "WE" => Weekday::Wednesday,
        "TH" => Weekday::Thursday,
        "FR" => Weekday::Friday,
        "SA" => Weekday::Saturday,
        "SU" => Weekday::Sunday,
        _ => return Err(RuleError::Malformed),
    })
}

/// Parse a list of numbers within `min..=max`, sorted without repeats. Zero
/// is refused when negative numbers are allowed (positions count from one).
fn numbers(v: &str, name: &'static str, min: i16, max: i16) -> Result<Vec<i16>, RuleError> {
    let mut out = Vec::new();
    for item in v.split(',') {
        let n: i16 = item.trim().parse().map_err(|_| RuleError::Malformed)?;
        if n < min || n > max || (min < 0 && n == 0) {
            return Err(RuleError::Range(name));
        }
        out.push(n);
    }
    out.sort_unstable();
    out.dedup();
    Ok(out)
}

fn clock_numbers(v: &str, name: &'static str, max: i8) -> Result<Vec<i8>, RuleError> {
    Ok(numbers(v, name, 0, i16::from(max))?
        .into_iter()
        .filter_map(|n| i8::try_from(n).ok())
        .collect())
}

fn parse_until(v: &str) -> Result<Until, RuleError> {
    let bad = |_| RuleError::Malformed;
    if v.len() == 8 {
        return Date::strptime("%Y%m%d", v).map(Until::Date).map_err(bad);
    }
    let (body, utc) = v.strip_suffix('Z').map_or((v, false), |b| (b, true));
    let at = DateTime::strptime("%Y%m%dT%H%M%S", body).map_err(bad)?;
    Ok(if utc {
        Until::Utc(at)
    } else {
        Until::Local(at)
    })
}

impl Rule {
    /// Parse the value of an `RRULE` property.
    pub(crate) fn parse(text: &str) -> Result<Self, RuleError> {
        let mut rule = Self {
            freq: Freq::Daily,
            interval: 1,
            count: None,
            until: None,
            week_start: Weekday::Monday,
            months: 0,
            month_days: Positions::default(),
            year_days: Vec::new(),
            weeks: Positions::default(),
            weekdays: 0,
            nth_weekdays: [Positions::default(); 7],
            hours: Vec::new(),
            minutes: Vec::new(),
            seconds: Vec::new(),
            set_pos: Vec::new(),
        };
        let mut seen: Vec<String> = Vec::new();
        for part in text.split(';').map(str::trim).filter(|p| !p.is_empty()) {
            let (key, value) = part.split_once('=').ok_or(RuleError::Malformed)?;
            let key = key.trim().to_ascii_uppercase();
            let value = value.trim().to_ascii_uppercase();
            if seen.contains(&key) {
                return Err(RuleError::Part);
            }
            rule.set_part(&key, &value)?;
            seen.push(key);
        }
        if !seen.iter().any(|k| k == "FREQ") {
            return Err(RuleError::Malformed);
        }
        rule.check()?;
        Ok(rule)
    }

    fn set_part(&mut self, key: &str, v: &str) -> Result<(), RuleError> {
        let positive = |name| match v.parse::<u32>() {
            Ok(0) => Err(RuleError::Range(name)),
            Ok(n) => Ok(n),
            Err(_) => Err(RuleError::Malformed),
        };
        match key {
            "FREQ" => {
                self.freq = match v {
                    "HOURLY" => Freq::Hourly,
                    "DAILY" => Freq::Daily,
                    "WEEKLY" => Freq::Weekly,
                    "MONTHLY" => Freq::Monthly,
                    "YEARLY" => Freq::Yearly,
                    _ => return Err(RuleError::Frequency),
                }
            }
            "INTERVAL" => self.interval = positive("INTERVAL")?,
            "COUNT" => self.count = Some(positive("COUNT")?),
            "UNTIL" => self.until = Some(parse_until(v)?),
            "WKST" => self.week_start = parse_weekday(v)?,
            "BYMONTH" => {
                for n in numbers(v, "BYMONTH", 1, 12)? {
                    self.months |= 1 << n;
                }
            }
            "BYMONTHDAY" => {
                for n in numbers(v, "BYMONTHDAY", -31, 31)? {
                    self.month_days.insert(n);
                }
            }
            "BYYEARDAY" => self.year_days = numbers(v, "BYYEARDAY", -366, 366)?,
            "BYWEEKNO" => {
                for n in numbers(v, "BYWEEKNO", -53, 53)? {
                    self.weeks.insert(n);
                }
            }
            "BYDAY" => self.set_by_day(v)?,
            "BYHOUR" => self.hours = clock_numbers(v, "BYHOUR", 23)?,
            "BYMINUTE" => self.minutes = clock_numbers(v, "BYMINUTE", 59)?,
            "BYSECOND" => self.seconds = clock_numbers(v, "BYSECOND", 59)?,
            "BYSETPOS" => self.set_pos = numbers(v, "BYSETPOS", -366, 366)?,
            _ => return Err(RuleError::Part),
        }
        Ok(())
    }

    fn set_by_day(&mut self, v: &str) -> Result<(), RuleError> {
        for item in v.split(',').map(str::trim) {
            let split = item.len().checked_sub(2).ok_or(RuleError::Malformed)?;
            let (ordinal, day) = item.split_at_checked(split).ok_or(RuleError::Malformed)?;
            let day = weekday_index(parse_weekday(day)?);
            if ordinal.is_empty() {
                self.weekdays |= 1 << day;
                continue;
            }
            let n: i16 = ordinal.parse().map_err(|_| RuleError::Malformed)?;
            if n == 0 || n.abs() > 53 {
                return Err(RuleError::Range("BYDAY"));
            }
            self.nth_weekdays[day].insert(n);
        }
        Ok(())
    }

    fn check(&self) -> Result<(), RuleError> {
        let has_nth = self.nth_weekdays.iter().any(|p| !p.is_empty());
        if has_nth && !matches!(self.freq, Freq::Monthly | Freq::Yearly) {
            return Err(RuleError::NotWithFrequency("an ordinal BYDAY"));
        }
        if has_nth && !self.weeks.is_empty() {
            return Err(RuleError::NotWithFrequency(
                "an ordinal BYDAY with BYWEEKNO",
            ));
        }
        if !self.weeks.is_empty() && self.freq != Freq::Yearly {
            return Err(RuleError::NotWithFrequency("BYWEEKNO"));
        }
        if !self.year_days.is_empty() && !matches!(self.freq, Freq::Hourly | Freq::Yearly) {
            return Err(RuleError::NotWithFrequency("BYYEARDAY"));
        }
        if self.freq == Freq::Weekly && !self.month_days.is_empty() {
            return Err(RuleError::NotWithFrequency("BYMONTHDAY"));
        }
        // An hourly rule only filters by BYHOUR.
        let hours = match self.freq {
            Freq::Hourly => 1,
            _ => self.hours.len().max(1),
        };
        let times = hours * self.minutes.len().max(1) * self.seconds.len().max(1);
        if times > MAX_TIMES {
            return Err(RuleError::TooManyTimes);
        }
        Ok(())
    }

    /// Refuse a rule that doesn't fit its start: a date has no hours.
    pub(crate) fn for_start(self, series: &Series) -> Result<Self, RuleError> {
        if series.all_day && self.freq == Freq::Hourly {
            return Err(RuleError::NotWithFrequency("an all-day start"));
        }
        Ok(self)
    }

    /// Whether `UNTIL` is before the start, which leaves an empty series.
    pub(crate) fn ends_before(&self, series: &Series) -> bool {
        match (self.until_instant(series), series.resolve(series.start)) {
            (Some(until), Some(start)) => until < start,
            _ => false,
        }
    }

    /// The last moment `UNTIL` allows. A date-only value covers that whole
    /// day in the series' zone; a floating one is read in that zone. An
    /// all-day series uses only the date.
    fn until_instant(&self, series: &Series) -> Option<Timestamp> {
        let until = self.until?;
        let at = match until {
            _ if series.all_day => until.date().at(0, 0, 0, 0),
            Until::Date(d) => d.at(23, 59, 59, 0),
            Until::Local(at) => at,
            Until::Utc(at) => {
                let z = at.to_zoned_datetime(TimeZone::UTC).ok()?;
                return Some(z.timestamp());
            }
        };
        series.resolve(at)
    }

    /// Fill the parts a rule leaves to `DTSTART` (RFC 5545 §3.3.10): the
    /// weekday, the day of the month and the month.
    fn with_defaults(&self, start: Date) -> Self {
        let mut rule = self.clone();
        let has_day = self.weekdays != 0
            || !self.month_days.is_empty()
            || !self.year_days.is_empty()
            || self.nth_weekdays.iter().any(|p| !p.is_empty());
        if has_day {
            return rule;
        }
        match self.freq {
            Freq::Hourly | Freq::Daily => {}
            Freq::Yearly if !self.weeks.is_empty() => {
                rule.weekdays = 1 << weekday_index(start.weekday());
            }
            Freq::Weekly => rule.weekdays = 1 << weekday_index(start.weekday()),
            Freq::Monthly => rule.month_days.insert(i16::from(start.day())),
            Freq::Yearly => {
                rule.month_days.insert(i16::from(start.day()));
                if rule.months == 0 {
                    rule.months = 1 << start.month();
                }
            }
        }
        rule
    }

    /// The wall times of one day, in order, or of one `hour` of it.
    fn times(&self, series: &Series, hour: Option<i8>) -> Vec<Time> {
        let start = series.start.time();
        if series.all_day {
            return vec![start];
        }
        let or = |list: &[i8], default| match list {
            [] => vec![default],
            _ => list.to_vec(),
        };
        let hours = match hour {
            None => or(&self.hours, start.hour()),
            Some(h) if self.hours.is_empty() || self.hours.contains(&h) => vec![h],
            Some(_) => Vec::new(),
        };
        let mut out = Vec::new();
        for &h in &hours {
            for &m in &or(&self.minutes, start.minute()) {
                for &s in &or(&self.seconds, start.second()) {
                    out.extend(Time::new(h, m, s, 0));
                }
            }
        }
        out
    }

    fn month_matches(&self, d: Date) -> bool {
        self.months == 0 || (self.months >> d.month()) & 1 == 1
    }

    fn week_matches(&self, d: Date) -> bool {
        if self.weeks.is_empty() {
            return true;
        }
        // Week 1 is the first with at least four days in the year, so a week
        // belongs to the year of its fourth day.
        let fourth = self.week_of(d).saturating_add(3.days());
        let n = fourth.day_of_year();
        self.weeks
            .contains((n - 1) / 7, (fourth.days_in_year() - n) / 7)
    }

    /// Whether `d`, in a matching month, meets every other day part.
    fn day_matches(&self, d: Date) -> bool {
        let before = i16::from(d.day()) - 1;
        let after = i16::from(d.days_in_month()) - i16::from(d.day());
        if !self.month_days.is_empty() && !self.month_days.contains(before, after) {
            return false;
        }
        if !self.year_days.is_empty() {
            let n = d.day_of_year();
            let from_end = n - d.days_in_year() - 1;
            if ![n, from_end]
                .iter()
                .any(|n| self.year_days.binary_search(n).is_ok())
            {
                return false;
            }
        }
        if !self.week_matches(d) {
            return false;
        }
        let day = weekday_index(d.weekday());
        if (self.weekdays >> day) & 1 == 1 {
            return true;
        }
        let nth = self.nth_weekdays[day];
        if nth.is_empty() {
            return self.weekdays == 0 && self.nth_weekdays.iter().all(|p| p.is_empty());
        }
        // An ordinal counts within the month, or within the year for a yearly
        // rule without BYMONTH.
        let (before, after) = if self.freq == Freq::Yearly && self.months == 0 {
            let n = d.day_of_year();
            (n - 1, d.days_in_year() - n)
        } else {
            (before, after)
        };
        nth.contains(before / 7, after / 7)
    }

    /// First and last day of the `k`th interval after the one holding
    /// `start`. `None` past the end of the calendar.
    fn period(&self, start: Date, k: u32) -> Option<(Date, Date)> {
        let n = i64::from(k).checked_mul(i64::from(self.interval))?;
        match self.freq {
            // One hour: see `hour_period`.
            Freq::Hourly => None,
            Freq::Daily => {
                let d = start.checked_add(1.day().checked_mul(n).ok()?).ok()?;
                Some((d, d))
            }
            Freq::Weekly => {
                let first = self
                    .week_of(start)
                    .checked_add(1.week().checked_mul(n).ok()?)
                    .ok()?;
                Some((first, first.saturating_add(6.days())))
            }
            Freq::Monthly => {
                let first = start
                    .first_of_month()
                    .checked_add(1.month().checked_mul(n).ok()?)
                    .ok()?;
                Some((first, first.last_of_month()))
            }
            Freq::Yearly => {
                let first = start
                    .first_of_year()
                    .checked_add(1.year().checked_mul(n).ok()?)
                    .ok()?;
                Some((first, first.last_of_year()))
            }
        }
    }

    /// Day and hour of the `k`th interval of an hourly rule.
    fn hour_period(&self, start: DateTime, k: u32) -> Option<(Date, i8)> {
        let hours = i64::from(k)
            .checked_mul(i64::from(self.interval))?
            .checked_add(i64::from(start.hour()))?;
        let day = start
            .date()
            .checked_add(1.day().checked_mul(hours / 24).ok()?)
            .ok()?;
        Some((day, i8::try_from(hours % 24).ok()?))
    }

    /// First day of the week holding `d`.
    fn week_of(&self, d: Date) -> Date {
        let back = d.weekday().since(self.week_start);
        d.saturating_sub(i64::from(back).days())
    }

    /// The last interval that starts on or before `target`, so a search can
    /// begin there and not at `DTSTART`.
    fn periods_until(&self, start: DateTime, target: Date) -> u32 {
        let (start, hour) = (start.date(), i64::from(start.hour()));
        if target <= start {
            return 0;
        }
        let days = |from: Date| from.duration_until(target).as_hours() / 24;
        let years = i64::from(target.year()) - i64::from(start.year());
        let units = match self.freq {
            Freq::Hourly => days(start) * 24 - hour,
            Freq::Daily => days(start),
            Freq::Weekly => days(self.week_of(start)) / 7,
            Freq::Monthly => years * 12 + i64::from(target.month()) - i64::from(start.month()),
            Freq::Yearly => years,
        };
        u32::try_from(units / i64::from(self.interval)).unwrap_or(0)
    }

    /// Occurrences from `lo` to `hi`, both included, at most `max`.
    ///
    /// `DTSTART` counts only when the rule matches it.
    pub(crate) fn expand(
        &self,
        series: &Series,
        lo: Timestamp,
        hi: Timestamp,
        max: usize,
        budget: &mut Budget,
    ) -> Expansion {
        let mut out = Expansion::default();
        let rule = self.with_defaults(series.start.date());
        let start = series.start.date();
        let until = self.until_instant(series);
        // Wall dates that surely cover lo..=hi: DST shifts stay within a day.
        let wall_date = |t: Timestamp| series.zone.to_datetime(t).date();
        let first_day = wall_date(lo).saturating_sub(1.day());
        let last_day = wall_date(until.map_or(hi, |u| u.min(hi))).saturating_add(1.day());

        let mut times = match rule.freq {
            Freq::Hourly => Vec::new(),
            _ => rule.times(series, None),
        };
        let steps = MAX_STEPS_PER_SERIES.min(budget.0);
        let mut left = steps;
        let mut counted = 0u32;
        // COUNT needs every occurrence from the start; other rules can skip.
        let mut k = match self.count {
            Some(_) => 0,
            None => rule.periods_until(series.start, first_day),
        };
        let mut set = Vec::new();
        'search: loop {
            let period = if rule.freq == Freq::Hourly {
                rule.hour_period(series.start, k).map(|(day, hour)| {
                    times = rule.times(series, Some(hour));
                    (day, day)
                })
            } else {
                rule.period(start, k)
            };
            let Some((first, last)) = period else { break };
            if first > last_day {
                break;
            }
            if !rule.collect_period(first, last, &times, &mut set, &mut left) {
                out.exhausted = true;
                break;
            }
            for &at in &set {
                if at < series.start {
                    continue;
                }
                if self.count.is_some_and(|c| counted >= c) || out.times.len() >= max {
                    break 'search;
                }
                if at.date() < first_day {
                    counted += 1;
                    continue;
                }
                let Some(ts) = series.resolve(at) else {
                    continue;
                };
                if until.is_some_and(|u| ts > u) {
                    continue;
                }
                counted += 1;
                if ts >= lo && ts <= hi {
                    out.times.push(ts);
                }
            }
            let Some(next) = k.checked_add(1) else { break };
            k = next;
        }
        // Two wall times can be one moment where the clocks go forward.
        out.times.sort_unstable();
        out.times.dedup();
        budget.0 -= steps - left;
        out
    }

    /// Put one interval's occurrences in `set`, in order, with `BYSETPOS`
    /// applied. Returns `false` when `left` runs out.
    fn collect_period(
        &self,
        first: Date,
        last: Date,
        times: &[Time],
        set: &mut Vec<DateTime>,
        left: &mut u32,
    ) -> bool {
        set.clear();
        let mut spend = |n: usize| {
            let rest = u32::try_from(n).ok().and_then(|n| left.checked_sub(n));
            *left = rest.unwrap_or(0);
            rest.is_some()
        };
        if !spend(self.set_pos.len()) {
            return false;
        }
        let mut day = Some(first);
        while let Some(d) = day.filter(|d| *d <= last) {
            if !spend(1) {
                return false;
            }
            if !self.month_matches(d) {
                day = d.last_of_month().tomorrow().ok();
                continue;
            }
            if self.day_matches(d) {
                if !spend(times.len()) {
                    return false;
                }
                set.extend(times.iter().map(|t| d.to_datetime(*t)));
            }
            day = d.tomorrow().ok();
        }
        if !self.set_pos.is_empty() {
            let mut picked: Vec<usize> = self
                .set_pos
                .iter()
                .filter_map(|&p| {
                    let n = usize::from(p.unsigned_abs());
                    if p > 0 {
                        Some(n - 1)
                    } else {
                        set.len().checked_sub(n)
                    }
                })
                .filter(|&i| i < set.len())
                .collect();
            picked.sort_unstable();
            picked.dedup();
            *set = picked.into_iter().map(|i| set[i]).collect();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    const NY: &str = "America/New_York";

    fn series(zone: &str, start: &str) -> Series {
        Series {
            start: start.parse().unwrap(),
            zone: TimeZone::get(zone).unwrap(),
            all_day: false,
        }
    }

    fn all(rule: &str, series: &Series, max: usize) -> Vec<Timestamp> {
        let found = Rule::parse(rule).unwrap().expand(
            series,
            Timestamp::MIN,
            Timestamp::MAX,
            max,
            &mut Budget::new(u32::MAX),
        );
        assert!(!found.exhausted, "{rule}");
        found.times
    }

    /// First `max` local dates, checking that each is at the start's time.
    fn dates(rule: &str, start: &str, max: usize) -> String {
        let s = series(NY, start);
        let days: Vec<_> = all(rule, &s, max)
            .into_iter()
            .map(|t| {
                let at = s.zone.to_datetime(t);
                assert_eq!(at.time(), s.start.time(), "{rule}");
                at.date().to_string()
            })
            .collect();
        days.join(" ")
    }

    /// Local wall times in `zone`.
    fn walls(rule: &str, zone: &str, start: &str, max: usize) -> Vec<String> {
        let s = series(zone, start);
        all(rule, &s, max)
            .into_iter()
            .map(|t| t.to_zoned_datetime(s.zone.clone()).strftime("%F %H:%M %z"))
            .map(|t| t.to_string())
            .collect()
    }

    #[test]
    fn rfc5545_daily_and_weekly_examples() {
        assert_eq!(
            dates("FREQ=DAILY;INTERVAL=10;COUNT=5", "1997-09-02T09:00", 99),
            "1997-09-02 1997-09-12 1997-09-22 1997-10-02 1997-10-12"
        );
        // Until 24 December 00:00 UTC, so the last one is on the 23rd.
        let s = series(NY, "1997-09-02T09:00");
        let until = all("FREQ=DAILY;UNTIL=19971224T000000Z", &s, 999);
        assert_eq!(until.len(), 113);
        assert_eq!(until[112].to_string(), "1997-12-23T14:00:00Z");
        assert_eq!(
            dates(
                "FREQ=WEEKLY;INTERVAL=2;UNTIL=19971224T000000Z;WKST=SU;BYDAY=MO,WE,FR",
                "1997-09-01T09:00",
                99
            ),
            "1997-09-01 1997-09-03 1997-09-05 1997-09-15 1997-09-17 1997-09-19 1997-09-29 \
             1997-10-01 1997-10-03 1997-10-13 1997-10-15 1997-10-17 1997-10-27 1997-10-29 \
             1997-10-31 1997-11-10 1997-11-12 1997-11-14 1997-11-24 1997-11-26 1997-11-28 \
             1997-12-08 1997-12-10 1997-12-12 1997-12-22"
        );
    }

    #[test]
    fn rfc5545_week_start_changes_the_result() {
        assert_eq!(
            dates(
                "FREQ=WEEKLY;INTERVAL=2;COUNT=4;BYDAY=TU,SU;WKST=MO",
                "1997-08-05T09:00",
                99
            ),
            "1997-08-05 1997-08-10 1997-08-19 1997-08-24"
        );
        assert_eq!(
            dates(
                "FREQ=WEEKLY;INTERVAL=2;COUNT=4;BYDAY=TU,SU;WKST=SU",
                "1997-08-05T09:00",
                99
            ),
            "1997-08-05 1997-08-17 1997-08-19 1997-08-31"
        );
    }

    #[test]
    fn rfc5545_monthly_examples() {
        for (rule, start, max, want) in [
            (
                "FREQ=MONTHLY;COUNT=10;BYDAY=1FR",
                "1997-09-05T09:00",
                99,
                "1997-09-05 1997-10-03 1997-11-07 1997-12-05 1998-01-02 1998-02-06 1998-03-06 \
                 1998-04-03 1998-05-01 1998-06-05",
            ),
            (
                "FREQ=MONTHLY;INTERVAL=2;COUNT=10;BYDAY=1SU,-1SU",
                "1997-09-07T09:00",
                99,
                "1997-09-07 1997-09-28 1997-11-02 1997-11-30 1998-01-04 1998-01-25 1998-03-01 \
                 1998-03-29 1998-05-03 1998-05-31",
            ),
            (
                "FREQ=MONTHLY;COUNT=6;BYDAY=-2MO",
                "1997-09-22T09:00",
                99,
                "1997-09-22 1997-10-20 1997-11-17 1997-12-22 1998-01-19 1998-02-16",
            ),
            (
                "FREQ=MONTHLY;BYMONTHDAY=-3",
                "1997-09-28T09:00",
                6,
                "1997-09-28 1997-10-29 1997-11-28 1997-12-29 1998-01-29 1998-02-26",
            ),
            (
                "FREQ=MONTHLY;COUNT=10;BYMONTHDAY=1,-1",
                "1997-09-30T09:00",
                99,
                "1997-09-30 1997-10-01 1997-10-31 1997-11-01 1997-11-30 1997-12-01 1997-12-31 \
                 1998-01-01 1998-01-31 1998-02-01",
            ),
            (
                "FREQ=MONTHLY;INTERVAL=18;COUNT=10;BYMONTHDAY=10,11,12,13,14,15",
                "1997-09-10T09:00",
                99,
                "1997-09-10 1997-09-11 1997-09-12 1997-09-13 1997-09-14 1997-09-15 1999-03-10 \
                 1999-03-11 1999-03-12 1999-03-13",
            ),
            // Friday the 13th. DTSTART doesn't match, so it isn't listed.
            (
                "FREQ=MONTHLY;BYDAY=FR;BYMONTHDAY=13",
                "1997-09-02T09:00",
                5,
                "1998-02-13 1998-03-13 1998-11-13 1999-08-13 2000-10-13",
            ),
            (
                "FREQ=MONTHLY;COUNT=3;BYDAY=TU,WE,TH;BYSETPOS=3",
                "1997-09-04T09:00",
                99,
                "1997-09-04 1997-10-07 1997-11-06",
            ),
            (
                "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-2",
                "1997-09-29T09:00",
                7,
                "1997-09-29 1997-10-30 1997-11-27 1997-12-30 1998-01-29 1998-02-26 1998-03-30",
            ),
            // 30 February is skipped, not moved.
            (
                "FREQ=MONTHLY;BYMONTHDAY=15,30;COUNT=5",
                "2007-01-15T09:00",
                99,
                "2007-01-15 2007-01-30 2007-02-15 2007-03-15 2007-03-30",
            ),
        ] {
            assert_eq!(dates(rule, start, max), want, "{rule}");
        }
    }

    #[test]
    fn rfc5545_yearly_examples() {
        for (rule, start, max, want) in [
            (
                "FREQ=YEARLY;INTERVAL=2;COUNT=10;BYMONTH=1,2,3",
                "1997-03-10T09:00",
                99,
                "1997-03-10 1999-01-10 1999-02-10 1999-03-10 2001-01-10 2001-02-10 2001-03-10 \
                 2003-01-10 2003-02-10 2003-03-10",
            ),
            (
                "FREQ=YEARLY;BYDAY=20MO",
                "1997-05-19T09:00",
                3,
                "1997-05-19 1998-05-18 1999-05-17",
            ),
            (
                "FREQ=YEARLY;BYMONTH=3;BYDAY=TH",
                "1997-03-13T09:00",
                7,
                "1997-03-13 1997-03-20 1997-03-27 1998-03-05 1998-03-12 1998-03-19 1998-03-26",
            ),
            (
                "FREQ=YEARLY;INTERVAL=4;BYMONTH=11;BYDAY=TU;BYMONTHDAY=2,3,4,5,6,7,8",
                "1996-11-05T09:00",
                3,
                "1996-11-05 2000-11-07 2004-11-02",
            ),
        ] {
            assert_eq!(dates(rule, start, max), want, "{rule}");
        }
    }

    #[test]
    fn missing_days_are_skipped() {
        assert_eq!(
            dates("FREQ=MONTHLY", "2026-01-31T09:00", 4),
            "2026-01-31 2026-03-31 2026-05-31 2026-07-31"
        );
        assert_eq!(
            dates("FREQ=YEARLY", "2096-02-29T09:00", 3),
            "2096-02-29 2104-02-29 2108-02-29"
        );
    }

    #[test]
    fn plain_and_ordinal_days_add_up() {
        // rrule and python-dateutil keep only days that match both kinds.
        assert_eq!(
            dates("FREQ=MONTHLY;BYDAY=1MO,FR", "2026-06-01T09:00", 6),
            "2026-06-01 2026-06-05 2026-06-12 2026-06-19 2026-06-26 2026-07-03"
        );
        // rrule refuses -5.
        assert_eq!(
            dates("FREQ=MONTHLY;BYDAY=-5FR", "2026-01-02T09:00", 3),
            "2026-01-02 2026-05-01 2026-07-03"
        );
    }

    #[test]
    fn set_positions_count_from_the_whole_first_week() {
        // DTSTART is a Wednesday; Monday of that week is position 1, so the
        // first match is the next week. rrule counted from DTSTART.
        assert_eq!(
            dates(
                "FREQ=WEEKLY;INTERVAL=4;BYDAY=MO,WE;BYSETPOS=1",
                "2023-09-20T08:30",
                2
            ),
            "2023-10-16 2023-11-13"
        );
    }

    #[test]
    fn several_times_a_day() {
        assert_eq!(
            walls(
                "FREQ=DAILY;BYHOUR=9,17;BYMINUTE=0,30",
                "UTC",
                "2026-01-01T17:00",
                4
            ),
            [
                "2026-01-01 17:00 +0000",
                "2026-01-01 17:30 +0000",
                "2026-01-02 09:00 +0000",
                "2026-01-02 09:30 +0000"
            ]
        );
    }

    #[test]
    fn rfc5545_year_day_and_week_number_examples() {
        assert_eq!(
            dates(
                "FREQ=YEARLY;INTERVAL=3;COUNT=10;BYYEARDAY=1,100,200",
                "1997-01-01T09:00",
                99
            ),
            "1997-01-01 1997-04-10 1997-07-19 2000-01-01 2000-04-09 2000-07-18 2003-01-01 \
             2003-04-10 2003-07-19 2006-01-01"
        );
        assert_eq!(
            dates("FREQ=YEARLY;BYWEEKNO=20;BYDAY=MO", "1997-05-12T09:00", 3),
            "1997-05-12 1998-05-11 1999-05-17"
        );
        // Counted from the end, across a leap year.
        assert_eq!(
            dates("FREQ=YEARLY;BYYEARDAY=-307", "2027-02-28T09:00", 3),
            "2027-02-28 2028-02-29 2029-02-28"
        );
    }

    #[test]
    fn week_numbers_cross_the_new_year() {
        // Week 1 of 2026 starts on 29 December 2025; 2026 has 53 weeks.
        assert_eq!(
            dates("FREQ=YEARLY;BYWEEKNO=1;BYDAY=MO,FR", "2025-12-01T09:00", 4),
            "2025-12-29 2026-01-02 2027-01-04 2027-01-08"
        );
        for week in ["53", "-1"] {
            let rule = format!("FREQ=YEARLY;BYWEEKNO={week};BYDAY=MO,FR");
            assert_eq!(
                dates(&rule, "2026-12-01T09:00", 2),
                "2026-12-28 2027-01-01",
                "{rule}"
            );
        }
        // WKST moves the weeks: from Sunday, 2027 starts its week 1 on 3
        // January, and 1 January 2026 is in a week 53.
        assert_eq!(
            dates(
                "FREQ=YEARLY;BYWEEKNO=1;BYDAY=SU;WKST=SU",
                "2026-01-01T09:00",
                2
            ),
            "2026-01-04 2027-01-03"
        );
    }

    #[test]
    fn week_numbers_match_the_iso_calendar() {
        let rules: Vec<_> = (1..=53)
            .map(|n| {
                let from_end = Rule::parse(&format!("FREQ=YEARLY;BYWEEKNO=-{n}")).unwrap();
                (
                    Rule::parse(&format!("FREQ=YEARLY;BYWEEKNO={n}")).unwrap(),
                    from_end,
                )
            })
            .collect();
        let mut day = jiff::civil::date(2019, 12, 1);
        while day.year() < 2034 {
            let iso = day.iso_week_date();
            let last = jiff::civil::date(iso.year(), 12, 28).iso_week_date().week();
            for (n, (rule, from_end)) in (1i8..).zip(&rules) {
                assert_eq!(rule.week_matches(day), iso.week() == n, "{day} {n}");
                assert_eq!(
                    from_end.week_matches(day),
                    last + 1 - iso.week() == n,
                    "{day} -{n}"
                );
            }
            day = day.tomorrow().unwrap();
        }
    }

    #[test]
    fn a_week_number_alone_uses_the_weekday_of_the_start() {
        // rrule and python-dateutil gave all seven days of the week.
        assert_eq!(
            dates("FREQ=YEARLY;BYWEEKNO=20", "2026-05-13T09:00", 3),
            "2026-05-13 2027-05-19 2028-05-17"
        );
    }

    #[test]
    fn hourly_rules() {
        // RFC 5545: every 3 hours from 9 AM to 5 PM on a day.
        assert_eq!(
            walls(
                "FREQ=HOURLY;INTERVAL=3;UNTIL=19970902T210000Z",
                NY,
                "1997-09-02T09:00",
                9
            ),
            [
                "1997-09-02 09:00 -0400",
                "1997-09-02 12:00 -0400",
                "1997-09-02 15:00 -0400"
            ]
        );
        assert_eq!(
            walls(
                "FREQ=HOURLY;INTERVAL=8;BYDAY=MO",
                "UTC",
                "2026-06-07T22:15",
                4
            ),
            [
                "2026-06-08 06:15 +0000",
                "2026-06-08 14:15 +0000",
                "2026-06-08 22:15 +0000",
                "2026-06-15 06:15 +0000"
            ]
        );
        assert_eq!(
            walls(
                "FREQ=HOURLY;BYHOUR=9,10;BYMINUTE=0,30;BYSETPOS=-1",
                "UTC",
                "2026-06-07T09:00",
                3
            ),
            [
                "2026-06-07 09:30 +0000",
                "2026-06-07 10:30 +0000",
                "2026-06-08 09:30 +0000"
            ]
        );
    }

    #[test]
    fn hourly_rules_keep_wall_hours_when_the_clocks_change() {
        // Every 8 hours stays at 06:00, 14:00 and 22:00.
        assert_eq!(
            walls("FREQ=HOURLY;INTERVAL=8", NY, "2026-03-07T22:00", 3),
            [
                "2026-03-07 22:00 -0500",
                "2026-03-08 06:00 -0400",
                "2026-03-08 14:00 -0400"
            ]
        );
        assert_eq!(
            walls("FREQ=HOURLY;INTERVAL=8", NY, "2026-10-31T22:00", 3),
            [
                "2026-10-31 22:00 -0400",
                "2026-11-01 06:00 -0500",
                "2026-11-01 14:00 -0500"
            ]
        );
        // Forward: 02:00 is 03:00, which shows once but uses up two of COUNT.
        assert_eq!(
            walls("FREQ=HOURLY;COUNT=5", NY, "2026-03-08T00:00", 9),
            [
                "2026-03-08 00:00 -0500",
                "2026-03-08 01:00 -0500",
                "2026-03-08 03:00 -0400",
                "2026-03-08 04:00 -0400"
            ]
        );
        // A dose at 02:00 is not lost.
        assert_eq!(
            walls("FREQ=HOURLY;INTERVAL=8", NY, "2026-03-07T18:00", 3),
            [
                "2026-03-07 18:00 -0500",
                "2026-03-08 03:00 -0400",
                "2026-03-08 10:00 -0400"
            ]
        );
        // Back: 01:00 happens twice and shows the first time.
        assert_eq!(
            walls("FREQ=HOURLY", NY, "2026-11-01T00:00", 3),
            [
                "2026-11-01 00:00 -0400",
                "2026-11-01 01:00 -0400",
                "2026-11-01 02:00 -0500"
            ]
        );
    }

    #[test]
    fn keeps_the_local_hour_across_dst() {
        assert_eq!(
            walls("FREQ=WEEKLY", "Europe/London", "2026-10-18T09:00", 3),
            [
                "2026-10-18 09:00 +0100",
                "2026-10-25 09:00 +0000",
                "2026-11-01 09:00 +0000"
            ]
        );
    }

    #[test]
    fn a_time_in_a_dst_gap_moves_forward_and_still_counts() {
        assert_eq!(
            walls("FREQ=DAILY;COUNT=3", NY, "2026-03-07T02:30", 9),
            [
                "2026-03-07 02:30 -0500",
                "2026-03-08 03:30 -0400",
                "2026-03-09 02:30 -0400"
            ]
        );
        // Midnight does not exist on this day; rrule dropped it.
        assert_eq!(
            walls(
                "FREQ=DAILY;COUNT=2",
                "America/Santiago",
                "2024-09-07T00:00",
                9
            ),
            ["2024-09-07 00:00 -0400", "2024-09-08 01:00 -0300"]
        );
    }

    #[test]
    fn a_start_in_a_dst_gap_or_overlap_keeps_its_wall_time() {
        assert_eq!(
            walls("FREQ=DAILY", NY, "2026-03-08T02:30", 2),
            ["2026-03-08 03:30 -0400", "2026-03-09 02:30 -0400"]
        );
        // The first 01:30 of the overlap, then 01:30 in winter time.
        assert_eq!(
            walls("FREQ=DAILY", NY, "2026-11-01T01:30", 2),
            ["2026-11-01 01:30 -0400", "2026-11-02 01:30 -0500"]
        );
    }

    #[test]
    fn until_forms() {
        let last = |rule: &str| dates(rule, "2026-12-01T22:00", 99).split(' ').count();
        // 22:00 in New York is 03:00 UTC on the next day.
        assert_eq!(last("FREQ=DAILY;UNTIL=20261203"), 3);
        assert_eq!(last("FREQ=DAILY;UNTIL=20261203T220000"), 3);
        assert_eq!(last("FREQ=DAILY;UNTIL=20261203T215959"), 2);
        assert_eq!(last("FREQ=DAILY;UNTIL=20261203T030000Z"), 2);
        assert_eq!(last("FREQ=DAILY;UNTIL=20261203T025959Z"), 1);
        let day = Series {
            all_day: true,
            ..series("UTC", "2026-12-01T00:00")
        };
        for until in ["20261203", "20261203T000000", "20261203T120000Z"] {
            let rule = format!("FREQ=DAILY;UNTIL={until}");
            assert_eq!(all(&rule, &day, 99).len(), 3, "{until}");
        }
        let early = Rule::parse("FREQ=DAILY;UNTIL=20261130").unwrap();
        assert!(early.ends_before(&day));
    }

    #[test]
    fn a_window_far_from_the_start_gives_the_same_result() {
        let s = series("Europe/London", "2001-01-31T07:30");
        let lo: Timestamp = "2026-05-01T00:00:00Z".parse().unwrap();
        for rule in [
            "FREQ=HOURLY;INTERVAL=7",
            "FREQ=YEARLY;INTERVAL=2;BYWEEKNO=1,-1",
            "FREQ=YEARLY;BYYEARDAY=-1,60",
            "FREQ=DAILY;INTERVAL=13",
            "FREQ=WEEKLY;INTERVAL=3;BYDAY=SU,WE;WKST=SU",
            "FREQ=MONTHLY;INTERVAL=5",
            "FREQ=YEARLY;INTERVAL=3;BYMONTH=6;BYDAY=-1WE",
        ] {
            let expand = |rule: &str| {
                let rule = Rule::parse(rule).unwrap();
                rule.expand(&s, lo, Timestamp::MAX, 5, &mut Budget::new(u32::MAX))
            };
            let got = expand(rule);
            assert_eq!(got.times.len(), 5, "{rule}");
            // COUNT turns skipping off.
            let want = expand(&format!("{rule};COUNT=99999"));
            assert_eq!(got, want, "{rule}");
        }
    }

    #[test]
    fn refuses_what_it_does_not_support() {
        for rule in [
            "",
            "COUNT=3",
            "FREQ",
            "FREQ=MINUTELY",
            "FREQ=SECONDLY",
            "FREQ=HOURLY;BYDAY=1MO",
            "FREQ=HOURLY;BYWEEKNO=3",
            "FREQ=DAILY;FREQ=WEEKLY",
            "FREQ=DAILY;INTERVAL=0",
            "FREQ=DAILY;INTERVAL=-1",
            "FREQ=DAILY;COUNT=0",
            "FREQ=DAILY;COUNT=99999999999999999999",
            "FREQ=DAILY;UNTIL=2026",
            "FREQ=DAILY;UNTIL=20261399",
            "FREQ=DAILY;BYDAY=1MO",
            "FREQ=WEEKLY;BYMONTHDAY=3",
            "FREQ=MONTHLY;BYDAY=0MO",
            "FREQ=MONTHLY;BYDAY=54MO",
            "FREQ=MONTHLY;BYDAY=é",
            "FREQ=MONTHLY;BYDAY=",
            "FREQ=MONTHLY;BYMONTHDAY=0",
            "FREQ=MONTHLY;BYMONTHDAY=32",
            "FREQ=YEARLY;BYMONTH=13",
            "FREQ=YEARLY;BYWEEKNO=54",
            "FREQ=YEARLY;BYWEEKNO=0",
            "FREQ=YEARLY;BYWEEKNO=20;BYDAY=1MO",
            "FREQ=MONTHLY;BYWEEKNO=20",
            "FREQ=YEARLY;BYYEARDAY=367",
            "FREQ=DAILY;BYYEARDAY=100",
            "FREQ=YEARLY;BYSETPOS=367",
            "FREQ=DAILY;BYHOUR=24",
            "FREQ=DAILY;BYHOUR=1,2,3,4,5,6,7;BYMINUTE=1,2,3,4,5,6,7",
            "FREQ=MONTHLY;RSCALE=CHINESE",
        ] {
            assert!(Rule::parse(rule).is_err(), "{rule}");
        }
        // Case, spaces and stray semicolons are fine.
        assert!(Rule::parse(" freq=weekly; byday=mo ,fr;").is_ok());
    }

    #[test]
    fn hostile_rules_end_quickly() {
        let began = Instant::now();
        for start in ["0001-01-01T00:00", "2026-01-01T09:00", "9999-12-31T23:59"] {
            for rule in [
                "FREQ=DAILY;COUNT=4294967295",
                "FREQ=DAILY;INTERVAL=4294967295",
                "FREQ=YEARLY;INTERVAL=4294967295;COUNT=9",
                "FREQ=DAILY;BYMONTH=2;BYMONTHDAY=30;COUNT=5",
                "FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=30",
                "FREQ=MONTHLY;BYDAY=53MO;UNTIL=99991231T235959Z",
                "FREQ=DAILY;BYSETPOS=366",
                "FREQ=HOURLY;COUNT=4294967295",
                "FREQ=HOURLY;INTERVAL=4294967295",
                "FREQ=HOURLY;BYMONTH=2;BYMONTHDAY=30",
                "FREQ=HOURLY;INTERVAL=2;BYHOUR=1;BYYEARDAY=366,-366",
                "FREQ=YEARLY;BYWEEKNO=53;BYYEARDAY=100",
                "FREQ=YEARLY;BYMONTHDAY=31,30,29;BYDAY=MO,TU,WE,TH,FR,SA,SU;BYHOUR=0,1,2;BYSETPOS=-366",
            ] {
                for zone in [NY, "Pacific/Kiritimati"] {
                    let found = Rule::parse(rule).unwrap().expand(
                        &series(zone, start),
                        Timestamp::MIN,
                        Timestamp::MAX,
                        400,
                        &mut Budget::new(u32::MAX),
                    );
                    assert!(found.times.len() <= 400);
                }
            }
        }
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "{:?}",
            began.elapsed()
        );
    }

    #[test]
    fn a_spent_budget_stops_the_search() {
        let mut budget = Budget::new(10);
        let rule = Rule::parse("FREQ=DAILY;BYMONTH=2;BYMONTHDAY=30").unwrap();
        let s = series("UTC", "2026-02-01T09:00");
        for _ in 0..2 {
            let found = rule.expand(&s, Timestamp::MIN, Timestamp::MAX, 9, &mut budget);
            assert!(found.exhausted && found.times.is_empty());
            assert_eq!(budget.0, 0);
        }
    }
}
