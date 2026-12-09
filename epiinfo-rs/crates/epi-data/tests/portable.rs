//! The portable app's paths: with EPIINFO_DOCS / EPIINFO_HOME / EPIINFO_TEMP
//! set (as epi_ui::portable does), Epi Info's folder, the home folder and
//! temporary files all stay inside the app's Data folder. (A test binary
//! of its own: it changes the environment.)

use std::path::PathBuf;

#[test]
fn everything_stays_in_the_data_folder() {
    let data = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("usb/EpiInfo/Data");
    std::fs::create_dir_all(data.join("temp")).unwrap();
    std::env::set_var("EPIINFO_DOCS", &data);
    std::env::set_var("EPIINFO_HOME", &data);
    std::env::set_var("EPIINFO_TEMP", data.join("temp"));
    let here = PathBuf::from("/somewhere");
    assert_eq!(epi_data::resolve(&here, "~/Documents/EpiInfo/demo.db"), data.join("demo.db"));
    assert_eq!(epi_data::resolve(&here, "~/Documents/EpiInfo/Templates"), data.join("Templates"));
    assert_eq!(epi_data::resolve(&here, "~/Documents/EpiInfo"), data);
    assert_eq!(epi_data::resolve(&here, "~/notes.csv"), data.join("notes.csv"));
    assert_eq!(
        epi_data::resolve(&here, "~/Documents/EpiInfoOther/x.csv"),
        data.join("Documents/EpiInfoOther/x.csv")
    );
    assert_eq!(epi_data::resolve(&here, "data.csv"), here.join("data.csv"));
    assert_eq!(epi_data::temp_dir(), data.join("temp"));
    // an .mdb opened while portable converts inside Data/temp, and cleans up
    if let Some(dir) = std::env::var_os("EPI_SAMPLES").map(PathBuf::from) {
        let m = epi_data::mdb::MdbProject::open(&dir.join("Sample/Sample.mdb")).unwrap();
        assert!(m.sqlite_file().starts_with(data.join("temp")));
        drop(m);
        assert_eq!(std::fs::read_dir(data.join("temp")).unwrap().count(), 0);
    }
}
