//! Sieben Link, the part inside. ODK Collect sends to an address inside the
//! phone, and from there a record goes one of two ways:
//! - in a file (forms.rs, serve.rs): kept here, locked for the base, and sent
//!   by any messenger. It stays here until the base's receipt.
//! - over a line (line.rs): each connection of Collect is led, encrypted, to
//!   the one computer the scanned code names. Nothing is stored here.

pub mod code;
pub mod forms;
mod line;
pub mod serve;

#[cfg(target_os = "android")]
mod android;

pub use line::{Link, Reach};
