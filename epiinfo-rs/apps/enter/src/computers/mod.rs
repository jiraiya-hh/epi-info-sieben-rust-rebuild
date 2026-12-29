//! Collecting with other computers on the same Wi-Fi: the base answers the
//! others' Enter over an encrypted line, and nothing outside takes part.
//! Those who are far away send files (offline/files.rs). The base gives a key for each
//! project; whoever has it can take a form of that project and send records.
//! The answering is done in the Receive window (receive.rs), a program of
//! its own, so that Enter stays free for other work.

pub mod base;
pub mod desk;
pub mod firewall;
pub mod join;
pub mod key;
pub mod line;
pub mod receive;
pub mod settings;
