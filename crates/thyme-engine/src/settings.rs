//! `Settings1`: reads the config file for the settings page and edits it.
//!
//! The file belongs to the user. An edit changes only the keys it names and
//! keeps comments, order and formatting; it is refused as a whole when one
//! value is wrong or when the file is not the one the page was showing.
//! Errors name keys, never the values of other keys.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{Map, Value as Json, json};
use thyme_model::ClockTime;
use thyme_model::config::{AccountConfig, AccountKind, Config, ContextConfig, Dow};
use thyme_model::ids::PAYLOAD_VERSION;
use thyme_model::views::{LearningStatus, SyncState};
use toml_edit::{
    Array, ArrayOfTables, Decor, DocumentMut, InlineTable, Item, Table, TableLike, Value,
};

/// Largest `changes` argument, in bytes.
const MAX_CHANGES: usize = 64 * 1024;
/// Most names in one list.
const MAX_LIST: usize = 100;
/// Longest name, in characters.
const MAX_NAME: usize = 200;
/// Longest calendar id, in bytes (as in the `CalDAV` provider).
const MAX_CALENDAR_ID: usize = 255;
/// The context the page calls "work hours".
const WORK_HOURS: &str = "work hours";

/// Why a `Settings1` call failed. The config file is as it was.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SettingsError {
    /// The file changed since the caller read it.
    #[error("the config file was changed by another program")]
    Conflict,
    /// A change that is not allowed; starts with the key.
    #[error("{0}")]
    InvalidValue(String),
    /// The file has a mistake that the user has to fix first.
    #[error("{0}")]
    ConfigInvalid(String),
    /// The file could not be read or written.
    #[error("{0}")]
    NotSaved(String),
    /// A server could not be asked for its calendars.
    #[error("{0}")]
    Unavailable(String),
    /// The session is locked.
    #[error("the screen is locked")]
    ScreenLocked,
}

type Result<T, E = SettingsError> = std::result::Result<T, E>;

fn invalid<T>(key: &str, why: impl std::fmt::Display) -> Result<T> {
    Err(SettingsError::InvalidValue(format!("{key}: {why}")))
}

/// What a key accepts.
#[derive(Debug, Clone, Copy)]
enum Kind {
    Bool,
    Time,
    Int(i64, i64),
    Names,
    Day,
    WorkHours,
}

/// Every setting on the page: section, key, kind.
const SETTINGS: [(&str, &str, Kind); 20] = [
    ("lock", "titles", Kind::Bool),
    ("lock", "hidden_projects", Kind::Names),
    ("lock", "night_start", Kind::Time),
    ("lock", "night_end", Kind::Time),
    ("nudges", "briefing", Kind::Bool),
    ("nudges", "briefing_from", Kind::Time),
    ("nudges", "briefing_until", Kind::Time),
    ("nudges", "drift", Kind::Bool),
    ("nudges", "heads_up", Kind::Bool),
    ("nudges", "heads_up_min", Kind::Int(1, 120)),
    ("nudges", "summary", Kind::Bool),
    ("nudges", "summary_at", Kind::Time),
    ("nudges", "dnd", Kind::Bool),
    ("ranking", "learn", Kind::Bool),
    ("ranking", "work_hours", Kind::WorkHours),
    ("routine", "todoist_recurring_with_time", Kind::Bool),
    ("routine", "projects", Kind::Names),
    ("routine", "labels", Kind::Names),
    ("routine", "grace_min", Kind::Int(0, 240)),
    ("review", "day", Kind::Day),
];

/// The config file as it is now.
#[derive(Debug)]
pub(crate) struct File {
    /// Where it really is, behind any symlinks.
    target: PathBuf,
    /// `None` when there is no file, which is an empty config.
    bytes: Option<Vec<u8>>,
}

impl File {
    pub(crate) fn read(path: &Path) -> Result<Self> {
        let failed = |e: io::Error| SettingsError::NotSaved(format!("reading the config: {e}"));
        let target = match std::fs::canonicalize(path) {
            Ok(p) => p,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if std::fs::symlink_metadata(path).is_ok() {
                    return Err(SettingsError::NotSaved(
                        "the config file is a link to a file that does not exist".to_owned(),
                    ));
                }
                path.to_owned()
            }
            Err(e) => return Err(failed(e)),
        };
        let bytes = match std::fs::read(&target) {
            Ok(b) => Some(b),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(failed(e)),
        };
        Ok(Self { target, bytes })
    }

    /// Names these exact contents.
    pub(crate) fn revision(&self) -> String {
        let mut h = DefaultHasher::new();
        self.bytes.hash(&mut h);
        format!("{:016x}", h.finish())
    }

    fn text(&self) -> Result<&str> {
        std::str::from_utf8(self.bytes.as_deref().unwrap_or_default())
            .map_err(|_| SettingsError::ConfigInvalid("the file is not UTF-8 text".to_owned()))
    }

    pub(crate) fn config(&self) -> Result<Config> {
        let text = self.text()?;
        Config::from_toml(text).map_err(|e| SettingsError::ConfigInvalid(e.summary(text)))
    }

    /// Make `changes` (JSON) and save, unless the file is no longer `revision`.
    pub(crate) fn apply(&self, revision: &str, changes: &str) -> Result<()> {
        if self.revision() != revision {
            return Err(SettingsError::Conflict);
        }
        let new = edit(self.text()?, changes)?;
        if self.bytes.as_deref().unwrap_or_default() == new.as_bytes() {
            return Ok(());
        }
        match thyme_auth::replace_if_unchanged(&self.target, self.bytes.as_deref(), new.as_bytes())
        {
            Ok(true) => Ok(()),
            Ok(false) => Err(SettingsError::Conflict),
            Err(e) => Err(SettingsError::NotSaved(format!("writing the config: {e}"))),
        }
    }
}

/// One account on the page. No address, user name, email or command.
#[derive(Debug, Serialize)]
struct AccountView<'a> {
    id: &'a str,
    kind: &'static str,
    name: &'a str,
    calendar_color: Option<&'a str>,
    lock_hidden: bool,
    disabled: bool,
    state: Option<SyncState>,
}

/// Payload of `Settings1.Get`.
#[derive(Debug, Serialize)]
pub(crate) struct SettingsView<'a> {
    v: u32,
    revision: String,
    problem: Option<String>,
    settings: Map<String, Json>,
    defaults: Map<String, Json>,
    accounts: Vec<AccountView<'a>>,
    projects: Vec<&'a str>,
    labels: Vec<&'a str>,
    learning: LearningStatus,
}

impl<'a> SettingsView<'a> {
    pub(crate) fn new(
        revision: String,
        problem: Option<String>,
        cfg: &'a Config,
        state: impl Fn(&str) -> Option<SyncState>,
        projects: Vec<&'a str>,
        labels: Vec<&'a str>,
        learning: LearningStatus,
    ) -> Self {
        let accounts = cfg.accounts.iter().map(|a| AccountView {
            id: &a.id,
            kind: a.kind.as_str(),
            name: &a.name,
            calendar_color: a.calendar_color.as_deref(),
            lock_hidden: a.lock_hidden,
            disabled: a.disabled,
            state: if a.disabled { None } else { state(&a.id) },
        });
        Self {
            v: PAYLOAD_VERSION,
            revision,
            problem,
            settings: settings_of(cfg),
            defaults: settings_of(&Config::default()),
            accounts: accounts.collect(),
            projects,
            labels,
            learning,
        }
    }
}

fn is_work_hours(name: &str) -> bool {
    name.trim().eq_ignore_ascii_case(WORK_HOURS)
}

fn work_hours(cfg: &Config) -> Option<&ContextConfig> {
    cfg.ranking.contexts.iter().find(|c| is_work_hours(&c.name))
}

/// Every setting of the page as `section.key`.
fn settings_of(cfg: &Config) -> Map<String, Json> {
    let all = serde_json::to_value(cfg).unwrap_or_default();
    SETTINGS
        .iter()
        .map(|&(section, key, kind)| {
            let v = match kind {
                Kind::WorkHours => work_hours(cfg).map_or(Json::Null, |c| {
                    json!({
                        "enabled": !c.disabled, "days": c.days, "start": c.start, "end": c.end,
                        "projects": c.projects, "labels": c.labels,
                    })
                }),
                _ => all[section][key].clone(),
            };
            (format!("{section}.{key}"), v)
        })
        .collect()
}

/// `text` with `changes` made, if every one of them is allowed.
pub(crate) fn edit(text: &str, changes: &str) -> Result<String> {
    let before =
        Config::from_toml(text).map_err(|e| SettingsError::ConfigInvalid(e.summary(text)))?;
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|_| SettingsError::ConfigInvalid("not valid TOML".to_owned()))?;
    if changes.len() > MAX_CHANGES {
        return invalid("changes", "too long");
    }
    let changes: Json = serde_json::from_str(changes)
        .map_err(|_| SettingsError::InvalidValue("changes: not valid JSON".to_owned()))?;
    let mut touched = Vec::new();
    let mut renames = Vec::new();
    for (part, v) in object("changes", &changes)? {
        match part.as_str() {
            "settings" => {
                for (key, v) in object("settings", v)? {
                    setting(&mut doc, key, v)?;
                    touched.push(key.as_str());
                }
            }
            "accounts" => {
                for (id, v) in object("accounts", v)? {
                    if let Some(new) = account(&mut doc, &before, id, v)? {
                        renames.push((id.as_str(), new));
                    }
                }
            }
            _ => return invalid("changes", "only settings and accounts are allowed"),
        }
    }
    rename_routines(&mut doc, &before, &renames);
    let text = doc.to_string();
    let after = Config::from_toml(&text).map_err(|e| {
        SettingsError::NotSaved(format!("the change does not fit: {}", e.summary(&text)))
    })?;
    check(&after, &touched)?;
    for (id, new) in &renames {
        let taken = |a: &AccountConfig| a.id != *id && a.name.eq_ignore_ascii_case(new);
        if after.accounts.iter().any(taken) {
            return invalid(
                &format!("accounts.{id}.name"),
                "another account has this name",
            );
        }
    }
    Ok(text)
}

/// Rules about more than one key, for the keys that were changed.
fn check(cfg: &Config, touched: &[&str]) -> Result<()> {
    let any = |keys: [&str; 2]| keys.iter().any(|k| touched.contains(k));
    if any(["lock.night_start", "lock.night_end"]) {
        match (cfg.lock.night_start, cfg.lock.night_end) {
            (Some(_), None) => return invalid("lock.night_end", "night hours need an end too"),
            (None, Some(_)) => return invalid("lock.night_start", "night hours need a start too"),
            (Some(a), Some(b)) if a == b => {
                return invalid("lock.night_end", "must differ from the start");
            }
            _ => {}
        }
    }
    if any(["nudges.briefing_from", "nudges.briefing_until"])
        && cfg.nudges.briefing_from >= cfg.nudges.briefing_until
    {
        return invalid("nudges.briefing_until", "must be later than the start");
    }
    Ok(())
}

fn object<'a>(key: &str, v: &'a Json) -> Result<&'a Map<String, Json>> {
    match v {
        Json::Object(m) => Ok(m),
        _ => invalid(key, "expected an object"),
    }
}

fn boolean(key: &str, v: &Json) -> Result<bool> {
    v.as_bool()
        .map_or_else(|| invalid(key, "expected true or false"), Ok)
}

fn time(key: &str, v: &Json) -> Result<ClockTime> {
    let Some(s) = v.as_str() else {
        return invalid(key, "expected HH:MM");
    };
    s.parse().or_else(|_| {
        // Only what could have been meant as a time.
        let got: String = s.chars().filter(|c| !c.is_control()).take(8).collect();
        invalid(key, format!("expected HH:MM, got {got:?}"))
    })
}

fn name(key: &str, v: &Json) -> Result<String> {
    let Some(s) = v.as_str().map(str::trim) else {
        return invalid(key, "expected a name");
    };
    if s.is_empty() || s.chars().count() > MAX_NAME {
        return invalid(key, format!("a name has 1 to {MAX_NAME} characters"));
    }
    if s.contains(char::is_control) {
        return invalid(key, "a name can't have control characters");
    }
    // A calendar address is a secret, and the config is no place for one.
    if s.contains("://") {
        return invalid(key, "this looks like an address, not a name");
    }
    Ok(s.to_owned())
}

fn names(key: &str, v: &Json) -> Result<Vec<String>> {
    let Some(list) = v.as_array() else {
        return invalid(key, "expected a list of names");
    };
    if list.len() > MAX_LIST {
        return invalid(key, format!("at most {MAX_LIST} names"));
    }
    let mut out: Vec<String> = Vec::new();
    for v in list {
        let n = name(key, v)?;
        if !out.contains(&n) {
            out.push(n);
        }
    }
    Ok(out)
}

fn day(key: &str, v: &Json) -> Result<String> {
    match (serde_json::from_value::<Dow>(v.clone()), v.as_str()) {
        (Ok(_), Some(d)) => Ok(d.to_owned()),
        _ => invalid(key, "expected mon, tue, wed, thu, fri, sat or sun"),
    }
}

fn color(key: &str, v: &Json) -> Result<String> {
    match v.as_str().and_then(|c| crate::sanitize::color(Some(c))) {
        Some(c) => Ok(c.to_ascii_lowercase()),
        None => invalid(key, "expected a colour like #87b188"),
    }
}

fn strings(list: &[String]) -> Value {
    Value::Array(list.iter().map(String::as_str).collect::<Array>())
}

/// Change one `section.key`.
fn setting(doc: &mut DocumentMut, full: &str, v: &Json) -> Result<()> {
    let Some(&(section, key, kind)) = SETTINGS
        .iter()
        .find(|(s, k, _)| full.split_once('.') == Some((s, k)))
    else {
        let shown: String = full.chars().filter(|c| !c.is_control()).take(60).collect();
        return invalid(&shown, "not a setting of this page");
    };
    if let Kind::WorkHours = kind {
        return set_work_hours(doc, full, v);
    }
    if v.is_null() {
        let Some(item) = doc.get_mut(section) else {
            return Ok(());
        };
        let kept = item.as_table_like_mut().map(|t| remove(t, key));
        if let (Some(kept), Some(t)) = (kept, item.as_table_mut()) {
            append(t.decor_mut(), &kept);
        }
        return Ok(());
    }
    let new = match kind {
        Kind::Bool => boolean(full, v)?.into(),
        Kind::Time => time(full, v)?.to_string().into(),
        Kind::Int(lo, hi) => match v.as_i64() {
            Some(n) if (lo..=hi).contains(&n) => n.into(),
            _ => return invalid(full, format!("expected a whole number from {lo} to {hi}")),
        },
        Kind::Names => strings(&names(full, v)?),
        Kind::Day => day(full, v)?.into(),
        Kind::WorkHours => return Ok(()),
    };
    put(table(doc, section)?, key, new);
    Ok(())
}

/// The table of a section, made if there is none.
fn table<'a>(doc: &'a mut DocumentMut, section: &str) -> Result<&'a mut dyn TableLike> {
    doc.entry(section)
        .or_insert_with(|| {
            let mut t = Table::new();
            // It gets a header once it holds a value.
            t.set_implicit(true);
            Item::Table(t)
        })
        .as_table_like_mut()
        .ok_or_else(|| SettingsError::ConfigInvalid(format!("{section} is not a table")))
}

/// Set a key. An existing value keeps the comments around it, and a list
/// also those between the entries that stay.
fn put(t: &mut dyn TableLike, key: &str, mut new: Value) {
    match t.get_mut(key).and_then(Item::as_value_mut) {
        Some(Value::Array(old)) if new.is_array() => {
            let want: Vec<String> = new
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect();
            old.retain(|v| v.as_str().is_some_and(|s| want.iter().any(|w| w == s)));
            for w in want {
                if !old.iter().any(|v| v.as_str() == Some(&w)) {
                    old.push(w);
                }
            }
        }
        Some(old) => {
            *new.decor_mut() = old.decor().clone();
            *old = new;
        }
        None => {
            t.insert(key, Item::Value(new));
        }
    }
}

/// The lines of `s` that are comments, each after a line break.
fn comments(s: Option<&str>) -> String {
    s.into_iter()
        .flat_map(str::lines)
        .map(str::trim)
        .filter(|l| l.starts_with('#'))
        .fold(String::new(), |out, l| out + "\n" + l)
}

/// Remove a key. The comments at it move to the line before, or if it was the
/// first, below another key. Returns them if there is no other key.
fn remove(t: &mut dyn TableLike, key: &str) -> String {
    let Some(old) = t.get(key) else {
        return String::new();
    };
    let prefix = t.key(key).and_then(|k| k.leaf_decor().prefix());
    let suffix = old.as_value().and_then(|v| v.decor().suffix());
    let kept =
        comments(prefix.and_then(|p| p.as_str())) + &comments(suffix.and_then(|s| s.as_str()));
    let is_value = |(k, v): &(&str, &Item)| *k != key && v.is_value();
    let before = t.iter().take_while(|(k, _)| *k != key).filter(is_value);
    let neighbour = before.last().or_else(|| t.iter().find(is_value));
    let neighbour = neighbour.map(|(k, _)| k.to_owned());
    t.remove(key);
    let neighbour = neighbour.and_then(|k| t.get_mut(&k)?.as_value_mut());
    if let Some(v) = neighbour {
        append(v.decor_mut(), &kept);
        return String::new();
    }
    kept
}

/// Add comment lines after a value or a table header.
fn append(d: &mut Decor, comments: &str) {
    if !comments.is_empty() {
        let old = d.suffix().and_then(|s| s.as_str()).unwrap_or_default();
        d.set_suffix(format!("{old}{comments}"));
    }
}

/// The entry of an array of tables (either way of writing it) whose `field`
/// passes the test.
fn find<'a>(
    list: Option<&'a mut Item>,
    field: &str,
    test: impl Fn(&str) -> bool,
) -> Option<&'a mut dyn TableLike> {
    let is = |t: &dyn TableLike| t.get(field).and_then(Item::as_str).is_some_and(&test);
    match list? {
        Item::ArrayOfTables(a) => a.iter_mut().find(|t| is(*t)).map(|t| t as _),
        Item::Value(Value::Array(a)) => a
            .iter_mut()
            .filter_map(Value::as_inline_table_mut)
            .find(|t| is(*t))
            .map(|t| t as _),
        _ => None,
    }
}

/// Append an entry to an array of tables, written the way the others are.
fn push(parent: &mut dyn TableLike, key: &str, fields: Vec<(&str, Value)>) {
    if let Some(Item::Value(Value::Array(a))) = parent.get_mut(key) {
        a.push(Value::InlineTable(InlineTable::from_iter(fields)));
        return;
    }
    let mut t = Table::new();
    for (k, v) in fields {
        t.insert(k, Item::Value(v));
    }
    if let Some(a) = parent.get_mut(key).and_then(Item::as_array_of_tables_mut) {
        a.push(t);
        return;
    }
    let mut a = ArrayOfTables::new();
    a.push(t);
    parent.insert(key, Item::ArrayOfTables(a));
}

fn set_work_hours(doc: &mut DocumentMut, key: &str, v: &Json) -> Result<()> {
    let v = object(key, v)?;
    let mut fields = Vec::new();
    let mut disabled = false;
    let mut ends = Vec::new();
    for want in ["enabled", "days", "start", "end", "projects", "labels"] {
        let full = format!("{key}.{want}");
        let Some(v) = v.get(want) else {
            return invalid(&full, "missing");
        };
        let new: Value = match want {
            "enabled" => {
                disabled = !boolean(&full, v)?;
                continue;
            }
            "days" => {
                let Some(days) = v.as_array() else {
                    return invalid(&full, "expected a list of days");
                };
                let days: Result<Vec<String>> = days.iter().map(|d| day(&full, d)).collect();
                let mut days = days?;
                days.dedup();
                strings(&days)
            }
            "start" | "end" => {
                let t = time(&full, v)?;
                ends.push(t);
                t.to_string().into()
            }
            _ => strings(&names(&full, v)?),
        };
        fields.push((want, new));
    }
    if v.len() != 6 {
        return invalid(key, "it has a field that work hours don't have");
    }
    if ends.first() == ends.last() {
        return invalid(&format!("{key}.end"), "must differ from the start");
    }
    let ranking = table(doc, "ranking")?;
    if let Some(t) = find(ranking.get_mut("contexts"), "name", is_work_hours) {
        for (k, v) in fields {
            put(t, k, v);
        }
        if disabled || t.contains_key("disabled") {
            put(t, "disabled", disabled.into());
        }
        return Ok(());
    }
    fields.insert(0, ("name", WORK_HOURS.into()));
    if disabled {
        fields.push(("disabled", true.into()));
    }
    push(ranking, "contexts", fields);
    Ok(())
}

/// Change one account. Returns its new name if that changes.
fn account(doc: &mut DocumentMut, before: &Config, id: &str, v: &Json) -> Result<Option<String>> {
    let Some(known) = before.account(id) else {
        let shown: String = id.chars().filter(|c| !c.is_control()).take(60).collect();
        return invalid(&format!("accounts.{shown}"), "no such account");
    };
    let mut renamed = None;
    for (key, v) in object(&format!("accounts.{id}"), v)? {
        let full = format!("accounts.{id}.{key}");
        let new: Option<Value> = match key.as_str() {
            "name" => {
                let new = name(&full, v)?;
                renamed = (new != known.name).then(|| new.clone());
                Some(new.into())
            }
            "calendar_color" if v.is_null() => None,
            "calendar_color" => Some(color(&full, v)?.into()),
            "lock_hidden" | "disabled" => Some(boolean(&full, v)?.into()),
            "calendars" => {
                calendars(doc, known, &full, v)?;
                continue;
            }
            _ => {
                let shown: String = key.chars().filter(|c| !c.is_control()).take(60).collect();
                return invalid(
                    &format!("accounts.{id}.{shown}"),
                    "can only be changed in the config file",
                );
            }
        };
        change(account_table(doc, id)?, key, new);
    }
    Ok(renamed)
}

/// `routine.calendars` names calendars too; it would lose track of a renamed
/// one. `renames` holds account ids and their new names.
fn rename_routines(doc: &mut DocumentMut, before: &Config, renames: &[(&str, String)]) {
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    let new_name = |entry: &str| {
        let mut named = before.accounts.iter().filter(|a| same(&a.name, entry));
        let (Some(a), None) = (named.next(), named.next()) else {
            return None;
        };
        // An entry that is an account's id goes on working.
        if before.accounts.iter().any(|a| same(&a.id, entry)) {
            return None;
        }
        let (_, new) = renames.iter().find(|(id, _)| *id == a.id)?;
        Some(new.as_str())
    };
    let routine = doc.get_mut("routine").and_then(Item::as_table_like_mut);
    let list = routine
        .and_then(|t| t.get_mut("calendars"))
        .and_then(Item::as_array_mut);
    for v in list.into_iter().flat_map(Array::iter_mut) {
        if let Some(new) = v.as_str().and_then(new_name) {
            let mut value = Value::from(new);
            *value.decor_mut() = v.decor().clone();
            *v = value;
        }
    }
}

fn account_table<'a>(doc: &'a mut DocumentMut, id: &str) -> Result<&'a mut dyn TableLike> {
    find(doc.get_mut("accounts"), "id", |x| x == id)
        .ok_or_else(|| SettingsError::InvalidValue(format!("accounts.{id}: no such account")))
}

/// Set or remove a key of an account or a calendar. Those always have an
/// `id`, so a removed key's comments have a line to go to.
fn change(t: &mut dyn TableLike, key: &str, new: Option<Value>) {
    match new {
        Some(new) => put(t, key, new),
        None => {
            remove(t, key);
        }
    }
}

fn calendars(doc: &mut DocumentMut, known: &AccountConfig, full: &str, v: &Json) -> Result<()> {
    if known.kind != AccountKind::Caldav {
        return invalid(full, "this account is a single calendar or has none");
    }
    for (id, v) in object(full, v)? {
        if id.is_empty() || id.len() > MAX_CALENDAR_ID || id.contains(char::is_control) {
            return invalid(full, "not a calendar id");
        }
        let t = account_table(doc, &known.id)?;
        if find(t.get_mut("calendars"), "id", |x| x == id).is_none() {
            push(t, "calendars", vec![("id", id.as_str().into())]);
        }
        for (key, v) in object(&format!("{full}.{id}"), v)? {
            let full = format!("{full}.{id}.{key}");
            let new: Option<Value> = match key.as_str() {
                "calendar_color" | "lock_hidden" if v.is_null() => None,
                "calendar_color" => Some(color(&full, v)?.into()),
                "lock_hidden" | "disabled" => Some(boolean(&full, v)?.into()),
                _ => return invalid(full.trim_end_matches(key), "unknown calendar setting"),
            };
            let t = account_table(doc, &known.id)?;
            if let Some(t) = find(t.get_mut("calendars"), "id", |x| x == id) {
                change(t, key, new);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
