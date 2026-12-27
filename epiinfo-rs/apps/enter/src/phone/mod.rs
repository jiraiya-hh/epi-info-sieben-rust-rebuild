//! Collect with phones: this computer as the server ODK Collect gets a form
//! from and sends its records to, over the same Wi-Fi. Every record is saved
//! straight into the project that is open, a file or a PostgreSQL server;
//! the phone never talks to the database itself. What phones do and do not
//! do: docs/phones.md. A device without the app fills in the form in its
//! browser (web.rs).

mod expr;
pub mod far;
pub mod file;
pub mod receive;
mod rules;
pub mod server;
mod web;
pub mod xform;

#[cfg(test)]
mod tests;
