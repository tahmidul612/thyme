//! ICS calendars from a secret URL (for example Google's secret iCal
//! address).
//!
//! The feed is untrusted input. The parser caps the download at
//! [`MAX_BYTES`], expands recurrences only inside the sync window and at
//! most [`MAX_PER_SERIES`] times per series, and keeps at most
//! [`MAX_EVENTS`] occurrences.

use std::collections::{HashMap, HashSet};

use futures_util::StreamExt;
use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp, ToSpan};
use thyme_auth::Secret;
use thyme_model::domain::global_id;
use thyme_model::{Event, EventWhen};

use crate::net::{client, net_err, status_err};
use crate::{Delta, ProviderError, SyncContext};

/// Largest feed we read.
pub const MAX_BYTES: usize = 8 * 1024 * 1024;
/// Most occurrences per recurring series inside the window.
pub const MAX_PER_SERIES: u16 = 400;
/// Most rule iterations per series (about 55 years of a daily rule).
pub const MAX_ITERATIONS: usize = 20_000;
/// Most occurrences kept per feed.
pub const MAX_EVENTS: usize = 3000;

/// ICS provider for one calendar URL.
#[derive(Debug)]
pub struct IcsProvider {
    account: String,
    calendar: String,
    color: Option<String>,
    url: Secret,
    allow_http: bool,
    http: reqwest::Client,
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
        let text = String::from_utf8_lossy(&body);
        let events = parse_feed(&text, &self.meta(), ctx);
        Ok(Delta {
            tasks: None,
            events: Some(events),
            done: Vec::new(),
        })
    }

    fn meta(&self) -> FeedMeta<'_> {
        FeedMeta {
            account: &self.account,
            calendar: &self.calendar,
            color: self.color.as_deref(),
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
}

/// A content line: name, params, value.
#[derive(Debug, Clone)]
struct Prop {
    name: String,
    params: Vec<(String, String)>,
    value: String,
}

impl Prop {
    fn param(&self, key: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }
}

/// Unfold folded lines (RFC 5545 §3.1).
fn unfold(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if let Some(rest) = line.strip_prefix([' ', '\t'])
            && let Some(last) = out.last_mut()
        {
            last.push_str(rest);
            continue;
        }
        if !line.is_empty() {
            out.push(line.to_owned());
        }
    }
    out
}

fn parse_prop(line: &str) -> Option<Prop> {
    // Find the first ':' outside double quotes.
    let mut in_quotes = false;
    let mut colon = None;
    for (i, c) in line.char_indices() {
        match c {
            '"' => in_quotes = !in_quotes,
            ':' if !in_quotes => {
                colon = Some(i);
                break;
            }
            _ => {}
        }
    }
    let colon = colon?;
    let (head, value) = (&line[..colon], &line[colon + 1..]);
    let mut parts = head.split(';');
    let name = parts.next()?.trim().to_ascii_uppercase();
    let params = parts
        .filter_map(|p| {
            let (k, v) = p.split_once('=')?;
            Some((
                k.trim().to_ascii_uppercase(),
                v.trim_matches('"').to_owned(),
            ))
        })
        .collect();
    Some(Prop {
        name,
        params,
        value: value.to_owned(),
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IcsTime {
    Date(Date),
    At(Timestamp),
}

fn parse_time(prop: &Prop, default_tz: &TimeZone) -> Option<(IcsTime, Option<String>)> {
    parse_time_value(
        prop.value.trim(),
        prop.param("VALUE"),
        prop.param("TZID"),
        default_tz,
    )
}

fn parse_time_value(
    v: &str,
    value_type: Option<&str>,
    tzid: Option<&str>,
    default_tz: &TimeZone,
) -> Option<(IcsTime, Option<String>)> {
    if value_type.is_some_and(|t| t.eq_ignore_ascii_case("DATE")) || v.len() == 8 {
        let d = Date::strptime("%Y%m%d", v.get(..8)?).ok()?;
        return Some((IcsTime::Date(d), None));
    }
    let (body, utc) = match v.strip_suffix('Z') {
        Some(b) => (b, true),
        None => (v, false),
    };
    let dt = DateTime::strptime("%Y%m%dT%H%M%S", body).ok()?;
    if utc {
        let ts = dt.to_zoned_datetime(TimeZone::UTC).ok()?.timestamp();
        return Some((IcsTime::At(ts), Some("UTC".to_owned())));
    }
    // Unknown (for example Windows) zone names fall back to the user's zone.
    let (tz, name) = match tzid.and_then(|n| TimeZone::get(n).ok().map(|tz| (tz, n))) {
        Some((tz, n)) => (tz, Some(n.to_owned())),
        None => (
            default_tz.clone(),
            default_tz.iana_name().map(str::to_owned),
        ),
    };
    let ts = dt.to_zoned_datetime(tz).ok()?.timestamp();
    Some((IcsTime::At(ts), name))
}

#[derive(Debug, Default)]
struct RawEvent {
    uid: Option<String>,
    summary: Option<String>,
    start: Option<(IcsTime, Option<String>)>,
    start_local: Option<String>,
    end: Option<IcsTime>,
    duration: Option<Span>,
    rrule: Option<String>,
    exdates: Vec<IcsTime>,
    recurrence_id: Option<IcsTime>,
    cancelled: bool,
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
        .find(|w| is_meeting_url(w))
        .map(str::to_owned)
}

fn collect_events(lines: &[String], default_tz: &TimeZone) -> Vec<RawEvent> {
    let mut events = Vec::new();
    let mut cur: Option<RawEvent> = None;
    let mut depth_other = 0u32;
    for line in lines {
        let Some(p) = parse_prop(line) else { continue };
        match (
            p.name.as_str(),
            p.value.trim().to_ascii_uppercase().as_str(),
        ) {
            ("BEGIN", "VEVENT") if cur.is_none() => {
                cur = Some(RawEvent::default());
                continue;
            }
            ("END", "VEVENT") => {
                if let Some(ev) = cur.take() {
                    events.push(ev);
                }
                continue;
            }
            ("BEGIN", _) if cur.is_some() => {
                depth_other += 1;
                continue;
            }
            ("END", _) if cur.is_some() && depth_other > 0 => {
                depth_other -= 1;
                continue;
            }
            _ => {}
        }
        let Some(ev) = cur.as_mut() else { continue };
        if depth_other > 0 {
            continue; // VALARM and friends
        }
        match p.name.as_str() {
            "UID" => ev.uid = Some(p.value.trim().to_owned()),
            "SUMMARY" => ev.summary = Some(unescape(&p.value)),
            "DTSTART" => {
                ev.start = parse_time(&p, default_tz);
                ev.start_local = Some(p.value.trim().to_owned());
            }
            "DTEND" => ev.end = parse_time(&p, default_tz).map(|t| t.0),
            "DURATION" => ev.duration = parse_duration(p.value.trim()),
            "RRULE" => ev.rrule = Some(p.value.trim().to_owned()),
            "EXDATE" => {
                for v in p.value.split(',') {
                    if let Some((t, _)) =
                        parse_time_value(v.trim(), p.param("VALUE"), p.param("TZID"), default_tz)
                    {
                        ev.exdates.push(t);
                    }
                }
            }
            "RECURRENCE-ID" => ev.recurrence_id = parse_time(&p, default_tz).map(|t| t.0),
            "STATUS" => ev.cancelled = p.value.trim().eq_ignore_ascii_case("CANCELLED"),
            "URL" | "X-GOOGLE-CONFERENCE" if ev.url.is_none() => {
                ev.url = find_meeting_link(p.value.trim());
            }
            "DESCRIPTION" | "LOCATION" if ev.url.is_none() => {
                ev.url = find_meeting_link(&unescape(&p.value));
            }
            _ => {}
        }
    }
    events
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

/// Expand the RRULE of a master event into occurrence starts in the window.
/// Rewrite `UNTIL` so `rrule` accepts it (RFC 5545 §3.3.10):
/// - a DATE start keeps a date-only `UNTIL`, which we express as UTC
///   midnight to match the UTC-midnight DTSTART we build for all-day events;
/// - a date-time start needs a UTC `UNTIL`: a date-only value becomes the
///   end of that day in the start's zone, and a floating date-time is read
///   in the start's zone.
fn normalize_until(rule: &str, start: IcsTime, zone: &TimeZone) -> String {
    rule.split(';')
        .map(|part| {
            let Some((k, v)) = part.split_once('=') else {
                return part.to_owned();
            };
            if !k.trim().eq_ignore_ascii_case("UNTIL") {
                return part.to_owned();
            }
            let v = v.trim();
            let utc = |dt: DateTime, tz: &TimeZone| {
                dt.to_zoned_datetime(tz.clone()).ok().map(|z| {
                    z.timestamp()
                        .to_zoned_datetime(TimeZone::UTC)
                        .strftime("%Y%m%dT%H%M%SZ")
                        .to_string()
                })
            };
            let date = v.get(..8).and_then(|d| Date::strptime("%Y%m%d", d).ok());
            let fixed = match (start, date) {
                (_, None) => None,
                (IcsTime::Date(_), Some(d)) => Some(format!("{}T000000Z", d.strftime("%Y%m%d"))),
                (IcsTime::At(_), Some(_)) if v.ends_with('Z') => None,
                (IcsTime::At(_), Some(d)) if v.len() == 8 => utc(d.at(23, 59, 59, 0), zone),
                (IcsTime::At(_), Some(_)) => DateTime::strptime("%Y%m%dT%H%M%S", v)
                    .ok()
                    .and_then(|dt| utc(dt, zone)),
            };
            fixed.map_or_else(|| part.to_owned(), |f| format!("UNTIL={f}"))
        })
        .collect::<Vec<_>>()
        .join(";")
}

fn expand(
    ev: &RawEvent,
    start: IcsTime,
    tzname: Option<&str>,
    ctx: &SyncContext,
    len: Span,
) -> Vec<IcsTime> {
    let Some(raw_rule) = ev.rrule.as_deref() else {
        return vec![start];
    };
    let zone = match (start, tzname) {
        (IcsTime::At(_), Some(name)) => TimeZone::get(name).unwrap_or(TimeZone::UTC),
        _ => TimeZone::UTC,
    };
    let rule = normalize_until(raw_rule, start, &zone);
    let rule = rule.as_str();
    let uid_hash = fnv(ev.uid.as_deref().unwrap_or(""));
    // Build a canonical DTSTART line rrule understands.
    let dtstart = match start {
        IcsTime::Date(d) => format!("DTSTART:{}T000000Z", d.strftime("%Y%m%d")),
        IcsTime::At(ts) => match tzname {
            Some(name) if name != "UTC" => {
                let Ok(tz) = TimeZone::get(name) else {
                    return vec![start];
                };
                format!(
                    "DTSTART;TZID={name}:{}",
                    ts.to_zoned_datetime(tz).strftime("%Y%m%dT%H%M%S")
                )
            }
            _ => format!(
                "DTSTART:{}",
                ts.to_zoned_datetime(TimeZone::UTC)
                    .strftime("%Y%m%dT%H%M%SZ")
            ),
        },
    };
    let set: rrule::RRuleSet = match format!("{dtstart}\nRRULE:{rule}").parse() {
        Ok(s) => s,
        Err(first) => {
            // A DTSTART inside a DST gap or overlap is rejected; retry in UTC,
            // which keeps the series at the cost of an hour's drift across DST.
            let IcsTime::At(ts) = start else {
                tracing::debug!(uid = %uid_hash, error = %first, "unsupported RRULE; keeping the first occurrence");
                return vec![start];
            };
            let utc = format!(
                "DTSTART:{}\nRRULE:{rule}",
                ts.to_zoned_datetime(TimeZone::UTC)
                    .strftime("%Y%m%dT%H%M%SZ")
            );
            match utc.parse() {
                Ok(s) => s,
                Err(e) => {
                    tracing::debug!(uid = %uid_hash, error = %e, "unsupported RRULE; keeping the first occurrence");
                    return vec![start];
                }
            }
        }
    };
    // Widen the lower bound by the event length so running events are kept.
    // Zoned arithmetic: a Timestamp rejects day units, which dropped all-day
    // occurrences on the window's first day.
    let lower = ctx
        .window_start
        .to_zoned_datetime(TimeZone::UTC)
        .checked_sub(len)
        .map_or(ctx.window_start, |z| z.timestamp());
    let (Some(after), Some(before)) = (to_chrono(lower), to_chrono(ctx.window_end)) else {
        return vec![start];
    };
    // Iterate ourselves: rrule's own limit counts occurrences before the
    // window, which drops long-running series. Our bounds are the window,
    // MAX_PER_SERIES and MAX_ITERATIONS.
    let mut out = Vec::new();
    for (i, d) in set.into_iter().enumerate() {
        if i >= MAX_ITERATIONS || d > before || out.len() >= usize::from(MAX_PER_SERIES) {
            break;
        }
        if d < after {
            continue;
        }
        let Ok(ts) = Timestamp::from_second(d.timestamp()) else {
            continue;
        };
        out.push(match start {
            IcsTime::Date(_) => IcsTime::Date(ts.to_zoned_datetime(TimeZone::UTC).date()),
            IcsTime::At(_) => IcsTime::At(ts),
        });
    }
    out
}

fn to_chrono(ts: Timestamp) -> Option<chrono::DateTime<rrule::Tz>> {
    chrono::DateTime::from_timestamp(ts.as_second(), 0).map(|d| d.with_timezone(&rrule::Tz::UTC))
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

/// Parse a feed into event occurrences inside the context's window.
pub fn parse_feed(text: &str, meta: &FeedMeta<'_>, ctx: &SyncContext) -> Vec<Event> {
    let lines = unfold(text);
    let raw = collect_events(&lines, &ctx.tz);

    // Overrides keyed by (uid, original start).
    let mut overrides: HashMap<(String, String), &RawEvent> = HashMap::new();
    for ev in &raw {
        if let (Some(uid), Some(rid)) = (&ev.uid, ev.recurrence_id) {
            overrides.insert((uid.clone(), time_key(rid)), ev);
        }
    }

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for ev in raw.iter().filter(|e| e.recurrence_id.is_none()) {
        if ev.cancelled {
            continue;
        }
        let Some((start, tzname)) = ev.start.clone() else {
            continue;
        };
        let uid = ev
            .uid
            .clone()
            .unwrap_or_else(|| fnv(ev.start_local.as_deref().unwrap_or("")));
        let len = event_len(ev, start);
        let exdates: HashSet<String> = ev.exdates.iter().map(|t| time_key(*t)).collect();
        for occ in expand(ev, start, tzname.as_deref(), ctx, len) {
            let key = time_key(occ);
            if exdates.contains(&key) {
                continue;
            }
            let (source, occ_start) = match overrides.get(&(uid.clone(), key.clone())) {
                Some(o) if o.cancelled => continue,
                Some(o) => match o.start.clone() {
                    Some((s, _)) => (*o, s),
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
    // Overrides whose master is missing from the feed still show.
    for ((uid, key), o) in &overrides {
        let id_key = format!("{uid}|{key}");
        if o.cancelled
            || seen.contains(&id_key)
            || raw
                .iter()
                .any(|e| e.recurrence_id.is_none() && e.uid.as_ref() == Some(uid))
        {
            continue;
        }
        let Some((s, _)) = o.start.clone() else {
            continue;
        };
        let Some(when) = make_when(s, event_len(o, s)) else {
            continue;
        };
        if overlaps(&when, ctx) && out.len() < MAX_EVENTS {
            out.push(build_event(o, o, meta, uid, &id_key, when));
        }
    }
    out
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
        id: global_id(meta.account, &fnv(id_key)),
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
        recurring: master.rrule.is_some(),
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
        let lines = unfold("SUMMARY:Hello\r\n  world\r\nUID:1\r\n");
        assert_eq!(
            lines,
            vec!["SUMMARY:Hello world".to_owned(), "UID:1".to_owned()]
        );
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
    fn until_normalisation() {
        let ny = TimeZone::get("America/New_York").unwrap();
        let at = IcsTime::At(Timestamp::UNIX_EPOCH);
        assert_eq!(
            normalize_until("FREQ=DAILY;UNTIL=20261201T090000", at, &ny),
            "FREQ=DAILY;UNTIL=20261201T140000Z"
        );
        assert_eq!(
            normalize_until("FREQ=DAILY;UNTIL=20261201", at, &ny),
            "FREQ=DAILY;UNTIL=20261202T045959Z"
        );
        assert_eq!(
            normalize_until("FREQ=DAILY;UNTIL=20261201T090000Z", at, &ny),
            "FREQ=DAILY;UNTIL=20261201T090000Z"
        );
        let d = IcsTime::Date(jiff::civil::date(2026, 1, 1));
        assert_eq!(
            normalize_until("UNTIL=20261201;FREQ=WEEKLY", d, &TimeZone::UTC),
            "UNTIL=20261201T000000Z;FREQ=WEEKLY"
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

    proptest::proptest! {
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
