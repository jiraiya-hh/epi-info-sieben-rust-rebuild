//! Generate the offline reference from the same entries as the command tree.
use super::COMMANDS;
use std::{fmt::Write, path::Path};

const GUIDE: &str = include_str!("../../launcher/src/guide.html");
const CH13: &str = include_str!("../../../docs/chapter-13.md");
const PDF: &str = "https://stacks.cdc.gov/view/cdc/40256/cdc_40256_DS1.pdf";
const SAME: &str = "Same as Epi Info 7";
const ADDED: &str = "Added in Sieben";

fn difference(name: &str) -> &str {
	match name {
		"ASSIGN" => "The epidemic-week and ID objects are built in. Other Windows DLL calls are unavailable.",
		"DEFINE" => "Permanent variables live in permanent-variables.json.",
		"DELETE" | "UNDELETE" => "On read-only sources, changes last for the session.",
		"DIALOG" => "Input masks are ignored. DBVIEWS lists project forms.",
		"DISPLAY" => "OUTTABLE saves a session table.",
		"IF" => "In a row-by-row IF, use ASSIGN, DEFINE, RECODE or a nested IF.",
		"KMSURVIVAL" => "OUTTABLE saves the life table.",
		"MEANS" => "OUTTABLE saves group summaries.",
		"QUIT" => "The Analysis window stays open.",
		"READ" => "Use a CSV export for REDCap. SQL Server, MySQL, MongoDB and Web Survey are unavailable.",
		"RUNPGM" => "Reads programs saved in Epi Info 7 projects. Sieben saves new programs as files.",
		"SET" => "STATISTICS changes the detail shown by FREQ and TABLES.",
		"TYPEOUT" => "Text styles appear in saved HTML. The window shows plain text.",
		"WRITE" => "Access files are read-only. Write to CSV, Excel, SQLite or PostgreSQL.",
		"COXPH" => "Time functions affect the fitted model.",
		"FREQ" => "Code tables show labels by default.",
		"TABLES" => "Missing strata are skipped. Fisher and chi-square p-values can differ.",
		"MATCH" => "Shows exact and mid-p values and keeps zero or infinite odds ratios.",
		"LOGISTIC" | "REGRESS" => "With NOINTERCEPT, the first categorical predictor keeps every level.",
		"LOGISTIC (matched)" => "Handles more than one case in a matched set.",
		_ => SAME,
	}
}

fn guide_name<'a>(label: &'a str, group: &str) -> &'a str {
	if group == "Graphs" {
		return "GRAPH";
	}
	match label {
		"LOGISTIC (matched)" => "LOGISTIC",
		"DELETE" => "DELETE RECORDS",
		"IF" => "IF / THEN / ELSE",
		"CANCEL SORT" => "CANCEL SELECT / SORT",
		_ => label,
	}
}

fn escape(s: &str) -> String {
	s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn table(html: &mut String, title: &str, column: &str) {
	writeln!(html, "<h2>{title}</h2><table><thead><tr><th>{column}</th><th>Epi Info 7</th><th>In Sieben</th></tr></thead><tbody>").unwrap();
}

fn row(
	html: &mut String,
	label: &str,
	page: Option<&str>,
	description: &str,
	example: &str,
	note: &str,
) {
	let guide = page
		.map(|p| format!(r#"<a href="{PDF}">p. {p}</a>"#))
		.unwrap_or_else(|| ADDED.into());
	let example = escape(example).replace('\n', "&#10;");
	writeln!(html, "<tr><th scope=\"row\">{}</th><td>{guide}</td><td>{}<pre>{example}</pre>{}</td></tr>", escape(label), escape(description), escape(note)).unwrap();
}

fn reference() -> String {
	let style = GUIDE.split_once("<style>").unwrap().1.split_once("</style>").unwrap().0;
	let mut html = format!("<!doctype html>\n<html lang=\"en\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>Classic Analysis reference · Epi Info Sieben</title><style>{style}pre {{ white-space: pre-wrap; overflow-wrap: anywhere; }} td, th {{ vertical-align: top; }}\n</style><h1>Classic Analysis reference</h1>\n");
	let mut pages = std::collections::HashMap::new();
	for line in CH13.lines().filter(|line| line.starts_with("| 13-")) {
		let mut cells = line.trim_matches('|').split('|').map(str::trim);
		let page = cells.next().unwrap();
		pages.insert(cells.next().unwrap(), page);
	}
	for (group, commands) in COMMANDS {
		table(&mut html, group, "Command");
		for &(label, description, example, _) in *commands {
			let page = pages.get(guide_name(label, group)).copied();
			assert!(
				page.is_some()
					|| matches!(
						label,
						"HEADER" | "MATCH" | "MAP (areas)" | "MAP (points)"
					),
				"Missing page for {label}"
			);
			let mut note = difference(label);
			if page.is_none() && note == SAME {
				note = "";
			}
			row(&mut html, label, page, description, example, note);
		}
		html.push_str("</tbody></table>\n");
	}
	html.push_str("</html>\n");
	html
}

#[test]
fn reference_is_current() {
	assert_eq!(
		include_str!("../../../docs/commands.html"),
		reference(),
		"run cargo test -p analysis -- --ignored regen"
	);
}

#[test]
#[ignore]
fn regen() {
	let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/commands.html");
	std::fs::write(path, reference()).unwrap();
}
