//! Domain types for Thyme: tasks, events, the D-Bus contract payloads
//! (`DayView`, `AheadView`, `LockSnapshot`, `Status`), the config schema and
//! every identifier. This crate does no I/O.
#![deny(missing_docs)]

pub mod clock;
pub mod config;
pub mod domain;
pub mod ids;
pub mod views;

pub use clock::ClockTime;
pub use domain::{CalendarRef, Due, Event, EventWhen, Task};
