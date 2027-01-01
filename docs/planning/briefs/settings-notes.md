# Settings notes

What is behind the settings page, and why. The contract is `docs/api/dbus.md` § Settings1; the user's side is `docs/configuration.md` § The settings page.

## Layout

| Path | What |
| --- | --- |
| `crates/thyme-engine/src/settings.rs` | Reads the file, checks changes and edits the text (`toml_edit`). No D-Bus, no engine state |
| `Engine::settings_json`, `apply_settings`, `calendars_json` | The three methods, with the locked-screen check |
| `thyme_auth::replace_if_unchanged` | Atomic write that gives way to another program's save |
| `plasma/kcm/thymesettings.*` | The module's C++ class: D-Bus calls, and the user's unsaved changes on top of the daemon's view |
| `plasma/kcm/ui/` | One QML file per tab, `AccountPage.qml` for one account |
| `plasma/kcm/tests/run.sh [DIR]` | Builds and tests it offscreen on a private bus; with `DIR` it saves a picture of each page |

## Decisions taken without the owner

- **No secret crosses the bus.** Adding an account stays in `thyme account add`; the page shows the command with a copy button. An encrypted D-Bus session, as the Secret Service has, would allow a form later.
- **`Settings1` is closed while the session is locked,** whoever calls. The check on the lock package proves that our QML can't call it. This also covers anything else in the greeter's process.
- **The page never overwrites an edit.** `Apply` names the revision it was based on. After a conflict the page shows the new file with the user's changes still on top, and the user presses Apply again.
- **Work hours can be turned off and kept:** `[[ranking.contexts]]` has a new key, `disabled`.
- **Renaming an account** also renames it in `routine.calendars`, which matches calendars by name.
- **Defaults** resets the settings and leaves accounts alone.
- **Not on the page:** the sync interval, the time zone, drift and motion of the lock screen, contexts other than work hours, `routine.calendars`, `email` and `open_with`. They stay in the file.

## Things to know

- **A new config is in use before its accounts are reconnected.** `apply_settings` reloads the file, so display settings and lock exclusions count at once. `State::rebuild` remembers that the scheduler still owes the providers a round.
- **D-Bus can start the daemon for a `Settings1` call,** so the first call can come before logind said whether the screen is locked. `EngineOptions::watches_lock` keeps the settings closed until then, for a minute at most.
- **`Calendars` waits up to 4 s for an account that is on but not connected yet:** the page asks right after turning one on.
- **`thyme account add` reads the config again** after the user typed the secret. It used to write the version from before the prompt, and would have undone a change made on the page meanwhile.
- **A config mistake is logged as one line without the value.** The full TOML error quotes the line, which could be a calendar address in the wrong place.
- **The module is not found by System Settings after a user-local install.** Checked with `kcmshell6 --list`. The installer's menu entry sets `QT_PLUGIN_PATH` for that one process.
- **Tried by hand** in `kcmshell6` against the mock, on a virtual display.
- **Not tried:** the page inside the System Settings window, a real CalDAV server, and a screen reader.
