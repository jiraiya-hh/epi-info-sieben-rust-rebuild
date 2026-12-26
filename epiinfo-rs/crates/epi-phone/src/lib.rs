//! What Epi Info Sieben and its phone app (phone-helper) must agree on: how
//! a file is locked, what a phone's file holds, and the little of HTTP that
//! ODK Collect speaks. Both are built from this one description.

pub mod http;
pub mod locked;
pub mod packet;
