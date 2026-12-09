//! MEANS against R on 300 datasets (1–5 groups, with and without ties):
//! descriptives incl. type-2 percentiles (Epi Info's rule), aov F,
//! bartlett.test, kruskal.test, t.test pooled and Welch.

use epi_stats::means::{compare, describe};

fn num(s: &str) -> f64 {
    match s {
        "NA" | "NaN" => f64::NAN,
        "Inf" => f64::INFINITY,
        v => v.parse().unwrap(),
    }
}

fn close(a: f64, b: f64, rel: f64) -> bool {
    (a.is_nan() && b.is_nan())
        || a == b
        || (a - b).abs() <= rel * b.abs().max(1e-300)
        || (a - b).abs() < 1e-12
}

#[test]
fn matches_r() {
    let mut bad = Vec::new();
    let mut n = 0;
    for line in include_str!("fixtures/means_r.csv").lines().skip(1) {
        let f: Vec<&str> = line.split('|').collect();
        let groups: Vec<Vec<f64>> =
            f[0].split(';').map(|g| g.split(' ').map(num).collect()).collect();
        n += 1;
        // obs, total, mean, var, sd, min, p25, median, p75, max
        for (g, want) in groups.iter().zip(f[1].split(';')) {
            let w: Vec<f64> = want.split(',').map(num).collect();
            let d = describe(g).unwrap();
            let got = [
                d.obs, d.total, d.mean, d.variance, d.std_dev, d.min, d.p25, d.median, d.p75, d.max,
            ];
            for (i, (a, b)) in got.iter().zip(&w).enumerate() {
                if !close(*a, *b, 1e-9) {
                    bad.push(format!("{}: desc[{i}] rust={a} r={b}", f[0]));
                }
            }
        }
        if groups.len() < 2 {
            continue;
        }
        let t = compare(&groups).unwrap();
        let w: Vec<f64> = f[2].split(',').map(num).collect();
        let got = [
            t.anova.f,
            t.anova.p,
            t.anova.ss_between,
            t.anova.ss_within,
            t.bartlett.statistic,
            t.bartlett.p,
            t.kruskal_wallis.statistic,
            t.kruskal_wallis.p,
        ];
        let names = ["F", "F p", "SS between", "SS within", "Bartlett", "Bartlett p", "KW", "KW p"];
        for i in 0..8 {
            if !close(got[i], w[i], 1e-8) {
                bad.push(format!("{}: {} rust={} r={}", f[0], names[i], got[i], w[i]));
            }
        }
        if let Some((p, u)) = t.t_tests {
            // R reports group 1 − group 2, as here.
            let got = [p.t, p.df, p.p, p.lower, p.upper, u.t, u.df, u.p, u.lower, u.upper];
            for i in 0..10 {
                if !close(got[i], w[8 + i], 1e-8) {
                    bad.push(format!("{}: t[{i}] rust={} r={}", f[0], got[i], w[8 + i]));
                }
            }
        }
    }
    assert_eq!(n, 300);
    assert!(
        bad.is_empty(),
        "{} mismatches:\n{}",
        bad.len(),
        bad.iter().take(30).cloned().collect::<Vec<_>>().join("\n")
    );
}

#[test]
fn mode_is_smallest_most_frequent() {
    assert_eq!(describe(&[3.0, 1.0, 3.0, 1.0, 2.0]).unwrap().mode, 1.0);
    assert_eq!(describe(&[5.0, 7.0, 7.0]).unwrap().mode, 7.0);
}
