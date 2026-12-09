//! SET STATISTICS levels: the detail each level shows or hides in FREQ and
//! a 2 x 2 TABLES, as Epi Info's single-table statistics do.

use epi_analysis::program::{parse, Session};
use std::path::PathBuf;

const DATA: &str = "ID,Exposed,Ill\n1,Yes,Yes\n2,Yes,Yes\n3,Yes,No\n4,No,Yes\n5,No,No\n6,No,No\n";

fn run(tag: &str, level: &str, statements: &str) -> String {
    let dir = PathBuf::from(std::env::temp_dir())
        .join(format!("epi-stats-level-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("data.csv"), DATA).unwrap();
    let src = format!("READ {{data.csv}}\nSET STATISTICS = {level}\n{statements}\n");
    let mut s = Session::new(dir);
    s.run(&parse(&src).unwrap()).unwrap_or_else(|e| panic!("{e}\n{}", s.output));
    s.output
}

#[test]
fn freq_none_shows_no_confidence_limits() {
    let out = run("freq-none", "NONE", "FREQ Ill");
    assert!(out.contains("STATISTICS = NONE"), "{out}");
    assert!(!out.contains("Conf Limits"), "{out}");
}

#[test]
fn freq_minimal_shows_confidence_limits() {
    let out = run("freq-minimal", "MINIMAL", "FREQ Ill");
    assert!(out.contains("Conf Limits"), "{out}");
}

#[test]
fn freq_intermediate_shows_confidence_limits() {
    let out = run("freq-intermediate", "INTERMEDIATE", "FREQ Ill");
    assert!(out.contains("Conf Limits"), "{out}");
}

#[test]
fn freq_complete_shows_confidence_limits() {
    let out = run("freq-complete", "COMPLETE", "FREQ Ill");
    assert!(out.contains("Conf Limits"), "{out}");
}

#[test]
fn tables_none_shows_no_statistics() {
    let out = run("tables-none", "NONE", "TABLES Exposed Ill");
    assert!(out.contains("Exposed") && out.contains("Ill"), "{out}");
    for stat in ["Odds ratio", "Risk ratio", "Chi-square", "Fisher exact", "Mid-p"] {
        assert!(!out.contains(stat), "unexpected {stat}:\n{out}");
    }
}

#[test]
fn tables_minimal_shows_only_the_minimal_single_table_statistics() {
    let out = run("tables-minimal", "MINIMAL", "TABLES Exposed Ill");
    for stat in [
        "Odds ratio (cross product)",
        "Risk ratio (RR)",
        "Chi-square, Mantel-Haenszel",
        "Fisher exact",
    ] {
        assert!(out.contains(stat), "missing {stat}:\n{out}");
    }
    for stat in [
        "Odds ratio (MLE)",
        "Risk difference",
        "Chi-square, uncorrected",
        "Chi-square, corrected (Yates)",
        "Mid-p exact",
    ] {
        assert!(!out.contains(stat), "unexpected {stat}:\n{out}");
    }
}

#[test]
fn tables_intermediate_adds_risk_difference_and_the_chi_square_tests() {
    let out = run("tables-intermediate", "INTERMEDIATE", "TABLES Exposed Ill");
    for stat in [
        "Odds ratio (cross product)",
        "Risk ratio (RR)",
        "Risk difference (RD%)",
        "Chi-square, uncorrected",
        "Chi-square, Mantel-Haenszel",
        "Chi-square, corrected (Yates)",
        "Fisher exact",
    ] {
        assert!(out.contains(stat), "missing {stat}:\n{out}");
    }
    for stat in ["Odds ratio (MLE)", "Mid-p exact"] {
        assert!(!out.contains(stat), "unexpected {stat}:\n{out}");
    }
}

#[test]
fn tables_complete_shows_the_full_single_table_statistics() {
    let out = run("tables-complete", "COMPLETE", "TABLES Exposed Ill");
    for stat in [
        "Odds ratio (cross product)",
        "Odds ratio (MLE)",
        "Risk ratio (RR)",
        "Risk difference (RD%)",
        "Chi-square, uncorrected",
        "Chi-square, Mantel-Haenszel",
        "Chi-square, corrected (Yates)",
        "Mid-p exact",
        "Fisher exact",
    ] {
        assert!(out.contains(stat), "missing {stat}:\n{out}");
    }
}
