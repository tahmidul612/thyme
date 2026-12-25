use super::*;

const CONFIG: &str = r##"# My settings
[lock]          # the lock screen
# Nobody needs to see these.
hidden_projects = [
    "Health", # private
    "Money",
]
titles = true   # for now
# I sleep badly.
night_start = "22:30" # late
night_end = "06:30"

[[ranking.contexts]]
name = "Work Hours"
start = "09:00"
end = "17:00"
projects = ["Work"]
boost = 5.5

[[ranking.contexts]]
name = "evening"
start = "18:00"
end = "22:00"

[routine]
calendars = ["Habits", "Family"] # by name

[[accounts]]
# the shared one
id = "ics-family"
kind = "ics"
name = "Family"
calendar_color = "#87b188" # sage
open_with = "firefox {url}"

[[accounts]]
id = "cloud"
kind = "caldav"
name = "Cloud"
url = "https://dav.example.com/"
username = "someone"

[[accounts.calendars]]
id = "team" # work
lock_hidden = false
"##;

fn change_ok(text: &str, changes: &Json) -> String {
    edit(text, &changes.to_string()).unwrap()
}

fn refused(text: &str, changes: &Json) -> String {
    match edit(text, &changes.to_string()) {
        Err(SettingsError::InvalidValue(e)) => e,
        other => panic!("{other:?}"),
    }
}

#[test]
fn no_change_is_byte_for_byte_the_same() {
    assert_eq!(change_ok(CONFIG, &json!({})), CONFIG);
    let same = json!({"settings": {"lock.titles": true, "lock.night_end": "06:30",
        "lock.hidden_projects": ["Money", "Health"]}, "accounts": {"cloud": {"name": "Cloud"}}});
    assert_eq!(change_ok(CONFIG, &same), CONFIG);
}

#[test]
fn an_edit_changes_only_its_own_lines() {
    let new = change_ok(
        CONFIG,
        &json!({
            "settings": {"lock.titles": false, "lock.hidden_projects": ["Money", "Gifts"], "lock.night_start": "23:00"},
            "accounts": {"ics-family": {"name": "Home", "calendar_color": "#AABBCC", "lock_hidden": true}}
        }),
    );
    let expected = CONFIG
        .replace("titles = true ", "titles = false ")
        .replace("    \"Health\", # private\n", "")
        .replace("22:30", "23:00")
        .replace("name = \"Family\"", "name = \"Home\"")
        .replace("\"Habits\", \"Family\"", "\"Habits\", \"Home\"")
        .replace("#87b188", "#aabbcc")
        .replace(
            "open_with = \"firefox {url}\"\n",
            "open_with = \"firefox {url}\"\nlock_hidden = true\n",
        );
    // The list was edited too; compare it by value and the rest by text.
    let without_list = |s: &str| {
        let (a, rest) = s.split_once("hidden_projects").unwrap();
        a.to_owned() + rest.split_once("]\n").unwrap().1
    };
    assert_eq!(without_list(&new), without_list(&expected));
    let cfg = Config::from_toml(&new).unwrap();
    assert_eq!(cfg.lock.hidden_projects, ["Money", "Gifts"]);
}

#[test]
fn removing_a_key_keeps_its_comments() {
    let off = json!({"settings": {"lock.night_start": null, "lock.night_end": null},
        "accounts": {"ics-family": {"calendar_color": null}}});
    let new = change_ok(CONFIG, &off);
    for c in ["# I sleep badly.", "# late", "# sage"] {
        assert!(new.contains(c), "{c} is gone:\n{new}");
    }
    let cfg = Config::from_toml(&new).unwrap();
    assert_eq!((cfg.lock.night_start, cfg.lock.night_end), (None, None));
    assert_eq!(cfg.accounts[0].calendar_color, None);
    // The only key of a table, and the first of one.
    for text in [
        "[review] # weekly\n# lazy\nday = \"sat\"\n",
        "[review]\n# lazy\nday = \"sat\"\n[lock]\n",
        "review = { day = \"sat\" }\n",
        "review.day = \"sat\"\n",
    ] {
        let new = change_ok(text, &json!({"settings": {"review.day": null}}));
        assert_eq!(Config::from_toml(&new).unwrap().review.day, Dow::Sun);
        assert_eq!(new.contains("# lazy"), text.contains("# lazy"), "{new}");
        assert_eq!(new.contains("# weekly"), text.contains("# weekly"));
    }
}

#[test]
fn work_hours_edit_their_own_context() {
    let hours = |enabled| {
        json!({"settings": {"ranking.work_hours": {"enabled": enabled, "days": ["mon", "fri"],
            "start": "08:00", "end": "16:00", "projects": ["Work"], "labels": ["office"]}}})
    };
    let cfg = Config::from_toml(&change_ok(CONFIG, &hours(true))).unwrap();
    let c = &cfg.ranking.contexts;
    assert_eq!(c.len(), 2);
    assert_eq!((c[0].name.as_str(), c[0].boost), ("Work Hours", 5.5));
    assert_eq!(c[0].days, [Dow::Mon, Dow::Fri]);
    assert_eq!(c[0].start.to_string(), "08:00");
    assert_eq!(c[1].name, "evening");
    let off = change_ok(CONFIG, &hours(false));
    let cfg = Config::from_toml(&off).unwrap();
    assert!(cfg.ranking.contexts[0].disabled);
    assert_eq!(cfg.ranking.contexts[0].projects, ["Work"], "kept");
    let on = Config::from_toml(&change_ok(&off, &hours(true))).unwrap();
    assert!(!on.ranking.contexts[0].disabled);
    // Made when there is none, whatever the file looks like.
    for text in [
        "",
        "[ranking]\nlearn = false\n",
        "ranking = { learn = false }\n",
    ] {
        let new = change_ok(text, &hours(true));
        let cfg = Config::from_toml(&new).unwrap();
        assert_eq!(cfg.ranking.contexts.len(), 1, "{new}");
        assert_eq!(cfg.ranking.learn, text.is_empty());
        assert_eq!(
            settings_of(&cfg)["ranking.work_hours"],
            hours(true)["settings"]["ranking.work_hours"]
        );
    }
}

#[test]
fn calendars_get_an_entry_when_they_need_one() {
    let changes = json!({"accounts": {"cloud": {"calendars": {
        "team": {"lock_hidden": null, "disabled": true},
        "own": {"calendar_color": "#112233", "lock_hidden": true}}}}});
    let new = change_ok(CONFIG, &changes);
    assert!(new.contains("# work"));
    let cfg = Config::from_toml(&new).unwrap();
    let cloud = cfg.account("cloud").unwrap();
    let team = cloud.calendar("team").unwrap();
    assert_eq!((team.lock_hidden, team.disabled), (None, true));
    let own = cloud.calendar("own").unwrap();
    assert_eq!(own.calendar_color.as_deref(), Some("#112233"));
    assert_eq!(own.lock_hidden, Some(true));
    // Accounts written as inline tables.
    let text = "accounts = [{ id = \"cloud\", kind = \"caldav\", name = \"C\" }]\n";
    let cfg = Config::from_toml(&change_ok(text, &changes)).unwrap();
    assert_eq!(cfg.accounts[0].calendars.len(), 2);
    let e = refused(
        CONFIG,
        &json!({"accounts": {"ics-family": {"calendars": {}}}}),
    );
    assert!(e.starts_with("accounts.ics-family.calendars: "), "{e}");
}

#[test]
fn names_stay_unique_and_can_swap() {
    let rename =
        |a: &str, b: &str| json!({"accounts": {"cloud": {"name": a}, "ics-family": {"name": b}}});
    let new = change_ok(CONFIG, &rename("Family", "Cloud"));
    let cfg = Config::from_toml(&new).unwrap();
    assert_eq!(cfg.account("cloud").unwrap().name, "Family");
    assert_eq!(cfg.routine.calendars, ["Habits", "Cloud"]);
    let e = refused(CONFIG, &json!({"accounts": {"cloud": {"name": "family"}}}));
    assert_eq!(e, "accounts.cloud.name: another account has this name");
}

#[test]
fn errors_name_the_key() {
    let s = |key: &str, v: Json| refused(CONFIG, &json!({"settings": {key: v}}));
    assert_eq!(
        s("lock.night_end", json!("25:00")),
        "lock.night_end: expected HH:MM"
    );
    assert_eq!(
        s("lock.night_end", Json::Null),
        "lock.night_end: night hours need an end too"
    );
    assert!(s("lock.night_end", json!("22:30")).contains("differ"));
    assert!(s("nudges.briefing_from", json!("12:00")).contains("later than"));
    assert!(s("nudges.heads_up_min", json!(0)).contains("from 1 to 120"));
    assert!(s("nudges.heads_up_min", json!(2.5)).contains("whole number"));
    assert!(s("lock.titles", json!("yes")).contains("true or false"));
    assert!(s("review.day", json!("Sunday")).contains("expected mon"));
    assert!(s("ranking.work_hours", Json::Null).contains("object"));
    assert!(s("ranking.work_hours", json!({"enabled": true})).contains("days: missing"));
    let a = |v: Json| refused(CONFIG, &json!({"accounts": {"ics-family": v}}));
    assert!(a(json!({"calendar_color": "red"})).contains("#87b188"));
    assert!(a(json!({"disabled": null})).contains("true or false"));
    let gone = refused(CONFIG, &json!({"accounts": {"nope": {"name": "x"}}}));
    assert_eq!(gone, "accounts: there is no account with this id");
}

#[test]
fn private_and_dangerous_keys_are_out_of_reach() {
    for key in ["open_with", "url", "username", "email", "id", "kind"] {
        let e = refused(CONFIG, &json!({"accounts": {"cloud": {key: "x"}}}));
        assert!(
            e.ends_with("can only be changed in the config file") && !e.contains(key),
            "{e}"
        );
    }
    for key in [
        "general.timezone",
        "sync.active_min",
        "routine.calendars",
        "accounts",
        "lock.",
    ] {
        let e = refused(CONFIG, &json!({"settings": {key: "x"}}));
        assert!(e.ends_with("not on this page"), "{e}");
    }
    // An address pasted as a name neither lands in the file nor comes back.
    let address = "https://calendar.example.com/private-abc/basic.ics";
    let e = refused(CONFIG, &json!({"accounts": {"cloud": {"name": address}}}));
    assert!(e.contains("looks like an address") && !e.contains("private-abc"));
    let e = refused(CONFIG, &json!({"settings": {"lock.night_end": address}}));
    assert!(!e.contains("calendar.example"), "{e}");
}

#[test]
fn a_broken_file_is_left_to_the_user() {
    let e = edit("[lock]\nheadings = true\n", "{}").unwrap_err();
    assert_eq!(
        e,
        SettingsError::ConfigInvalid("line 2: unknown field `headings`".to_owned())
    );
}

#[test]
fn every_setting_exists_and_its_default_can_be_written() {
    let defaults = settings_of(&Config::default());
    assert_eq!(defaults.len(), SETTINGS.len());
    for (key, v) in &defaults {
        let optional = ["lock.night_start", "lock.night_end", "ranking.work_hours"];
        assert_eq!(v.is_null(), optional.contains(&key.as_str()), "{key}");
        if !v.is_null() {
            let new = change_ok("", &json!({"settings": {key: v}}));
            assert_eq!(Config::from_toml(&new).unwrap(), Config::default(), "{key}");
        }
    }
}

proptest::proptest! {
    // Whatever is asked, the file parses again and says exactly that, and no
    // comment is lost.
    #[test]
    fn what_is_asked_is_what_the_file_says(
        titles in proptest::option::of(proptest::bool::ANY),
        hidden in proptest::collection::vec("[A-Za-z\"'\\\\#\u{e9} ]{0,8}x", 0..4),
        night in proptest::option::of((0i8..24, 0i8..24)),
        minutes in proptest::option::of(1i64..=120),
        start in 0usize..3,
    ) {
        let text = [CONFIG, "", "# only this\nlock.titles = false\n"][start];
        let hour = |h: i8| format!("{h:02}:15");
        let night = night.filter(|(a, b)| a != b);
        let mut hidden: Vec<String> = hidden.iter().map(|h| h.trim().to_owned()).collect();
        hidden.sort();
        hidden.dedup();
        let asked = json!({
            "lock.titles": titles, "lock.hidden_projects": hidden,
            "lock.night_start": night.map(|n| hour(n.0)), "lock.night_end": night.map(|n| hour(n.1)),
            "nudges.heads_up_min": minutes,
        });
        let new = change_ok(text, &json!({"settings": asked}));
        let got = settings_of(&Config::from_toml(&new).unwrap());
        proptest::prop_assert_eq!(&got["lock.titles"], &json!(titles.unwrap_or(true)));
        proptest::prop_assert_eq!(&got["lock.night_end"], &asked["lock.night_end"]);
        proptest::prop_assert_eq!(&got["nudges.heads_up_min"], &json!(minutes.unwrap_or(10)));
        let mut list: Vec<String> = serde_json::from_value(got["lock.hidden_projects"].clone()).unwrap();
        list.sort();
        proptest::prop_assert_eq!(list, hidden);
        for c in ["# My settings", "# Nobody needs", "# I sleep badly.", "# for now", "# only this"] {
            proptest::prop_assert_eq!(new.contains(c), text.contains(c), "{}", new);
        }
    }
}

#[test]
fn no_error_repeats_what_was_sent() {
    let secret = "s3cr3t";
    let mut asked = vec![
        json!(secret),
        json!({secret: {}}),
        json!({"settings": secret}),
        json!({"settings": {secret: 1}}),
        json!({"settings": {"ranking.work_hours": {secret: 1}}}),
        json!({"accounts": {secret: {}}}),
        json!({"accounts": {"cloud": secret}}),
        json!({"accounts": {"cloud": {secret: 1}}}),
        json!({"accounts": {"cloud": {"calendars": {secret: secret}}}}),
        json!({"accounts": {"cloud": {"calendars": {secret: {secret: 1}}}}}),
        json!({"accounts": {"cloud": {"calendars": {secret: {"disabled": secret}}}}}),
    ];
    for (section, key, kind) in SETTINGS {
        let v = match kind {
            // Any text is a name; one with an address in it is refused.
            Kind::Names => json!([format!("https://{secret}")]),
            _ => json!(secret),
        };
        asked.push(json!({"settings": {format!("{section}.{key}"): v}}));
    }
    let hours = json!({"enabled": true, "days": ["mon"], "start": "09:00", "end": "17:00",
        "projects": [], "labels": []});
    for key in ["enabled", "days", "start", "end", "projects"] {
        let mut hours = hours.clone();
        hours[key] = if key == "days" {
            json!([secret])
        } else {
            json!(secret)
        };
        asked.push(json!({"settings": {"ranking.work_hours": hours}}));
    }
    for key in ["calendar_color", "lock_hidden", "disabled"] {
        asked.push(json!({"accounts": {"cloud": {key: secret}}}));
    }
    asked.push(json!({"accounts": {"cloud": {"name": format!("https://{secret}")}}}));
    for changes in asked {
        let e = refused(CONFIG, &changes);
        assert!(!e.contains(secret), "{changes}: {e}");
    }
}

#[test]
fn other_peoples_tasks_can_be_turned_on_and_back() {
    let on = change_ok(
        CONFIG,
        &json!({"settings": {"general.show_others_tasks": true}}),
    );
    assert!(Config::from_toml(&on).unwrap().general.show_others_tasks);
    let off = change_ok(
        &on,
        &json!({"settings": {"general.show_others_tasks": null}}),
    );
    assert!(!Config::from_toml(&off).unwrap().general.show_others_tasks);
    assert!(off.contains("# Nobody needs to see these."));
}
