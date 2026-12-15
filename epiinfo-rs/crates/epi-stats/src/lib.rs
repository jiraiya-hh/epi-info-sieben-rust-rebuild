//! Epidemiologic statistics from CDC Epi Info 7, rebuilt in Rust.
//!
//! Each module names the Epi Info source it replaces. Results are checked
//! against CDC's own code (see `oracle/` and `tests/`).

pub mod anthstat;
pub mod binomial;
pub mod dist;
pub mod exact;
pub mod freq;
pub mod linear;
pub mod logistic;
pub mod matched;
pub mod means;
pub mod mxn;
pub mod normality;
pub mod poisson;
pub mod sample_size;
pub mod stratified;
pub mod studentized;
pub mod survey;
pub mod survival;
pub mod table2x2;
pub mod trend;

pub use table2x2::{TwoByTwo, TwoByTwoResults};
