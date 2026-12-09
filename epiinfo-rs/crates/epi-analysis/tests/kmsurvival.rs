//! KMSURVIVAL on data: Gehan's 6-MP leukaemia trial (CDC sample LEUKEM2),
//! failure = CENSORED 0, or a Yes/No status; checked against R survival.

use epi_analysis::kmsurvival;
use std::path::PathBuf;

fn fixture() -> epi_data::Dataset {
    epi_data::open(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/km_data.csv"), None)
        .unwrap()
}

#[test]
fn fixture_by_treatment() {
    let d = fixture();
    let r = kmsurvival(&d, "SURVTIME", Some("TREATMENT"), "CENSORED", "0", 0.95).unwrap();
    assert_eq!(r.missing, 1);
    let labels: Vec<&str> = r.groups.iter().map(|(l, _)| l.as_str()).collect();
    assert_eq!(labels, ["6-MP", "Placebo"]);
    assert_eq!(
        (r.groups[0].1.n, r.groups[0].1.failures, r.groups[0].1.median),
        (20.0, 8.0, Some(23.0))
    );
    assert_eq!(
        (r.groups[1].1.n, r.groups[1].1.failures, r.groups[1].1.median),
        (21.0, 21.0, Some(8.0))
    );
    let (lr, _) = r.tests.unwrap();
    assert!((lr.statistic - 18.1127241315637).abs() < 1e-9, "{}", lr.statistic);
    // the same with the Yes/No status: failure = (+)
    let y = kmsurvival(&d, "SURVTIME", Some("TREATMENT"), "RELAPSE", "(+)", 0.95).unwrap();
    assert_eq!(y.tests, r.tests);
    let y = kmsurvival(&d, "SURVTIME", Some("TREATMENT"), "RELAPSE", "Yes", 0.95).unwrap();
    assert_eq!(y.tests, r.tests);
}

#[test]
fn errors() {
    let d = fixture();
    let e = kmsurvival(&d, "SURVTIME", None, "CENSORED", "7", 0.95).unwrap_err();
    assert!(e.to_string().contains("no failures"), "{e}");
    assert!(kmsurvival(&d, "TREATMENT", None, "CENSORED", "0", 0.95).is_err());
    let one = kmsurvival(&d, "SURVTIME", None, "CENSORED", "0", 0.95).unwrap();
    assert!(one.tests.is_none());
}

/// The CDC sample itself: all 42 patients; log-rank 16.79 (Gehan's classic).
#[test]
fn leukem2_sample() {
    let Some(dir) = std::env::var_os("EPI_SAMPLES").map(PathBuf::from) else { return };
    let d = epi_data::open(&dir.join("Sample/Sample.mdb"), Some("LEUKEM2")).unwrap();
    let r = kmsurvival(&d, "SURVTIME", Some("TREATMENT"), "CENSORED", "0", 0.95).unwrap();
    let (lr, wil) = r.tests.unwrap();
    assert!((lr.statistic - 16.79294).abs() < 1e-4, "{}", lr.statistic);
    assert!((wil.statistic - 13.45793).abs() < 1e-4, "{}", wil.statistic);
    assert_eq!(r.groups[0].1.median, Some(23.0));
}
