//! Complex-sample estimates against R's survey package (Taylor
//! linearization, PSUs within strata, lonely PSUs = "certainty") on 119
//! stratified cluster samples: percents, means, a domain, a difference of
//! means, and 2 x 2 risk ratio, odds ratio and risk difference.

use epi_stats::survey::{freq, mean, mean_difference, two_by_two, Design};

fn close(got: f64, want: f64) -> bool {
    (got - want).abs() <= 1e-9 * want.abs().max(1.0)
}

#[test]
fn matches_r_survey() {
    let mut bad = Vec::new();
    for (n, line) in include_str!("fixtures/survey_r.csv").lines().enumerate() {
        let f: Vec<&str> = line.split('|').collect();
        let recs: Vec<Vec<f64>> =
            f[0].split(';').map(|r| r.split(' ').map(|v| v.parse().unwrap()).collect()).collect();
        let r: Vec<f64> = f[1].split(',').map(|v| v.parse().unwrap()).collect();
        let stratum: Vec<usize> = recs.iter().map(|x| x[0] as usize).collect();
        let psu: Vec<usize> = recs.iter().map(|x| x[1] as usize).collect();
        let weight: Vec<f64> = recs.iter().map(|x| x[2]).collect();
        let d = Design { weight: &weight, stratum: &stratum, psu: &psu };
        let mut check = |what: &str, got: f64, want: f64| {
            if !close(got, want) {
                bad.push(format!("line {n} {what}: rust={got} r={want}"));
            }
        };
        check("df", d.df() as f64, r[0]);
        let cat: Vec<Option<usize>> = recs.iter().map(|x| Some(x[3] as usize)).collect();
        let all = vec![true; recs.len()];
        let dom1: Vec<bool> = recs.iter().map(|x| x[7] == 1.0).collect();
        let dom0: Vec<bool> = recs.iter().map(|x| x[7] == 0.0).collect();
        for (k, row) in freq(&cat, 3, &all, &d, 0.95).iter().enumerate() {
            check(&format!("pct {k}"), row.percent.value / 100.0, r[1 + k]);
            check(&format!("pct se {k}"), row.percent.se / 100.0, r[4 + k]);
        }
        for (k, row) in freq(&cat, 3, &dom1, &d, 0.95).iter().enumerate() {
            check(&format!("domain pct {k}"), row.percent.value / 100.0, r[7 + k]);
            check(&format!("domain pct se {k}"), row.percent.se / 100.0, r[10 + k]);
        }
        let y: Vec<f64> = recs.iter().map(|x| x[6]).collect();
        let m = mean(&y, &all, &d, 0.95).unwrap();
        check("mean", m.value, r[13]);
        check("mean se", m.se, r[14]);
        let m1 = mean(&y, &dom1, &d, 0.95).unwrap();
        check("domain mean", m1.value, r[15]);
        check("domain mean se", m1.se, r[16]);
        let diff = mean_difference(&y, &dom1, &dom0, &d, 0.95).unwrap();
        check("difference", diff.value, r[17]);
        check("difference se", diff.se, r[18]);
        let exposed: Vec<Option<bool>> = recs.iter().map(|x| Some(x[4] == 1.0)).collect();
        let ill: Vec<Option<bool>> = recs.iter().map(|x| Some(x[5] == 1.0)).collect();
        let t = two_by_two(&exposed, &ill, &d, 0.95);
        if let Some(rr) = t.risk_ratio {
            check("RR", rr.value, r[19]);
            check("se log RR", rr.se / rr.value, r[20]);
        }
        if let Some(or) = t.odds_ratio {
            check("OR", or.value, r[21]);
            check("se log OR", or.se / or.value, r[22]);
        }
        if let Some(rd) = t.risk_difference {
            check("RD", rd.value / 100.0, r[23]);
            check("RD se", rd.se / 100.0, r[24]);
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
fn limits_use_t_with_psus_minus_strata() {
    // 2 strata x 3 PSUs: df 4, t(0.975, 4) = 2.776
    let stratum = [0, 0, 0, 1, 1, 1];
    let psu = [0, 1, 2, 0, 1, 2];
    let weight = [1.0; 6];
    let d = Design { weight: &weight, stratum: &stratum, psu: &psu };
    assert_eq!(d.df(), 4);
    assert!((d.multiplier(0.95) - 2.7764451).abs() < 1e-6);
    // a single PSU: 1.96, as Epi Info
    let one = Design { weight: &weight[..2], stratum: &[0, 0], psu: &[0, 0] };
    assert_eq!(one.multiplier(0.95), 1.96);
}
