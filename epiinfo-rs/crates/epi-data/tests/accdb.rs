//! Access 2007 (.accdb, ACE12) opens through the same extension-based path as
//! .mdb, using jetdb (no mdbtools needed).

use std::path::Path;

fn access2007() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../cdc-epi-info-7/Epi.Data.Office/Resources/Access2007.accdb")
}

/// CDC ships an empty Access 2007 template. It must open through the same
/// extension-based path as .mdb and list its tables (here: none) without error.
#[test]
fn opens_access_2007_accdb() {
    let path = access2007();
    assert!(path.is_file(), "missing {}", path.display());

    // The same extension dispatch the apps use to list a file's parts
    // (forms then tables), with no error.
    let parts = epi_data::parts(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    println!("Access2007.accdb parts: {parts:?}");
    assert!(parts.is_empty(), "expected the empty CDC template, got {parts:?}");

    // READ with nothing chosen is routed to the Access reader: an empty
    // database has no table to choose, rather than being rejected as an
    // unknown file type.
    let err = epi_data::open(&path, None).unwrap_err().to_string();
    assert!(err.contains("choose a table"), "not routed to the Access reader: {err}");
}
