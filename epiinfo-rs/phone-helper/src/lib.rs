//! Sieben Link, the part inside. ODK Collect sends to an address inside the
//! phone; each of its connections is led, encrypted, to the one computer the
//! scanned code names. Nothing is stored here but the codes: a record stays
//! in Collect until the computer has answered that it is saved.

pub mod code;
mod line;

#[cfg(target_os = "android")]
mod android;

pub use line::{Link, Reach};
