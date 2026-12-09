use epi_stats::anthstat::{enter, Sex};
#[test]
fn csharp_grid() {
    let mut max = 0f64;
    let mut count = 0;
    for line in include_str!("anthstat/enter.tsv").lines().skip(1) {
        let c: Vec<_> = line.split('\t').collect();
        let n = |i: usize| c[i].parse::<f64>().unwrap();
        if c[0] == "CDC 2000" && c[1] == "WtLgth" {
            continue;
        }
        let z = enter::score(c[0], c[1], n(2), n(3), if n(4) == 1. { Sex::Boy } else { Sex::Girl })
            .unwrap()
            .unwrap();
        max = max.max((z - n(5)).abs());
        assert_eq!(enter::percentile(z), Some(n(6)), "{line}");
        count += 1;
    }
    println!("{count} C# comparisons, max SD {max}");
    assert!(max < 1e-8);
}

#[test]
fn saved_length_then_weight_matches_published_lms() {
    for line in include_str!("anthstat/cdc-wtlgth.tsv").lines().skip(1) {
        let c: Vec<_> = line.split('\t').collect();
        let n = |i: usize| c[i].parse::<f64>().unwrap();
        let z = enter::score(
            "CDC 2000",
            "WtLgth",
            n(1),
            n(2),
            if n(0) == 1. { Sex::Boy } else { Sex::Girl },
        )
        .unwrap()
        .unwrap();
        assert!((z - n(3)).abs() < 1e-8);
        assert_eq!(enter::percentile(z), Some(n(4)));
    }
}
