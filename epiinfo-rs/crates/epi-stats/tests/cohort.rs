//! Compares two-proportion sample sizes (StatCalc "Cohort or cross-sectional")
//! with CDC's code on 508 inputs. `fixtures/cohort_oracle.csv` comes from
//! `oracle/StatCalcOracle -- cohort`.
//!
//! CDC's approximate z (`ANorm`) puts 37 of 4572 numbers one person per group
//! away from the exact answer, always at a rounding boundary (e.g. 71931 vs
//! 71930). The test allows exactly that: 1 per group, 2 in a total.

use epi_stats::sample_size::{p1_from_odds_ratio, TwoProportions};

#[test]
fn matches_cdc_cohort() {
    let text = include_str!("fixtures/cohort_oracle.csv");
    let mut diffs = Vec::new();
    let mut n = 0;
    for line in text.lines().skip(1) {
        let f: Vec<f64> = line.split(',').map(|x| x.parse().unwrap()).collect();
        let (alpha, power, ratio, p2, or, p1) = (f[0], f[1], f[2], f[3], f[4], f[5]);
        let p1 = if or != 0.0 { p1_from_odds_ratio(p2, or) } else { p1 };
        let s =
            TwoProportions { confidence: 1.0 - alpha, power: power / 100.0, ratio, p1, p2 }.sizes();
        let got = [
            s.kelsey.n1,
            s.kelsey.n2,
            s.kelsey.total,
            s.fleiss.n1,
            s.fleiss.n2,
            s.fleiss.total,
            s.fleiss_cc.n1,
            s.fleiss_cc.n2,
            s.fleiss_cc.total,
        ];
        for (i, g) in got.iter().enumerate() {
            n += 1;
            let want = f[6 + i] as u64;
            let allowed = if i % 3 == 2 { 2 } else { 1 };
            if g.abs_diff(want) > allowed {
                diffs.push(format!("{line}: col {i} rust={g} cdc={want}"));
            }
        }
    }
    assert_eq!(n, 508 * 9);
    if !diffs.is_empty() {
        panic!("{} of {n} differ:\n{}", diffs.len(), diffs.join("\n"));
    }
}
