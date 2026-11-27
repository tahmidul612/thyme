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
    s.date_label = clean(&s.date_label);
    s.all_day.truncate(MAX_ALL_DAY);
    for a in &mut s.all_day {
        *a = clean(a);
    }
    if let Some(n) = &mut s.next {
        n.title = clean(&n.title);
        n.start = cap(&n.start);
        n.end = cap(&n.end);
    }
    s.timeline.truncate(MAX_TIMELINE);
    for t in &mut s.timeline {
        t.title = clean(&t.title);
        t.color = color(t.color.as_deref());
    }
    s.routine.items.truncate(MAX_ROUTINE);
    for r in &mut s.routine.items {
        r.title = clean(&r.title);
    }
    s.ranked.truncate(MAX_RANKED);
    for r in &mut s.ranked {
        r.title = clean(&r.title);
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
            i.title = clean(&i.title);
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
        *t = clean(t);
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
            s.timeline.pop();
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
