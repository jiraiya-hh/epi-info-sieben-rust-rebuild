//! Epidemiologic statistics from CDC Epi Info 7, rebuilt in Rust.
//!
//! Each module names the Epi Info source it replaces. Results are checked
//! against CDC's own code (see `oracle/` and `tests/`).

pub mod anthstat;
pub mod binomial;
pub mod cancel;
pub mod checks;
pub mod correlation;
pub mod dist;
pub mod exact;
pub mod freq;
pub mod linear;
pub mod logistic;
pub mod logistic_checks;
pub mod lowess;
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

/// A p-value written as R writes it (`format.pval`, 4 significant digits):
/// 0.02134, 1.23e-05, and "< 2.2e-16" below R's machine-precision floor.
/// One style everywhere, so a table never mixes 0.0000000012 and 1.2e-09.
pub fn format_p(v: f64) -> String {
	if v.is_nan() {
		return "Undefined".into();
	}
	if v < 2.2e-16 {
		return "< 2.2e-16".into();
	}
	if v < 1e-4 {
		// Rust writes 1.23e-5; R pads the exponent to two digits
		let s = format!("{v:.2e}");
		return match s.split_once("e-") {
			Some((m, e)) if e.len() == 1 => format!("{m}e-0{e}"),
			_ => s,
		};
	}
	let decimals = (3 - v.log10().floor() as i32).max(0) as usize;
	format!("{v:.decimals$}")
}

#[cfg(test)]
mod format_p_tests {
	use super::format_p;

	#[test]
	fn p_values_look_like_r() {
		assert_eq!(format_p(0.021_344), "0.02134");
		assert_eq!(format_p(0.5), "0.5000");
		assert_eq!(format_p(1.234e-5), "1.23e-05");
		assert_eq!(format_p(1.23e-11), "1.23e-11");
		assert_eq!(format_p(1e-20), "< 2.2e-16");
		assert_eq!(format_p(0.0), "< 2.2e-16");
		assert_eq!(format_p(f64::NAN), "Undefined");
	}
}
