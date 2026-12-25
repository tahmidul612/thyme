//! The Thyme engine: one scheduler, the SQLite cache, dedupe, the view
//! builders, the lock-screen sanitiser and the lock display state.
//!
//! `thymed` wraps an [`Engine`] in D-Bus interfaces; nothing here knows
//! about D-Bus.
#![deny(missing_docs)]

pub mod dedupe;
mod engine;
mod hidden;
pub mod join;
mod learning;
pub mod lockctl;
pub mod nudges;
pub mod paths;
mod review;
pub mod sanitize;
mod settings;
pub mod store;
pub mod views;

pub use engine::{Clock, Engine, EngineError, EngineOptions, SecretConnector, SnoozePreset};
pub use hidden::HiddenProjects;
pub use review::Coverage;
pub use settings::SettingsError;
