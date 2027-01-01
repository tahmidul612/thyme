//! Every identifier Thyme exposes, in one place so a rename is one edit.
//!
//! The owner segment is the GitHub account that hosts the repo (`tahmidul612`)
//! (see `docs/api/dbus.md`).

/// Reverse-DNS application id.
pub const APP_ID: &str = "io.github.tahmidul612.thyme";
/// Well-known D-Bus name owned by `thymed` on the session bus.
pub const BUS_NAME: &str = "io.github.tahmidul612.Thyme";
/// Object path serving every interface.
pub const OBJECT_PATH: &str = "/io/github/tahmidul612/Thyme";
/// Agenda interface (panel, popup, desktop, CLI).
pub const AGENDA_IFACE: &str = "io.github.tahmidul612.Thyme.Agenda1";
/// Read-only lock-screen interface.
pub const LOCKVIEW_IFACE: &str = "io.github.tahmidul612.Thyme.LockView1";
/// Display-control interface.
pub const CONTROL_IFACE: &str = "io.github.tahmidul612.Thyme.Control1";
/// Settings interface (the settings page only).
pub const SETTINGS_IFACE: &str = "io.github.tahmidul612.Thyme.Settings1";
/// Daemon binary name.
pub const DAEMON_BIN: &str = "thymed";
/// CLI binary name.
pub const CLI_BIN: &str = "thyme";
/// Directory name under the XDG base directories.
pub const XDG_DIR: &str = "thyme";
/// Config file name inside `$XDG_CONFIG_HOME/thyme/`.
pub const CONFIG_FILE: &str = "config.toml";
/// Cache database file name inside `$XDG_CACHE_HOME/thyme/`.
pub const CACHE_DB: &str = "cache.sqlite";
/// Learned ranking file name inside `$XDG_STATE_HOME/thyme/`.
pub const LEARNED_FILE: &str = "learned-ranking.json";
/// `application` attribute on every Secret Service item we create.
pub const SECRET_APP_ATTR: &str = "io.github.tahmidul612.thyme";
/// Payload version carried in every JSON payload as `"v"`.
pub const PAYLOAD_VERSION: u32 = 1;
