//! Binomial results against R (pbinom/dbinom, binom.test Clopper-Pearson) and
//! against CDC's binpdf (`oracle/StatCalcOracle -- binomial`) on 309 inputs.

use epi_stats::binomial::binomial;

fn rows(text: &str) -> Vec<Vec<f64>> {
	text.lines()
		.skip(1)
		.map(|l| l.split(',').map(|v| v.trim().parse().unwrap()).collect())
		.collect()
}

const NAMES: [&str; 5] = ["<", "<=", "=", ">=", ">"];

#[test]
fn matches_r_binomial() {
	let mut bad = Vec::new();
	for r in rows(include_str!("fixtures/binomial_r.csv")) {
		let (n, x, p) = (r[0] as u64, r[1] as u64, r[2] / 100.0);
		let b = binomial(n, x, p);
		let got = [b.less, b.less_equal, b.equal, b.greater_equal, b.greater];
		for i in 0..5 {
			let w = r[3 + i];
			if (got[i] - w).abs() > (1e-11 * w.abs()).max(1e-300) {
				bad.push(format!(
					"{n},{x},{}: P({}) rust={:e} r={w:e}",
					r[2], NAMES[i], got[i]
				));
			}
		}
		for (name, g, w) in [("lower", b.ci_lower, r[8]), ("upper", b.ci_upper, r[9])] {
			if (g - w).abs() > 1e-10 {
				bad.push(format!("{n},{x}: CI {name} rust={g} r={w}"));
			}
		}
	}
	assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}

/// CDC agrees to 1e-9 on the probabilities and p-value. Its interval is
/// counts, found by bisection to 1e-5 and rounded, so allow ±1 case.
///
/// CDC defect: chooseyforlep overflows for large n (here 8 inputs, all with
/// n > 1,280), returning NaN probabilities. Those rows are counted, not compared.
#[test]
fn matches_cdc_binomial() {
	let mut bad = Vec::new();
	let (mut n_rows, mut overflow) = (0, 0);
	for r in rows(include_str!("fixtures/binomial_oracle.csv")) {
		n_rows += 1;
		if r[3..9].iter().any(|v| !v.is_finite()) {
			overflow += 1;
			assert!(r[0] > 1000.0, "CDC overflow at small n: {r:?}");
			continue;
		}
		let (n, x, p) = (r[0] as u64, r[1] as u64, r[2] / 100.0);
		let b = binomial(n, x, p);
		let got =
			[b.less, b.less_equal, b.equal, b.greater_equal, b.greater, b.p_two_tailed];
		for i in 0..6 {
			if (got[i] - r[3 + i]).abs() > 1e-9 {
				bad.push(format!(
					"{n},{x},{}: col {i} rust={:e} cdc={:e}",
					r[2],
					got[i],
					r[3 + i]
				));
			}
		}
		let (lo, hi) = b.ci_counts(n);
		if lo.abs_diff(r[9] as u64) > 1 || hi.abs_diff(r[10] as u64) > 1 {
			bad.push(format!(
				"{n},{x}: CI counts rust={lo}-{hi} cdc={}-{}",
				r[9], r[10]
			));
		}
	}
	assert_eq!(n_rows, 309);
	assert_eq!(overflow, 8);
	assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}
