// SPDX-License-Identifier: MIT
//! Alarms and timers: what rings when (`time`, `model`), what is kept (`store`), what others ask
//! (`request`), and what a ringing alarm does (`sound`, `outputs`). docs/CONTRACT.md has the whole.
pub mod bus;
pub mod clock;
pub mod daemon;
pub mod model;
pub mod outputs;
pub mod parse;
pub mod request;
pub mod sound;
pub mod speaker;
pub mod store;
pub mod time;
pub mod tones;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The service's D-Bus name and interface.
pub const SERVICE: &str = "org.omamobile.Alarm1";
pub const PATH: &str = "/org/omamobile/Alarm1";
/// Owned by a shell that shows ringing alarms itself; then the app is not opened.
pub const CARD: &str = "org.omamobile.AlarmCard";
/// The app, which D-Bus starts.
pub const APP: &str = "org.omamobile.Clock";
