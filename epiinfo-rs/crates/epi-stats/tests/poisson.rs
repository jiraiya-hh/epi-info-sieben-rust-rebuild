//! Poisson tails against CDC's poipdf (`oracle/StatCalcOracle -- poisson`,
//! which calls Strat2X2.vb directly) and against R (ppois/dpois) on 310 inputs.

use epi_stats::poisson::poisson_tails;

fn rows(text: &str) -> Vec<Vec<f64>> {
	text.lines()
		.skip(1)
		.map(|l| l.split(',').map(|v| v.trim().parse().unwrap()).collect())
		.collect()
}

fn got(r: &[f64]) -> [f64; 5] {
	let t = poisson_tails(r[0] as u64, r[1]);
	[t.less, t.less_equal, t.equal, t.greater_equal, t.greater]
}

const NAMES: [&str; 5] = ["<", "<=", "=", ">=", ">"];

/// R is the precise reference: every value to 1e-12 relative.
#[test]
fn matches_r_poisson() {
	let mut bad = Vec::new();
	for r in rows(include_str!("fixtures/poisson_r.csv")) {
		for (i, g) in got(&r).iter().enumerate() {
			let w = r[2 + i];
			if (g - w).abs() > (1e-12 * w.abs()).max(1e-300) {
				bad.push(format!(
					"x={} λ={} P({}) rust={g:e} r={w:e}",
					r[0], r[1], NAMES[i]
				));
			}
		}
	}
	assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}

/// CDC agrees to 1e-9 absolute: its upper tails are 1 − (lower tail), so
/// tiny upper tails lose relative precision but not absolute.
///
/// CDC defect: λʲ overflows for large counts (here 25 inputs, all with 153+
/// observed events), and poipdf then returns ±infinity or NaN as
/// probabilities. Those rows are counted, not compared; R covers them.
#[test]
fn matches_cdc_poisson() {
	let mut bad = Vec::new();
	let (mut n, mut cdc_overflow) = (0, 0);
	for r in rows(include_str!("fixtures/poisson_oracle.csv")) {
		n += 1;
		if r[2..].iter().any(|v| !v.is_finite()) {
			cdc_overflow += 1;
			assert!(r[0] >= 100.0, "CDC overflow at a small count: {r:?}");
			continue;
		}
		for (i, g) in got(&r).iter().enumerate() {
			let w = r[2 + i];
			if (g - w).abs() > 1e-9 {
				bad.push(format!(
					"x={} λ={} P({}) rust={g:e} cdc={w:e}",
					r[0], r[1], NAMES[i]
				));
			}
		}
	}
	assert_eq!(n, 310);
	assert_eq!(cdc_overflow, 25);
	assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}
