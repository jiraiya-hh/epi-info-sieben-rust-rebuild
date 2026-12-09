//! Chapter 14 functions, each checked against what CDC's rule computes
//! (Epi.Core.EnterInterpreter/Rules/Functions/Rule_*.cs).

use epi_analysis::program::{eval, parse_expr, Val};
use epi_data::{Column, ColumnData, Dataset, Date};

fn data() -> Dataset {
    Dataset {
        columns: vec![
            Column::new("NAME", ColumnData::Text(vec![Some("anna smith".into()), Some("Bo".into())])),
            Column::new("X", ColumnData::Number(vec![Some(-2.5), Some(3.565)])),
            Column::new("T", ColumnData::Text(vec![Some("1990/01/15".into()), Some("12/25/2024".into())])),
            Column::new("VISIT", ColumnData::Date(vec![Date::from_ymd(2024, 2, 29), Date::from_ymd(2024, 3, 1)])),
        ],
    }
}

fn at(expr: &str, row: usize) -> Val {
    eval(&parse_expr(expr).unwrap(), &data(), row).unwrap_or_else(|e| panic!("{expr}: {e}"))
}

fn num(expr: &str, row: usize) -> f64 {
    match at(expr, row) {
        Val::Num(x) => x,
        v => panic!("{expr}: {v:?}"),
    }
}

fn text(expr: &str, row: usize) -> String {
    match at(expr, row) {
        Val::Text(t) => t,
        v => panic!("{expr}: {v:?}"),
    }
}

#[test]
fn round_is_half_away_from_zero_with_optional_decimals() {
    assert_eq!(num("ROUND(X)", 0), -3.0);
    assert_eq!(num("ROUND(2.5)", 0), 3.0);
    assert_eq!(num("ROUND(X, 2)", 1), 3.57);
    assert_eq!(num("ROUND(X, 1)", 0), -2.5);
}

#[test]
fn text_functions() {
    assert_eq!(num("FINDTEXT(\"SMITH\", NAME)", 0), 6.0); // 1-based, ignores case
    assert_eq!(num("FINDTEXT(\"x\", NAME)", 1), 0.0);
    assert_eq!(num("STRLEN(NAME)", 0), 10.0);
    assert_eq!(text("LINEBREAK()", 0), "\n");
}

#[test]
fn dates_and_times() {
    assert_eq!(at("TXTTODATE(T)", 0), Val::Date(Date::from_ymd(1990, 1, 15).unwrap()));
    assert_eq!(at("TXTTODATE(T)", 1), Val::Date(Date::from_ymd(2024, 12, 25).unwrap()));
    assert_eq!(at("TXTTODATE(\"no date\")", 0), Val::Missing);
    assert_eq!(text("NUMTOTIME(13, 45, 10)", 0), "13:45:10");
    assert_eq!(num("HOUR(TXTTODATE(\"2024-01-01 14:05:09\"))", 0), 14.0);
    assert_eq!(num("MINUTE(TXTTODATE(\"2024-01-01 14:05:09\"))", 0), 5.0);
    assert_eq!(num("SECOND(TXTTODATE(\"2024-01-01 14:05:09\"))", 0), 9.0);
}

#[test]
fn format_named_and_patterns() {
    assert_eq!(text("FORMAT(X, \"0.00\")", 1), "3.57");
    assert_eq!(text("FORMAT(1234567.891, \"Standard\")", 0), "1,234,567.89");
    assert_eq!(text("FORMAT(0.256, \"Percent\")", 0), "25.60%");
    assert_eq!(text("FORMAT(VISIT, \"dd/MM/yyyy\")", 0), "29/02/2024");
    assert_eq!(text("FORMAT(VISIT, \"Long Date\")", 1), "March 1, 2024");
    assert_eq!(text("FORMAT(0, \"Yes/No\")", 0), "No");
    assert_eq!(text("FORMAT(X)", 0), "-2.5");
}

#[test]
fn numbers_files_and_counts() {
    assert_eq!(num("RECORDCOUNT", 0), 2.0);
    assert_eq!(num("STEP(5, 3)", 0), 1.0);
    assert_eq!(num("STEP(2, 3)", 0), 0.0);
    assert_eq!(num("COS(0)", 0), 1.0);
    for _ in 0..50 {
        let r = num("RND(1, 4)", 0);
        assert!((1.0..4.0).contains(&r) && r.fract() == 0.0, "{r}");
    }
    let here = env!("CARGO_MANIFEST_DIR").to_string() + "/Cargo.toml";
    assert_eq!(at(&format!("EXISTS(\"{here}\")"), 0), Val::Bool(true));
    assert_eq!(at("EXISTS(\"/no/such/file\")", 0), Val::Bool(false));
    assert!(matches!(at(&format!("FILEDATE(\"{here}\")"), 0), Val::DateTime(_)));
}
