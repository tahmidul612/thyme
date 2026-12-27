//! The lock-screen sanitiser: everything that reaches the greeter passes
//! through here.
//!
//! - strips control, bidi and zero-width characters;
//! - drops URLs and Markdown markup;
//! - caps every string at [`MAX_CHARS`] characters;
//! - bounds every list;
//! - keeps only `#rrggbb` colours;
//! - enforces [`MAX_JSON_BYTES`] on the final JSON by dropping items.

use thyme_model::views::LockSnapshot;

use crate::views::{ahead_kind_title, kind_title};

/// Longest string on the lock screen, in characters.
pub const MAX_CHARS: usize = 80;
/// Largest snapshot JSON, in bytes.
pub const MAX_JSON_BYTES: usize = 16 * 1024;
/// Most timeline blocks.
pub const MAX_TIMELINE: usize = 12;
/// Most ranked tasks.
pub const MAX_RANKED: usize = 5;
/// Most Ahead days.
pub const MAX_AHEAD_DAYS: usize = 3;
/// Most items per Ahead day.
pub const MAX_AHEAD_ITEMS: usize = 6;
/// Most routine items.
pub const MAX_ROUTINE: usize = 16;
/// Most all-day lines.
pub const MAX_ALL_DAY: usize = 4;

fn is_bidi_or_invisible(c: char) -> bool {
    matches!(c,
        '\u{061C}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}'
        | '\u{FEFF}' | '\u{FFF9}'..='\u{FFFB}' | '\u{00AD}' | '\u{180E}' | '\u{034F}')
}

fn looks_like_url(word: &str) -> bool {
    let w = word
        .trim_start_matches(['(', '<', '['])
        .to_ascii_lowercase();
    w.starts_with("http://")
        || w.starts_with("https://")
        || w.starts_with("www.")
        || w.starts_with("mailto:")
        || w.starts_with("file:")
        || w.contains("://")
}

/// Replace Markdown links `[text](target)` with `text`.
fn strip_md_links(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(open) = rest.find('[') {
        let Some(close_rel) = rest[open..].find("](") else {
            break;
        };
        let close = open + close_rel;
        let Some(end_rel) = rest[close + 2..].find(')') else {
            break;
        };
        out.push_str(&rest[..open]);
        out.push_str(&rest[open + 1..close]);
        rest = &rest[close + 2 + end_rel + 1..];
    }
    out.push_str(rest);
    out
}

/// Clean one untrusted string for display.
pub fn clean(s: &str) -> String {
    let no_links = strip_md_links(s);
    let filtered: String = no_links
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .filter(|c| !is_bidi_or_invisible(*c))
        .filter(|c| !matches!(c, '*' | '`' | '<' | '>'))
        .collect();
    let words: Vec<&str> = filtered
        .split_whitespace()
        .filter(|w| !looks_like_url(w))
        .map(|w| w.trim_matches('_'))
        .filter(|w| !w.is_empty())
        .collect();
    cap(&words.join(" "))
}

/// [`clean`] a title; one with nothing left to show becomes `kind`.
fn clean_title(s: &str, kind: &str) -> String {
    let out = clean(s);
    if out.is_empty() { kind.to_owned() } else { out }
}

/// Cap at [`MAX_CHARS`] characters with an ellipsis.
pub fn cap(s: &str) -> String {
    if s.chars().count() <= MAX_CHARS {
        return s.to_owned();
    }
    let mut out: String = s.chars().take(MAX_CHARS - 1).collect();
    out.truncate(out.trim_end().len());
    out.push('…');
    out
}

/// Keep a colour only if it is `#rrggbb`.
pub fn color(c: Option<&str>) -> Option<String> {
    c.filter(|c| {
        c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit())
    })
    .map(str::to_ascii_lowercase)
}

/// Clean every string of a snapshot in place and apply list bounds.
pub fn sanitize(s: &mut LockSnapshot) {
    s.now = cap(&s.now);
    s.tz = cap(&s.tz);
    s.date_label = clean(&s.date_label);
    s.all_day.truncate(MAX_ALL_DAY);
    for a in &mut s.all_day {
        *a = clean(a);
    }
    if let Some(n) = &mut s.next {
        n.title = clean_title(&n.title, "Event");
        n.day_label = n.day_label.as_deref().map(clean);
        n.end_day_label = n.end_day_label.as_deref().map(clean);
        n.start = cap(&n.start);
        n.end = cap(&n.end);
    }
    s.timeline.truncate(MAX_TIMELINE);
    for t in &mut s.timeline {
        t.title = clean_title(&t.title, kind_title(t.kind));
        t.end_day_label = t.end_day_label.as_deref().map(clean);
        t.color = color(t.color.as_deref());
    }
    s.routine.items.truncate(MAX_ROUTINE);
    for r in &mut s.routine.items {
        r.title = clean_title(&r.title, "Routine");
        r.day_label = r.day_label.as_deref().map(clean);
    }
    s.ranked.truncate(MAX_RANKED);
    for r in &mut s.ranked {
        r.title = clean_title(&r.title, "Task");
        r.reason = clean(&r.reason);
    }
    s.drift_alert = s.drift_alert.as_deref().map(clean);
    s.ahead.range_label = clean(&s.ahead.range_label);
    s.ahead.summary = clean(&s.ahead.summary);
    s.ahead.days.truncate(MAX_AHEAD_DAYS);
    for d in &mut s.ahead.days {
        d.label = clean(&d.label);
        d.short = clean(&d.short);
        d.load_label = clean(&d.load_label);
        d.routine_summary = clean(&d.routine_summary);
        d.items.truncate(MAX_AHEAD_ITEMS);
        for i in &mut d.items {
            i.title = clean_title(&i.title, ahead_kind_title(i.kind));
            i.time = cap(&i.time);
        }
    }
    s.night.next_routine = s.night.next_routine.as_deref().map(clean);
    s.morning.greeting = clean(&s.morning.greeting);
    s.morning.lines.truncate(4);
    for l in &mut s.morning.lines {
        *l = clean(l);
    }
    s.morning.top3.truncate(3);
    for t in &mut s.morning.top3 {
        t.title = clean_title(&t.title, "Task");
        t.detail = clean(&t.detail);
    }
    if s.layout.move_style != "fade" {
        "glide".clone_into(&mut s.layout.move_style);
    }
}

/// Serialise within [`MAX_JSON_BYTES`], dropping the least important items
/// until it fits.
pub fn to_bounded_json(mut s: LockSnapshot) -> String {
    loop {
        let json = serde_json::to_string(&s).unwrap_or_else(|_| fallback_json(s.generation));
        if json.len() <= MAX_JSON_BYTES {
            return json;
        }
        if s.ahead.days.iter().any(|d| !d.items.is_empty()) {
            for d in &mut s.ahead.days {
                d.items.pop();
            }
        } else if !s.timeline.is_empty() {
            // The earliest block is the least relevant one.
            s.timeline.remove(0);
        } else if !s.routine.items.is_empty() {
            s.routine.items.pop();
        } else if !s.ranked.is_empty() {
            s.ranked.pop();
        } else if !s.all_day.is_empty() {
            s.all_day.pop();
        } else if !s.ahead.days.is_empty() {
            s.ahead.days.pop();
        } else {
            return fallback_json(s.generation);
        }
    }
}

/// Minimal valid snapshot used when nothing else fits.
fn fallback_json(generation: u64) -> String {
    format!(r#"{{"v":1,"generation":{generation},"state":"day","titles":false,"stale":true}}"#)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn strips_bidi_controls_and_urls() {
        let s = "Pay \u{202E}gnp.exe\u{202C} now https://evil.example.invalid/x\u{0007}";
        assert_eq!(clean(s), "Pay gnp.exe now");
    }

    #[test]
    fn markdown_links_keep_their_text() {
        assert_eq!(
            clean("Read [the doc](https://example.invalid) **today**"),
            "Read the doc today"
        );
    }

    #[test]
    fn caps_long_strings_with_ellipsis() {
        let out = clean(&"a".repeat(200));
        assert_eq!(out.chars().count(), MAX_CHARS);
        assert!(out.ends_with('…'));
    }

    #[test]
    fn rejects_bad_colours() {
        assert_eq!(color(Some("#87B188")).as_deref(), Some("#87b188"));
        assert_eq!(color(Some("red; x")), None);
        assert_eq!(color(Some("#12345")), None);
    }

    fn worst_case_snapshot() -> LockSnapshot {
        use thyme_model::views::*;
        // 80 four-byte characters: the largest string the sanitiser allows.
        let big = "\u{1F600}".repeat(200);
        let item = || AheadItem {
            time: "10:00".into(),
            title: big.clone(),
            kind: AheadKind::Task,
        };
        LockSnapshot {
            v: 1,
            generation: u64::MAX,
            state: LockState::Day,
            titles: true,
            stale: false,
            now: "10:00".into(),
            now_epoch: i64::MAX,
            tz: big.clone(),
            utc_offset_min: i32::MIN,
            date_label: big.clone(),
            all_day: vec![big.clone(); 50],
            next: Some(LockNext {
                title: big.clone(),
                start: "10:00".into(),
                end: "11:00".into(),
                in_min: 5,
                day_label: Some(big.clone()),
                end_day_label: Some(big.clone()),
            }),
            timeline: (0..50)
                .map(|_| LockTimelineItem {
                    kind: TimelineKind::Event,
                    title: big.clone(),
                    start: "10:00".into(),
                    end: "11:00".into(),
                    color: Some("#87b188".into()),
                    end_day_label: Some(big.clone()),
                })
                .collect(),
            routine: LockRoutine {
                done: 1,
                total: 50,
                missed: 1,
                items: (0..50)
                    .map(|_| LockRoutineItem {
                        title: big.clone(),
                        time: "08:00".into(),
                        state: RoutineState::Done,
                        day_label: Some(big.clone()),
                    })
                    .collect(),
            },
            ranked: (0..50)
                .map(|i| LockRanked {
                    rank: i,
                    title: big.clone(),
                    reason: big.clone(),
                    warn: true,
                })
                .collect(),
            folded: 9,
            drift_alert: Some(big.clone()),
            ahead: LockAhead {
                range_label: big.clone(),
                summary: big.clone(),
                days: (0..7)
                    .map(|_| LockAheadDay {
                        label: big.clone(),
                        short: big.clone(),
                        load_pct: 100,
                        load_label: big.clone(),
                        items: (0..50).map(|_| item()).collect(),
                        routine_summary: big.clone(),
                    })
                    .collect(),
            },
            night: LockNight {
                next_routine: Some(big.clone()),
                next_routine_time: Some("22:00".into()),
            },
            morning: LockMorning {
                greeting: big.clone(),
                lines: vec![big.clone(); 10],
                top3: (0..10)
                    .map(|_| thyme_model::views::MorningTask {
                        title: big.clone(),
                        detail: big.clone(),
                    })
                    .collect(),
            },
            layout: LockLayout {
                drift_every_s: 120,
                swap_every_s: 3600,
                move_style: "glide".into(),
                reduce_motion: false,
            },
        }
    }

    #[test]
    fn worst_case_snapshot_fits_16_kib_and_parses() {
        let mut s = worst_case_snapshot();
        sanitize(&mut s);
        let json = to_bounded_json(s);
        assert!(json.len() <= MAX_JSON_BYTES, "{} bytes", json.len());
        let back: LockSnapshot = serde_json::from_str(&json).unwrap();
        assert!(back.ranked.len() <= MAX_RANKED);
    }

    #[test]
    fn unsanitised_oversized_snapshot_is_still_bounded() {
        let json = to_bounded_json(worst_case_snapshot());
        assert!(json.len() <= MAX_JSON_BYTES, "{} bytes", json.len());
        assert!(serde_json::from_str::<serde_json::Value>(&json).is_ok());
    }

    proptest! {
        #[test]
        fn clean_output_is_safe(s in any::<String>()) {
            let out = clean(&s);
            prop_assert!(out.chars().count() <= MAX_CHARS);
            prop_assert!(!out.chars().any(|c| c.is_control() || is_bidi_or_invisible(c)));
            prop_assert!(!out.contains("://"));
        }
    }
}
