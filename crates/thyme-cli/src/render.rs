//! Plain-text rendering of the contract payloads. State is always shown in
//! words or symbols, never by colour alone.

use std::fmt::Write;

use serde_json::Value;

/// Titles come from untrusted senders. A control character could drive the
/// terminal (escape sequences) or fake extra lines, and bidi overrides
/// reorder the text around them, so neither is ever printed.
pub fn printable_text(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .filter(|c| {
            !matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}'
                | '\u{2028}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
        })
        .collect()
}

fn printable(v: &Value) -> Value {
    match v {
        Value::String(s) => Value::String(printable_text(s)),
        Value::Array(a) => a.iter().map(printable).collect(),
        Value::Object(o) => o.iter().map(|(k, v)| (k.clone(), printable(v))).collect(),
        other => other.clone(),
    }
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

fn arr<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v[k].as_array().map_or(&[], Vec::as_slice)
}

fn sync_line(sync: &Value) -> String {
    let state = s(sync, "state");
    let ago = sync["updated_min_ago"]
        .as_u64()
        .map_or_else(|| "never".to_owned(), |m| format!("{m} min ago"));
    let mut line = format!("sync {state}, updated {ago}");
    if let Some(m) = sync["message"].as_str() {
        let _ = write!(line, " ({m})");
    }
    line
}

/// `thyme today`.
#[expect(clippy::too_many_lines, reason = "one block per section")]
pub fn today(v: &Value) -> String {
    let v = &printable(v);
    let mut o = String::new();
    let _ = writeln!(
        o,
        "{} {} · {}  [{}]",
        s(v, "weekday"),
        s(v, "date"),
        s(v, "now"),
        sync_line(&v["sync"])
    );
    for a in arr(v, "all_day") {
        let detail = s(a, "detail");
        let _ = writeln!(
            o,
            "All day: {}{}",
            s(a, "title"),
            if detail.is_empty() {
                String::new()
            } else {
                format!(" ({detail})")
            }
        );
    }
    let next = &v["next"];
    if next.is_object() {
        let in_min = next["in_min"].as_i64().unwrap_or(0);
        let when = if in_min == 0 {
            "now".to_owned()
        } else {
            format!("in {in_min} min")
        };
        let join = if next["joinable"].as_bool() == Some(true) {
            "  [join available]"
        } else {
            ""
        };
        let day = next["day_label"]
            .as_str()
            .map(|d| format!("{d} "))
            .unwrap_or_default();
        let end_day = next["end_day_label"]
            .as_str()
            .map(|d| format!(" (ends {d})"))
            .unwrap_or_default();
        let _ = writeln!(
            o,
            "Next: {} {day}{}–{}{end_day} ({when}){join}",
            s(next, "title"),
            s(next, "start"),
            s(next, "end")
        );
    }
    if let Some(f) = v["free_until"].as_str() {
        let _ = writeln!(o, "Free until {f}");
    }
    let timeline = arr(v, "timeline");
    if !timeline.is_empty() {
        let _ = writeln!(o, "\nTimeline");
        for t in timeline {
            let kind = match s(t, "kind") {
                "suggested" => " (suggested)",
                "busy" => " (busy)",
                "task" => " (task)",
                _ => "",
            };
            let past = if t["past"].as_bool() == Some(true) {
                "·"
            } else {
                " "
            };
            let _ = writeln!(
                o,
                " {past}{}–{}  {}{kind}",
                s(t, "start"),
                s(t, "end"),
                s(t, "title")
            );
        }
    }
    let r = &v["routine"];
    let items = arr(r, "items");
    if !items.is_empty() {
        let _ = writeln!(
            o,
            "\nRoutine {}/{} done, {} missed",
            r["done"].as_u64().unwrap_or(0),
            r["total"].as_u64().unwrap_or(0),
            r["missed"].as_u64().unwrap_or(0)
        );
        for i in items {
            let mark = match s(i, "state") {
                "done" => "✓ done    ",
                "missed" => "✗ missed  ",
                "next" => "→ next    ",
                _ => "  upcoming",
            };
            let time = if s(i, "time").is_empty() {
                "     "
            } else {
                s(i, "time")
            };
            let day = i["day_label"]
                .as_str()
                .map(|d| format!("{d} "))
                .unwrap_or_default();
            let _ = writeln!(o, "  {mark} {day}{time}  {}", s(i, "title"));
        }
    }
    let ranked = arr(v, "ranked");
    let _ = writeln!(o, "\nDo next");
    if ranked.is_empty() {
        let _ = writeln!(o, "  All clear.");
    }
    for t in ranked {
        let warn = if t["overdue"].as_bool() == Some(true) {
            " !"
        } else {
            ""
        };
        let _ = writeln!(
            o,
            "  #{} {}{warn} — {} ({})",
            t["rank"],
            s(t, "title"),
            s(t, "reason"),
            s(t, "meta")
        );
    }
    if let Some(n) = v["folded"].as_u64().filter(|n| *n > 0) {
        let _ = writeln!(o, "  +{n} folded");
    }
    for d in arr(v, "drift_alerts") {
        let _ = writeln!(
            o,
            "\nDrift: {} not checked · {} late",
            s(d, "title"),
            s(d, "late")
        );
    }
    o
}

/// `thyme ahead`.
pub fn ahead(v: &Value) -> String {
    let v = &printable(v);
    let mut o = String::new();
    let _ = writeln!(o, "Ahead · {}", s(v, "range_label"));
    if !s(v, "summary").is_empty() {
        let _ = writeln!(o, "{}", s(v, "summary"));
    }
    for d in arr(v, "days") {
        let _ = writeln!(
            o,
            "\n{} ({})  load {}% · {}",
            s(d, "label"),
            s(d, "short"),
            d["load_pct"],
            s(d, "load_label")
        );
        for i in arr(d, "items") {
            let time = if s(i, "time").is_empty() {
                "     "
            } else {
                s(i, "time")
            };
            let kind = match s(i, "kind") {
                "bin" => " (bins)",
                "allday" => " (all day)",
                "task" => " (task)",
                _ => "",
            };
            let _ = writeln!(o, "  {time}  {}{kind}", s(i, "title"));
        }
        let _ = writeln!(o, "  {}", s(d, "routine_summary"));
    }
    if let Some(p) = v["someday_pick"].as_object() {
        let _ = writeln!(
            o,
            "\nSomeday pick: {}",
            p.get("title").and_then(Value::as_str).unwrap_or("")
        );
    }
    if v["review"].is_object() {
        review(&mut o, &v["review"]);
    }
    o
}

fn review(o: &mut String, r: &Value) {
    let n = |k: &str| r[k].as_u64().unwrap_or(0);
    let _ = writeln!(o, "\nWeekly review · {}", s(r, "range_label"));
    let partial = match n("logged_days") {
        7 => String::new(),
        d => format!(" (incomplete: {d} of 7 days logged)"),
    };
    let _ = writeln!(
        o,
        "  Routine: {} done, {} missed{partial}",
        n("done"),
        n("missed")
    );
    let hint = match n("overdue_movable") {
        0 => String::new(),
        m => format!(" (`thyme move-overdue` moves {m} to today)"),
    };
    let _ = writeln!(o, "  To triage: {} overdue{hint}", n("triage"));
    let _ = writeln!(o, "  Unscheduled: {}", n("unscheduled"));
    let w = &r["next_week"];
    let heaviest = &w["heaviest"];
    let heaviest = if heaviest.is_object() {
        format!(
            ", heaviest on {} ({})",
            s(heaviest, "label"),
            s(heaviest, "load_label")
        )
    } else {
        String::new()
    };
    let _ = writeln!(
        o,
        "  Next week: {}, load {}%{heaviest}",
        s(w, "range_label"),
        w["load_pct"]
    );
}

/// `None` when the daemon is older and does not say.
fn learning_line(l: &Value) -> Option<String> {
    let events = l["events"].as_u64()?;
    let state = match (l["enabled"].as_bool(), l["active"].as_bool()) {
        (Some(true), Some(true)) => "active",
        (Some(true), _) => "not active yet",
        _ => "off",
    };
    let plural = if events == 1 { "" } else { "s" };
    Some(format!("{state}, {events} event{plural} seen"))
}

/// `thyme status`.
pub fn status(v: &Value) -> String {
    let v = &printable(v);
    let mut o = String::new();
    let demo = if v["demo"].as_bool() == Some(true) {
        " (demo data)"
    } else {
        ""
    };
    let _ = writeln!(o, "Lock screen: {}{demo}", s(v, "lock_state"));
    for p in arr(v, "pending") {
        let _ = writeln!(o, "  pending: {} at {}", s(p, "state"), s(p, "at"));
    }
    for p in arr(v, "renamed_hidden_projects") {
        let _ = writeln!(
            o,
            "  hidden project “{}” is now called “{}”. It stays hidden; add the new name to hidden_projects in the config, and keep the old one",
            s(p, "hidden_as"),
            s(p, "name")
        );
    }
    if let Some(line) = learning_line(&v["learning"]) {
        let _ = writeln!(o, "Learned ranking: {line}");
    }
    let _ = writeln!(o, "Sync: {}", sync_line(&v["sync"]));
    for a in arr(v, "accounts") {
        let ago = a["updated_min_ago"]
            .as_u64()
            .map_or_else(|| "never".to_owned(), |m| format!("{m} min ago"));
        let _ = writeln!(
            o,
            "  {} [{}] {}: {}, updated {ago}",
            s(a, "id"),
            s(a, "kind"),
            s(a, "name"),
            s(a, "state")
        );
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn untrusted_titles_cannot_drive_the_terminal() {
        let v = serde_json::json!({"all_day": [
            {"title": "\u{1b}[2J\u{9b}31mParty\nNext: fake\u{202E}", "detail": ""}]});
        let out = today(&v);
        assert!(out.contains("Party Next: fake"), "{out:?}");
        assert!(!out.contains(['\u{1b}', '\u{9b}', '\u{202E}']), "{out:?}");
    }

    #[test]
    fn status_names_a_hidden_project_that_was_renamed() {
        let out = status(&serde_json::json!({
            "renamed_hidden_projects": [{"hidden_as": "Private", "name": "Health"}]
        }));
        assert!(out.contains("“Private” is now called “Health”"), "{out}");
        // Another project may still have the old name.
        assert!(
            out.contains("add the new name") && out.contains("keep the old one"),
            "{out}"
        );
    }

    #[test]
    fn status_says_whether_the_learned_ranking_is_in_use() {
        let line = |enabled, active, events| {
            status(&serde_json::json!({
                "learning": {"enabled": enabled, "active": active, "events": events}
            }))
        };
        assert!(line(true, true, 80).contains("Learned ranking: active, 80 events seen\n"));
        assert!(line(true, false, 1).contains("not active yet, 1 event seen"));
        assert!(line(false, false, 80).contains("off, 80 events seen"));
        assert!(!status(&serde_json::json!({})).contains("Learned"));
    }

    #[test]
    fn ahead_shows_the_review_and_says_when_it_is_incomplete() {
        let mut v = serde_json::json!({"range_label": "Mon 30 – Wed 2", "summary": "", "days": [],
            "review": {"range_label": "Mon 23 – Sun 29", "done": 24, "missed": 5,
                "logged_days": 4, "triage": 4, "overdue_movable": 3, "unscheduled": 31,
                "next_week": {"range_label": "Mon 30 – Sun 6", "load_pct": 45, "heaviest":
                    {"date": "2026-12-01", "label": "Tuesday", "load_pct": 80, "load_label": "2 events · 6 h"}}}});
        let out = ahead(&v);
        for line in [
            "Weekly review · Mon 23 – Sun 29",
            "Routine: 24 done, 5 missed (incomplete: 4 of 7 days logged)",
            "To triage: 4 overdue (`thyme move-overdue` moves 3 to today)",
            "Unscheduled: 31",
            "Next week: Mon 30 – Sun 6, load 45%, heaviest on Tuesday (2 events · 6 h)",
        ] {
            assert!(
                out.contains(&format!("  {line}\n")) || out.contains(&format!("\n{line}\n")),
                "{line}: {out}"
            );
        }
        v["review"]["logged_days"] = 7.into();
        v["review"]["overdue_movable"] = 0.into();
        v["review"]["next_week"]["heaviest"] = Value::Null;
        let out = ahead(&v);
        assert!(
            out.contains("5 missed\n") && out.contains("4 overdue\n") && out.contains("45%\n"),
            "{out}"
        );
        v["review"] = Value::Null;
        assert!(!ahead(&v).contains("review"));
    }

    #[test]
    fn today_renders_states_in_words() {
        let v: Value = serde_json::from_str(
            r#"{"weekday":"Friday","date":"2026-11-27","now":"10:00","sync":{"state":"ok","updated_min_ago":1,"message":null},
            "all_day":[],"next":null,"free_until":null,"timeline":[],
            "routine":{"done":1,"total":2,"missed":1,"items":[{"title":"Stretch","time":"07:30","state":"missed","day_label":"Wed"}]},
            "ranked":[{"rank":1,"title":"Call","reason":"Quick 15 min","meta":"due Wed","overdue":true}],"folded":2,"drift_alerts":[]}"#,
        )
        .unwrap();
        let out = today(&v);
        assert!(out.contains("✗ missed"));
        assert!(out.contains("Wed 07:30  Stretch"), "{out}");
        assert!(out.contains("#1 Call ! — Quick 15 min (due Wed)"));
        assert!(out.contains("+2 folded"));
    }
}
