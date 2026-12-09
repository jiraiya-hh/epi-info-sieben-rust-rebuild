//! FREQ on Epi Info's sample projects (skipped unless EPI_SAMPLES points at
//! them and mdbtools is installed; see epi-data's tests/samples.rs).

use epi_analysis::{freq, FreqOptions};
use epi_stats::freq::LimitMethod;
use std::path::PathBuf;

fn project(rel: &str, form: &str) -> Option<epi_data::Dataset> {
    let dir = PathBuf::from(std::env::var_os("EPI_SAMPLES")?);
    if !epi_data::mdb::mdbtools_available() {
        return None;
    }
    Some(epi_data::open(&dir.join(rel), Some(form)).unwrap())
}

/// CDC's Oswego case study: FREQ ILL gives No 29 (38.67%), Yes 46 (61.33%),
/// exact limits as Epi Info prints them; 54 ate vanilla ice cream.
#[test]
fn oswego_freq() {
    let Some(d) = project("Sample/Sample.mdb", "Oswego") else { return };
    let t = freq(&d, "ILL", &FreqOptions::default()).unwrap();
    assert_eq!(t.method, LimitMethod::Exact);
    let rows: Vec<(&str, u64)> = t.rows.iter().map(|r| (r.label.as_str(), r.count)).collect();
    assert_eq!(rows, [("No", 29), ("Yes", 46)]);
    let yes = &t.rows[1];
    assert!((yes.percent - 61.333333).abs() < 1e-4);
    assert!((yes.lower - 49.379584).abs() < 1e-4 && (yes.upper - 72.363187).abs() < 1e-4);
    let v = freq(&d, "VANILLA", &FreqOptions::default()).unwrap();
    assert_eq!(v.rows.iter().find(|r| r.label == "Yes").unwrap().count, 54);
}

/// Lyme has 1,159 records, so FREQ switches to Wilson limits.
#[test]
fn lyme_uses_wilson() {
    let Some(d) = project("Lyme/Lyme.mdb", "CaseReport") else { return };
    let t = freq(&d, "Sex", &FreqOptions::default()).unwrap();
    assert_eq!(t.total, 1159);
    assert_eq!(t.method, LimitMethod::Wilson);
}

/// Lyme's Sex, Race and ErythemaMigrans are comment-legal fields: records
/// store codes ("1", "2"), the code tables hold "1- Male" etc. FREQ shows the
/// labels in code order; --codes shows what Epi Info prints.
#[test]
fn lyme_value_labels() {
    let Some(d) = project("Lyme/Lyme.mdb", "CaseReport") else { return };
    let rows = |var: &str, codes: bool| -> Vec<(String, u64)> {
        let opts = FreqOptions { codes, ..Default::default() };
        freq(&d, var, &opts).unwrap().rows.into_iter().map(|r| (r.label, r.count)).collect()
    };
    assert_eq!(rows("Sex", false), [("Male".to_string(), 672), ("Female".to_string(), 487)]);
    assert_eq!(rows("Sex", true), [("1".to_string(), 672), ("2".to_string(), 487)]);
    assert_eq!(rows("ErythemaMigrans", false), [("Yes".to_string(), 436), ("No".to_string(), 124)]);
    assert_eq!(rows("Race", false).last().unwrap(), &("White".to_string(), 878));
}

/// Oswego case study: of 54 who ate vanilla ice cream 43 were ill and 11 not;
/// of 21 who did not, 3 were ill and 18 not. Risk ratio 5.57, odds ratio 23.45.
#[test]
fn oswego_vanilla_by_ill() {
    use epi_analysis::{crosstab, TableStats};
    let Some(d) = project("Sample/Sample.mdb", "Oswego") else { return };
    let t = crosstab(&d, "VANILLA", "ILL", None).unwrap();
    assert_eq!(
        (t.row_labels.clone(), t.col_labels.clone()),
        (vec!["Yes".to_string(), "No".into()], vec!["Yes".to_string(), "No".into()])
    );
    assert_eq!(t.counts, [[43, 11], [3, 18]]);
    let TableStats::TwoByTwo(r) = t.stats(0.95).unwrap() else { panic!() };
    assert!((r.risk_ratio.value.unwrap() - 5.5741).abs() < 1e-4);
    assert!((r.odds_ratio.value.unwrap() - 23.4545).abs() < 1e-4);
}

/// Oswego VANILLA by ILL stratified by SEX: women 27/4/3/10, men 16/7/0/8;
/// the strata add up to the crude table; MH odds ratio 37.64.
#[test]
fn oswego_vanilla_by_ill_by_sex() {
    let Some(d) = project("Sample/Sample.mdb", "Oswego") else { return };
    let s = epi_analysis::crosstab_strata(&d, "VANILLA", "ILL", "SEX").unwrap();
    let counts: Vec<(&str, Vec<Vec<u64>>)> =
        s.strata.iter().map(|(l, t)| (l.as_str(), t.counts.clone())).collect();
    assert_eq!(
        counts,
        [("Female", vec![vec![27, 4], vec![3, 10]]), ("Male", vec![vec![16, 7], vec![0, 8]])]
    );
    let r = s.summary(0.95).unwrap();
    assert_eq!((r.crude.odds_ratio.value.unwrap() * 1e4).round() / 1e4, 23.4545);
    assert!((r.mh_odds_ratio.value.unwrap() - 37.6398).abs() < 1e-4);
    assert!(r.homogeneity.woolf_odds_ratio.value.is_nan()); // a zero cell
    assert!((r.homogeneity.breslow_day.value - 0.8156).abs() < 1e-4);
}

/// Oswego MEANS AGE by ILL, checked against R run on mdbtools' own CSV export
/// (base + page table joined in R): every figure below is R's.
#[test]
fn oswego_means_age_by_ill() {
    let Some(d) = project("Sample/Sample.mdb", "Oswego") else { return };
    let m = epi_analysis::means(&d, "AGE", Some("ILL")).unwrap();
    let g: Vec<(&str, f64, f64, f64, f64, f64)> = m
        .groups
        .iter()
        .map(|(l, s)| (l.as_str(), s.obs, s.total, s.p25, s.median, s.p75))
        .collect();
    assert_eq!(g, [("No", 29.0, 955.0, 14.0, 35.0, 50.0), ("Yes", 46.0, 1806.0, 17.0, 38.5, 59.0)]);
    let t = m.tests.unwrap();
    let (pooled, welch) = t.t_tests.unwrap();
    let close = |a: f64, b: f64| (a - b).abs() < 1e-8;
    assert!(close(pooled.p, 0.2156019851) && close(welch.p, 0.2101098832));
    assert!((welch.df - 62.3293).abs() < 1e-4);
    assert!((t.anova.f - 1.560368).abs() < 1e-6);
    assert!(close(t.bartlett.p, 0.7297863334) && close(t.kruskal_wallis.p, 0.2812261664));
}

/// Oswego incubation: HOURS(TIMESUPPER, DATEONSET) for the 22 ill people with
/// both recorded runs 3 to 7 hours, median 4, as CDC's case study (and as
/// computed from the raw mdbtools export).
#[test]
fn oswego_incubation_hours() {
    use epi_data::{Column, ColumnData};
    let Some(mut d) = project("Sample/Sample.mdb", "Oswego") else { return };
    assert_eq!(d.column("DATEONSET").unwrap().data.kind(), epi_data::Kind::DateTime);
    let h = d
        .column("TIMESUPPER")
        .unwrap()
        .data
        .hours_until(&d.column("DATEONSET").unwrap().data)
        .unwrap();
    d.set_column(Column::new("INCUBATION", h));
    // only the ill
    let ColumnData::YesNo(ill_col) = &d.column("ILL").unwrap().data else {
        panic!("ILL is yes/no")
    };
    let ill: Vec<usize> = (0..d.rows()).filter(|&i| ill_col[i] == Some(true)).collect();
    let ColumnData::Number(inc) = &d.column("INCUBATION").unwrap().data else { panic!() };
    let vals: Vec<f64> = ill.iter().filter_map(|&i| inc[i]).collect();
    let s = epi_stats::means::describe(&vals).unwrap();
    assert_eq!((s.obs, s.min, s.median, s.max), (22.0, 3.0, 4.0, 7.0));
    assert!((s.mean - 4.2955).abs() < 1e-4);
}

/// The Oswego analysis as an Epi Info program: incubation via ASSIGN HOURS(),
/// SELECT the ill, MEANS; TABLES; RECODE age bands.
#[test]
fn oswego_program() {
    use epi_analysis::program::{parse, Session};
    let Some(dir) = std::env::var_os("EPI_SAMPLES").map(PathBuf::from) else { return };
    let program = parse(
        r#"
* Oswego church supper, April 1940
READ {Sample.mdb}:Oswego
DEFINE Incubation NUMERIC
ASSIGN Incubation = HOURS(TIMESUPPER, DATEONSET)
RECODE AGE TO AgeGroup
    LOVALUE - 19 = "0-19"
    20 - 39 = "20-39"
    40 - HIVALUE = "40+"
END
TABLES VANILLA ILL
SELECT ILL = (+)
MEANS Incubation
FREQ AgeGroup
"#,
    )
    .unwrap();
    let mut s = Session::new(dir.join("Sample"));
    s.run(&program).unwrap_or_else(|e| panic!("{e}\n{}", s.output));
    let out = &s.output;
    assert!(out.contains("READ Sample.mdb:Oswego: 75 records"));
    assert!(out.contains("SELECT: 46 of 75 records"));
    // TABLES before SELECT: the full case-study table
    assert!(out.contains("Risk ratio (RR)                     5.5741"), "{out}");
    // MEANS Incubation among the ill: 22 with both times, median 4
    let row = out.lines().skip_while(|l| !l.contains("Minimum")).nth(1).unwrap();
    assert_eq!(row.split_whitespace().collect::<Vec<_>>(), ["3", "3", "4", "6", "7", "3"]);
}

/// RUNPGM's project library on CDC's sample projects: list any programs saved
/// in their metaPrograms tables, and run the first one (skipped when
/// EPI_SAMPLES is unset).
#[test]
fn sample_project_programs() {
    let Some(dir) = std::env::var_os("EPI_SAMPLES").map(PathBuf::from) else { return };
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .flat_map(|d| std::fs::read_dir(d.path()).into_iter().flatten().flatten())
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("mdb") || x.eq_ignore_ascii_case("accdb"))
        })
        .collect();
    files.sort();
    let mut found: Vec<(PathBuf, Vec<(String, String)>)> = Vec::new();
    for f in &files {
        if let Ok(programs) = epi_data::programs(f) {
            if !programs.is_empty() {
                found.push((f.clone(), programs));
            }
        }
    }
    for (f, programs) in &found {
        println!(
            "{}: {} program(s): {}",
            f.display(),
            programs.len(),
            programs.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", ")
        );
    }
    if found.is_empty() {
        println!("no sample project has metaPrograms rows");
        return;
    }
    // Run the first one through the same lookup RUNPGM uses.
    let (f, programs) = &found[0];
    let name = &programs[0].0;
    let mut s = epi_analysis::program::Session::new(f.parent().unwrap().to_path_buf());
    let program =
        epi_analysis::program::parse(&format!("RUNPGM {{{}}}:{:?}\n", f.display(), name)).unwrap();
    // Listing above already proved the rows; running a sample program may
    // READ its own data, so its own errors are not the point here.
    let _ = s.run(&program);
    assert!(s.output.contains("RUNPGM"), "{}", s.output);
}

/// CDC's Sample project saves an analysis program called Statistics. Running it
/// with `RUNPGM {<samples>/Sample/Sample.mdb}:Statistics` must get past its
/// READ line: the sample lives at <samples>/Sample/Sample.mdb (not under
/// Projects/), so the relative READ is found from the project's parent folder.
#[test]
fn runpgm_project_statistics_gets_past_read() {
    let Some(dir) = std::env::var_os("EPI_SAMPLES").map(PathBuf::from) else { return };
    let project = dir.join("Sample/Sample.mdb");
    if !project.is_file() {
        return;
    }
    let program =
        epi_analysis::program::parse(&format!("RUNPGM {{{}}}:Statistics\n", project.display()))
            .unwrap();
    let mut s = epi_analysis::program::Session::new(dir.clone());
    let _ = s.run(&program);
    assert!(s.output.contains("\n  READ "), "did not get past its READ line:\n{}", s.output);
}
