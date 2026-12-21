//! Generate the offline reference from the same entries as the command tree.
use super::{tree_name, ADDED_IN_SIEBEN, COMMANDS, NOT_IN_EPI_INFO_7};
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
		"TABLE1" => "TABLE1 summarises the selected records without weights. BY adds group columns and drops records with a missing group. Numbers show mean (SD) by default or median [Q1, Q3] with STATISTIC=MEDIAN. Dates show median [Q1, Q3]. Category percentages use non-missing values. PVALUE uses Welch’s t-test for two means, one-way ANOVA for more than two means, and Kruskal–Wallis for medians and dates. For categories it uses Fisher’s exact test if any expected count is below 5 and Pearson’s chi-square without continuity correction otherwise. If Fisher’s test exceeds its work limit, TABLE1 shows the chi-square p-value with a footnote.",
		"KEEP" | "DROP" => "Use * to match any part of a variable name. READ restores the source variables. At least one variable must remain.",
		"RENAME" => "Choose a name that is unused in the current dataset. READ restores the original names.",
		"RESHAPE" => "LONG moves same-type variables into one value column and carries the other variables along. WIDE makes one record per ID and one column per BY value. It reports duplicate ID and BY pairs and lists dropped variables. WIDE keeps an existing value prefix, so Temp_D0 from LONG comes back as Temp_D0. Use WRITE to save the result.",
		"DESCRIBE" => "List variable names to summarise just those variables. Add BY and a variable name to summarise each group. DESCRIBE uses the selected records and ignores weights.",
		"DISPLAY" => "First values previews up to five selected records per variable (printed only; OUTTABLE keeps its Epi Info 7 columns).",
		"IF" => "In a row-by-row IF, use ASSIGN, DEFINE, RECODE or a nested IF.",
		"KMSURVIVAL" => "OUTTABLE saves the life table.",
		"MEANS" => "OUTTABLE saves group summaries. ANOVA output includes eta-squared.",
		"TTEST" => "Reports the paired mean difference with its 95% CI and Cohen's dz.",
		"QUIT" => "The Analysis window stays open.",
		"READ" => "Use a CSV export for REDCap. SQL Server, MySQL, MongoDB and Web Survey are unavailable.",
		"RUNPGM" => "Reads programs saved in Epi Info 7 projects. Sieben saves new programs as files.",
		"SET" => "STATISTICS changes the detail shown by FREQ and TABLES. SET TIMING = ON shows elapsed time after each command. SET TIMING = OFF hides it (the default).",
		"TYPEOUT" => "Text styles appear in saved HTML. The window shows plain text.",
		"WRITE" => "Access files are read-only. Write to CSV, Excel, SQLite or PostgreSQL.",
		"COXPH" => "Time functions such as AGE :LN(STIME): fit an extended Cox model.",
		"FREQ" => "Code tables show labels by default.",
		"MAP (areas)" => "For rates, use COUNT or SUM with POPULATION=\"attr\", where attr is a population field in the boundary file. PER sets the scale (100, 1000, 10000 or 100000, with 1000 as the default). SMOOTH applies global empirical Bayes smoothing. Choose POPULATION or DENOMINATOR.",
		"MAP (points)" => "Add FACILITIES={facilities.csv} RADIUS=2 to draw a 2 km ring around each facility and count records inside each ring. Choose FACILITIES or RADIUSGROUP.",
		"CLUSTERS" => "Cases can link through other cases. MINCASES defaults to 2.",
		"NEAREST" => "The facility name output and name field are optional.",
		"MATCH" => "Shows exact and mid-p values and keeps zero or infinite odds ratios.",
		"LOGISTIC" => "With NOINTERCEPT, the first categorical predictor keeps every level.",
		"REGRESS" => "With NOINTERCEPT, the first categorical predictor keeps every level. One-predictor output includes a Spearman bootstrap CI (2,000 resamples, seed 20261215).",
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

/// The printed page ("13-72") opens at its place in the full user guide PDF
/// (645 pages): each chapter starts at a fixed offset.
fn guide(page: &str) -> String {
	let at = page.split_once('-').and_then(|(ch, n)| {
		let n: u32 = n.trim().split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()?;
		let offset = match ch.trim() {
			"9" => 345,
			"13" => 510,
			"14" => 601,
			_ => return None,
		};
		Some(n + offset)
	});
	match at {
		Some(at) => format!(r#"<a href="{PDF}#page={at}">p. {page}</a>"#),
		None => format!(r#"<a href="{PDF}">p. {page}</a>"#),
	}
}

fn row(html: &mut String, label: &str, guide: &str, description: &str, example: &str, note: &str) {
	let example = escape(example).replace('\n', "&#10;");
	writeln!(html, "<tr><th scope=\"row\">{}</th><td>{guide}</td><td>{}<pre>{example}</pre>{}</td></tr>", escape(label), escape(description), escape(note)).unwrap();
}

fn data_details(label: &str) -> Option<(&'static str, &'static str, &'static str)> {
	Some(match label {
		"REMOVE EMPTY" => (
			"REMOVE EMPTY",
			"Checks the entire working dataset for records and variables whose values are all missing. Reports both counts. Changes last until the next READ. Use WRITE to save them. In R: janitor::remove_empty().",
			"Epi Info 7 has no REMOVE EMPTY command.",
		),
		"DUPLICATES" => (
			"DUPLICATES variable [variable ...] | DUPLICATES *",
			"Checks the selected records. Use * to compare all variables. Missing values match other missing values in the same variable. The report groups repeat records and shows each group size in DupeCount. If the data already contain DupeCount, its heading gets a numeric suffix in the report. In R: janitor::get_dupes().",
			"Epi Info 7 has no DUPLICATES command.",
		),
		"ROUND" => (
			"ROUND(number [, decimals])",
			"Omit decimals to round to a whole number. Midpoints round away from zero: ROUND(2.5) gives 3 and ROUND(-2.5) gives -3.",
			"Same midpoint rule as Epi Info 7 Classic Analysis. The CDC Rule_Round implementation uses Math.Round with MidpointRounding.AwayFromZero.",
		),
		"EXCELDATE" => (
			"EXCELDATE(number)",
			"Uses the Excel 1900 date system. Serial 1 is 1900-01-01, 59 is 1900-02-28 and 61 is 1900-03-01. Serial 60 (the fictitious 1900-02-29), missing and invalid numbers return missing. The fractional part is time of day and is discarded. In R: janitor::excel_numeric_to_date().",
			"Epi Info 7 has no EXCELDATE function.",
		),
		"CLEANNAMES" => (
			"CLEANNAMES",
			"Read a dataset first. Names use lowercase ASCII letters, digits and underscores. A name beginning with a digit gets an x prefix. Repeated names receive suffixes such as _2. The output lists the old and new names. READ restores the source names. WRITE saves the new names. In R: janitor::clean_names().",
			"Epi Info 7 has no CLEANNAMES command.",
		),
		"READ" | "Combine files" => (
			"READ {file}[:sheet] [ {file}[:sheet] ... ] [SOURCE=column] [FILL] [PROBLEMS=OUT|IN|STOP]",
			"List CSV and Excel files in record order, or use * and ? in a file name to take matching files in name order. SOURCE gives each row the file name without its extension. Headings match by name, ignoring case and extra spaces. FILL allows missing columns and converts conflicting types to text. Completely empty rows and columns, title rows above the headings, and repeated headings are reported. OUT leaves problem rows out, IN keeps them with a Problem column, and STOP ends the read. Use READ Problems to inspect them.",
			"Epi Info 7 lacks file patterns and lists in READ, SOURCE, FILL, PROBLEMS and the Combine files dialog.",
		),
		"TABLES" => (
			"TABLES exposure outcome [STRATAVAR=variable] [WEIGHTVAR=variable] [PSUVAR=variable] [EXACT=ON]",
			"Missing strata are skipped. Fisher and chi-square p-values can differ. When the adjusted exact calculation would exceed 320 million convolution pairs, the report gives Mantel–Haenszel limits and a note.",
			"Sieben reports Cramér's V and adds EXACT=ON to request the exact adjusted limits even when the work limit is exceeded.",
		),
		"MERGE" => (
			"MERGE {file}[:table] current_key::other_key [AND current_key::other_key ...] [APPEND|UPDATE]",
			"APPEND adds records whose keys are absent from the current data. UPDATE copies values into matching records. Omit both options to update matches and add new records. Changes stay in this session until WRITE.",
			"Sieben lists the keys of records skipped by APPEND and can merge CSV, Excel and SQLite data.",
		),
		"RELATE" => (
			"RELATE {file}[:table] current_key::other_key [AND current_key::other_key ...] [ALL|MATCHING] [UNIQUE]",
			"By default or with ALL, current records without a match stay in the data. MATCHING leaves them out. A repeated lookup key repeats each matching record; UNIQUE stops if any lookup key repeats. Related fields with a name already in use get the table or sheet name (or file stem) and a dot before the field name.",
			"Sieben accepts CSV, Excel and SQLite sources, warns about repeated lookup keys, lists unmatched keys, and adds UNIQUE. Epi Info 7 Classic Analysis relates Epi Info 7 projects and uses sequence numbers for duplicate field names.",
		),
		_ => return None,
	})
}

fn data_row(html: &mut String, label: &str, guide: &str, description: &str, example: &str) -> bool {
	let Some((syntax, comments, difference)) = data_details(label) else { return false };
	let (description, syntax, comments, example, difference) = (
		escape(description),
		escape(syntax),
		escape(comments),
		escape(example).replace('\n', "&#10;"),
		escape(difference),
	);
	writeln!(html, "<tr><th scope=\"row\">{}</th><td>{guide}</td><td><b>Description</b><p>{description}</p><b>Syntax</b><pre>{syntax}</pre><b>Comments</b><p>{comments}</p><b>Example</b><pre>{example}</pre><b>Difference from Epi Info 7</b><p>{difference}</p></td></tr>", escape(label)).unwrap();
	true
}

fn function_example(name: &str) -> String {
	let args = match name {
		"AND, OR, XOR, NOT" => return "Age >= 18 AND Ill = (+)".into(),
		n if n.starts_with("Arithmetic") => return "Weight / Height ^ 2".into(),
		n if n.starts_with("Comparisons") => return "Age >= 18".into(),
		"LIKE" => return r#"District LIKE "North*""#.into(),
		"DAY" | "HOUR" | "MONTH" | "YEAR" => "Onset",
		"DAYS" | "HOURS" | "MINUTES" | "MONTHS" | "SECONDS" | "YEARS" => "Onset, Visit",
		"ABS" | "EXP" | "LN" | "LOG" | "TRUNC" => "2.5",
		"EXISTS" | "FILEDATE" => r#""cases.csv""#,
		"FINDTEXT" => r#""North", District"#,
		"FORMAT" => {
			return "FORMAT(Weight, \"0.00\")\nFORMAT(Onset, \"dd mmm yyyy\")".into()
		}
		"NUMTODATE" => "2024, 3, 1",
		"NUMTOTIME" => "9, 30, 0",
		"RECORDCOUNT" | "SYSTEMDATE" | "SYSTEMTIME" => return name.into(),
		"RND" => "1, 7",
		"SUBSTRING" => "District, 1, 3",
		"TXTTODATE" => r#""2024-03-01""#,
		"TXTTONUM" => r#""12.5""#,
		"UPPERCASE" => "District",
		n if n.starts_with("COS,") => return "COS(0)".into(),
		n if n.starts_with("EPIWEEK,") => return "EPIWEEK(Onset)".into(),
		n if n.starts_with("LAGVALUE,") => {
			return "ASSIGN Previous = LAGVALUE(Visit)".into()
		}
		n if n.starts_with("POISSONLCL,") => return "POISSONLCL(5)".into(),
		"ISUNIQUE" => "CaseID",
		n if n.starts_with("SYSTEMLATITUDE,") => return "SYSTEMLATITUDE".into(),
		_ => panic!("Add an example for {name}"),
	};
	format!("{name}({args})")
}

fn functions(html: &mut String) {
	table(html, "Functions and operators", "Function or operator");
	for line in include_str!("../../../docs/chapter-14.md").lines() {
		let cells: Vec<_> = line.trim_matches('|').split('|').map(str::trim).collect();
		let (page, name) = match cells.as_slice() {
			[page, name, "Works", _] => (Some(*page), *name),
			[name, "Works" | "Left out on purpose", _] => (None, *name),
			_ => continue,
		};
		let note = match name.split(',').next().unwrap() {
			"FORMAT" => {
				"System formats use a fixed style regardless of regional settings. VB-style date patterns now work with d dd ddd dddd, m mm mmm mmmm, yy yyyy, and h hh nn ss. Use / - . , : and spaces between parts. Day and month names are in English."
			}
			"NUMTOTIME" => "Time-only values are stored as text.",
			"TXTTODATE" => "Invalid date text gives a missing value.",
			"COS" => "CURRENTUSER gives the login name without the Windows domain.",
			"LAGVALUE" => "LAGVALUE keeps the field’s original type.",
			"POISSONLCL" => "Exact Poisson limits can differ in the last digits.",
			"ISUNIQUE" => "Same as Epi Info 7 (Enter check code)",
			"SYSTEMLATITUDE" => "These Android features are unavailable on desktop.",
			_ => SAME,
		};
		let link = page.map(guide).unwrap_or_else(|| "Unlisted in the guide".into());
		if name == "ROUND" {
			data_row(html, "ROUND", &link, "Round a number to a chosen number of decimal places.", "DEFINE RoundedWeight NUMERIC\nASSIGN RoundedWeight = ROUND(Weight, 1)");
			continue;
		}
		row(html, &name.replace('`', ""), &link, "", &function_example(name), note);
	}
	for (name, example, note) in [
		("DMY", r#"DMY("29/02/2024")"#, "Read day, month, year."),
		("MDY", r#"MDY("02-29-2024")"#, "Read month, day, year."),
		("YMD", r#"YMD("2024.02.29")"#, "Read year, month, day."),
	] {
		row(html, name, ADDED, note, example, "Use four-digit years and /, - or . separators. Invalid dates give a missing value.");
	}
	for (name, example, note) in [
		("FLOORDATE", r#"FLOORDATE(Onset, "week", 2)"#, "First day of a week, month, quarter or year. Weeks start Sunday by default. For weeks, give 1 (Sunday) through 7 (Saturday) to choose a different start."),
		("ADDMONTHS", "ADDMONTHS(Onset, 1)", "Move by a whole number of months. If the day is too large, use the last day of the destination month."),
		("WEEKDAY", "WEEKDAY(Onset)", "Day of the week from 1 (Sunday) through 7 (Saturday)."),
		("QUARTER", "QUARTER(Onset)", "Calendar quarter from 1 (January through March) through 4 (October through December)."),
	] {
		row(html, name, ADDED, "", example, note);
	}

	data_row(
		html,
		"EXCELDATE",
		ADDED,
		"Convert an Excel serial number to a date.",
		"DEFINE VisitDate DATEFORMAT\nASSIGN VisitDate = EXCELDATE(VisitSerial)",
	);
	html.push_str("</tbody></table>\n");
}

fn reference() -> String {
	let style = GUIDE.split_once("<style>").unwrap().1.split_once("</style>").unwrap().0;
	let mut html = format!("<!doctype html>\n<html lang=\"en\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>Classic Analysis reference · Epi Info Sieben</title><style>{style}pre {{ white-space: pre-wrap; overflow-wrap: anywhere; }} td, th {{ vertical-align: top; }}\n</style><h1>Classic Analysis reference</h1>\n<p>Commands and functions work as they do in Epi Info 7. The page number opens the same command in CDC's Epi Info 7 user guide. Where Sieben differs, the last column says how.</p>\n");
	let mut pages = std::collections::HashMap::new();
	for line in CH13.lines().filter(|line| line.starts_with("| 13-")) {
		let mut cells = line.trim_matches('|').split('|').map(str::trim);
		let page = cells.next().unwrap();
		pages.insert(cells.next().unwrap(), page);
	}
	for (group, commands) in COMMANDS {
		table(&mut html, group, "Command");
		for &(label, description, example, _) in *commands {
			if matches!(label, "EXCELDATE" | "ROUND") {
				continue; // Documented under functions.
			}
			let page = pages.get(guide_name(label, group)).copied();
			assert!(
				page.is_some()
					|| matches!(
						label,
						"HEADER" | "MATCH"
							| "MAP (areas)" | "MAP (points)" | "NEAREST"
							| "CLUSTERS" | "TTEST" | "DESCRIBE" | "TABLE1"
							| "RESHAPE" | "KEEP" | "DROP" | "RENAME"
							| "Combine files" | "CLEANNAMES" | "DUPLICATES"
							| "REMOVE EMPTY"
					),
				"Missing page for {label}"
			);
			let added = NOT_IN_EPI_INFO_7.iter().any(|(name, hover)| {
				*name == tree_name(label) && hover.starts_with(ADDED_IN_SIEBEN)
			});
			let mut note = difference(label);
			if (added || page.is_none()) && note == SAME {
				note = "";
			}
			let link = match (added, page, label) {
				(true, _, _) => ADDED.into(),
				(false, Some(page), _) => guide(page),
				// In Epi Info 7 but not in the printed chapter 13.
				(false, None, "HEADER") => guide("9-60"),
				(false, None, _) => "—".into(),
			};
			if !data_row(&mut html, label, &link, description, example) {
				row(&mut html, label, &link, description, example, note);
			}
		}
		html.push_str("</tbody></table>\n");
	}
	functions(&mut html);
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
