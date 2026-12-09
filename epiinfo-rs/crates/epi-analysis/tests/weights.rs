//! WEIGHTVAR without PSUVAR: frequency weights. A summary table of counts,
//! weighted, must give exactly what the record-level data give.

use std::path::PathBuf;

fn run(src: &str) -> Result<String, String> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut s = epi_analysis::program::Session::new(dir);
    let p = epi_analysis::program::parse(src).map_err(|e| e.to_string())?;
    s.run(&p).map_err(|e| e.to_string())?;
    Ok(s.output)
}

/// Oswego's VANILLA x ILL as four rows of counts: 43 / 11 / 3 / 18, as the
/// 75 records give (RR 5.5741, OR 23.4545); a zero count drops its row.
#[test]
fn counts_table_equals_records() {
    let out = run("READ {oswego_counts.csv}\nTABLES VANILLA ILL WEIGHTVAR=COUNT\n").unwrap();
    assert!(out.contains("5 rows counted as 75 records"), "{out}");
    assert!(out.contains("23.4545") && out.contains("5.5741"), "{out}");
    let d = epi_data::open(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/oswego_counts.csv"),
        None,
    )
    .unwrap();
    let w = epi_analysis::weights::expand(&d, "COUNT").unwrap();
    assert_eq!(w.rows(), 75);
    let t = epi_analysis::crosstab(&w, "VANILLA", "ILL", None).unwrap();
    assert_eq!(t.counts, vec![vec![43, 11], vec![3, 18]]);
}

#[test]
fn freq_and_means_weighted() {
    let out = run(
        "READ {oswego_counts.csv}\nFREQ ILL WEIGHTVAR=COUNT\nMEANS AGEMID ILL WEIGHTVAR=COUNT\n",
    )
    .unwrap();
    // ILL: 46 Yes, 29 No; mean AGEMID among the ill = (43*30 + 3*20)/46
    assert!(out.contains("46") && out.contains("61.33%"), "{out}");
    assert!(out.contains(&format!("{:.4}", (43.0 * 30.0 + 3.0 * 20.0) / 46.0)), "{out}");
}

#[test]
fn bad_weights_are_explained() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/oswego_counts.csv");
    let mut d = epi_data::open(&dir, None).unwrap();
    d.set_column(epi_data::Column::new(
        "W",
        epi_data::ColumnData::Number(vec![Some(1.5), Some(1.0), Some(1.0), Some(1.0), Some(1.0)]),
    ));
    let e = epi_analysis::weights::expand(&d, "W").unwrap_err().to_string();
    assert!(e.contains("whole numbers") && e.contains("PSUVAR"), "{e}");
    d.set_column(epi_data::Column::new(
        "W",
        epi_data::ColumnData::Number(vec![Some(-1.0), None, None, None, None]),
    ));
    assert!(epi_analysis::weights::expand(&d, "W").unwrap_err().to_string().contains("negative"));
    d.set_column(epi_data::Column::new(
        "W",
        epi_data::ColumnData::Number(vec![Some(3e6), None, None, None, None]),
    ));
    assert!(epi_analysis::weights::expand(&d, "W").unwrap_err().to_string().contains("too many"));
    assert!(run("READ {oswego_counts.csv}\nFREQ ILL WEIGHTVAR=VANILLA\n")
        .unwrap_err()
        .contains("must be a number"));
}

/// The models with WEIGHTVAR: Oswego's counts give the record-level odds
/// ratio for vanilla (23.4545 = 43·18 / 11·3) and the same fit as 75 rows.
#[test]
fn models_weighted() {
    let out = run("READ {oswego_counts.csv}\nLOGISTIC ILL = VANILLA WEIGHTVAR=COUNT\nREGRESS AGEMID = VANILLA WEIGHTVAR=COUNT\n").unwrap();
    assert!(out.contains("23.4545"), "{out}");
    assert!(out.contains("(WEIGHTVAR=COUNT: frequency weights)"), "{out}");
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/oswego_counts.csv");
    let d = epi_data::open(&dir, None).unwrap();
    let t = [epi_analysis::TermSpec::parse("VANILLA")];
    let w = epi_analysis::logistic_weighted(&d, "ILL", &t, Some("COUNT"), 0.95).unwrap();
    let e = epi_analysis::logistic(
        &epi_analysis::weights::expand(&d, "COUNT").unwrap(),
        "ILL",
        &t,
        0.95,
    )
    .unwrap();
    for (a, b) in w.fit.terms.iter().zip(&e.fit.terms) {
        assert!((a.coef - b.coef).abs() < 1e-9 && (a.se - b.se).abs() < 1e-9);
    }
    let r =
        run("READ {oswego_counts.csv}\nLOGISTIC ILL = VANILLA MATCHVAR=AGEMID WEIGHTVAR=COUNT\n")
            .unwrap_err();
    assert!(r.contains("MATCHVAR with WEIGHTVAR"), "{r}");
}
