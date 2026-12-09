use epi_stats::anthstat::*;

#[test]
fn who2006_oracle() {
    let mut max = 0f64;
    let mut counts = [0; 2];
    for line in include_str!("anthstat/who2006.tsv").lines().skip(1) {
        let c: Vec<_> = line.split('\t').collect();
        let v = Visit {
            sex: match c[0] {
                "1" => Some(Sex::Boy),
                "2" => Some(Sex::Girl),
                _ => None,
            },
            age_days: c[1].parse().ok(),
            kg: c[2].parse().ok(),
            cm: c[3].parse().ok(),
            position: Some(if c[4] == "L" { Position::Recumbent } else { Position::Standing }),
            oedema: c[5] == "y",
            ..Default::default()
        };
        for (i, indicator) in
            [Indicator::WeightForAge, Indicator::HeightForAge, Indicator::WeightForSize]
                .into_iter()
                .enumerate()
        {
            let actual = who2006(v, indicator);
            let expected = c[6 + i * 2];
            if expected == "NA" {
                assert!(
                    actual.is_err() && !matches!(actual, Err(Missing::Table)),
                    "{line}: {actual:?}"
                );
                counts[1] += 1;
            } else {
                let s = actual.unwrap();
                let d = (s.z - expected.parse::<f64>().unwrap()).abs();
                max = max.max(d);
                assert!(d <= 0.0050000001, "{line}: {s:?}");
                assert_eq!(s.flagged, c[7 + i * 2] == "1", "{line}");
                counts[0] += 1;
            }
        }
    }
    println!("{counts:?} scored/missing; max difference {max}");
}

#[test]
fn who2006_lms_oracle() {
    let mut maxima = [0f64; 3];
    let mut scored = 0;
    let mut missing = 0;
    for line in include_str!("anthstat/who2006-lms.tsv").lines().skip(1) {
        let c: Vec<_> = line.split('\t').collect();
        let v = Visit {
            sex: Some(if c[0] == "1" { Sex::Boy } else { Sex::Girl }),
            age_days: c[1].parse().ok(),
            cm: c[2].parse().ok(),
            position: match c[3] {
                "L" => Some(Position::Recumbent),
                "H" => Some(Position::Standing),
                _ => None,
            },
            oedema: c[4] == "y",
            kg: c[5].parse().ok(),
            head_cm: c[6].parse().ok(),
            arm_cm: c[7].parse().ok(),
            triceps_mm: c[8].parse().ok(),
            subscapular_mm: c[9].parse().ok(),
        };
        use Indicator::*;
        let indicator = match c[10] {
            "wei" => WeightForAge,
            "len" => HeightForAge,
            "wfl" => WeightForSize,
            "bmi" => BmiForAge,
            "hc" => HeadForAge,
            "ac" => ArmForAge,
            "ts" => TricepsForAge,
            "ss" => SubscapularForAge,
            _ => panic!(),
        };
        let result = who2006(v, indicator);
        if c[11] == "NA" {
            assert!(
                matches!(result, Err(Missing::Oedema | Missing::OutsideReference)),
                "{line}: {result:?}"
            );
            missing += 1;
        } else {
            let score = result.unwrap();
            assert_eq!(score.flagged, c[12] == "1", "{line}");
            for (i, (actual, col, tolerance)) in
                [(score.z, 11, 0.0050000001), (score.z, 13, 1e-8), (score.percentile, 14, 0.005)]
                    .into_iter()
                    .enumerate()
            {
                let diff = (actual - c[col].parse::<f64>().unwrap()).abs();
                assert!(diff <= tolerance, "{line}: {score:?} diff {diff}");
                maxima[i] = maxima[i].max(diff);
            }
            scored += 1;
        }
    }
    println!("{scored} scored, {missing} missing, max differences {maxima:?}");
}

#[test]
fn standing_before_nine_months() {
    let row = include_str!("anthstat/young-standing.tsv").lines().nth(1).unwrap();
    let c: Vec<_> = row.split('\t').collect();
    let visit = Visit {
        sex: Some(Sex::Boy),
        age_days: c[1].parse().ok(),
        kg: c[2].parse().ok(),
        cm: c[3].parse().ok(),
        position: Some(Position::Standing),
        ..Default::default()
    };
    for (indicator, expected) in
        [Indicator::HeightForAge, Indicator::WeightForSize, Indicator::BmiForAge]
            .into_iter()
            .zip(&c[7..])
    {
        let result = who2006(visit, indicator).unwrap();
        assert_eq!(result.adjusted_cm, c[5].parse().ok());
        assert!((result.z - expected.parse::<f64>().unwrap()).abs() <= 0.005);
    }
}
