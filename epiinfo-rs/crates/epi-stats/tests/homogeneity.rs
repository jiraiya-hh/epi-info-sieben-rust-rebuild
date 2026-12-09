//! TABLES homogeneity tests on 231 sets of strata: Woolf (odds and risk
//! ratio) against CDC's Single2x2.bdOR / bdRR (same formula, tight), and
//! Breslow–Day: Tarone-corrected against CDC's bdtOR (bisection to 1e-5),
//! uncorrected against epiR's bOR.homog (which reports that version).
//! (epiR's Woolf tests use a different variant, so they are not compared.)

use epi_stats::stratified::analyze;
use epi_stats::TwoByTwo;

fn parse(text: &str) -> Vec<(Vec<TwoByTwo>, Vec<f64>)> {
    text.lines()
        .skip(1)
        .map(|l| {
            let f: Vec<&str> = l.split('|').collect();
            let strata = f[0]
                .split(';')
                .map(|s| {
                    let v: Vec<f64> = s.trim().split(' ').map(|x| x.parse().unwrap()).collect();
                    TwoByTwo::new(v[0], v[1], v[2], v[3])
                })
                .collect();
            (strata, f[1..].iter().map(|v| v.parse().unwrap_or(f64::NAN)).collect())
        })
        .collect()
}

fn close(a: f64, b: f64, rel: f64, abs: f64) -> bool {
    (a.is_nan() && b.is_nan()) || (a - b).abs() <= abs.max(rel * b.abs())
}

#[test]
fn matches_cdc() {
    let rows = parse(include_str!("fixtures/bd_oracle.csv"));
    assert_eq!(rows.len(), 231);
    let mut bad = Vec::new();
    for (strata, w) in &rows {
        let h = analyze(strata, 0.95).homogeneity;
        // CDC's bisection stops at 1e-5 on the odds-ratio scale.
        if !close(h.breslow_day.value, w[0], 2e-3, 2e-4) {
            bad.push(format!("{strata:?}: BD rust={} cdc={}", h.breslow_day.value, w[0]));
        }
        // Woolf: CDC gives inf/NaN with a zero cell; Rust NaN.
        for (name, got, want) in [
            ("Woolf OR", h.woolf_odds_ratio.value, w[2]),
            ("Woolf RR", h.woolf_risk_ratio.value, w[4]),
        ] {
            let want = if want.is_finite() { want } else { f64::NAN };
            if !close(got, want, 1e-9, 1e-12) {
                bad.push(format!("{strata:?}: {name} rust={got} cdc={want}"));
            }
        }
    }
    assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn breslow_day_matches_epir() {
    let mut bad = Vec::new();
    for (strata, w) in parse(include_str!("fixtures/bd_r.csv")) {
        let h = analyze(&strata, 0.95).homogeneity.breslow_day_uncorrected;
        if !close(h.value, w[0], 1e-9, 1e-12) || !close(h.p, w[1], 1e-9, 1e-15) {
            bad.push(format!(
                "{strata:?}: BD rust=({}, {}) epiR=({}, {})",
                h.value, h.p, w[0], w[1]
            ));
        }
    }
    assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}
