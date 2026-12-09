//! Compares the Rust port with CDC's own code on 392 tables.
//!
//! `fixtures/sigtable_oracle.csv` is produced by `oracle/` (CDC's VB.NET
//! `cTable.SigTable` run on .NET); regenerate it with `oracle/regenerate.sh`.

use epi_stats::TwoByTwo;
use std::collections::HashMap;

/// Relative-or-absolute closeness.
fn close(got: f64, want: f64, rel: f64, abs: f64) -> bool {
	if got.is_nan() && want.is_nan() {
		return true;
	}
	if got.is_infinite() || want.is_infinite() {
		return got == want;
	}
	(got - want).abs() <= abs.max(rel * want.abs())
}

/// CDC writes an undefined value as an empty field and infinity as -1.
fn cdc(v: &str) -> Option<f64> {
	if v.is_empty() {
		return None;
	}
	let x: f64 = v.parse().unwrap();
	Some(if x == -1.0 { f64::INFINITY } else { x })
}

#[test]
fn matches_cdc_sigtable() {
	let text = include_str!("fixtures/sigtable_oracle.csv");
	let mut lines = text.lines();
	let header: Vec<&str> = lines.next().unwrap().split(',').collect();
	let mut failures = Vec::new();
	let mut rows = 0;

	for line in lines {
		rows += 1;
		let cols: Vec<&str> = line.split(',').collect();
		let row: HashMap<&str, &str> =
			header.iter().cloned().zip(cols.iter().cloned()).collect();
		let num = |k: &str| row[k].parse::<f64>().unwrap();
		let (a, b, c, d, conf) = (num("a"), num("b"), num("c"), num("d"), num("conf"));
		let r = TwoByTwo::new(a, b, c, d).analyze(conf);
		let mut check = |name: &str, got: Option<f64>, rel: f64, abs: f64| {
			let want = cdc(row[name]);
			let ok = match (got, want) {
				(None, None) => true,
				// Known CDC limitation: `PfromX2` returns exactly 0 for any
				// p below ~1e-7. Rust gives the true value (checked against R).
				(Some(g), Some(w)) if name.ends_with("2P") && w == 0.0 => g < 1e-7,
				(Some(g), Some(w)) => close(g, w, rel, abs),
				// CDC leaves RR/RD as NaN for empty rows; treat None == NaN.
				(None, Some(w)) => w.is_nan(),
				(Some(g), None) => g.is_nan(),
			};
			if !ok {
				failures.push(format!(
					"{a},{b},{c},{d} @{conf}: {name} rust={got:?} cdc={want:?}"
				));
			}
		};

		// Closed-form statistics: same formulas, so near machine precision.
		check("OddsRatioEstimate", r.odds_ratio.value, 1e-12, 0.0);
		check("OddsRatioLower", r.odds_ratio.lower, 1e-12, 0.0);
		check("OddsRatioUpper", r.odds_ratio.upper, 1e-12, 0.0);
		check("RiskRatioEstimate", r.risk_ratio.value, 1e-12, 0.0);
		check("RiskRatioLower", r.risk_ratio.lower, 1e-12, 0.0);
		check("RiskRatioUpper", r.risk_ratio.upper, 1e-12, 0.0);
		check("RiskDifferenceEstimate", r.risk_difference.value, 1e-12, 1e-12);
		check("RiskDifferenceLower", r.risk_difference.lower, 1e-12, 1e-12);
		check("RiskDifferenceUpper", r.risk_difference.upper, 1e-12, 1e-12);
		check("ChiSquareUncorrectedVal", Some(r.chi_uncorrected.value), 1e-12, 1e-12);
		check("ChiSquareMantelVal", Some(r.chi_mantel_haenszel.value), 1e-12, 1e-12);
		check("ChiSquareYatesVal", Some(r.chi_yates.value), 1e-12, 1e-12);
		check("LowNPQ", Some(r.low_npq), 1e-12, 1e-12);
		// p-values: CDC uses a series that loses digits for small p and
		// returns 0 once chi-square >= 100. Agreement to 1e-9 absolute.
		check("ChiSquareUncorrected2P", Some(r.chi_uncorrected.p), 1e-7, 1e-9);
		check("ChiSquareMantel2P", Some(r.chi_mantel_haenszel.p), 1e-7, 1e-9);
		check("ChiSquareYates2P", Some(r.chi_yates.p), 1e-7, 1e-9);

		// Exact statistics: CDC's root finder stops early, so limits agree
		// to about 6 significant digits; p-values are sums, so ~1e-12.
		match r.exact {
			Some(e) => {
				check("OddsRatioMLEEstimate", Some(e.cmle), 1e-5, 1e-9);
				check("OddsRatioMLEFisherLower", Some(e.fisher_lower), 1e-5, 1e-9);
				check("OddsRatioMLEFisherUpper", Some(e.fisher_upper), 1e-5, 1e-9);
				check("OddsRatioMLEMidPLower", Some(e.midp_lower), 1e-5, 1e-9);
				check("OddsRatioMLEMidPUpper", Some(e.midp_upper), 1e-5, 1e-9);
				check("FisherExactP", Some(e.fisher_p_one_tailed()), 1e-9, 1e-12);
				check("MidP", Some(e.midp_one_tailed()), 1e-9, 1e-12);
				check("FisherExact2P", Some(e.fisher_p_two_tailed), 1e-9, 1e-12);
			}
			None => {
				// CDC: error code 2 in the CMLE slot, zeros elsewhere.
				assert_eq!(row["OddsRatioMLEEstimate"], "2", "{line}");
			}
		}
	}

	assert_eq!(rows, 392);
	if !failures.is_empty() {
		panic!("{} mismatches:\n{}", failures.len(), failures.join("\n"));
	}
}
