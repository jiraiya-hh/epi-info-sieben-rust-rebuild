//! Compares the Rust port with R (base `fisher.test`, `chisq.test`) on the
//! same 392 tables. `fixtures/r_reference.csv` comes from `oracle/r_reference.R`.
//!
//! R is the independent check where CDC is weak (chi-square p-values below
//! 1e-7, which CDC reports as 0). R's `fisher.test` solves the CMLE and the
//! exact limits with `uniroot`'s default tolerance (~1e-4), so those are
//! compared loosely; CDC is the tight check for them (see `oracle.rs`).

use epi_stats::TwoByTwo;
use std::collections::HashMap;

fn close(got: f64, want: f64, rel: f64, abs: f64) -> bool {
    if got.is_infinite() || want.is_infinite() {
        return got == want;
    }
    (got - want).abs() <= abs.max(rel * want.abs())
}

#[test]
fn matches_r() {
    let text = include_str!("fixtures/r_reference.csv");
    let mut lines = text.lines();
    let header: Vec<&str> = lines.next().unwrap().split(',').collect();
    let mut failures = Vec::new();

    for line in lines {
        let row: HashMap<&str, &str> = header.iter().cloned().zip(line.split(',')).collect();
        let get = |k: &str| -> Option<f64> {
            match row[k] {
                "" | "NA" => None,
                "Inf" => Some(f64::INFINITY),
                v => Some(v.parse().unwrap()),
            }
        };
        let (a, b, c, d, conf) = (
            get("a").unwrap(),
            get("b").unwrap(),
            get("c").unwrap(),
            get("d").unwrap(),
            get("conf").unwrap(),
        );
        let r = TwoByTwo::new(a, b, c, d).analyze(conf);
        let mut check = |name: &str, got: Option<f64>, rel: f64, abs: f64| {
            let want = get(name);
            let ok = match (got, want) {
                (_, None) => true, // R could not compute it (empty margin)
                (Some(g), Some(w)) => close(g, w, rel, abs),
                (None, Some(_)) => false,
            };
            if !ok {
                failures.push(format!("{a},{b},{c},{d} @{conf}: {name} rust={got:?} r={want:?}"));
            }
        };

        // R's chisq.test returns NaN for tables with an empty margin.
        if r.chi_uncorrected.value.is_finite() {
            check("chi_uncorrected", Some(r.chi_uncorrected.value), 1e-12, 1e-12);
            check("chi_uncorrected_p", Some(r.chi_uncorrected.p), 1e-9, 1e-15);
        }
        // R applies the Yates correction only when |ad - bc| > n/2... both clamp at 0.
        if r.chi_yates.value.is_finite() {
            check("chi_yates", Some(r.chi_yates.value), 1e-12, 1e-12);
            check("chi_yates_p", Some(r.chi_yates.p), 1e-9, 1e-15);
        }
        if let Some(e) = r.exact {
            check("fisher_p2", Some(e.fisher_p_two_tailed), 1e-9, 1e-15);
            // uniroot's tolerance is absolute on the OR scale and its search
            // is capped (e.g. it returns 2^14 for 200,3,4,150), so these are a
            // sanity check on the log scale only; CDC is the tight check.
            for (name, got) in [
                ("cmle", e.cmle),
                ("fisher_lower", e.fisher_lower),
                ("fisher_upper", e.fisher_upper),
            ] {
                let want = get(name);
                let ok = match want {
                    None => true,
                    // Outside 0.001..1000 uniroot breaks down (R returns 0,
                    // 2^14 or 2^52 for finite limits); CDC covers that range.
                    Some(w) if w.is_finite() && w != 0.0 && !(1e-3..=1e3).contains(&w) => true,
                    Some(w) if w == 0.0 && got.is_finite() && got > 0.0 && got < 1e-3 => true,
                    Some(w) if w.is_finite() && w > 1e3 && got.is_finite() => true,
                    Some(w) if w.is_infinite() || got.is_infinite() => w == got,
                    Some(w) if w == 0.0 || got == 0.0 => w == got,
                    Some(w) => (got.ln() - w.ln()).abs() < 0.1,
                };
                if !ok {
                    failures.push(format!("{a},{b},{c},{d} @{conf}: {name} rust={got} r={want:?}"));
                }
            }
        }
    }

    if !failures.is_empty() {
        panic!("{} mismatches:\n{}", failures.len(), failures.join("\n"));
    }
}
