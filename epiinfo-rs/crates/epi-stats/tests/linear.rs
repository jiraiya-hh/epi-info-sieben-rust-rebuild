//! Linear regression against R's lm() on 150 datasets (1–5 predictors,
//! 8–400 records; one-predictor sets also check Pearson and Spearman).

use epi_stats::linear::{linear, linear_fit, LinearError};

fn close(got: f64, want: f64) -> bool {
    (got - want).abs() <= 1e-8 * want.abs().max(1.0) || (want.is_nan() && got.is_nan())
}

#[test]
fn matches_r_lm() {
    let mut bad = Vec::new();
    for (n, line) in include_str!("fixtures/linear_r.csv").lines().enumerate() {
        let f: Vec<&str> = line.split('|').collect();
        let recs: Vec<Vec<f64>> =
            f[0].split(';').map(|r| r.split(' ').map(|v| v.parse().unwrap()).collect()).collect();
        let y: Vec<f64> = recs.iter().map(|r| r[0]).collect();
        let x: Vec<Vec<f64>> = recs.iter().map(|r| r[1..].to_vec()).collect();
        let names: Vec<String> = (1..recs[0].len()).map(|j| format!("x{j}")).collect();
        let want: Vec<f64> = f[1].split(',').map(|v| v.parse().unwrap()).collect();
        let g: Vec<f64> = f[2].split(',').map(|v| v.parse().unwrap()).collect();
        let fit = linear(&y, &x, &names, 0.95).unwrap();
        for (t, c) in fit.terms.iter().zip(want.chunks(6)) {
            for (name, got, w) in [
                ("coef", t.coef, c[0]),
                ("lower", t.lower, c[1]),
                ("upper", t.upper, c[2]),
                ("se", t.se, c[3]),
                ("F", t.f, c[4]),
                ("p", t.p, c[5]),
            ] {
                if !close(got, w) && !(name == "p" && (got - w).abs() < 1e-14) {
                    bad.push(format!("line {n} {} {name}: rust={got} r={w}", t.name));
                }
            }
        }
        let nan = |o: Option<epi_stats::linear::Correlation>| {
            o.map_or([f64::NAN; 3], |c| [c.r, c.t, c.p])
        };
        let [pr, pt, pp] = nan(fit.pearson);
        let [sr, st, sp] = nan(fit.spearman);
        let checks = [
            ("r2", fit.r_squared, g[0]),
            ("reg SS", fit.regression_ss, g[1]),
            ("F", fit.f, g[2]),
            ("F p", fit.f_p, g[3]),
            ("SSE", fit.residual_ss, g[4]),
            ("SST", fit.total_ss, g[5]),
            ("pearson", pr, g[6]),
            ("pearson t", pt, g[7]),
            ("pearson p", pp, g[8]),
            ("spearman", sr, g[9]),
            ("spearman t", st, g[10]),
            ("spearman p", sp, g[11]),
        ];
        for (name, got, w) in checks {
            if !close(got, w) && !(name.ends_with(" p") && (got - w).abs() < 1e-14) {
                bad.push(format!("line {n} {name}: rust={got} r={w}"));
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

#[test]
fn collinear_and_too_few() {
    let names = vec!["a".to_string(), "b".to_string()];
    let x = vec![vec![1.0, 2.0], vec![2.0, 4.0], vec![3.0, 6.0], vec![4.0, 8.0], vec![5.0, 10.0]];
    assert_eq!(
        linear(&[1.0, 3.0, 2.0, 5.0, 4.0], &x, &names, 0.95).unwrap_err(),
        LinearError::Singular
    );
    assert_eq!(
        linear(&[1.0, 3.0, 2.0], &x[..3], &names, 0.95).unwrap_err(),
        LinearError::TooFewRecords
    );
    // a constant predictor duplicates the intercept
    let c = vec![vec![1.0], vec![1.0], vec![1.0], vec![1.0]];
    assert_eq!(
        linear(&[1.0, 2.0, 3.0, 5.0], &c, &names[..1], 0.95).unwrap_err(),
        LinearError::Singular
    );
}

/// NOINTERCEPT against R's `lm(c(7, 8) ~ c(3, 4) - 1)`: coefficient 2.12,
/// SE 0.16, F 175.5625, and R-squared = 2809/2825 from the uncentred
/// total sum of squares 113 (residual df 1).
#[test]
fn no_intercept_matches_r() {
    let y = [7.0, 8.0];
    let x = vec![vec![3.0], vec![4.0]];
    let names = vec!["x1".to_string()];
    let fit = linear_fit(&y, &x, None, &names, 0.95, false).unwrap();
    assert_eq!(fit.terms.len(), 1);
    assert_eq!(fit.terms[0].name, "x1");
    let tcrit = 12.7062047361747; // qt(0.975, 1)
    let checks = [
        ("coef", fit.terms[0].coef, 2.12),
        ("se", fit.terms[0].se, 0.16),
        ("lower", fit.terms[0].lower, 2.12 - tcrit * 0.16),
        ("upper", fit.terms[0].upper, 2.12 + tcrit * 0.16),
        ("F", fit.terms[0].f, 175.5625),
        ("r2", fit.r_squared, 2809.0 / 2825.0),
        ("reg SS", fit.regression_ss, 112.36),
        ("SSE", fit.residual_ss, 0.64),
        ("SST", fit.total_ss, 113.0),
    ];
    for (name, got, want) in checks {
        assert!(close(got, want), "{name}: rust={got} r={want}");
    }
    assert_eq!((fit.regression_df, fit.residual_df, fit.total_df), (1.0, 1.0, 2.0));
    assert!(fit.pearson.is_none());
}
