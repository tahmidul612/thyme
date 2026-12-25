//! XDG paths.

use std::path::PathBuf;

use thyme_model::ids::{CACHE_DB, CONFIG_FILE, LEARNED_FILE, XDG_DIR};

fn base(var: &str, fallback: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(fallback)))
}

/// `$XDG_CONFIG_HOME/thyme/config.toml`.
pub fn config_file() -> Option<PathBuf> {
    base("XDG_CONFIG_HOME", ".config").map(|b| b.join(XDG_DIR).join(CONFIG_FILE))
}

/// `$XDG_CACHE_HOME/thyme/cache.sqlite`.
pub fn cache_db() -> Option<PathBuf> {
    base("XDG_CACHE_HOME", ".cache").map(|b| b.join(XDG_DIR).join(CACHE_DB))
}

/// `$XDG_STATE_HOME/thyme/learned-ranking.json`.
pub fn learned_file() -> Option<PathBuf> {
    base("XDG_STATE_HOME", ".local/state").map(|b| b.join(XDG_DIR).join(LEARNED_FILE))
}
