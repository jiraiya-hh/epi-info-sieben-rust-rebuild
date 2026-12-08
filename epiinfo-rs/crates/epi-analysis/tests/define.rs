//! PERMANENT variables: kept in permanent-variables.json and reloaded by a
//! new Session. (A test binary of its own: it changes EPIINFO_HOME.)

use epi_analysis::program::{parse, Session};

#[test]
fn permanent_survives_a_new_session_and_undefine_removes_it() {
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
        assert_eq!(s.data.as_ref().unwrap().column("Saved").unwrap().data.display(0).as_deref(), Some("99"));
        assert!(s.data.as_ref().unwrap().column("Gone").is_none());
    }

    // A new Session reloads Saved from the file; Gone stayed undefined.
    let mut s = Session::new(&data);
    s.run(&parse("READ {a.csv}\nASSIGN Plus = Saved + 1\n").unwrap()).unwrap();
    let saved = s.data.as_ref().unwrap().column("Saved").unwrap();
    assert_eq!(saved.data.display(0).as_deref(), Some("99"));
    assert_eq!(saved.data.display(1).as_deref(), Some("99"));
    assert_eq!(s.data.as_ref().unwrap().column("Plus").unwrap().data.display(0).as_deref(), Some("100"));

    let file = home.join("settings").join("permanent-variables.json");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("\"Saved\""), "{text}");
    assert!(!text.contains("\"Gone\""), "{text}");
}
