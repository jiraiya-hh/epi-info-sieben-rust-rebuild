//! FREQ confidence limits against CDC's cFreq (freq.vb) on 410 (count, total)
//! pairs: exact limits below 300, Wilson from 300 (CDC's ExactCI is only
//! called, and only terminates reliably, below 300).

use epi_stats::freq::{freq_limits, wilson, LimitMethod};

#[test]
fn matches_cdc_freq_limits() {
	let mut bad = Vec::new();
	let mut n_rows = 0;
	for line in include_str!("fixtures/freqci_oracle.csv").lines().skip(1) {
		let f: Vec<f64> = line.split(',').map(|v| v.parse().unwrap_or(f64::NAN)).collect();
		let (a, n) = (f[0] as u64, f[1] as u64);
		n_rows += 1;
		// Wilson: the same formula, every row.
		let (wl, wu) = wilson(a as f64, n as f64, 1.96);
		if (wl - f[4]).abs() > 1e-12 || (wu - f[5]).abs() > 1e-12 {
			bad.push(format!(
				"{a}/{n}: wilson rust=({wl},{wu}) cdc=({},{})",
				f[4], f[5]
			));
		}
		let (lo, hi, m) = freq_limits(a, n);
		if n < 300 {
			assert_eq!(m, LimitMethod::Exact);
			// CDC's ExactCI gives upper 0 for a = n (FREQ then prints 1).
			let cdc_hi = if a == n { 1.0 } else { f[3] };
			if (lo - f[2]).abs() > 1e-6 || (hi - cdc_hi).abs() > 1e-6 {
				bad.push(format!(
					"{a}/{n}: exact rust=({lo},{hi}) cdc=({},{})",
					f[2], f[3]
				));
			}
		} else {
			assert_eq!(m, LimitMethod::Wilson);
		}
	}
	assert_eq!(n_rows, 410);
	assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn oswego_ill() {
	// 46 of 75 ill: Epi Info's exact limits 49.38% to 72.36%.
	let (lo, hi, m) = freq_limits(46, 75);
	assert_eq!(m, LimitMethod::Exact);
	assert!((lo - 0.4937958449660756).abs() < 1e-9 && (hi - 0.7236318702551067).abs() < 1e-9);
}
