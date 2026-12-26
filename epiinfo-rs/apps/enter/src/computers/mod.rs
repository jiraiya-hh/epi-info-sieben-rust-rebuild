//! Collecting with other computers without a server: the base's Enter answers
//! the others' Enter over an encrypted line. The base gives a key; whoever
//! has it can take a form and send records.

pub mod base;
pub mod join;
pub mod key;
pub mod line;
