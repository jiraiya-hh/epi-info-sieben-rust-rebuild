//! PERMANENT variables: kept in permanent-variables.json and reloaded by a
//! new Session. (A test binary of its own: it changes EPIINFO_HOME.)

use epi_analysis::program::{parse, Session};

// EPIINFO_HOME is a process-wide setting; keep the tests that change it
// from running on top of one another.
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn permanent_survives_a_new_session_and_undefine_removes_it() {
    let _guard = ENV_LOCK.lock().unwrap();
    let home = std::env::temp_dir().join(format!("epi-perm-home-{}", std::process::id()));
    let data = std::env::temp_dir().join(format!("epi-perm-data-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("a.csv"), "ID\n1\n2\n").unwrap();
    std::env::set_var("EPIINFO_HOME", &home);

    // First session: DEFINE PERMANENT, ASSIGN it, and UNDEFINE another.
    {
        let mut s = Session::new(&data);
        s.run(
            &parse(
                "READ {a.csv}\nDEFINE Saved PERMANENT NUMERIC\nASSIGN Saved = 99\nDEFINE Gone PERMANENT TEXTINPUT\nASSIGN Gone = \"x\"\nUNDEFINE Gone\n",
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(
            s.data.as_ref().unwrap().column("Saved").unwrap().data.display(0).as_deref(),
            Some("99")
        );
        assert!(s.data.as_ref().unwrap().column("Gone").is_none());
    }

    // A new Session reloads Saved from the file; Gone stayed undefined.
    let mut s = Session::new(&data);
    s.run(&parse("READ {a.csv}\nASSIGN Plus = Saved + 1\n").unwrap()).unwrap();
    let saved = s.data.as_ref().unwrap().column("Saved").unwrap();
    assert_eq!(saved.data.display(0).as_deref(), Some("99"));
    assert_eq!(saved.data.display(1).as_deref(), Some("99"));
    assert_eq!(
        s.data.as_ref().unwrap().column("Plus").unwrap().data.display(0).as_deref(),
        Some("100")
    );

    let file = home.join("settings").join("permanent-variables.json");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("\"Saved\""), "{text}");
    assert!(!text.contains("\"Gone\""), "{text}");
}

#[test]
fn global_and_permanent_can_be_defined_and_assigned_before_read() {
    let _guard = ENV_LOCK.lock().unwrap();
    let home = std::env::temp_dir().join(format!("epi-before-read-home-{}", std::process::id()));
    let data = std::env::temp_dir().join(format!("epi-before-read-data-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("a.csv"), "ID\n1\n2\n").unwrap();
    std::env::set_var("EPIINFO_HOME", &home);

    // DEFINE and ASSIGN happen before any READ; the single value then appears
    // on every row once the data is read.
    let mut s = Session::new(&data);
    s.run(
        &parse(
            "DEFINE G GLOBAL NUMERIC\nASSIGN G = 5\nDEFINE P PERMANENT NUMERIC\nASSIGN P = 7\nREAD {a.csv}\nLIST G P\n",
        )
        .unwrap(),
    )
    .unwrap();
    for (name, want) in [("G", "5"), ("P", "7")] {
        let col = s.data.as_ref().unwrap().column(name).unwrap();
        assert_eq!(col.data.display(0).as_deref(), Some(want), "{name} row 1");
        assert_eq!(col.data.display(1).as_deref(), Some(want), "{name} row 2");
    }

    // A constant expression works without a record, but a field still needs READ.
    let mut s = Session::new(&data);
    let err = s.run(&parse("DEFINE H GLOBAL NUMERIC\nASSIGN H = ID\n").unwrap()).unwrap_err();
    assert_eq!(err.message, "no data: use READ first");
}

#[test]
fn define_with_an_expression_sets_each_record() {
    let _guard = ENV_LOCK.lock().unwrap();
    let home = std::env::temp_dir().join(format!("epi-define-expr-home-{}", std::process::id()));
    let data = std::env::temp_dir().join(format!("epi-define-expr-data-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("a.csv"), "ID\n1\n2\n").unwrap();
    std::env::set_var("EPIINFO_HOME", &home);

    let mut s = Session::new(&data);
    s.run(&parse("READ {a.csv}\nDEFINE X NUMERIC = 2+3\n").unwrap()).unwrap();
    let x = s.data.as_ref().unwrap().column("X").unwrap();
    assert_eq!(x.data.display(0).as_deref(), Some("5"));
    assert_eq!(x.data.display(1).as_deref(), Some("5"));
}

#[test]
fn define_global_expression_before_read() {
    let _guard = ENV_LOCK.lock().unwrap();
    let home = std::env::temp_dir().join(format!("epi-define-global-home-{}", std::process::id()));
    let data = std::env::temp_dir().join(format!("epi-define-global-data-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("a.csv"), "ID\n1\n2\n").unwrap();
    std::env::set_var("EPIINFO_HOME", &home);

    let mut s = Session::new(&data);
    s.run(&parse("DEFINE G GLOBAL = 7\nREAD {a.csv}\n").unwrap()).unwrap();
    let g = s.data.as_ref().unwrap().column("G").unwrap();
    assert_eq!(g.data.display(0).as_deref(), Some("7"));
    assert_eq!(g.data.display(1).as_deref(), Some("7"));
}
