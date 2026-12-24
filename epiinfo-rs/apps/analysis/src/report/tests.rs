use super::*;

const PROGRAM: &str = "READ {cases.csv}
HEADER 1 \"Weekly report\"
TYPEOUT \"Cases <5 years & over.\"
HEADER 2 \"Who\"
FREQ ILL
TABLES SEX ILL
GRAPH AGE GRAPHTYPE=\"Column\"";

/// Analysis after a run of `PROGRAM` on three records in `dir`.
fn ran(dir: &std::path::Path) -> App {
	std::fs::write(dir.join("cases.csv"), "ILL,AGE,SEX\nYes,5,F\nNo,7,M\nYes,5,F\n").unwrap();
	let mut app = App::new(None, None);
	app.run_history_example(
		&PROGRAM.replace("cases.csv", &dir.join("cases.csv").display().to_string()),
	);
	app
}

/// The text of one file inside a .docx.
fn inside(docx: &std::path::Path, name: &str) -> String {
	let mut zip = zip::ZipArchive::new(std::fs::File::open(docx).unwrap()).unwrap();
	let mut text = String::new();
	std::io::Read::read_to_string(&mut zip.by_name(name).unwrap(), &mut text).unwrap();
	text
}

#[test]
fn the_window_opens_with_the_programs_title() {
	let dir = tempfile::tempdir().unwrap();
	let report = ran(dir.path()).new_report();
	assert_eq!(report.front.title, "Weekly report");
	assert!(report.path.ends_with(".docx"));
	assert!(!report.front.date.is_empty());
}

#[test]
fn a_word_report_has_headings_text_tables_and_graphs() {
	let dir = tempfile::tempdir().unwrap();
	let mut app = ran(dir.path());
	let mut report = app.new_report();
	report.path = dir.path().join("new folder/week 3").display().to_string();
	report.front.author = "A & B".into();
	assert!(app.save_report(&report), "{}", app.status);
	let file = dir.path().join("new folder/week 3.docx");
	let text = inside(&file, "word/document.xml");
	assert_eq!(text.matches("Weekly report").count(), 1, "the title only once");
	assert!(text.contains(
		r#"<w:pStyle w:val="Heading2"/></w:pPr><w:r><w:rPr></w:rPr><w:t xml:space="preserve">Who<"#
	));
	assert!(text.contains("Cases &lt;5 years &amp; over."));
	assert_eq!(text.matches("<w:tbl>").count(), 1);
	assert!(text.contains("66.67%"));
	assert!(text.contains("Odds ratio"));
	assert!(!text.contains("TABLES SEX ILL"), "commands are left out");
	assert_eq!(text.matches("<w:drawing>").count(), 1);
	assert!(inside(&file, "docProps/core.xml").contains("<dc:creator>A &amp; B<"));
	let mut zip = zip::ZipArchive::new(std::fs::File::open(&file).unwrap()).unwrap();
	let mut png = Vec::new();
	std::io::Read::read_to_end(&mut zip.by_name("word/media/graph1.png").unwrap(), &mut png)
		.unwrap();
	let picture = image::load_from_memory(&png).unwrap();
	assert_eq!((picture.width(), picture.height()), (1800, 960));
}

#[test]
fn a_markdown_report_keeps_its_graphs_beside_it() {
	let dir = tempfile::tempdir().unwrap();
	let mut app = ran(dir.path());
	let mut report = app.new_report();
	report.path = dir.path().join("week 3.md").display().to_string();
	report.follow_ending();
	assert!(app.save_report(&report), "{}", app.status);
	let text = std::fs::read_to_string(dir.path().join("week 3.md")).unwrap();
	assert!(text.starts_with("# Weekly report\n\n"));
	assert!(text.contains("Cases \\<5 years & over."));
	assert!(text.contains("\n### Who\n"));
	assert!(text.contains("| ILL | Frequency | Percent |"));
	assert!(text.contains("(<week 3-graphs/graph1.png>)"));
	assert!(dir.path().join("week 3-graphs/graph1.png").is_file());
}

#[test]
fn a_web_page_report_names_its_author() {
	let dir = tempfile::tempdir().unwrap();
	let mut app = ran(dir.path());
	let mut report = app.new_report();
	report.path = dir.path().join("week.html").display().to_string();
	report.follow_ending();
	report.front.author = "<Ann>".into();
	report.front.date = "3 May".into();
	assert!(app.save_report(&report), "{}", app.status);
	let text = std::fs::read_to_string(dir.path().join("week.html")).unwrap();
	assert!(text.contains("<p class=\"byline\">&lt;Ann&gt; · 3 May</p>"));
	assert!(text.contains("<svg"));
}

#[test]
fn the_ending_and_the_kind_agree() {
	let mut report = SaveReport { path: "/r/week.docx".into(), ..Default::default() };
	report.set_format(Format::Markdown);
	assert_eq!(report.path, "/r/week.md");
	report.path = "/r/week.HTML".into();
	report.follow_ending();
	assert_eq!(report.format, Format::WebPage);
	report.path = "/r/v1.2 May".into();
	report.set_format(Format::Word);
	assert_eq!(report.file(std::path::Path::new("/")), PathBuf::from("/r/v1.2 May.docx"));
}

#[test]
fn letters_xml_forbids_are_left_out() {
	let front = Front { title: "a\u{1}b".into(), ..Default::default() };
	let dir = tempfile::tempdir().unwrap();
	let file = dir.path().join("r.docx");
	std::fs::write(&file, docx::document(&front, &[], &[]).unwrap()).unwrap();
	assert!(inside(&file, "word/document.xml").contains(">ab<"));
}

#[test]
fn a_report_that_cannot_be_written_says_so() {
	let dir = tempfile::tempdir().unwrap();
	let mut app = ran(dir.path());
	std::fs::write(dir.path().join("in-the-way"), "").unwrap();
	let mut report = app.new_report();
	report.path = dir.path().join("in-the-way/week.docx").display().to_string();
	assert!(!app.save_report(&report));
	assert!(app.status.starts_with("Could not save"), "{}", app.status);
}
