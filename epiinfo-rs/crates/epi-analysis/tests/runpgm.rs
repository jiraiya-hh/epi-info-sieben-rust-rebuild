//! RUNPGM's project library: RUNPGM "Name" runs a program saved in the
//! project READ; RUNPGM {project}:Name runs one saved in another project.

use std::path::PathBuf;

fn dir() -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("runpgm");
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A SQLite project with a `metaPrograms` row. Our own schema has no
/// metaPrograms table (reading is enough), so this test adds one by hand,
/// in Epi Info 7's layout: Name and Content.
fn project(name: &str) -> PathBuf {
    let path = dir().join(name);
    let _ = std::fs::remove_file(&path);
    let mut p = epi_data::project::Project::create(&path, "Survey").unwrap();
    let f = p.add_form("Cases").unwrap();
    p.add_field(
        "Cases",
        f.pages[0].page_id,
        &epi_data::project::FieldDef::new("Ill", "Ill", epi_data::project::FieldType::YesNo),
    )
    .unwrap();
    drop(p);

    let db = epi_data::db::Db::sqlite(&path).unwrap();
    db.batch(
        "CREATE TABLE metaPrograms (ProgramId INTEGER PRIMARY KEY, Name TEXT NOT NULL, Content TEXT NOT NULL,
         Comment TEXT, DateCreated TEXT, DateModified TEXT, Author TEXT)",
    )
    .unwrap();
    db.exec(
        "INSERT INTO metaPrograms (Name, Content) VALUES (?1, ?2)",
        &[
            epi_data::db::Val::Text("Library".into()),
            epi_data::db::Val::Text("TYPEOUT \"ran the library program\"\n".into()),
        ],
    )
    .unwrap();
    path
}

fn run(s: &mut epi_analysis::program::Session, src: &str) -> Result<(), String> {
    let p = epi_analysis::program::parse(src).map_err(|e| e.to_string())?;
    s.run(&p).map_err(|e| e.to_string())
}

#[test]
fn runpgm_runs_a_program_saved_in_the_open_project() {
    let path = project("library.db");
    let mut s = epi_analysis::program::Session::new(dir());
    run(&mut s, &format!("READ {{{}}}:Cases\nRUNPGM \"Library\"\n", path.display())).unwrap();
    assert!(s.output.contains("ran the library program"), "{}", s.output);
}

#[test]
fn runpgm_runs_a_program_saved_in_another_project() {
    let path = project("other.db");
    let mut s = epi_analysis::program::Session::new(dir());
    run(&mut s, &format!("RUNPGM {{{}}}:Library\n", path.display())).unwrap();
    assert!(s.output.contains("ran the library program"), "{}", s.output);
}

#[test]
fn runpgm_missing_library_name_keeps_the_file_error() {
    let path = project("missing.db");
    let mut s = epi_analysis::program::Session::new(dir());
    run(&mut s, &format!("READ {{{}}}:Cases\n", path.display())).unwrap();
    let e = run(&mut s, "RUNPGM \"NoSuch\"\n").unwrap_err();
    assert!(e.contains("NoSuch"), "{e}");
}
