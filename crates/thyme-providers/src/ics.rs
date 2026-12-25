//! ICS calendars from a secret URL (for example Google's secret iCal
//! address).
//!
//! The feed is untrusted input. The parser caps the download at
//! [`MAX_BYTES`], expands recurrences only inside the sync window and at
//! most [`MAX_PER_SERIES`] times per series, spends at most
//! [`MAX_STEPS_PER_FEED`] steps on rules, and keeps at most [`MAX_EVENTS`]
//! occurrences with bounded text.

use std::collections::{HashMap, HashSet};

use futures_util::StreamExt;
use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Span, Timestamp, ToSpan};
use thyme_auth::Secret;
use thyme_model::domain::global_id;
use thyme_model::{CalendarRef, Event, EventWhen};

use crate::net::{client, net_err, status_err};
use crate::recur::{Budget, Rule, RuleError, Series};
use crate::windows_zones::windows_to_iana;
use crate::{Delta, ProviderError, SyncContext};

/// Largest feed we read.
pub const MAX_BYTES: usize = 8 * 1024 * 1024;
/// Most occurrences per recurring series inside the window.
pub const MAX_PER_SERIES: usize = 400;
/// Most recurrence steps per feed; a step looks at about one day. Series
/// expanded after that show no occurrences.
pub const MAX_STEPS_PER_FEED: u32 = 10_000_000;
/// Most occurrences kept per feed.
pub const MAX_EVENTS: usize = 3000;
/// Longest text kept from one property, in bytes. Every occurrence of a
/// series carries its own copy.
const MAX_TEXT: usize = 1024;
/// Longest rule kept, in bytes. A longer one is refused.
const MAX_RULE: usize = 4096;
/// Longest unfolded line, in bytes; the rest of a longer one is ignored.
const MAX_LINE: usize = 1024 * 1024;
/// Longest description searched for a meeting link, in bytes.
const MAX_SEARCHED: usize = 64 * 1024;
/// Most `VEVENT`s kept per feed. Real ones take over 200 bytes each, so a
/// feed under [`MAX_BYTES`] rarely gets here.
const MAX_RAW_EVENTS: usize = 40_000;
/// Most `EXDATE` and `RDATE` values kept per feed.
const MAX_DATES: usize = 200_000;

/// ICS provider for one calendar URL.
#[derive(Debug)]
pub struct IcsProvider {
    account: String,
    calendar: String,
    color: Option<String>,
    url: Secret,
    allow_http: bool,
    http: reqwest::Client,
    /// Unsupported rules in the last feed, to warn only when it changes.
    unsupported: usize,
}

impl IcsProvider {
    /// New provider. `url` is the secret feed address.
    ///
    /// # Errors
    /// Fails if the HTTP client cannot be built.
    pub fn new(
        account: impl Into<String>,
        calendar: impl Into<String>,
        color: Option<String>,
        url: Secret,
    ) -> Result<Self, ProviderError> {
        Ok(Self {
            account: account.into(),
            calendar: calendar.into(),
            color,
            url,
            allow_http: false,
            http: client(true)?,
            unsupported: 0,
        })
    }

    /// Allow plain `http://` (tests against a local server only).
    #[must_use]
    pub fn allow_http(mut self) -> Self {
        self.allow_http = true;
        if let Ok(c) = client(false) {
            self.http = c;
        }
        self
    }

    /// Account id.
    pub fn account(&self) -> &str {
        &self.account
    }

    fn fetch_url(&self) -> Result<String, ProviderError> {
        let raw = self.url.expose();
        if let Some(rest) = raw.strip_prefix("webcal://") {
            return Ok(format!("https://{rest}"));
        }
        if raw.starts_with("https://") || (self.allow_http && raw.starts_with("http://")) {
            return Ok(raw.to_owned());
        }
        Err(ProviderError::Rejected(
            "calendar URL must use https".to_owned(),
        ))
    }

    /// Download and expand the feed.
    ///
    /// # Errors
    /// See [`ProviderError`].
    pub async fn sync(&mut self, ctx: &SyncContext) -> Result<Delta, ProviderError> {
        let url = self.fetch_url()?;
        let resp = self.http.get(url).send().await.map_err(net_err)?;
        if !resp.status().is_success() {
            return Err(status_err(resp.status()));
        }
        let mut body = Vec::new();
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(net_err)?;
            if body.len() + chunk.len() > MAX_BYTES {
                return Err(ProviderError::Parse("calendar feed too large".to_owned()));
            }
            body.extend_from_slice(&chunk);
        }
        let text = into_text(body);
        check_calendar(&text)?;
        let feed = read_feed(&text, &self.meta(), ctx);
        if feed.unsupported > 0 && feed.unsupported != self.unsupported {
            tracing::warn!(
                account = %self.account,
                series = feed.unsupported,
                "unsupported recurrence rules; these series show only their first occurrence"
            );
        }
        self.unsupported = feed.unsupported;
        if feed.truncated {
            tracing::warn!(account = %self.account, "the feed is over our limits; some events or dates are left out");
        }
        Ok(Delta {
            tasks: None,
            events: Some(feed.events),
            done: Vec::new(),
            skipped: Vec::new(),
            projects: None,
        })
    }

    fn meta(&self) -> FeedMeta<'_> {
        FeedMeta {
            account: &self.account,
            calendar: &self.calendar,
            color: self.color.as_deref(),
            calendar_ref: None,
        }
    }
}

/// Labels attached to every event of a feed.
#[derive(Debug, Clone, Copy)]
pub struct FeedMeta<'a> {
    /// Account id.
    pub account: &'a str,
    /// Calendar display name.
    pub calendar: &'a str,
    /// Colour.
    pub color: Option<&'a str>,
    /// Which calendar of the account, when it has several.
    pub calendar_ref: Option<&'a CalendarRef>,
}

/// Refuse a body that isn't a whole calendar, such as a login page or a cut
/// download. It would otherwise read as a calendar without events and clear
/// the good data. The errors hold no part of the body.
fn check_calendar(text: &str) -> Result<(), ProviderError> {
    let text = text.trim_start_matches(|c: char| c == '\u{feff}' || c.is_whitespace());
    let mut open = None;
    for line in text.lines().map(str::trim_end) {
        if line.eq_ignore_ascii_case("BEGIN:VCALENDAR") {
            open = Some(true);
        } else if line.eq_ignore_ascii_case("END:VCALENDAR") {
            open = open.map(|_| false);
        }
        if open.is_none() {
            break; // The first line must open the calendar.
        }
    }
    let problem = match open {
        Some(false) => return Ok(()),
        Some(true) => "the calendar is cut off",
        None => "the response is not a calendar",
    };
    Err(ProviderError::Parse(problem.to_owned()))
}

/// The start of `s`, at most `max` bytes.
fn cap(s: &str, max: usize) -> &str {
    &s[..s.floor_char_boundary(max)]
}

/// Decode in place, with `?` for bytes that aren't UTF-8. A lossy copy could
/// take three times the feed's size.
fn into_text(mut body: Vec<u8>) -> String {
    let mut from = 0;
    while let Err(e) = std::str::from_utf8(&body[from..]) {
        let start = from + e.valid_up_to();
        let end = e.error_len().map_or(body.len(), |n| start + n);
        body[start..end].fill(b'?');
        from = end;
    }
    String::from_utf8(body).unwrap_or_default()
}

/// A content line, borrowed from the feed.
#[derive(Debug, Clone, Copy)]
struct Prop<'a> {
    name: &'a str,
    params: &'a str,
    value: &'a str,
}

impl<'a> Prop<'a> {
    fn is(&self, name: &str) -> bool {
        self.name.eq_ignore_ascii_case(name)
    }

    fn param(&self, key: &str) -> Option<&'a str> {
        self.params
            .split(';')
            .filter_map(|p| p.split_once('='))
            .find(|(k, _)| k.trim().eq_ignore_ascii_case(key))
            .map(|(_, v)| v.trim_matches('"'))
    }
}

/// Call `f` with each line, unfolded (RFC 5545 §3.1), without empty ones.
/// Only a folded line is copied.
fn for_each_line(text: &str, mut f: impl FnMut(&str)) {
    let mut line: Option<&str> = None;
    // The unfolded text of `line`, when it is folded.
    let mut joined = String::new();
    for next in text.split('\n') {
        let next = next.strip_suffix('\r').unwrap_or(next);
        if let (Some(first), Some(rest)) = (line, next.strip_prefix([' ', '\t'])) {
            if joined.is_empty() {
                joined.push_str(cap(first, MAX_LINE));
            }
            joined.push_str(cap(rest, MAX_LINE.saturating_sub(joined.len())));
        } else if !next.is_empty()
            && let Some(done) = line.replace(next)
        {
            f(if joined.is_empty() { done } else { &joined });
            joined.clear();
        }
    }
    if let Some(done) = line {
        f(if joined.is_empty() { done } else { &joined });
    }
}

fn parse_prop(line: &str) -> Option<Prop<'_>> {
    // Find the first ':' outside double quotes.
    let mut in_quotes = false;
    let colon = line.bytes().position(|b| {
        in_quotes ^= b == b'"';
        b == b':' && !in_quotes
    })?;
    let (head, value) = (&line[..colon], &line[colon + 1..]);
    let (name, params) = head.split_once(';').unwrap_or((head, ""));
    Some(Prop {
        name: name.trim(),
        params,
        value,
    })
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n' | 'N') => out.push(' '),
                Some(other) => out.push(other),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// A parsed date or date-time value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum IcsTime {
    Date(Date),
    At(Timestamp),
}

/// A parsed date or date-time value with the wall time it was written in.
#[derive(Debug, Clone)]
struct Start {
    time: IcsTime,
    series: Series,
}

fn parse_time(prop: &Prop<'_>, default_tz: &TimeZone) -> Option<Start> {
    parse_time_value(
        prop.value.trim(),
        prop.param("VALUE"),
        prop.param("TZID"),
        default_tz,
    )
}

/// The zone a `TZID` names: an IANA or Windows name.
fn zone(tzid: &str) -> Option<TimeZone> {
    TimeZone::get(tzid)
        .or_else(|e| windows_to_iana(tzid).map_or(Err(e), TimeZone::get))
        .ok()
}

fn parse_time_value(
    v: &str,
    value_type: Option<&str>,
    tzid: Option<&str>,
    default_tz: &TimeZone,
) -> Option<Start> {
    if value_type.is_some_and(|t| t.eq_ignore_ascii_case("DATE")) || v.len() == 8 {
        let d = Date::strptime("%Y%m%d", v.get(..8)?).ok()?;
        return Some(Start {
            time: IcsTime::Date(d),
            series: Series {
                start: d.at(0, 0, 0, 0),
                zone: TimeZone::UTC,
                all_day: true,
            },
        });
    }
    let (body, utc) = match v.strip_suffix('Z') {
        Some(b) => (b, true),
        None => (v, false),
    };
    let start = DateTime::strptime("%Y%m%dT%H%M%S", body).ok()?;
    let zone = if utc {
        TimeZone::UTC
    } else {
        // Unknown zone names fall back to the user's zone.
        tzid.and_then(zone).unwrap_or_else(|| default_tz.clone())
    };
    let ts = start.to_zoned_datetime(zone.clone()).ok()?.timestamp();
    Some(Start {
        time: IcsTime::At(ts),
        series: Series {
            start,
            zone,
            all_day: false,
        },
    })
}

#[derive(Debug, Default)]
struct RawEvent {
    uid: Option<String>,
    summary: Option<String>,
    start: Option<Start>,
    start_local: Option<String>,
    end: Option<IcsTime>,
    duration: Option<Span>,
    rrule: Option<String>,
    rdates: Vec<IcsTime>,
    exdates: Vec<IcsTime>,
    recurrence_id: Option<IcsTime>,
    cancelled: bool,
    /// The user declined it.
    declined: bool,
    url: Option<String>,
}

fn parse_duration(v: &str) -> Option<Span> {
    v.parse::<Span>().ok()
}

/// Meeting hosts whose links we surface for Join.
pub const MEETING_HOSTS: &[&str] = &[
    "meet.google.com",
    "zoom.us",
    "teams.microsoft.com",
    "teams.live.com",
    "meet.jit.si",
];

/// Whether `url` is an `https` link to a known meeting host. The host is
/// taken from the WHATWG parse, the same parse the opener uses, so tricks
/// like `https://evil.example\.zoom.us/` (where `\` acts as `/`) fail.
pub fn is_meeting_url(url: &str) -> bool {
    let Ok(u) = url::Url::parse(url) else {
        return false;
    };
    u.scheme() == "https"
        && u.host_str().is_some_and(|host| {
            MEETING_HOSTS
                .iter()
                .any(|h| host == *h || host.ends_with(&format!(".{h}")))
        })
}

fn find_meeting_link(text: &str) -> Option<String> {
    text.split(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\''))
        .filter(|w| w.starts_with("https://"))
        .map(|w| w.trim_end_matches(['.', ',', ')', ';']))
        .find(|w| w.len() <= MAX_TEXT && is_meeting_url(w))
        .map(str::to_owned)
}

/// The values of an `EXDATE` or `RDATE`. An `RDATE` period gives its start.
fn parse_time_list(p: Prop<'_>, default_tz: &TimeZone) -> impl Iterator<Item = IcsTime> {
    let (value_type, tzid) = (p.param("VALUE"), p.param("TZID"));
    p.value.split(',').filter_map(move |v| {
        let v = v.split_once('/').map_or(v, |(start, _)| start);
        let t = parse_time_value(v.trim(), value_type, tzid, default_tz)?;
        Some(t.time)
    })
}

/// Whether `text` opens and closes a calendar.
pub(crate) fn is_whole_calendar(text: &str) -> bool {
    check_calendar(text).is_ok()
}

/// Reads the `VEVENT`s of one calendar, from one or more texts.
#[derive(Default)]
pub(crate) struct FeedReader {
    /// The user's addresses, to find declined invitations.
    me: Vec<String>,
    events: Vec<RawEvent>,
    current: Option<RawEvent>,
    /// Open components inside the current event, such as `VALARM`.
    nested: u32,
    dates: usize,
    /// Events or dates were left out by a cap.
    truncated: bool,
}

impl FeedReader {
    pub(crate) fn new(me: Vec<String>) -> Self {
        Self {
            me,
            ..Self::default()
        }
    }

    pub(crate) fn read(&mut self, text: &str, default_tz: &TimeZone) {
        for_each_line(text, |line| self.line(line, default_tz));
        self.current = None;
        self.nested = 0;
    }

    /// Expand what was read inside the context's window.
    pub(crate) fn finish(self, meta: &FeedMeta<'_>, ctx: &SyncContext) -> Feed {
        let raw = self.events;
        let unsupported = raw
            .iter()
            .filter(|e| e.recurrence_id.is_none() && !e.cancelled)
            .filter(|e| {
                let rule = e.start.as_ref().and_then(|start| parse_rule(e, start));
                matches!(rule, Some(Err(_)))
            })
            .count();
        Feed {
            events: occurrences(&raw, meta, ctx),
            unsupported,
            truncated: self.truncated,
        }
    }

    fn line(&mut self, line: &str, default_tz: &TimeZone) {
        let Some(p) = parse_prop(line) else { return };
        let is_event = p.value.trim().eq_ignore_ascii_case("VEVENT");
        if p.is("END") && is_event {
            self.nested = 0;
            self.end_event();
            return;
        }
        let Some(ev) = self.current.as_mut() else {
            if p.is("BEGIN") && is_event {
                self.current = Some(RawEvent::default());
            }
            return;
        };
        if p.is("BEGIN") {
            self.nested = self.nested.saturating_add(1);
        } else if p.is("END") {
            self.nested = self.nested.saturating_sub(1);
        } else if self.nested == 0 && p.is("ATTENDEE") {
            ev.declined |= declined_by(&p, &self.me);
        } else if self.nested == 0 {
            let left = MAX_DATES - self.dates;
            let before = ev.exdates.len() + ev.rdates.len();
            ev.set(p, default_tz, left);
            let added = ev.exdates.len() + ev.rdates.len() - before;
            self.dates += added;
            self.truncated |= added > 0 && added == left;
        }
    }

    fn end_event(&mut self) {
        let Some(mut ev) = self.current.take() else {
            return;
        };
        ev.cancelled |= ev.declined;
        // Without a start only an override means anything: it can cancel.
        if ev.start.is_none() && ev.recurrence_id.is_none() {
            return;
        }
        if self.events.len() < MAX_RAW_EVENTS {
            self.events.push(ev);
        } else {
            self.truncated = true;
        }
    }
}

/// Whether an `ATTENDEE` is one of `me` and declined.
fn declined_by(p: &Prop<'_>, me: &[String]) -> bool {
    let value = p.value.trim();
    let mail = match value.split_at_checked(7) {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("mailto:") => rest,
        _ => value,
    };
    // iCloud can name attendees by an internal address and add EMAIL.
    let is_me = |a: &str| me.iter().any(|m| m.eq_ignore_ascii_case(a));
    (is_me(mail) || p.param("EMAIL").is_some_and(is_me))
        && p.param("PARTSTAT")
            .is_some_and(|s| s.eq_ignore_ascii_case("DECLINED"))
}

impl RawEvent {
    /// Apply one property. `dates` is how many more dates may be kept.
    fn set(&mut self, p: Prop<'_>, default_tz: &TimeZone, dates: usize) {
        let value = p.value.trim();
        match cap(p.name, 32).to_ascii_uppercase().as_str() {
            "UID" => {
                self.uid = Some(if value.len() > MAX_TEXT {
                    fnv(value)
                } else {
                    value.to_owned()
                });
            }
            "SUMMARY" => {
                // An escape takes two bytes for one.
                let text = unescape(cap(p.value, 2 * MAX_TEXT));
                self.summary = Some(cap(&text, MAX_TEXT).to_owned());
            }
            "DTSTART" => {
                self.start = parse_time(&p, default_tz);
                self.start_local = Some(cap(value, MAX_TEXT).to_owned());
            }
            "DTEND" => self.end = parse_time(&p, default_tz).map(|t| t.time),
            "DURATION" => self.duration = parse_duration(value),
            // Cut rules could mean something else; an empty one is refused.
            "RRULE" => {
                self.rrule = Some(if value.len() > MAX_RULE {
                    String::new()
                } else {
                    value.to_owned()
                });
            }
            "EXDATE" => self
                .exdates
                .extend(parse_time_list(p, default_tz).take(dates)),
            "RDATE" => self
                .rdates
                .extend(parse_time_list(p, default_tz).take(dates)),
            "RECURRENCE-ID" => self.recurrence_id = parse_time(&p, default_tz).map(|t| t.time),
            "STATUS" => self.cancelled = value.eq_ignore_ascii_case("CANCELLED"),
            "URL" | "X-GOOGLE-CONFERENCE" if self.url.is_none() => {
                self.url = find_meeting_link(value);
            }
            "DESCRIPTION" | "LOCATION" if self.url.is_none() => {
                self.url = find_meeting_link(&unescape(cap(p.value, MAX_SEARCHED)));
            }
            _ => {}
        }
    }
}

fn fnv(s: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn time_key(t: IcsTime) -> String {
    match t {
        IcsTime::Date(d) => d.to_string(),
        IcsTime::At(ts) => ts.as_second().to_string(),
    }
}

/// The instant an occurrence is ordered by; UTC midnight for a date.
fn instant(t: IcsTime) -> Option<Timestamp> {
    match t {
        IcsTime::Date(d) => Some(d.to_zoned_datetime(TimeZone::UTC).ok()?.timestamp()),
        IcsTime::At(ts) => Some(ts),
    }
}

fn parse_rule(ev: &RawEvent, start: &Start) -> Option<Result<Rule, RuleError>> {
    let rule = Rule::parse(ev.rrule.as_deref()?);
    Some(rule.and_then(|r| r.for_start(&start.series)))
}

/// Occurrence starts of a master event from `lo` to `hi`: its `RRULE`
/// expansion, or its own start, plus its `RDATE`s.
fn expand(
    ev: &RawEvent,
    start: &Start,
    lo: Timestamp,
    hi: Timestamp,
    budget: &mut Budget,
) -> Vec<IcsTime> {
    let mut out = Vec::new();
    match parse_rule(ev, start) {
        None => out.push(start.time),
        Some(Err(error)) => {
            let uid = fnv(ev.uid.as_deref().unwrap_or(""));
            tracing::debug!(%uid, %error, "unsupported RRULE; keeping the first occurrence");
            out.push(start.time);
        }
        // An UNTIL before DTSTART: only DTSTART itself is left.
        Some(Ok(rule)) if rule.ends_before(&start.series) => out.push(start.time),
        Some(Ok(rule)) => {
            let found = rule.expand(&start.series, lo, hi, MAX_PER_SERIES, budget);
            if found.exhausted {
                let uid = fnv(ev.uid.as_deref().unwrap_or(""));
                tracing::debug!(%uid, "RRULE stopped at the step limit");
            }
            out.extend(found.times.into_iter().map(|ts| match start.time {
                IcsTime::Date(_) => IcsTime::Date(TimeZone::UTC.to_datetime(ts).date()),
                IcsTime::At(_) => IcsTime::At(ts),
            }));
        }
    }
    let same_type = |t: &IcsTime| {
        matches!(
            (t, start.time),
            (IcsTime::Date(_), IcsTime::Date(_)) | (IcsTime::At(_), IcsTime::At(_))
        )
    };
    out.extend(
        ev.rdates
            .iter()
            .copied()
            .filter(same_type)
            .filter(|t| instant(*t).is_some_and(|ts| ts >= lo && ts <= hi))
            .take(MAX_PER_SERIES),
    );
    out
}

/// The range to expand for occurrences of length `len` that touch the window.
fn search_range(start: IcsTime, len: Span, ctx: &SyncContext) -> (Timestamp, Timestamp) {
    // Widen the lower bound by the event length so running events are kept.
    // Zoned arithmetic: a Timestamp rejects day units, which dropped all-day
    // occurrences on the window's first day.
    let lo = ctx
        .window_start
        .to_zoned_datetime(TimeZone::UTC)
        .checked_sub(len)
        .map_or(ctx.window_start, |z| z.timestamp());
    match start {
        IcsTime::At(_) => (lo, ctx.window_end),
        // The window's local dates can be a day either side of the UTC ones.
        IcsTime::Date(_) => {
            let day = SignedDuration::from_hours(24);
            (
                lo.checked_sub(day).unwrap_or(Timestamp::MIN),
                ctx.window_end.checked_add(day).unwrap_or(Timestamp::MAX),
            )
        }
    }
}

fn overlaps(when: &EventWhen, ctx: &SyncContext) -> bool {
    match *when {
        EventWhen::Timed { start, end } => end > ctx.window_start && start < ctx.window_end,
        EventWhen::AllDay { start, end } => {
            let ws = ctx.window_start.to_zoned_datetime(ctx.tz.clone()).date();
            let we = ctx.window_end.to_zoned_datetime(ctx.tz.clone()).date();
            end > ws && start <= we
        }
    }
}

/// What a feed holds.
pub(crate) struct Feed {
    pub(crate) events: Vec<Event>,
    /// Series whose rule we can't expand.
    pub(crate) unsupported: usize,
    /// Events or dates were left out by a cap.
    pub(crate) truncated: bool,
}

/// Parse a feed into event occurrences inside the context's window.
pub fn parse_feed(text: &str, meta: &FeedMeta<'_>, ctx: &SyncContext) -> Vec<Event> {
    read_feed(text, meta, ctx).events
}

fn read_feed(text: &str, meta: &FeedMeta<'_>, ctx: &SyncContext) -> Feed {
    let mut reader = FeedReader::default();
    reader.read(text, &ctx.tz);
    reader.finish(meta, ctx)
}

fn occurrences(raw: &[RawEvent], meta: &FeedMeta<'_>, ctx: &SyncContext) -> Vec<Event> {
    // Overrides keyed by (uid, original start).
    let mut overrides: HashMap<(String, String), &RawEvent> = HashMap::new();
    for ev in raw {
        if let (Some(uid), Some(rid)) = (&ev.uid, ev.recurrence_id) {
            overrides.insert((uid.clone(), time_key(rid)), ev);
        }
    }

    let mut masters: HashMap<&str, &RawEvent> = HashMap::new();
    let mut budget = Budget::new(MAX_STEPS_PER_FEED);
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for ev in raw.iter().filter(|e| e.recurrence_id.is_none()) {
        if let Some(uid) = &ev.uid {
            masters.insert(uid, ev);
        }
        if ev.cancelled {
            continue;
        }
        let Some(start) = &ev.start else {
            continue;
        };
        let uid = ev
            .uid
            .clone()
            .unwrap_or_else(|| fnv(ev.start_local.as_deref().unwrap_or("")));
        let len = event_len(ev, start.time);
        let (lo, hi) = search_range(start.time, len, ctx);
        let exdates: HashSet<IcsTime> = ev.exdates.iter().copied().collect();
        for occ in expand(ev, start, lo, hi, &mut budget) {
            let key = time_key(occ);
            if exdates.contains(&occ) {
                continue;
            }
            let (source, occ_start) = match overrides.get(&(uid.clone(), key.clone())) {
                Some(o) if o.cancelled => continue,
                Some(o) => match &o.start {
                    Some(s) => (*o, s.time),
                    None => (ev, occ),
                },
                None => (ev, occ),
            };
            let olen = if std::ptr::eq(source, ev) {
                len
            } else {
                event_len(source, occ_start)
            };
            let Some(when) = make_when(occ_start, olen) else {
                continue;
            };
            if !overlaps(&when, ctx) {
                continue;
            }
            let id_key = format!("{uid}|{key}");
            if !seen.insert(id_key.clone()) {
                continue;
            }
            out.push(build_event(source, ev, meta, &uid, &id_key, when));
            if out.len() >= MAX_EVENTS {
                return out;
            }
        }
    }
    // Overrides not reached above: the master is missing from the feed, or the
    // occurrence was moved into the window from outside it.
    for o in raw {
        let (Some(uid), Some(rid), Some(start)) = (&o.uid, o.recurrence_id, &o.start) else {
            continue;
        };
        if out.len() >= MAX_EVENTS {
            break;
        }
        let map_key = (uid.clone(), time_key(rid));
        let id_key = format!("{uid}|{}", map_key.1);
        let current = overrides
            .get(&map_key)
            .is_some_and(|last| std::ptr::eq(*last, o));
        if !current || o.cancelled || seen.contains(&id_key) {
            continue;
        }
        let Some(when) = make_when(start.time, event_len(o, start.time)) else {
            continue;
        };
        if !overlaps(&when, ctx) {
            continue;
        }
        let master = match masters.get(uid.as_str()) {
            None => o,
            Some(m) if has_occurrence(m, rid, &mut budget) => m,
            Some(_) => continue,
        };
        out.push(build_event(o, master, meta, uid, &id_key, when));
    }
    out
}

/// Whether the master has an occurrence at `at` that isn't excluded.
fn has_occurrence(master: &RawEvent, at: IcsTime, budget: &mut Budget) -> bool {
    let (Some(start), Some(ts)) = (&master.start, instant(at)) else {
        return false;
    };
    !master.cancelled
        && !master.exdates.contains(&at)
        && expand(master, start, ts, ts, budget).contains(&at)
}

fn event_len(ev: &RawEvent, start: IcsTime) -> Span {
    match (start, ev.end) {
        (IcsTime::At(s), Some(IcsTime::At(e))) if e > s => Span::new()
            .try_seconds(e.as_second() - s.as_second())
            .unwrap_or_default(),
        (IcsTime::Date(s), Some(IcsTime::Date(e))) if e > s => {
            let days = s.until(e).map_or(1, |sp| sp.get_days());
            Span::new().days(days.max(1))
        }
        _ => match (start, ev.duration) {
            (_, Some(d)) => d,
            (IcsTime::Date(_), None) => 1.day(),
            (IcsTime::At(_), None) => Span::new(),
        },
    }
}

fn make_when(start: IcsTime, len: Span) -> Option<EventWhen> {
    match start {
        IcsTime::Date(d) => {
            let days = len.get_days().max(1);
            let end = d.checked_add(Span::new().days(days)).ok()?;
            Some(EventWhen::AllDay { start: d, end })
        }
        IcsTime::At(s) => {
            // Calendar spans (days, weeks) need a zone; UTC is close enough for lengths.
            let end = s
                .to_zoned_datetime(TimeZone::UTC)
                .checked_add(len)
                .ok()
                .map_or(s, |z| z.timestamp());
            Some(EventWhen::Timed {
                start: s,
                end: end.max(s),
            })
        }
    }
}

fn build_event(
    source: &RawEvent,
    master: &RawEvent,
    meta: &FeedMeta<'_>,
    uid: &str,
    id_key: &str,
    when: EventWhen,
) -> Event {
    let summary = source.summary.clone().or_else(|| master.summary.clone());
    let busy_only = match summary.as_deref() {
        None => true,
        Some(s) => s.trim().is_empty() || s.trim().eq_ignore_ascii_case("busy"),
    };
    Event {
        id: match meta.calendar_ref {
            None => global_id(meta.account, &fnv(id_key)),
            // Two calendars of an account can hold the same event.
            Some(c) => global_id(meta.account, &fnv(&format!("{}|{id_key}", c.id))),
        },
        account: meta.account.to_owned(),
        calendar: meta.calendar.to_owned(),
        uid: uid.to_owned(),
        title: if busy_only {
            "Busy".to_owned()
        } else {
            summary.unwrap_or_default()
        },
        when,
        color: meta.color.map(str::to_owned),
        url: source.url.clone().or_else(|| master.url.clone()),
        busy_only,
        recurring: master.rrule.is_some() || !master.rdates.is_empty(),
        calendar_ref: meta.calendar_ref.cloned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> SyncContext {
        let tz = TimeZone::get("Europe/London").unwrap();
        let now: Timestamp = "2026-11-27T12:00:00Z".parse().unwrap();
        SyncContext {
            window_start: "2026-11-26T00:00:00Z".parse().unwrap(),
            window_end: "2026-12-05T00:00:00Z".parse().unwrap(),
            now,
            tz,
        }
    }

    const META: FeedMeta<'static> = FeedMeta {
        account: "ics-test",
        calendar: "Test",
        color: Some("#87b188"),
        calendar_ref: None,
    };

    const FEED: &str = include_str!("../fixtures/calendar.ics");

    fn events() -> Vec<Event> {
        parse_feed(FEED, &META, &ctx())
    }

    #[test]
    fn expands_daily_rule_inside_window_only() {
        let n = events()
            .iter()
            .filter(|e| e.title == "Morning stretch")
            .count();
        // 26 Nov .. 4 Dec inclusive is 9 days, minus one EXDATE (29 Nov).
        assert_eq!(n, 8);
    }

    #[test]
    fn applies_override_and_cancellation() {
        let ev = events();
        assert!(ev.iter().any(|e| e.title == "Book club (moved)"));
        assert!(!ev.iter().any(|e| e.title == "Book club" && matches!(e.when, EventWhen::Timed{start, ..} if start == "2026-12-02T19:00:00Z".parse::<Timestamp>().unwrap())));
    }

    #[test]
    fn parses_all_day_multi_day_event() {
        let ev = events();
        let trip = ev.iter().find(|e| e.title == "Long weekend away").unwrap();
        assert_eq!(
            trip.when,
            EventWhen::AllDay {
                start: jiff::civil::date(2026, 11, 25),
                end: jiff::civil::date(2026, 12, 2)
            }
        );
    }

    #[test]
    fn extracts_meeting_link_and_busy_blocks() {
        let ev = events();
        let standup = ev.iter().find(|e| e.title == "Planning call").unwrap();
        assert_eq!(
            standup.url.as_deref(),
            Some("https://meet.google.com/abc-defg-hij")
        );
        assert!(ev.iter().any(|e| e.busy_only && e.title == "Busy"));
    }

    #[test]
    fn honours_tzid_for_wall_time() {
        let ev = events();
        let e = ev.iter().find(|e| e.title == "Planning call").unwrap();
        // 10:00 in New York is 15:00 UTC in November.
        assert_eq!(
            e.timed_range().unwrap().0,
            "2026-11-27T15:00:00Z".parse::<Timestamp>().unwrap()
        );
    }

    #[test]
    fn ids_are_stable_across_parses() {
        let a: Vec<_> = events().into_iter().map(|e| e.id).collect();
        let b: Vec<_> = events().into_iter().map(|e| e.id).collect();
        assert_eq!(a, b);
    }

    #[test]
    fn unfolds_continuation_lines() {
        let unfold = |text: &str| {
            let mut lines = Vec::new();
            for_each_line(text, |l| lines.push(l.to_owned()));
            lines
        };
        assert_eq!(
            unfold("SUMMARY:Hello\r\n  world\r\n\t!\r\n\r\nUID:1\r\n"),
            ["SUMMARY:Hello world!", "UID:1"]
        );
        assert_eq!(unfold(" stray\nA:1\n\n b"), [" stray", "A:1b"]);
        assert_eq!(unfold("\r\n"), Vec::<String>::new());
    }

    #[test]
    fn reads_params_and_quotes() {
        let p = parse_prop("DTSTART;x=1;tzid=\"A:B\":20261127T090000").unwrap();
        assert_eq!((p.name, p.value), ("DTSTART", "20261127T090000"));
        assert_eq!(p.param("TZID"), Some("A:B"));
        assert_eq!(p.param("VALUE"), None);
    }

    #[test]
    fn bytes_that_are_not_utf8_become_question_marks() {
        assert_eq!(into_text(b"x\xe9 \xc3\xa9 \xf0\x9f".to_vec()), "x? é ??");
        assert_eq!(into_text(b"plain".to_vec()), "plain");
    }

    #[test]
    fn caps_say_when_they_leave_something_out() {
        let event = "BEGIN:VEVENT\nDTSTART:20261127\nEND:VEVENT\n";
        let truncated = |f: &str| read_feed(f, &META, &ctx()).truncated;
        assert!(!truncated(&event.repeat(MAX_RAW_EVENTS)));
        assert!(truncated(&event.repeat(MAX_RAW_EVENTS + 1)));
        let dates = "20261128,".repeat(MAX_DATES + 1);
        assert!(truncated(&feed(&format!(
            "DTSTART:20261127\nEXDATE:{dates}"
        ))));
    }

    fn feed(body: &str) -> String {
        format!(
            "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:t\nSUMMARY:x\n{body}\nEND:VEVENT\nEND:VCALENDAR\n"
        )
    }

    #[test]
    fn all_day_series_with_date_until_expands() {
        // H2: Google emits a DATE UNTIL for all-day series.
        let f = feed("DTSTART;VALUE=DATE:20260105\nRRULE:FREQ=WEEKLY;UNTIL=20271231");
        let n = parse_feed(&f, &META, &ctx()).len();
        assert!(n >= 1, "weekly all-day series with UNTIL vanished");
        let f = feed("DTSTART;VALUE=DATE:20260105\nRRULE:FREQ=DAILY;UNTIL=20261128");
        let days: Vec<_> = parse_feed(&f, &META, &ctx())
            .into_iter()
            .map(|e| e.when)
            .collect();
        // Window starts 26 Nov; UNTIL is inclusive: 26, 27, 28 Nov.
        assert_eq!(days.len(), 3, "{days:?}");
    }

    #[test]
    fn tzid_series_with_floating_until_expands() {
        // H6: floating UNTIL with a TZID start.
        let f = feed(
            "DTSTART;TZID=America/New_York:20260105T093000\nDURATION:PT30M\nRRULE:FREQ=WEEKLY;BYDAY=FR;UNTIL=20271231T093000",
        );
        let n = parse_feed(&f, &META, &ctx()).len();
        assert_eq!(n, 2, "Fridays 27 Nov and 4 Dec in the window");
        let f = feed(
            "DTSTART;TZID=America/New_York:20260105T093000\nDURATION:PT30M\nRRULE:FREQ=WEEKLY;BYDAY=FR;UNTIL=20261127",
        );
        assert_eq!(
            parse_feed(&f, &META, &ctx()).len(),
            1,
            "date-only UNTIL ends that day"
        );
    }

    #[test]
    fn backslash_host_trick_is_not_a_meeting_link() {
        // L3: WHATWG parses `\` as `/`, so the real host is evil.example.
        assert_eq!(
            find_meeting_link("Join https://evil.example\\.zoom.us/j/1 now"),
            None
        );
        assert!(!is_meeting_url("https://evil.example\\.zoom.us/j/1"));
        assert!(is_meeting_url("https://us02web.zoom.us/j/1"));
        assert!(!is_meeting_url("https://notzoom.us/j/1"));
        assert!(!is_meeting_url("http://meet.google.com/x"));
    }

    #[test]
    fn all_day_on_first_window_day_is_kept() {
        let f = feed("DTSTART;VALUE=DATE:20261126\nDTEND;VALUE=DATE:20261127\nRRULE:FREQ=YEARLY");
        assert_eq!(parse_feed(&f, &META, &ctx()).len(), 1);
    }

    #[test]
    fn extreme_dates_do_not_panic() {
        let feed = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:x\nSUMMARY:Hostile\nDTSTART:00010102T020000Z\nDTEND:20261127T130000Z\nEND:VEVENT\nBEGIN:VEVENT\nUID:y\nSUMMARY:Far\nDTSTART:20261127T100000Z\nDTEND:99991231T230000Z\nRRULE:FREQ=SECONDLY\nEND:VEVENT\nEND:VCALENDAR\n";
        let ev = parse_feed(feed, &META, &ctx());
        assert!(ev.iter().any(|e| e.title == "Hostile"));
    }

    /// `(title, start)` of each occurrence, sorted.
    fn starts(feed: &str) -> Vec<(String, String)> {
        let mut out: Vec<_> = parse_feed(feed, &META, &ctx())
            .into_iter()
            .map(|e| match e.when {
                EventWhen::Timed { start, .. } => (e.title, start.to_string()),
                EventWhen::AllDay { start, .. } => (e.title, start.to_string()),
            })
            .collect();
        out.sort();
        out
    }

    fn times(body: &str) -> Vec<String> {
        starts(&feed(body)).into_iter().map(|(_, t)| t).collect()
    }

    #[test]
    fn start_in_a_dst_gap_keeps_its_wall_time() {
        // 02:30 did not exist on 8 March 2026 in New York.
        assert_eq!(
            times("DTSTART;TZID=America/New_York:20260308T023000\nRRULE:FREQ=WEEKLY"),
            ["2026-11-29T07:30:00Z"]
        );
        // 01:30 happened twice on 1 November 2026.
        assert_eq!(
            times("DTSTART;TZID=America/New_York:20261101T013000\nRRULE:FREQ=WEEKLY"),
            ["2026-11-29T06:30:00Z"]
        );
    }

    #[test]
    fn windows_zone_names_are_mapped() {
        assert_eq!(
            times(
                "DTSTART;TZID=\"Pacific Standard Time\":20260601T090000\nRRULE:FREQ=WEEKLY\nEXDATE;TZID=Pacific Standard Time:20261130T090000"
            ),
            Vec::<String>::new()
        );
        assert_eq!(
            times("DTSTART;TZID=Pacific Standard Time:20260601T090000\nRRULE:FREQ=WEEKLY"),
            ["2026-11-30T17:00:00Z"]
        );
    }

    #[test]
    fn rdates_add_occurrences() {
        let body = "DTSTART;TZID=Europe/London:20261127T090000\nRDATE;TZID=Europe/London:20261128T100000,20261129T110000,20270601T090000\nRDATE;VALUE=PERIOD:20261130T120000Z/PT1H\nRDATE;VALUE=DATE:20261201\nEXDATE;TZID=Europe/London:20261129T110000";
        assert_eq!(
            times(body),
            [
                "2026-11-27T09:00:00Z",
                "2026-11-28T10:00:00Z",
                "2026-11-30T12:00:00Z"
            ]
        );
        assert!(
            parse_feed(&feed(body), &META, &ctx())
                .iter()
                .all(|e| e.recurring)
        );
        // An RDATE that repeats a rule's occurrence counts once.
        assert_eq!(
            times(
                "DTSTART;VALUE=DATE:20261127\nRRULE:FREQ=DAILY;COUNT=2\nRDATE;VALUE=DATE:20261128,20261202"
            ),
            ["2026-11-27", "2026-11-28", "2026-12-02"]
        );
    }

    #[test]
    fn unsupported_or_ended_rules_keep_the_first_occurrence() {
        for rule in [
            "FREQ=MINUTELY",
            "FREQ=YEARLY;RSCALE=HEBREW",
            "nonsense",
            "FREQ=DAILY;UNTIL=20200101T000000Z",
        ] {
            assert_eq!(
                times(&format!("DTSTART:20261127T090000Z\nRRULE:{rule}")),
                ["2026-11-27T09:00:00Z"],
                "{rule}"
            );
        }
    }

    #[test]
    fn hourly_series_expand_in_the_window() {
        assert_eq!(
            times(
                "DTSTART;TZID=Europe/London:20260601T060000\nRRULE:FREQ=HOURLY;INTERVAL=8;UNTIL=20261126T235959Z"
            ),
            [
                "2026-11-26T06:00:00Z",
                "2026-11-26T14:00:00Z",
                "2026-11-26T22:00:00Z"
            ]
        );
    }

    #[test]
    fn unsupported_rules_are_counted() {
        let count = |body: &str| read_feed(&feed(body), &META, &ctx()).unsupported;
        assert_eq!(count("DTSTART:20261127T090000Z\nRRULE:FREQ=SECONDLY"), 1);
        // A date has no hours.
        assert_eq!(count("DTSTART;VALUE=DATE:20261127\nRRULE:FREQ=HOURLY"), 1);
        assert_eq!(count("DTSTART:20261127T090000Z\nRRULE:FREQ=HOURLY"), 0);
        assert_eq!(count("DTSTART:20261127T090000Z"), 0);
    }

    #[test]
    fn overrides_move_occurrences_into_the_window() {
        let moved = |rid: &str, master: &str| {
            starts(&format!(
                "BEGIN:VEVENT\nUID:m\nSUMMARY:Series\nDTSTART:20260601T090000Z\nRRULE:FREQ=MONTHLY\n{master}\nEND:VEVENT\nBEGIN:VEVENT\nUID:m\nSUMMARY:Moved\nRECURRENCE-ID:{rid}\nDTSTART:20261127T090000Z\nEND:VEVENT\n"
            ))
            .into_iter()
            .map(|(title, _)| title)
            .collect::<Vec<_>>()
        };
        // 1 December is in the window, 1 November is not.
        assert_eq!(moved("20261101T090000Z", ""), ["Moved", "Series"]);
        // Not an occurrence of the series, or an excluded one.
        assert_eq!(moved("20261102T090000Z", ""), ["Series"]);
        assert_eq!(
            moved("20261101T090000Z", "EXDATE:20261101T090000Z"),
            ["Series"]
        );
    }

    #[test]
    fn all_day_series_reach_the_last_local_day_of_the_window() {
        // The window ends at 00:00 on 5 December in UTC, already 13:00 that
        // day in Auckland.
        let ctx = SyncContext {
            tz: TimeZone::get("Pacific/Auckland").unwrap(),
            window_end: "2026-12-04T23:00:00Z".parse().unwrap(),
            ..ctx()
        };
        let f = feed("DTSTART;VALUE=DATE:20251205\nRRULE:FREQ=YEARLY");
        assert_eq!(parse_feed(&f, &META, &ctx).len(), 1);
    }

    #[test]
    fn hostile_feeds_end_quickly() {
        use std::fmt::Write as _;
        use std::time::{Duration, Instant};

        // Each series alone reaches the per-series limit.
        let mut slow = String::new();
        for i in 0..20_000 {
            let _ = write!(
                slow,
                "BEGIN:VEVENT\nUID:{i}\nDTSTART:00010101T000000Z\nRRULE:FREQ=DAILY;COUNT=4000000000\nEND:VEVENT\n"
            );
        }
        // Overrides that each make us check a series that never matches.
        let mut overrides = "BEGIN:VEVENT\nUID:m\nDTSTART:19000101T090000Z\nRRULE:FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=30;COUNT=9\nEND:VEVENT\n".to_owned();
        for i in 0..20_000 {
            let _ = write!(
                overrides,
                "BEGIN:VEVENT\nUID:m\nRECURRENCE-ID:{:04}0101T090000Z\nDTSTART:20261127T090000Z\nEND:VEVENT\n",
                i % 9999 + 1
            );
        }
        let dates = "20261128T090000Z,".repeat(200_000);
        let lists = feed(&format!(
            "DTSTART:20261127T090000Z\nRRULE:FREQ=DAILY\nRDATE:{dates}\nEXDATE:{dates}"
        ));
        for (name, feed) in [("slow", slow), ("overrides", overrides), ("lists", lists)] {
            let began = Instant::now();
            let n = parse_feed(&feed, &META, &ctx()).len();
            assert!(n <= MAX_EVENTS);
            let took = began.elapsed();
            eprintln!("{name}: {took:?}");
            assert!(took < Duration::from_secs(20), "{name}: {took:?}");
        }
    }

    #[test]
    fn long_text_is_not_copied_into_every_occurrence() {
        let long = "é".repeat(500_000);
        let f = format!(
            "BEGIN:VEVENT\nUID:{long}\nSUMMARY:{long}\nURL:https://meet.google.com/{long}\nDTSTART:20261127T090000Z\nRRULE:FREQ=DAILY\nEND:VEVENT\n"
        );
        let ev = parse_feed(&f, &META, &ctx());
        assert_eq!(ev.len(), 8);
        assert!(
            ev.iter()
                .all(|e| e.uid.len() <= MAX_TEXT && e.title.len() <= MAX_TEXT && e.url.is_none())
        );
    }

    proptest::proptest! {
        #[test]
        fn rules_never_panic(
            rule in "FREQ=(DAILY|WEEKLY|MONTHLY|YEARLY)(;(INTERVAL|COUNT|BYMONTH|BYMONTHDAY|BYSETPOS|BYHOUR|BYDAY|UNTIL|WKST)=(-?[0-9]{1,10}|-?[1-5]?(MO|SU)|[0-9]{8}(T[0-9]{6}Z?)?)){0,4}",
            start in "[0-9]{4}(0[1-9]|1[0-2])(0[1-9]|[12][0-9])T[01][0-9][0-5][0-9]00Z?",
        ) {
            let _ = parse_feed(&feed(&format!("DTSTART:{start}\nRRULE:{rule}")), &META, &ctx());
        }

        #[test]
        fn parser_never_panics_on_arbitrary_input(s in ".{0,400}") {
            let _ = parse_feed(&s, &META, &ctx());
        }

        #[test]
        fn daily_series_count_matches_window(hour in 0u32..24, days_back in 0i64..400) {
            let start = jiff::civil::date(2026, 11, 26).checked_sub(Span::new().days(days_back)).unwrap();
            let feed = format!(
                "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:p\nSUMMARY:x\nDTSTART;TZID=Europe/London:{}T{hour:02}0000\nDURATION:PT30M\nRRULE:FREQ=DAILY\nEND:VEVENT\nEND:VCALENDAR\n",
                start.strftime("%Y%m%d"),
            );
            let n = parse_feed(&feed, &META, &ctx()).len();
            // The window covers 9 calendar days; every occurrence is in it once.
            proptest::prop_assert!((8..=10).contains(&n), "got {}", n);
        }
    }
}
