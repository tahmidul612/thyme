//! `thymed`: D-Bus interfaces over the [`thyme_engine::Engine`].
//!
//! Interface names are literals in the `#[interface]` attributes (the macro
//! needs literals); a test checks them against `thyme_model::ids`.
#![deny(missing_docs)]

pub mod dbus;
pub mod logind;
pub mod notify;
