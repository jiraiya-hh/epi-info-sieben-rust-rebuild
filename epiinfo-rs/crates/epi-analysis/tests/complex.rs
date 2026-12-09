//! Complex sample FREQ / TABLES / MEANS on CDC's samples, against R's
//! survey package: Smoke (strata, PSUs, sampling weights) and Epi10 (an EPI
//! vaccination-coverage cluster survey).

use epi_analysis::complex::{cs_freq, cs_means, cs_tables, SurveySpec};
use std::path::PathBuf;

fn close(got: f64, want: f64, what: &str) {
    assert!((got - want).abs() < 5e-7 * want.abs().max(1.0), "{what}: got {got}, R {want}");
}

fn sample(form: &str) -> Option<epi_data::Dataset> {
    let dir = PathBuf::from(std::env::var_os("EPI_SAMPLES")?);
    Some(epi_data::open(&dir.join("Sample/Sample.mdb"), Some(form)).unwrap())
}

#[test]
fn smoke_means_and_freq() {
    let Some(d) = sample("Smoke") else { return };
    let spec = SurveySpec {
        psu: "PSUID".into(),
        strata: Some("STRATA".into()),
        weight: Some("SAMPW".into()),
    };
    let m = cs_means(&d, "NUMCIGAR", Some("SEX"), &spec, 0.95).unwrap();
    assert_eq!(m.design.df, 222);
    close(m.rows[0].mean.value, 18.72233834, "mean sex 1");
    close(m.rows[0].mean.se, 1.592723408, "se sex 1");
    close(m.rows[1].mean.value, 16.10869258, "mean sex 2");
    close(m.rows[1].mean.se, 1.152935347, "se sex 2");
    let diff = m.difference.unwrap();
    assert!((diff.value - 2.6136).abs() < 1e-4 && (diff.se - 1.9622).abs() < 1e-4);
    let f = cs_freq(&d, "SMOKE", &spec, 0.95).unwrap();
    assert!((f.rows[0].1.percent.value - 24.629).abs() < 1e-3);
    assert!((f.rows[0].1.percent.se - 2.29).abs() < 0.01);
}

#[test]
fn epi10_coverage_and_two_by_two() {
    let Some(d) = sample("Epi10") else { return };
    let spec = SurveySpec { psu: "CLUSTER".into(), strata: None, weight: Some("POPW".into()) };
    let f = cs_freq(&d, "VAC", &spec, 0.95).unwrap();
    assert_eq!((f.design.psus, f.design.df), (30, 29));
    assert!((f.rows[0].1.percent.value - 55.263).abs() < 1e-3);
    let t = cs_tables(&d, "PRENATAL", "VAC", &spec, 0.95).unwrap();
    let x = t.two_by_two.unwrap();
    let (rr, or, rd) = (x.risk_ratio.unwrap(), x.odds_ratio.unwrap(), x.risk_difference.unwrap());
    close(rr.value, 1.427032, "RR");
    close(rr.se, 0.126191, "SE RR");
    close(or.value, 2.087541, "OR");
    close(or.se, 0.4056548, "SE OR");
    close(rd.value, 18.17439, "RD");
    close(rd.se, 4.671249, "SE RD");
}
