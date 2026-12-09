//! Conditional logistic regression against R's survival::clogit (exact
//! likelihood) on 120 matched datasets: 1:1, 1:M and M:N matching.

use epi_stats::logistic::conditional_logistic;

#[test]
fn matches_r_clogit() {
    let (mut bad, mut compared) = (Vec::new(), 0);
    for (n, line) in include_str!("fixtures/clogit_r.csv").lines().enumerate() {
        let f: Vec<&str> = line.split('|').collect();
        let recs: Vec<Vec<f64>> =
            f[0].split(';').map(|r| r.split(' ').map(|v| v.parse().unwrap()).collect()).collect();
        let y: Vec<f64> = recs.iter().map(|r| r[0]).collect();
        let set: Vec<usize> = recs.iter().map(|r| r[1] as usize).collect();
        let x: Vec<Vec<f64>> = recs.iter().map(|r| r[2..].to_vec()).collect();
        let names: Vec<String> = (1..recs[0].len() - 1).map(|j| format!("x{j}")).collect();
        let coefs: Vec<f64> = f[1].split(',').map(|v| v.parse().unwrap()).collect();
        let glob: Vec<f64> = f[2].split(',').map(|v| v.parse().unwrap()).collect();
        let fit = conditional_logistic(&y, &x, &set, &names, 0.95).unwrap();
        if coefs.chunks(4).any(|c| c[0].abs() > 10.0) {
            continue; // separation: R's estimates are not finite either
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

/// One case per set: the likelihood reduces to Epi Info's formula
/// exp(x_case·b) / Σ exp(x_i·b); a 1:1 design with one binary exposure
/// gives the matched-pair odds ratio, discordant pairs 12/4 = 3.
#[test]
fn one_to_one_binary_is_discordant_ratio() {
    let (mut y, mut x, mut set) = (Vec::new(), Vec::new(), Vec::new());
    let mut s = 0;
    // (case exposed, control exposed, number of pairs)
    for (ce, ke, count) in [(1.0, 0.0, 12), (0.0, 1.0, 4), (1.0, 1.0, 9), (0.0, 0.0, 20)] {
        for _ in 0..count {
            s += 1;
            y.extend([1.0, 0.0]);
            x.extend([vec![ce], vec![ke]]);
            set.extend([s, s]);
        }
    }
    let fit = conditional_logistic(&y, &x, &set, &["E".into()], 0.95).unwrap();
    assert!((fit.terms[0].odds_ratio - 3.0).abs() < 1e-9);
    assert_eq!(fit.n, 90); // all 45 pairs have a case and a control
}
