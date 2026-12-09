//! Kaplan–Meier tables, medians, log-rank and Wilcoxon (Gehan–Breslow)
//! against R survival::survfit / survdiff on 120 datasets with ties.

use epi_stats::survival::{compare, kaplan_meier};

fn num(s: &str) -> f64 {
    if s == "NA" {
        f64::NAN
    } else {
        s.parse().unwrap()
    }
}

fn close(got: f64, want: f64) -> bool {
    (want.is_nan() && got.is_nan()) || (got - want).abs() <= 1e-10 * want.abs().max(1.0)
}

#[test]
fn matches_r_survival() {
    let mut bad = Vec::new();
    for (n, line) in include_str!("fixtures/km_r.csv").lines().enumerate() {
        let f: Vec<&str> = line.split('|').collect();
        let recs: Vec<Vec<f64>> =
            f[0].split(';').map(|r| r.split(' ').map(num).collect()).collect();
        let groups = recs.iter().map(|r| r[2] as usize).max().unwrap() + 1;
        for part in f[1].split('/') {
            let v: Vec<f64> = part.split(',').map(num).collect();
            let g = v[0] as usize;
            let (t, e): (Vec<f64>, Vec<bool>) =
                recs.iter().filter(|r| r[2] as usize == g).map(|r| (r[0], r[1] == 1.0)).unzip();
            let km = kaplan_meier(&t, &e, 0.95);
            let want_med = v[1];
            let got_med = km.median.unwrap_or(f64::NAN);
            if !close(got_med, want_med) {
                bad.push(format!("line {n} group {g} median: rust={got_med} r={want_med}"));
            }
            let rows: Vec<&[f64]> = v[2..].chunks(8).collect();
            if rows.len() != km.rows.len() {
                bad.push(format!("line {n} group {g}: {} rows, R {}", km.rows.len(), rows.len()));
                continue;
            }
            for (r, w) in km.rows.iter().zip(rows) {
                let got =
                    [r.time, r.at_risk, r.failures, r.censored, r.survival, r.se, r.lower, r.upper];
                for (k, name) in
                    ["time", "at risk", "failures", "censored", "survival", "se", "lower", "upper"]
                        .iter()
                        .enumerate()
                {
                    if !close(got[k], w[k]) {
                        bad.push(format!(
                            "line {n} group {g} t={} {name}: rust={} r={}",
                            w[0], got[k], w[k]
                        ));
                    }
                }
            }
        }
        let tests: Vec<f64> = f[2].split(',').map(num).collect();
        let t: Vec<f64> = recs.iter().map(|r| r[0]).collect();
        let e: Vec<bool> = recs.iter().map(|r| r[1] == 1.0).collect();
        let grp: Vec<usize> = recs.iter().map(|r| r[2] as usize).collect();
        // R drops groups absent from the data; all groups appear here
        match compare(&t, &e, &grp, groups) {
            None => assert!(tests[0].is_nan(), "line {n}: expected tests"),
            Some((lr, wil)) => {
                if !close(lr.statistic, tests[0]) {
                    bad.push(format!("line {n} log-rank: rust={} r={}", lr.statistic, tests[0]));
                }
                if !close(wil.statistic, tests[1]) {
                    bad.push(format!("line {n} wilcoxon: rust={} r={}", wil.statistic, tests[1]));
                }
            }
        }
    }
    assert!(
        bad.is_empty(),
        "{} mismatches:\n{}",
        bad.len(),
        bad.iter().take(20).cloned().collect::<Vec<_>>().join("\n")
    );
}
