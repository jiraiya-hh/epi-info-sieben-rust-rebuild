//! Cox regression (Breslow ties) against R survival::coxph on 120 datasets,
//! a third stratified.

use epi_stats::survival::cox;

#[test]
fn matches_r_coxph() {
    let (mut bad, mut compared) = (Vec::new(), 0);
    for (n, line) in include_str!("fixtures/cox_r.csv").lines().enumerate() {
        let f: Vec<&str> = line.split('|').collect();
        let recs: Vec<Vec<f64>> =
            f[0].split(';').map(|r| r.split(' ').map(|v| v.parse().unwrap()).collect()).collect();
        let time: Vec<f64> = recs.iter().map(|r| r[0]).collect();
        let event: Vec<bool> = recs.iter().map(|r| r[1] == 1.0).collect();
        let strata: Vec<usize> = recs.iter().map(|r| r[2] as usize).collect();
        let x: Vec<Vec<f64>> = recs.iter().map(|r| r[3..].to_vec()).collect();
        let names: Vec<String> = (1..recs[0].len() - 2).map(|j| format!("x{j}")).collect();
        let coefs: Vec<f64> = f[1].split(',').map(|v| v.parse().unwrap()).collect();
        let glob: Vec<f64> = f[2].split(',').map(|v| v.parse().unwrap()).collect();
        let stratified = strata.iter().any(|&s| s != strata[0]);
        let fit = cox(&time, &event, &x, &names, stratified.then_some(&strata[..]), 0.95).unwrap();
        if coefs.chunks(4).any(|c| c[0].abs() > 8.0) {
            assert!(
                !fit.converged || fit.terms.iter().any(|t| t.coef.abs() > 8.0),
                "line {n}: infinite coefficient not flagged"
            );
            continue;
        }
        compared += 1;
        assert!(fit.converged, "line {n}: did not converge");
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
        for (name, got, want) in [
            ("logLik", fit.log_likelihood, glob[0]),
            ("logLik null", fit.log_likelihood_null, glob[1]),
            ("LR", fit.likelihood_ratio.0, glob[2]),
            ("score", fit.score.0, glob[3]),
        ] {
            if (got - want).abs() > 1e-7 * want.abs().max(1.0) {
                bad.push(format!("line {n} {name}: rust={got} r={want}"));
            }
        }
    }
    println!("{compared} fits compared");
    assert!(compared > 100);
    assert!(
        bad.is_empty(),
        "{} mismatches:\n{}",
        bad.len(),
        bad.iter().take(20).cloned().collect::<Vec<_>>().join("\n")
    );
}
