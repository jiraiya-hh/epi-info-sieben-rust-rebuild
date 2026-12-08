//! IF / THEN / ELSE: a constant condition runs once and allows any command;
//! a per-record condition keeps the record-wise ASSIGN / RECODE / DEFINE /
//! nested-IF behaviour.

use epi_analysis::program::{parse, Session};
use std::path::PathBuf;

fn setup(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("epi-if-block-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("outbreak.csv"),
        "ID,Age,Sex,Ill,Supper,Onset\n\
         1,8,F,Yes,4/18/1940 18:00,4/18/1940 22:00\n\
         2,35,M,Yes,4/18/1940 19:00,4/19/1940 01:00\n\
         3,52,F,No,4/18/1940 19:00,\n\
         4,,M,No,,\n\
         5,70,F,Yes,4/18/1940 20:00,4/18/1940 23:30\n",
    )
    .unwrap();
    dir
}

fn run(dir: &PathBuf, src: &str) -> Session {
    let mut s = Session::new(dir);
    s.run(&parse(src).unwrap()).unwrap_or_else(|e| panic!("{e}\n{}", s.output));
    s
}

fn texts(s: &Session, var: &str) -> Vec<Option<String>> {
    let c = s.data.as_ref().unwrap().column(var).unwrap();
    (0..c.data.len()).map(|i| c.label(i)).collect()
}

#[test]
fn global_condition_runs_report_commands() {
    let dir = setup("global-freq");
    let s = run(
        &dir,
        r#"
READ {outbreak.csv}
DEFINE ANSWER GLOBAL YN
ASSIGN ANSWER = (+)
IF ANSWER = (+) THEN
    FREQ Sex
    TABLES Sex Ill
END
"#,
    );
    assert!(s.output.contains("Frequency"), "FREQ did not run:\n{}", s.output);
    assert!(s.output.contains("Sex"), "{}", s.output);
    assert!(s.output.contains("Ill"), "TABLES did not run:\n{}", s.output);
}

#[test]
fn global_condition_else_branch() {
    let dir = setup("global-else");
    let s = run(
        &dir,
        r#"
READ {outbreak.csv}
DEFINE ANSWER GLOBAL YN
ASSIGN ANSWER = (-)
IF ANSWER = (+) THEN
    ASSIGN Choice = "Yes"
ELSE
    ASSIGN Choice = "No"
END
"#,
    );
    assert_eq!(texts(&s, "Choice"), vec![Some("No".into()); 5]);
}

#[test]
fn global_condition_needs_no_read() {
    let dir = setup("no-read");
    let s = run(
        &dir,
        r#"
DEFINE ANSWER GLOBAL YN
ASSIGN ANSWER = (+)
IF ANSWER = (+) THEN
    TYPEOUT "shown"
ELSE
    TYPEOUT "hidden"
END
"#,
    );
    assert!(s.output.contains("shown"), "{}", s.output);
    assert!(!s.output.contains("hidden"), "{}", s.output);
}

#[test]
fn nested_global_conditions_run_once() {
    let dir = setup("nested-global");
    let s = run(
        &dir,
        r#"
READ {outbreak.csv}
DEFINE A GLOBAL NUMERIC
DEFINE B GLOBAL NUMERIC
ASSIGN A = 1
ASSIGN B = 2
IF A = 1 THEN
    IF B = 2 THEN
        ASSIGN Inner = "both"
    END
END
"#,
    );
    assert_eq!(texts(&s, "Inner"), vec![Some("both".into()); 5]);
}

#[test]
fn nested_per_record_conditions_keep_branch_masks() {
    let dir = setup("nested-data");
    let s = run(
        &dir,
        r#"
READ {outbreak.csv}
IF Age < 18 THEN
    IF Sex = "F" THEN
        ASSIGN Inner = "girl-child"
    ELSE
        ASSIGN Inner = "other-child"
    END
ELSE
    ASSIGN Inner = "adult"
END
"#,
    );
    assert_eq!(
        texts(&s, "Inner"),
        vec![
            Some("girl-child".into()),
            Some("adult".into()),
            Some("adult".into()),
            Some("adult".into()),
            Some("adult".into()),
        ]
    );
}

#[test]
fn per_record_if_still_rejects_report_commands() {
    let dir = setup("reject-freq");
    let mut s = Session::new(&dir);
    let e = s
        .run(&parse("READ {outbreak.csv}\nIF Age < 18 THEN\nFREQ Sex\nEND\n").unwrap())
        .unwrap_err();
    assert!(e.message.contains("FREQ") && e.message.contains("data field"), "{e}");
}
