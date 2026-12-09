use epi_stats::anthstat::{
    cdc::{self, CdcSeries::*},
    Sex,
};

#[test]
fn published_percentiles() {
    let mut max_z = 0f64;
    let mut max_pct = 0f64;
    let mut count = 0;
    for line in include_str!("anthstat/cdc2000.tsv").lines().skip(1) {
        let c: Vec<_> = line.split('\t').collect();
        let series = match c[0] {
            "wtageinf" => InfantWeight,
            "lenageinf" => Length,
            "hcageinf" => Head,
            "wtleninf" => WeightForLength,
            "wtage" => ChildWeight,
            "statage" => Stature,
            "bmiagerev" => Bmi,
            "wtstat" => WeightForStature,
            _ => panic!(),
        };
        let sex = if c[1] == "1" { Sex::Boy } else { Sex::Girl };
        let num = |i: usize| c[i].parse::<f64>().unwrap();
        let result = cdc::at(series, sex, num(2), num(3)).unwrap();
        max_z = max_z.max((result.z - num(4)).abs());
        max_pct = max_pct.max((result.percentile - num(5)).abs());
        count += 1;
    }
    println!("{count} published comparisons, max SD {max_z}, max percentile {max_pct}");
    assert!(max_z < 0.005 && max_pct < 0.005);
}

#[test]
fn worked_example() {
    let result = cdc::completed_month(InfantWeight, Sex::Boy, 9., 9.7).unwrap();
    assert_eq!((result.z * 1000.).round(), 207.);
    assert_eq!(result.percentile.round(), 58.);
}

#[test]
fn modified_z_cutoffs() {
    for line in include_str!("anthstat/cdc-flags.tsv").lines().skip(1) {
        let c: Vec<_> = line.split('\t').collect();
        let series = match c[0] {
            "wtageinf" => InfantWeight,
            "statage" => Stature,
            "bmiagerev" => Bmi,
            "hcageinf" => Head,
            "wtstat" => WeightForStature,
            _ => panic!(),
        };
        let score =
            cdc::at(series, Sex::Boy, c[2].parse().unwrap(), c[3].parse().unwrap()).unwrap();
        assert_eq!(score.flagged, c[4] == "1", "{line}");
    }
}
