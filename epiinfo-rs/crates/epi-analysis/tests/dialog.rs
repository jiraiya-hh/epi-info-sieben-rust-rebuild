//! DIALOG: messages and questions, answered by a scripted "user".

use epi_analysis::program::{parse, Ask, AskKind, Asker, Session};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Run with these answers; returns the output, the data and what was asked.
fn run(
    src: &str,
    answers: &[Option<&str>],
) -> (Result<(), String>, String, epi_data::Dataset, Vec<Ask>) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut s = Session::new(dir);
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = asked.clone();
    let mut left: Vec<Option<String>> =
        answers.iter().rev().map(|a| a.map(str::to_string)).collect();
    s.asker = Some(Asker(Box::new(move |q: &Ask| {
        log.lock().unwrap().push(q.clone());
        left.pop().flatten()
    })));
    let r = s.run(&parse(src).unwrap()).map_err(|e| e.to_string());
    let asked = asked.lock().unwrap().clone();
    (r, s.output, s.data.unwrap_or_default(), asked)
}

#[test]
fn a_number_picks_the_records() {
    let (r, out, d, asked) = run("READ {cases.csv}\nDIALOG \"Oldest age to keep?\" MAXAGE NUMERIC TITLETEXT=\"Filter\"\nSELECT AGE <= MAXAGE\nLIST NAME\n", &[Some("20")]);
    r.unwrap();
    assert_eq!(
        asked[0],
        Ask { title: "Filter".into(), prompt: "Oldest age to keep?".into(), kind: AskKind::Number }
    );
    assert!(
        out.contains("MAXAGE = 20") && out.contains("Mg Tun") && !out.contains("Daw Mya"),
        "{out}"
    );
    assert!(d.column("MAXAGE").is_some());
}

#[test]
fn kinds_of_questions() {
    let src = "READ {cases.csv}\n\
        DIALOG \"Hello\"\n\
        DIALOG \"Which village?\" V DBVALUES cases VILLAGE\n\
        DIALOG \"Which variable?\" W DBVARIABLES\n\
        DIALOG \"Pick\" P \"red\", \"green\"\n\
        DIALOG \"Ill only?\" Q YN\n\
        DIALOG \"Since?\" S DATEFORMAT\n\
        DIALOG \"Name\" N TEXTINPUT\n\
        DIALOG \"Year\" Y\n\
        SELECT VILLAGE = V AND ILL = Q AND ONSET >= S\n";
    let (r, out, _, asked) = run(
        src,
        &[
            Some(""),
            Some("Loikaw"),
            Some("AGE"),
            Some("green"),
            Some("Yes"),
            Some("2026-11-21"),
            Some("Ko"),
            Some("2026"),
        ],
    );
    r.unwrap();
    let kinds: Vec<AskKind> = asked.iter().map(|a| a.kind.clone()).collect();
    assert_eq!(kinds[0], AskKind::Message);
    assert_eq!(kinds[1], AskKind::Choice(vec!["Demoso".into(), "Loikaw".into()]));
    assert!(matches!(&kinds[2], AskKind::Choice(v) if v.contains(&"AGE".to_string())));
    assert_eq!(kinds[3], AskKind::Choice(vec!["red".into(), "green".into()]));
    assert_eq!(&kinds[4..], &[AskKind::YesNo, AskKind::Date, AskKind::Text, AskKind::Number]);
    // only Daw Mya: Loikaw, ill, onset on or after the 21st
    assert!(out.contains("Q = Yes"), "{out}");
}

#[test]
fn answers_survive_read_and_cancel_stops() {
    let (r, out, d, _) =
        run("DIALOG \"Year\" YR NUMERIC\nREAD {cases.csv}\nLIST YR\n", &[Some("2026")]);
    r.unwrap();
    assert!(out.contains("2026"), "{out}");
    assert_eq!(d.column("YR").unwrap().data.display(3).as_deref(), Some("2026"));
    let (r, _, _, _) = run("READ {cases.csv}\nDIALOG \"Year\" YR NUMERIC\nFREQ ILL\n", &[None]);
    assert!(r.unwrap_err().contains("cancelled"));
    let (r, _, _, _) = run("DIALOG \"Year\" YR NUMERIC\n", &[Some("soon")]);
    assert!(r.unwrap_err().contains("not a number"));
}

#[test]
fn without_a_window() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut s = Session::new(dir.clone());
    s.run(&parse("DIALOG \"Starting the report\"\n").unwrap()).unwrap();
    assert!(s.output.contains("Starting the report"));
    let mut s = Session::new(dir);
    let e = s.run(&parse("DIALOG \"Year\" YR NUMERIC\n").unwrap()).unwrap_err();
    assert!(e.to_string().contains("Analysis window"));
}

#[test]
fn dbvalues_reads_the_named_table_not_the_current_column() {
    let (r, _, _, asked) = run(
        "READ {cases.csv}\nSUMMARIZE AGE::FIRST(NAME) TO T STRATAVAR=VILLAGE\nDIALOG \"Oldest name?\" M DBVALUES T AGE\n",
        &[Some("Ma Hla")],
    );
    r.unwrap();
    assert_eq!(asked[0].kind, AskKind::Choice(vec!["Ko Aung".into(), "Ma Hla".into()]));
}

#[test]
fn file_asks_carry_the_filter() {
    let (r, _, _, asked) = run(
        "DIALOG \"Data\" D READ \"*.csv\"\nDIALOG \"Out\" O WRITE \"*.csv;*.txt\"\nDIALOG \"DB\" B DATABASES\n",
        &[Some("in.csv"), Some("out.txt"), Some("p.db")],
    );
    r.unwrap();
    assert_eq!(asked[0].kind, AskKind::File { write: false, extensions: vec!["csv".into()] });
    assert_eq!(
        asked[1].kind,
        AskKind::File { write: true, extensions: vec!["csv".into(), "txt".into()] }
    );
    assert_eq!(
        asked[2].kind,
        AskKind::File {
            write: false,
            extensions: vec![
                "db".into(),
                "sqlite".into(),
                "mdb".into(),
                "accdb".into(),
                "prj".into()
            ]
        }
    );
}

#[test]
fn dbvariables_offers_defined_global_and_permanent() {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = LOCK.lock().unwrap();
    let home = std::env::temp_dir().join(format!("epi-dialog-perm-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::env::set_var("EPIINFO_HOME", &home);
    let (r, _, _, asked) = run(
        "DEFINE P PERMANENT NUMERIC\nDEFINE G GLOBAL NUMERIC\nDIALOG \"Var?\" W DBVARIABLES\nREAD {cases.csv}\nDEFINE D NUMERIC\nDIALOG \"Var?\" X DBVARIABLES\n",
        &[Some("G"), Some("D")],
    );
    r.unwrap();
    let first = match &asked[0].kind {
        AskKind::Choice(v) => v.clone(),
        k => panic!("{k:?}"),
    };
    assert!(first.iter().any(|n| n == "P"), "{first:?}");
    assert!(first.iter().any(|n| n == "G"), "{first:?}");
    let second = match &asked[1].kind {
        AskKind::Choice(v) => v.clone(),
        k => panic!("{k:?}"),
    };
    assert!(second.iter().any(|n| n == "D"), "{second:?}");
    let _ = std::fs::remove_dir_all(&home);
}
