//! M x N tables against CDC (`oracle/StatCalcOracle -- mxn`, SingleMxN.cs
//! compiled directly) and R (chisq.test, fisher.test) on 216 tables.

use epi_stats::mxn::{fisher_exact, pearson};

fn parse(text: &str) -> Vec<(Vec<Vec<u64>>, Vec<f64>)> {
	text.lines()
		.skip(1)
		.map(|l| {
			let f: Vec<&str> = l.split('|').collect();
			let t = f[0]
				.split(';')
				.map(|r| r.trim().split(' ').map(|x| x.parse().unwrap()).collect())
				.collect();
			let v = f[1..].iter().map(|x| x.parse().unwrap_or(f64::NAN)).collect();
			(t, v)
		})
		.collect()
}

fn as_f64(t: &[Vec<u64>]) -> Vec<Vec<f64>> {
	t.iter().map(|r| r.iter().map(|&x| x as f64).collect()).collect()
}

#[test]
fn chi_square_matches_cdc_and_r() {
	let mut bad = Vec::new();
	for (t, v) in parse(include_str!("fixtures/mxn_oracle.csv")) {
		let p = pearson(&as_f64(&t));
		// chi, flag, df, p
		if (p.chi_square - v[0]).abs() > 1e-9 * v[0].max(1.0) {
			bad.push(format!("{t:?}: chi rust={} cdc={}", p.chi_square, v[0]));
		}
		let flag = if p.min_expected < 1.0 {
			1.0
		} else if p.min_expected < 5.0 {
			5.0
		} else {
			0.0
		};
		if flag != v[1] || p.df != v[2] {
			bad.push(format!(
				"{t:?}: flag/df rust={flag}/{} cdc={}/{}",
				p.df, v[1], v[2]
			));
		}
		// CDC's PValFromChiSq is an approximation, off by up to ~1.2e-6, and
		// gives 0 for very small p.
		let cdc_ok = (p.p - v[3]).abs() <= 2e-6 || (v[3] == 0.0 && p.p < 1e-5);
		if !cdc_ok {
			bad.push(format!("{t:?}: p rust={} cdc={}", p.p, v[3]));
		}
	}
	for (t, v) in parse(include_str!("fixtures/mxn_r.csv")) {
		let p = pearson(&as_f64(&t));
		if (p.chi_square - v[0]).abs() > 1e-9 * v[0].max(1.0)
			|| (p.p - v[2]).abs() > 1e-12_f64.max(1e-9 * v[2])
		{
			bad.push(format!(
				"{t:?}: rust=({}, {}) r=({}, {})",
				p.chi_square, p.p, v[0], v[2]
			));
		}
	}
	assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn fisher_matches_r() {
	let (mut bad, mut compared, mut gave_up) = (Vec::new(), 0, 0);
	for (t, v) in parse(include_str!("fixtures/mxn_r.csv")) {
		if v[3].is_nan() {
			continue; // not computed in R (n > 120)
		}
		match fisher_exact(&t) {
			None => gave_up += 1, // over the work limit: "could not compute"
			Some(p) if (p - v[3]).abs() <= 1e-9_f64.max(1e-6 * v[3]) => compared += 1,
			other => bad.push(format!("{t:?}: rust={other:?} r={}", v[3])),
		}
	}
	println!("Fisher MxN vs R: {compared} match, {gave_up} over the work limit");
	assert!(compared > 130 && gave_up < 15, "{compared} compared, {gave_up} gave up");
	assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}

/// CDC's FEXACT translation gives wrong p-values for some tables (e.g.
/// [[5,2,1],[1,4,6],[2,2,3]]: CDC 0.17403, R and Rust 0.17696, also confirmed
/// by brute-force enumeration in mxn.rs). Every table where CDC and Rust
/// disagree must be one where R agrees with Rust, or one too large for R's
/// run (n > 120); those are counted.
#[test]
fn fisher_vs_cdc() {
	let r_rows = parse(include_str!("fixtures/mxn_r.csv"));
	let (mut agree, mut cdc_wrong, mut unconfirmed) = (0, 0, 0);
	let mut bad = Vec::new();
	for ((t, v), (_, rv)) in
		parse(include_str!("fixtures/mxn_oracle.csv")).into_iter().zip(r_rows)
	{
		if v[4].is_nan() {
			continue;
		}
		let Some(p) = fisher_exact(&t) else { continue };
		let close = |w: f64| (p - w).abs() <= 1e-9_f64.max(1e-6 * w);
		if close(v[4]) {
			agree += 1;
		} else if rv[3].is_nan() {
			unconfirmed += 1;
		} else if close(rv[3]) {
			cdc_wrong += 1;
		} else {
			bad.push(format!("{t:?}: rust={p} cdc={} r={}", v[4], rv[3]));
		}
	}
	println!("Fisher MxN: {agree} agree with CDC, {cdc_wrong} CDC wrong (R = Rust), {unconfirmed} unconfirmed (n > 120)");
	assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
	assert!(agree > 130 && cdc_wrong > 0);
}

/// The simulated p-value agrees with the exact one within Monte Carlo error
/// (4 standard errors) on every table where the exact test runs, and the
/// tables over the work limit now get a simulated p-value close to R's exact.
#[test]
fn simulated_fisher_agrees_with_exact() {
	use epi_stats::mxn::{fisher, fisher_simulated, FisherMethod};
	let b = 4_000;
	let (mut checked, mut fallback_checked) = (0, 0);
	let mut bad = Vec::new();
	for (t, v) in parse(include_str!("fixtures/mxn_r.csv")) {
		if v[3].is_nan() {
			continue;
		}
		let exact = v[3];
		let res = fisher(&t);
		let sim = if res.method == FisherMethod::Exact {
			fisher_simulated(&t, b, 7)
		} else {
			res.p
		};
		let n_sim = if res.method == FisherMethod::Exact { b } else { 10_000 };
		let se = (exact * (1.0 - exact) / n_sim as f64).sqrt().max(1.0 / n_sim as f64);
		if (sim - exact).abs() > 4.0 * se + 1.0 / n_sim as f64 {
			bad.push(format!("{t:?}: simulated {sim} vs exact {exact} (se {se:.2e})"));
		}
		if res.method == FisherMethod::Exact {
			checked += 1
		} else {
			fallback_checked += 1
		}
	}
	println!("simulated vs exact: {checked} tables, plus {fallback_checked} that fell back to simulation");
	assert!(fallback_checked >= 5);
	assert!(bad.is_empty(), "{} outside Monte Carlo error:\n{}", bad.len(), bad.join("\n"));
}

/// The exact test sums in a fixed order: the same table gives the same
/// p-value to the last bit, every run.
#[test]
fn fisher_exact_is_repeatable_to_the_bit() {
	let mut bad = Vec::new();
	let mut checked = 0;
	// small tables keep the test quick; each still runs the network algorithm
	for (t, _) in parse(include_str!("fixtures/mxn_oracle.csv")) {
		if t.iter().flatten().sum::<u64>() > 60 {
			continue;
		}
		checked += 1;
		let (first, again) = (fisher_exact(&t), fisher_exact(&t));
		if first.map(f64::to_bits) != again.map(f64::to_bits) {
			bad.push(format!("{t:?}: {first:?} then {again:?}"));
		}
	}
	assert!(checked > 20, "only {checked} small tables");
	assert!(bad.is_empty(), "{} tables differ between runs:\n{}", bad.len(), bad.join("\n"));
}
