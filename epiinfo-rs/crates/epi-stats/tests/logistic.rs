//! Logistic regression against R's glm(binomial) on 150 datasets
//! (1–4 predictors, 30–500 records).

use epi_stats::logistic::logistic;

#[test]
fn matches_r_glm() {
    let (mut bad, mut compared, mut separated) = (Vec::new(), 0, 0);
    for (n, line) in include_str!("fixtures/logistic_r.csv").lines().enumerate() {
        let f: Vec<&str> = line.split('|').collect();
        let recs: Vec<Vec<f64>> =
            f[0].split(';').map(|r| r.split(' ').map(|v| v.parse().unwrap()).collect()).collect();
        let y: Vec<f64> = recs.iter().map(|r| r[0]).collect();
        let x: Vec<Vec<f64>> = recs.iter().map(|r| r[1..].to_vec()).collect();
        let names: Vec<String> = (1..recs[0].len()).map(|j| format!("x{j}")).collect();
        let coefs: Vec<f64> = f[1].split(',').map(|v| v.parse().unwrap()).collect();
        let glob: Vec<f64> = f[2].split(',').map(|v| v.parse().unwrap()).collect();
        let fit = logistic(&y, &x, &names, 0.95).unwrap();
        // R warns "fitted probabilities 0 or 1": quasi-separation. Then the
        // estimates are not finite in truth; Rust must not claim a clean fit.
        let r_extreme = coefs.chunks(4).any(|c| c[0].abs() > 15.0);
        if r_extreme {
            separated += 1;
            assert!(
                !fit.converged || fit.terms.iter().any(|t| t.coef.abs() > 15.0),
                "line {n}: separation not flagged"
            );
            continue;
        }
        compared += 1;
        assert!(fit.converged, "line {n}: did not converge");
        // R gives estimate, SE, z, p per term (predictors then intercept)
        for (t, c) in fit.terms.iter().zip(coefs.chunks(4)) {
            for (name, got, want) in
                [("coef", t.coef, c[0]), ("se", t.se, c[1]), ("z", t.z, c[2]), ("p", t.p, c[3])]
            {
                if (got - want).abs() > 1e-7 * want.abs().max(1.0)
                    && !(name == "p" && (got - want).abs() < 1e-12)
                {
                    bad.push(format!("line {n} {} {name}: rust={got} r={want}", t.name));
                }
            }
        }
        let checks = [
            ("logLik", fit.log_likelihood, glob[0]),
            ("logLik null", fit.log_likelihood_null, glob[1]),
            ("LR", fit.likelihood_ratio.0, glob[2]),
            ("score", fit.score.0, glob[3]),
        ];
        for (name, got, want) in checks {
            if (got - want).abs() > 1e-7 * want.abs().max(1.0) {
                bad.push(format!("line {n} {name}: rust={got} r={want}"));
            }
        }
    }
    println!("{compared} fits compared, {separated} with separation");
    assert!(compared > 130);
    assert!(
        bad.is_empty(),
        "{} mismatches:\n{}",
        bad.len(),
        bad.iter().take(20).cloned().collect::<Vec<_>>().join("\n")
    );
}

#[test]
fn constant_outcome_and_collinear() {
    let x = vec![vec![1.0, 2.0], vec![0.0, 0.0], vec![1.0, 2.0], vec![0.0, 0.0]];
    let names = vec!["a".to_string(), "b".to_string()];
    assert!(logistic(&[1.0, 1.0, 1.0, 1.0], &x, &names, 0.95).is_err());
    // b = 2a: collinear
    assert_eq!(
        logistic(&[1.0, 0.0, 0.0, 1.0], &x, &names, 0.95).unwrap_err(),
        epi_stats::logistic::FitError::Singular
    );
}
