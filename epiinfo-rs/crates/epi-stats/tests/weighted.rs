//! Frequency weights against R on 60 datasets: glm(binomial, weights=),
//! coxph(weights=, ties="breslow") with fractional weights, and lm on the
//! records repeated by whole-number weights (with the one-predictor
//! Pearson and Spearman correlations).

use epi_stats::linear::linear_weighted;
use epi_stats::logistic::logistic_weighted;
use epi_stats::survival::cox_weighted;

fn close(got: f64, want: f64) -> bool {
    (got - want).abs() <= 1e-7 * want.abs().max(1.0)
}

#[test]
fn matches_r_weighted_models() {
    let mut bad = Vec::new();
    for (n, line) in include_str!("fixtures/weighted_r.csv").lines().enumerate() {
        let f: Vec<&str> = line.split('|').collect();
        let recs: Vec<Vec<f64>> =
            f[0].split(';').map(|r| r.split(' ').map(|v| v.parse().unwrap()).collect()).collect();
        let r: Vec<f64> = f[1].split(',').map(|v| v.parse().unwrap()).collect();
        let col = |j: usize| -> Vec<f64> { recs.iter().map(|x| x[j]).collect() };
        let (w, wi, y, yc, t) = (col(0), col(1), col(2), col(3), col(4));
        let ev: Vec<bool> = recs.iter().map(|x| x[5] == 1.0).collect();
        let x: Vec<Vec<f64>> = recs.iter().map(|x| vec![x[6], x[7]]).collect();
        let names = vec!["x1".to_string(), "x2".to_string()];
        let mut check = |what: String, got: f64, want: f64| {
            if !close(got, want) {
                bad.push(format!("line {n} {what}: rust={got} r={want}"));
            }
        };
        let g = logistic_weighted(&y, &x, Some(&w), &names, 0.95).unwrap();
        // separation: R's estimates run off to "infinity" too; not compared
        let separated = r[..3].iter().any(|c| c.abs() > 15.0);
        assert!(
            !separated || !g.converged || g.terms.iter().any(|t| t.coef.abs() > 15.0),
            "line {n}: separation not flagged"
        );
        for (j, tm) in g.terms.iter().enumerate().filter(|_| !separated) {
            check(format!("glm coef {j}"), tm.coef, r[j]);
            check(format!("glm se {j}"), tm.se, r[3 + j]);
        }
        let c = cox_weighted(&t, &ev, &x, Some(&w), &names, None, 0.95).unwrap();
        for (j, tm) in c.terms.iter().enumerate() {
            check(format!("cox coef {j}"), tm.coef, r[6 + j]);
            check(format!("cox se {j}"), tm.se, r[8 + j]);
        }
        check("cox loglik".into(), c.log_likelihood, r[10]);
        let l = linear_weighted(&yc, &x, Some(&wi), &names, 0.95).unwrap();
        for (j, tm) in l.terms.iter().enumerate() {
            check(format!("lm coef {j}"), tm.coef, r[11 + j]);
            check(format!("lm se {j}"), tm.se, r[14 + j]);
        }
        check("lm r2".into(), l.r_squared, r[17]);
        let x2: Vec<Vec<f64>> = recs.iter().map(|x| vec![x[7]]).collect();
        let one = linear_weighted(&yc, &x2, Some(&wi), &names[1..], 0.95).unwrap();
        check("pearson".into(), one.pearson.unwrap().r, r[18]);
        check("spearman".into(), one.spearman.unwrap().r, r[19]);
    }
    assert!(
        bad.is_empty(),
        "{} mismatches:\n{}",
        bad.len(),
        bad.iter().take(20).cloned().collect::<Vec<_>>().join("\n")
    );
}

/// Whole-number weights equal repeating the records.
#[test]
fn weights_equal_repeated_records() {
    let y = [1.0, 0.0, 1.0, 0.0, 1.0, 0.0];
    let x: Vec<Vec<f64>> = [1.0, 1.0, 0.0, 0.0, 2.0, 2.0].iter().map(|v| vec![*v]).collect();
    let w = [2.0, 1.0, 1.0, 3.0, 1.0, 2.0];
    let names = vec!["x".to_string()];
    let a = logistic_weighted(&y, &x, Some(&w), &names, 0.95).unwrap();
    let (mut ye, mut xe) = (Vec::new(), Vec::new());
    for i in 0..6 {
        for _ in 0..w[i] as usize {
            ye.push(y[i]);
            xe.push(x[i].clone());
        }
    }
    let b = epi_stats::logistic::logistic(&ye, &xe, &names, 0.95).unwrap();
    for (p, q) in a.terms.iter().zip(&b.terms) {
        assert!((p.coef - q.coef).abs() < 1e-9 && (p.se - q.se).abs() < 1e-9);
    }
    assert!((a.likelihood_ratio.0 - b.likelihood_ratio.0).abs() < 1e-9);
}
