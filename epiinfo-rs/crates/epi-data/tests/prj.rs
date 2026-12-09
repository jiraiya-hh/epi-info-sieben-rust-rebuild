//! A .prj (an Epi Info 7 project file) is read through the data file beside
//! it, EI7's default layout: the same base name, .mdb first.

use std::path::{Path, PathBuf};

fn sample_mdb() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../cdc-epi-info-7/Epi.Core/Projects/Sample/Sample.mdb")
}

#[test]
fn prj_reads_the_data_file_beside_it() {
    let mdb = sample_mdb();
    assert!(mdb.is_file(), "missing {}", mdb.display());

    let dir = std::env::temp_dir().join(format!("epi-prj-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let name_mdb = dir.join("Name.mdb");
    let name_prj = dir.join("Name.prj");
    std::fs::copy(&mdb, &name_mdb).unwrap();
    std::fs::write(
        &name_prj,
        r#"<Project id="..." name="Name" location=".">
  <CollectedData><Database connectionString="(encrypted)" dataDriver="Epi.Data.Office.AccessDBFactory, Epi.Data.Office" /></CollectedData>
</Project>"#,
    )
    .unwrap();

    let via_prj =
        epi_data::parts(&name_prj).unwrap_or_else(|e| panic!("{}: {e}", name_prj.display()));
    let via_mdb =
        epi_data::parts(&name_mdb).unwrap_or_else(|e| panic!("{}: {e}", name_mdb.display()));
    assert_eq!(via_prj, via_mdb);

    let prj = epi_data::open(&name_prj, Some("Oswego"))
        .unwrap_or_else(|e| panic!("{}: {e}", name_prj.display()));
    let direct = epi_data::open(&name_mdb, Some("Oswego"))
        .unwrap_or_else(|e| panic!("{}: {e}", name_mdb.display()));
    assert_eq!(prj.rows(), direct.rows());
    assert_eq!(prj.names(), direct.names());

    let _ = std::fs::remove_file(&name_prj);
    let _ = std::fs::remove_file(&name_mdb);
    let _ = std::fs::remove_dir(&dir);
}
