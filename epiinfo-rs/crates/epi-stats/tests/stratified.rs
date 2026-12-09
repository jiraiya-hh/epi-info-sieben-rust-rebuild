//! Stratified 2x2 tables against CDC (`oracle/StatCalcOracle -- strata`,
//! Strat2X2.vb called directly) and R (mantelhaen.test, epiR) on 231 sets.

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
            let vals = f[1..]
                .iter()
                .map(|v| match *v {
                    "Inf" | "∞" => f64::INFINITY,
                    "NaN" | "NA" => f64::NAN,
                    v => v.parse().unwrap(),
                })
                .collect();
            (strata, vals)
        })
        .collect()
}

fn close(a: f64, b: f64, rel: f64, abs: f64) -> bool {
    if a.is_infinite() || b.is_infinite() {
        return a == b;
    }
    (a - b).abs() <= abs.max(rel * b.abs())
}

/// Values in fixture column order:
/// mhOR, lo, hi, mhRR, lo, hi, cmle, exactLo, exactHi, chiUnc, pUnc, chiCor, pCor.
fn ours(strata: &[TwoByTwo]) -> [f64; 13] {
    let r = analyze(strata, 0.95);
    let e = r.exact.expect("informative");
    let g = |x: Option<f64>| x.unwrap_or(f64::NAN);
    [
        g(r.mh_odds_ratio.value),
        g(r.mh_odds_ratio.lower),
        g(r.mh_odds_ratio.upper),
        g(r.mh_risk_ratio.value),
        g(r.mh_risk_ratio.lower),
        g(r.mh_risk_ratio.upper),
        e.cmle,
        e.fisher_lower,
        e.fisher_upper,
        r.mh_chi.value,
        r.mh_chi.p,
        r.mh_chi_corrected.value,
        r.mh_chi_corrected.p,
    ]
}

const NAMES: [&str; 13] = [
    "MH OR",
    "MH OR lo",
    "MH OR hi",
    "MH RR",
    "MH RR lo",
    "MH RR hi",
    "CMLE",
    "exact lo",
    "exact hi",
    "MH chi",
    "MH p",
    "MH chi CC",
    "MH p CC",
];

#[test]
fn matches_cdc_strata() {
    let mut bad = Vec::new();
    let rows = parse(include_str!("fixtures/strata_oracle.csv"));
    assert_eq!(rows.len(), 231);
    for (strata, want) in &rows {
        let got = ours(strata);
        let r = analyze(strata, 0.95);
        let u_small = (r.mh_chi_corrected.value - r.mh_chi.value).abs() < 1e-15;
        for i in 0..13 {
            // CDC's PfromX2 returns 0 below ~1e-7 (Rust and R give the value).
            if (i == 10 || i == 12) && want[i] == 0.0 && got[i] < 1e-7 {
                continue;
            }
            // When |Σ(a − E a)| < 0.5 CDC still subtracts 0.5 (see stratified.rs).
            if (i == 11 || i == 12) && u_small {
                continue;
            }
            // Closed forms are the same formulas (z = 1.96): near machine precision.
            // CDC's PfromX2 is a series (~1e-9). Its exact CMLE and limits come
            // from a root-finder that stops at 1e-5 on the OR scale.
            let (rel, abs) = match i {
                0..=5 | 9 | 11 => (1e-12, 1e-12),
                10 | 12 => (1e-6, 1e-9),
                _ => (2e-4, 1e-4),
            };
            if !close(got[i], want[i], rel, abs) {
                bad.push(format!("{strata:?}: {} rust={} cdc={}", NAMES[i], got[i], want[i]));
            }
        }
    }
    assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn matches_r_strata() {
    let mut bad = Vec::new();
    for (strata, want) in parse(include_str!("fixtures/strata_r.csv")) {
        let got = ours(&strata);
        for i in 0..13 {
            // R's limits use z = 1.959964 where Epi Info (and Rust) use 1.96;
            // R's exact estimate and limits come from uniroot (tol ~1e-4).
            let (rel, abs) = match i {
                0 | 3 | 9 | 11 => (1e-12, 1e-12),
                10 | 12 => (1e-9, 1e-15),
                1 | 2 | 4 | 5 => (2e-4, 0.0),
                // uniroot drifts most on large limits (47.2567 vs R 47.2380);
                // CDC agrees with Rust there, and cmle_is_a_root checks precision.
                _ => (2e-3, 1e-4),
            };
            // Above 100, uniroot's error grows further (343.0 vs R 341.9);
            // compare on the log scale there.
            let big = (6..=8).contains(&i)
                && want[i] > 100.0
                && (got[i].ln() - want[i].ln()).abs() < 5e-3;
            if !close(got[i], want[i], rel, abs) && !big {
                bad.push(format!("{strata:?}: {} rust={} r={}", NAMES[i], got[i], want[i]));
            }
        }
    }
    assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}

/// The exact estimate solves E[Σa | OR] = observed Σa to full precision.
#[test]
fn cmle_is_a_root() {
    let strata = [TwoByTwo::new(10.0, 20.0, 5.0, 40.0), TwoByTwo::new(15.0, 10.0, 10.0, 30.0)];
    let e = analyze(&strata, 0.95).exact.unwrap();
    // Recompute E[Σa] at the CMLE by brute force over both strata.
    let w = |a: f64, b: f64, c: f64, d: f64, x: f64| {
        let ch = |n: f64, k: f64| {
            (0..k as u64).fold(1.0, |acc, i| acc * (n - i as f64) / (i as f64 + 1.0))
        };
        ch(a + b, x) * ch(c + d, a + c - x)
    };
    let (mut num, mut den) = (0.0, 0.0);
    for x1 in 0..=15 {
        for x2 in 0..=25 {
            let p = w(10.0, 20.0, 5.0, 40.0, x1 as f64)
                * w(15.0, 10.0, 10.0, 30.0, x2 as f64)
                * e.cmle.powi(x1 + x2);
            num += (x1 + x2) as f64 * p;
            den += p;
        }
    }
    assert!((num / den - 25.0).abs() < 1e-9, "E[Σa] = {}", num / den);
}
