//! Matched pairs against R (mcnemar.test, binom.test) — the tight check —
//! and against CDC's pmccTable (`oracle/StatCalcOracle -- matched`) for the
//! parts CDC gets right. 312 inputs.

use epi_stats::matched::MatchedPairs;

fn rows(text: &str) -> Vec<Vec<f64>> {
    text.lines()
        .skip(1)
        .map(|l| {
            l.split(',')
                .map(|v| match v.trim() {
                    "Inf" | "∞" => f64::INFINITY,
                    "NaN" => f64::NAN,
                    v => v.parse().unwrap(),
                })
                .collect()
        })
        .collect()
}

fn close(a: f64, b: f64, rel: f64) -> bool {
    if a.is_infinite() || b.is_infinite() {
        return a == b;
    }
    (a - b).abs() <= (rel * b.abs()).max(1e-300)
}

#[test]
fn matches_r_matched() {
    let mut bad = Vec::new();
    for r in rows(include_str!("fixtures/matched_r.csv")) {
        let m = MatchedPairs { x: r[0] as u64, y: r[1] as u64 }.analyze().unwrap();
        let checks = [
            ("McNemar", m.mcnemar, r[2]),
            ("McNemar p", m.mcnemar_p, r[3]),
            ("McNemar CC", m.mcnemar_corrected, r[4]),
            ("McNemar CC p", m.mcnemar_corrected_p, r[5]),
            ("exact 2-tailed p", m.exact_p_two_tailed, r[6]),
            ("exact lower", m.exact.0, r[7]),
            ("exact upper", m.exact.1, r[8]),
        ];
        for (name, g, w) in checks {
            if !close(g, w, 1e-9) {
                bad.push(format!("{},{}: {name} rust={g} r={w}", r[0], r[1]));
            }
        }
    }
    assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn matches_cdc_where_cdc_is_right() {
    let mut bad = Vec::new();
    let mut compared = 0;
    for r in rows(include_str!("fixtures/matched_oracle.csv")) {
        let (x, y) = (r[0] as u64, r[1] as u64);
        let m = MatchedPairs { x, y }.analyze().unwrap();
        // One-tailed exact p: CDC floors away its 0.5 correction here, so all rows.
        if !close(m.exact_p_one_tailed, r[11], 1e-9) && !r[11].is_nan() {
            bad.push(format!("{x},{y}: one-tailed rust={} cdc={}", m.exact_p_one_tailed, r[11]));
        }
        // Two-tailed mid-p: CDC's twoFish value.
        if !close(m.mid_p_two_tailed, r[12], 1e-9) && !r[12].is_nan() {
            bad.push(format!(
                "{x},{y}: mid-p two-tailed rust={} cdc={}",
                m.mid_p_two_tailed, r[12]
            ));
        }
        if x == 0 || y == 0 {
            continue; // CDC adds 0.5 to both cells; Rust does not.
        }
        compared += 1;
        let (tl, tu) = m.taylor.unwrap();
        for (name, g, w, rel) in [
            ("OR", m.odds_ratio, r[2], 1e-12),
            ("Taylor lower", tl, r[3], 1e-12),
            ("Taylor upper", tu, r[4], 1e-12),
            ("McNemar", m.mcnemar, r[7], 1e-12),
            // CDC finds exact limits by stepping F by 0.0001: ~2e-3 relative,
            // and up to ~5e-5 absolute for limits near 0.
            ("exact lower", m.exact.0, r[5], 2e-3),
            ("exact upper", m.exact.1, r[6], 2e-3),
        ] {
            let loose = name.starts_with("exact") && (g - w).abs() < 5e-5;
            if !close(g, w, rel) && !loose {
                bad.push(format!("{x},{y}: {name} rust={g} cdc={w}"));
            }
        }
        // CDC's corrected McNemar is (|X−Y|−1)² even when X = Y; Rust clamps at 0 like R.
        if x != y && !close(m.mcnemar_corrected, r[9], 1e-12) {
            bad.push(format!("{x},{y}: McNemar CC rust={} cdc={}", m.mcnemar_corrected, r[9]));
        }
        // CDC's PValFromChiSq is off by up to ~1.2e-6 absolute.
        if (m.mcnemar_p - r[8]).abs() > 2e-6 {
            bad.push(format!("{x},{y}: McNemar p rust={} cdc={}", m.mcnemar_p, r[8]));
        }
    }
    assert!(compared > 280, "only {compared} rows compared");
    assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn both_p_values_30_vs_10() {
    let m = MatchedPairs { x: 30, y: 10 }.analyze().unwrap();
    // Exact two-tailed: R's binom.test.
    assert!((m.exact_p_two_tailed - 0.0022214337732293673).abs() < 1e-9);
    // Two-tailed mid-p: what Epi Info 7 reports.
    assert!((m.mid_p_two_tailed - 0.0014504910141113214).abs() < 1e-9);
    assert!((m.mid_p_one_tailed - 0.0007252455070556607).abs() < 1e-12);
}

#[test]
fn mid_p_symmetric_matches_cdc() {
    // CDC's pmccTable.twoFish loops k < X + Y, so for 5 vs 5 it leaves out
    // P(X = 10) and reports 1 - 0.5^10 rather than 1.
    let m = MatchedPairs { x: 5, y: 5 }.analyze().unwrap();
    assert!((m.mid_p_one_tailed - 0.5).abs() < 1e-12);
    assert!((m.mid_p_two_tailed - 0.9990234375).abs() < 1e-12);
}
