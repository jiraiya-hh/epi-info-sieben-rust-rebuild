use epi_stats::anthstat::*;
#[test]
fn published_range_and_oracle() {
    let mut max = 0f64;
    let mut counts = [0; 3];
    for line in include_str!("anthstat/who2007.tsv").lines().skip(1) {
        let c: Vec<_> = line.split('\t').collect();
        let n = |i: usize| c[i].parse::<f64>().unwrap();
        let sex = if c[0] == "1" { Sex::Boy } else { Sex::Girl };
        let age = n(1);
        for (i, (indicator, x)) in [
            (Indicator::HeightForAge, n(2)),
            (Indicator::WeightForAge, n(3)),
            (Indicator::BmiForAge, n(3) / (n(2) / 100.).powi(2)),
        ]
        .into_iter()
        .enumerate()
        {
            let s = who2007(sex, age, indicator, x, c[4] == "y");
            if age < 61. {
                assert!(matches!(s, Err(Missing::UseWho2006)));
                counts[2] += 1;
            } else if c[5 + i * 2] == "NA" {
                assert!(matches!(s, Err(Missing::Oedema | Missing::OutsideReference)));
                counts[1] += 1;
            } else {
                let s = s.unwrap();
                max = max.max((s.z - n(5 + i * 2)).abs());
                assert_eq!(s.flagged, c[6 + i * 2] == "1");
                counts[0] += 1;
            }
        }
    }
    println!("{counts:?} scored/missing/below 61 months. Max difference {max}");
    assert!(max <= 0.005);
}

#[test]
fn published_under_five_fallback() {
    for line in include_str!("anthstat/who2006-last-month.tsv").lines().skip(1) {
        let c: Vec<_> = line.split('\t').collect();
        let v = Visit {
            sex: Some(if c[0] == "boys" { Sex::Boy } else { Sex::Girl }),
            age_days: c[1].parse().ok(),
            kg: c[2].parse().ok(),
            ..Default::default()
        };
        let result = who2006_published(v, Indicator::WeightForAge).unwrap();
        assert!(result.z.abs() < 1e-8 && (result.percentile - 50.).abs() < 0.005);
    }
}
