//! Calendars from a CalDAV server (RFC 4791), read-only.
//!
//! - **Discovery** (RFC 6764): the address the user gave, then
//!   `/.well-known/caldav`, then `/`, each asked for the user's principal and
//!   calendar home. It runs once and again after a failed sync.
//! - **Every sync** lists the calendar home. A calendar is fetched only when
//!   its change marker (`getctag` or `sync-token`) or the window changed.
//! - **Fetching** asks for the events that touch the window and reads them
//!   with the ICS parser and its limits. Recurrences expand here.
//!
//! A sync gives every calendar or fails, so a calendar never vanishes
//! because its server had a problem. Where the password may go is
//! decided in `dav.rs`.

use std::collections::HashMap;

use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use thyme_auth::Secret;
use thyme_model::config::AccountConfig;
use thyme_model::{CalendarRef, Event};
use url::Url;

use crate::dav::{
    Dav, Method, NS_APPLE, NS_CALDAV, NS_CS, NS_DAV, Response, child, parse, percent_decode,
    responses, server_url,
};
use crate::ics::{FeedMeta, FeedReader, MAX_EVENTS, is_whole_calendar};
use crate::net::client_without_redirects;
use crate::{Delta, ProviderError, SyncContext};

/// Most calendars per account.
pub const MAX_CALENDARS: usize = 50;
/// Longest calendar name kept, in characters.
const MAX_NAME: usize = 100;
/// Longest calendar id, in bytes. Calendars with a longer one are skipped.
const MAX_ID: usize = 255;

const FIND_HOME: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<d:propfind xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:prop><d:current-user-principal/><c:calendar-home-set/></d:prop></d:propfind>"#;

const LIST: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<d:propfind xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav" xmlns:cs="http://calendarserver.org/ns/" xmlns:a="http://apple.com/ns/ical/"><d:prop><d:resourcetype/><d:displayname/><d:owner/><d:sync-token/><cs:getctag/><c:supported-calendar-component-set/><a:calendar-color/></d:prop></d:propfind>"#;

/// CalDAV provider for one account.
#[derive(Debug)]
pub struct CaldavProvider {
    config: AccountConfig,
    password: Secret,
    allow_http: bool,
    dav: Option<Dav>,
    home: Option<Home>,
    fetched: HashMap<String, Fetched>,
}

/// What discovery found.
#[derive(Debug, Clone)]
struct Home {
    url: Url,
    /// Path of the user's principal, to tell own calendars from shared ones.
    principal: Option<String>,
}

/// The last good state of one calendar.
#[derive(Debug)]
struct Fetched {
    /// The server's change marker and everything else the events depend on.
    /// `None` when the server gives no marker.
    key: Option<FetchKey>,
    events: Vec<Event>,
}

#[derive(Debug, Clone, PartialEq)]
struct FetchKey {
    marker: String,
    window: (Timestamp, Timestamp),
    tz: TimeZone,
    calendar: Calendar,
}

/// One event calendar of the account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Calendar {
    /// Its id and whether it is the user's own.
    pub calendar: CalendarRef,
    /// Display name, from the config or the server.
    pub name: String,
    /// Colour `#rrggbb`, from the config or the server.
    pub color: Option<String>,
}

/// A calendar as listed by the server.
#[derive(Debug)]
struct Listed {
    calendar: Calendar,
    url: Url,
    /// Changes whenever the calendar does.
    marker: Option<String>,
}

impl Listed {
    fn id(&self) -> &str {
        &self.calendar.calendar.id
    }
}

/// Check a server address before it goes into the config.
///
/// # Errors
/// Says what is wrong with it.
pub fn check_server_url(url: &str) -> Result<(), &'static str> {
    server_url(url, false).map(|_| ())
}

/// A path as text without `/` at the ends, to compare addresses.
fn plain_path(url: &Url) -> String {
    percent_decode(url.path()).trim_matches('/').to_owned()
}

fn short(s: &str) -> String {
    s.chars().take(MAX_NAME).collect()
}

/// `#rrggbb` from `#RRGGBB` or Apple's `#RRGGBBAA`.
fn color(s: &str) -> Option<String> {
    let hex = s.strip_prefix('#')?;
    let ok = matches!(hex.len(), 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit());
    ok.then(|| format!("#{}", hex[..6].to_ascii_lowercase()))
}

impl CaldavProvider {
    /// New provider for a `caldav` account. A mistake in the config is
    /// reported by [`CaldavProvider::sync`], so other accounts still work.
    pub fn new(config: AccountConfig, password: Secret) -> Self {
        Self {
            config,
            password,
            allow_http: false,
            dav: None,
            home: None,
            fetched: HashMap::new(),
        }
    }

    /// Allow plain `http://` (tests against a local server only).
    #[must_use]
    pub fn allow_http(mut self) -> Self {
        self.allow_http = true;
        self
    }

    /// Account id.
    pub fn account(&self) -> &str {
        &self.config.id
    }

    fn connect(&self) -> Result<Dav, ProviderError> {
        let missing = |what: &str| ProviderError::Rejected(format!("the account has no {what}"));
        let url = self.config.url.as_deref().ok_or_else(|| missing("url"))?;
        let user = self.config.username.clone().unwrap_or_default();
        // Basic authentication ends the user name at the first colon.
        if user.is_empty() || user.contains(':') {
            return Err(missing("usable username"));
        }
        let url =
            server_url(url, self.allow_http).map_err(|e| ProviderError::Rejected(e.to_owned()))?;
        let http = client_without_redirects(!self.allow_http)?;
        Ok(Dav::new(http, url, user, self.password.clone()))
    }

    /// The account's event calendars, disabled ones included.
    ///
    /// # Errors
    /// See [`ProviderError`].
    pub async fn calendars(&mut self) -> Result<Vec<Calendar>, ProviderError> {
        let dav = match self.dav.take() {
            Some(dav) => dav,
            None => self.connect()?,
        };
        let result = self.list(&dav).await;
        self.dav = Some(dav);
        Ok(result?.into_iter().map(|l| l.calendar).collect())
    }

    /// Fetch what changed.
    ///
    /// # Errors
    /// See [`ProviderError`].
    pub async fn sync(&mut self, ctx: &SyncContext) -> Result<Delta, ProviderError> {
        let dav = match self.dav.take() {
            Some(dav) => dav,
            None => self.connect()?,
        };
        let result = self.sync_with(&dav, ctx).await;
        self.dav = Some(dav);
        if result.is_err() {
            // The account may have moved to another address.
            self.home = None;
        }
        Ok(Delta {
            events: Some(result?),
            ..Delta::default()
        })
    }

    async fn sync_with(
        &mut self,
        dav: &Dav,
        ctx: &SyncContext,
    ) -> Result<Vec<Event>, ProviderError> {
        let calendars = self.list(dav).await?;
        let off = |id: &str| self.config.calendar(id).is_some_and(|c| c.disabled);
        let calendars: Vec<_> = calendars.into_iter().filter(|c| !off(c.id())).collect();
        self.fetched
            .retain(|id, _| calendars.iter().any(|c| c.id() == id));
        let mut out: Vec<Event> = Vec::new();
        for c in calendars {
            let id = c.id().to_owned();
            let key = c.marker.as_ref().map(|marker| FetchKey {
                marker: marker.clone(),
                window: (ctx.window_start, ctx.window_end),
                tz: ctx.tz.clone(),
                calendar: c.calendar.clone(),
            });
            let current = self.fetched.get(&id).filter(|f| f.key.is_some());
            if current.is_none_or(|f| f.key != key) {
                let events = self.fetch(dav, &c, ctx).await.inspect_err(|error| {
                    tracing::warn!(account = %self.config.id, calendar = %id, %error, "calendar not fetched");
                })?;
                self.fetched.insert(id.clone(), Fetched { key, events });
            }
            if let Some(f) = self.fetched.get(&id) {
                let room = MAX_EVENTS - out.len();
                if f.events.len() > room {
                    tracing::warn!(account = %self.config.id, "too many events; some are left out");
                }
                out.extend(f.events.iter().take(room).cloned());
            }
        }
        Ok(out)
    }

    /// Find the calendar home.
    async fn discover(&self, dav: &Dav) -> Result<Home, ProviderError> {
        let server = dav.server();
        let mut starts = Vec::new();
        for path in ["", "/.well-known/caldav", "/"] {
            let url = dav.check(server, path)?;
            // A bare host is only worth asking after the well-known address.
            if (path.is_empty() && url.path() == "/") || starts.contains(&url) {
                continue;
            }
            starts.push(url);
        }
        let mut last = None;
        for start in starts {
            match self.home_from(dav, &start).await {
                Ok(Some(home)) => return Ok(home),
                Ok(None) => {}
                // This address has no CalDAV; the next one may.
                Err(e @ (ProviderError::Http(300..=499 | 501) | ProviderError::Parse(_))) => {
                    last = Some(e);
                }
                Err(e) => return Err(e),
            }
        }
        tracing::debug!(account = %self.config.id, error = ?last, "no calendar home found");
        Err(ProviderError::Rejected(
            "no calendars found at the server address".to_owned(),
        ))
    }

    /// Ask one address for the calendar home, over the principal if needed.
    async fn home_from(&self, dav: &Dav, start: &Url) -> Result<Option<Home>, ProviderError> {
        let mut at = start.clone();
        let mut principal = None;
        for _ in 0..2 {
            let (from, text) = dav.send(Method::Propfind, &at, "0", FIND_HOME).await?;
            let doc = parse(&text)?;
            let find = |ns: &str, name: &str| {
                responses(&doc)
                    .find_map(|r| r.prop_href(ns, name))
                    .map(|href| dav.check(&from, href))
                    .transpose()
            };
            if let Some(p) = find(NS_DAV, "current-user-principal")? {
                principal = Some(p);
            }
            if let Some(url) = find(NS_CALDAV, "calendar-home-set")? {
                let principal = principal.as_ref().map(plain_path);
                return Ok(Some(Home { url, principal }));
            }
            match &principal {
                Some(p) if *p != at => at = p.clone(),
                _ => return Ok(None),
            }
        }
        Ok(None)
    }

    async fn list(&mut self, dav: &Dav) -> Result<Vec<Listed>, ProviderError> {
        let home = match &self.home {
            Some(home) => home.clone(),
            None => self.discover(dav).await?,
        };
        let (from, text) = dav.send(Method::Propfind, &home.url, "1", LIST).await?;
        let doc = parse(&text)?;
        let mut out: Vec<Listed> = Vec::new();
        for r in responses(&doc) {
            if r.status() == Some(507) {
                return Err(incomplete());
            }
            let Some(c) = self.calendar(dav, &home, &from, r)? else {
                continue;
            };
            if out.iter().any(|o| o.id() == c.id()) {
                continue;
            }
            if out.len() == MAX_CALENDARS {
                tracing::warn!(account = %self.config.id, "too many calendars; some are left out");
                break;
            }
            out.push(c);
        }
        self.home = Some(home);
        Ok(out)
    }

    /// Read one entry of the calendar home. `None` for anything that isn't an
    /// event calendar: the home itself, inboxes, task lists, deleted ones.
    fn calendar(
        &self,
        dav: &Dav,
        home: &Home,
        from: &Url,
        r: Response<'_, '_>,
    ) -> Result<Option<Listed>, ProviderError> {
        let Some(kind) = r.prop(NS_DAV, "resourcetype") else {
            return Ok(None);
        };
        if child(kind, NS_CALDAV, "calendar").is_none() {
            return Ok(None);
        }
        // Without the list every component is allowed (RFC 4791 §5.2.3).
        let events = r
            .prop(NS_CALDAV, "supported-calendar-component-set")
            .is_none_or(|set| {
                set.children()
                    .filter(|n| n.has_tag_name((NS_CALDAV, "comp")))
                    .filter_map(|n| n.attribute("name"))
                    .any(|n| n.eq_ignore_ascii_case("VEVENT"))
            });
        let Some(href) = r.href().filter(|_| events) else {
            return Ok(None);
        };
        let url = dav.check(from, href)?;
        let path = url.path().trim_end_matches('/');
        let id = percent_decode(path.rsplit('/').next().unwrap_or(path));
        // Not cut: two calendars could end up with one id.
        if id.is_empty() || id.len() > MAX_ID {
            return Ok(None);
        }
        let owner = r
            .prop_href(NS_DAV, "owner")
            .and_then(|o| from.join(o).ok())
            .map(|o| plain_path(&o));
        let own =
            owner.is_some() && owner == home.principal && child(kind, NS_CS, "shared").is_none();
        let settings = self.config.calendar(&id);
        let name = settings
            .and_then(|s| s.name.as_deref())
            .or_else(|| r.text(NS_DAV, "displayname"))
            .unwrap_or(&self.config.name);
        let color = settings
            .and_then(|s| s.calendar_color.as_deref())
            .or_else(|| r.text(NS_APPLE, "calendar-color"))
            .and_then(color)
            .or_else(|| self.config.calendar_color.clone());
        let marker = r
            .text(NS_CS, "getctag")
            .or_else(|| r.text(NS_DAV, "sync-token"))
            .map(str::to_owned);
        Ok(Some(Listed {
            calendar: Calendar {
                name: short(name),
                color,
                calendar: CalendarRef { id, own },
            },
            url,
            marker,
        }))
    }

    async fn fetch(
        &self,
        dav: &Dav,
        c: &Listed,
        ctx: &SyncContext,
    ) -> Result<Vec<Event>, ProviderError> {
        // A day more on both sides: all-day and floating events have no zone,
        // and the server may read them in another one than we do.
        let day = SignedDuration::from_hours(24);
        let at = |t: Timestamp| t.strftime("%Y%m%dT%H%M%SZ").to_string();
        let from = at(ctx
            .window_start
            .saturating_sub(day)
            .unwrap_or(ctx.window_start));
        let to = at(ctx.window_end.saturating_add(day).unwrap_or(ctx.window_end));
        let query = format!(
            r#"<?xml version="1.0" encoding="utf-8"?>
<c:calendar-query xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:prop><c:calendar-data/></d:prop><c:filter><c:comp-filter name="VCALENDAR"><c:comp-filter name="VEVENT"><c:time-range start="{from}" end="{to}"/></c:comp-filter></c:comp-filter></c:filter></c:calendar-query>"#
        );
        let (_, text) = dav.send(Method::Report, &c.url, "1", &query).await?;
        let doc = parse(&text)?;
        let me = self.config.email.iter().chain(&self.config.username);
        let mut reader = FeedReader::new(me.cloned().collect());
        let mut unreadable = 0usize;
        for r in responses(&doc) {
            if r.status() == Some(507) {
                return Err(incomplete());
            }
            // An object deleted meanwhile has a status and no data.
            let Some(data) = r.prop(NS_CALDAV, "calendar-data") else {
                continue;
            };
            match data.text() {
                Some(data) if is_whole_calendar(data) => reader.read(data, &ctx.tz),
                _ => unreadable += 1,
            }
        }
        drop(doc);
        let meta = FeedMeta {
            account: &self.config.id,
            calendar: &c.calendar.name,
            color: c.calendar.color.as_deref(),
            calendar_ref: Some(&c.calendar.calendar),
        };
        let feed = reader.finish(&meta, ctx);
        if unreadable > 0 || feed.unsupported > 0 || feed.truncated {
            tracing::warn!(
                account = %self.config.id,
                calendar = %c.id(),
                unreadable,
                unsupported_rules = feed.unsupported,
                truncated = feed.truncated,
                "some events are missing or show once"
            );
        }
        Ok(feed.events)
    }
}

/// The server cut its answer (507): the rest would look deleted.
fn incomplete() -> ProviderError {
    ProviderError::Parse("the server's answer is incomplete".to_owned())
}
