use epi_data::csv_reader::read_csv;
use epi_data::{ColumnData, Date, Kind};

const SAMPLE: &str = "\
ID,Age,Sex,Ill,OnsetDate,Vanilla,Notes
1,11,Female,Yes,4/18/1940,Y,
2,52,Male,No,,N,ate late
3,65,Male,Yes,4/19/1940,Y,\"said \"\"fine\"\", then ill\"
4,NA,Female,(.),4/18/1940,.,
";

#[test]
fn detects_kinds_and_missing() {
    let d = read_csv(SAMPLE.as_bytes()).unwrap();
    assert_eq!(d.rows(), 4);
    assert_eq!(d.names(), ["ID", "Age", "Sex", "Ill", "OnsetDate", "Vanilla", "Notes"]);
    let kind = |n: &str| d.column(n).unwrap().data.kind();
    assert_eq!(kind("id"), Kind::Number); // names match without case
    assert_eq!(kind("Age"), Kind::Number);
    assert_eq!(kind("Sex"), Kind::Text);
    assert_eq!(kind("Ill"), Kind::YesNo);
    assert_eq!(kind("OnsetDate"), Kind::Date);
    assert_eq!(kind("Vanilla"), Kind::YesNo);
    assert_eq!(kind("Notes"), Kind::Text);

    let age = &d.column("Age").unwrap().data;
    assert_eq!(age, &ColumnData::Number(vec![Some(11.0), Some(52.0), Some(65.0), None]));
    assert!(d.column("Ill").unwrap().data.is_missing(3));
    let onset = &d.column("OnsetDate").unwrap().data;
    assert_eq!(onset.display(0).as_deref(), Some("1940-04-18"));
    assert!(onset.is_missing(1));
    assert_eq!(
        d.column("Notes").unwrap().data.display(2).as_deref(),
        Some("said \"fine\", then ill")
    );
    assert_eq!(Date::from_ymd(1940, 4, 19).unwrap().to_string(), "1940-04-19");
}

#[test]
fn one_zero_columns_stay_numbers() {
    let d = read_csv("x\n1\n0\n1\n".as_bytes()).unwrap();
    assert_eq!(d.columns[0].data.kind(), Kind::Number);
}

#[test]
fn ragged_rows_are_an_error() {
    assert!(read_csv("a,b\n1,2\n3\n".as_bytes()).is_err());
}

#[test]
fn date_times_are_detected_and_subtract() {
    let d = read_csv("Supper,Onset,Day\n4/18/1940 6:30 PM,1940-04-19 00:30,1940-04-18\n,1940-04-18 22:00,1940-04-19\n".as_bytes()).unwrap();
    assert_eq!(d.column("Supper").unwrap().data.kind(), Kind::DateTime);
    assert_eq!(d.column("Day").unwrap().data.kind(), Kind::Date);
    assert_eq!(d.column("Supper").unwrap().data.display(0).as_deref(), Some("1940-04-18 18:30"));
    let h = d.column("Supper").unwrap().data.hours_until(&d.column("Onset").unwrap().data).unwrap();
    assert_eq!(h, ColumnData::Number(vec![Some(6.0), None]));
    assert!(d.column("Day").unwrap().data.hours_until(&d.column("Onset").unwrap().data).is_some());
}

/// File names as people paste them: quotes, file://, ~, relative.
#[test]
fn resolve_written_paths() {
    use std::path::{Path, PathBuf};
    let base = Path::new("/work/project");
    assert_eq!(epi_data::resolve(base, "data.csv"), PathBuf::from("/work/project/data.csv"));
    assert_eq!(epi_data::resolve(base, " \"/data/a b.csv\" "), PathBuf::from("/data/a b.csv"));
    assert_eq!(epi_data::resolve(base, "file:///data/x.mdb"), PathBuf::from("/data/x.mdb"));
    assert_eq!(epi_data::resolve(base, "sub\\x.csv"), PathBuf::from("/work/project/sub/x.csv"));
    let home = PathBuf::from(std::env::var_os("HOME").unwrap());
    assert_eq!(epi_data::resolve(base, "~/x.csv"), home.join("x.csv"));
}

#[test]
fn missing_file_names_the_path() {
    let e = epi_data::open(std::path::Path::new("/no/such/place/data.csv"), None)
        .unwrap_err()
        .to_string();
    assert!(e.contains("there is no file at \"/no/such/place/data.csv\""), "{e}");
}

/// Codes with a leading zero stay text (phone numbers, IDs); plain numbers,
/// 0 and 0.5 stay numbers.
#[test]
fn leading_zeros_stay_text() {
    let col = |vals: &[&str]| {
        epi_data::csv_reader::infer(vals.iter().map(|v| Some(v.to_string())).collect())
    };
    assert!(matches!(col(&["0911", "0922"]), epi_data::ColumnData::Text(_)));
    assert!(matches!(col(&["007", "12"]), epi_data::ColumnData::Text(_)));
    assert!(matches!(col(&["0", "0.5", "12", "-0.25"]), epi_data::ColumnData::Number(_)));
}
