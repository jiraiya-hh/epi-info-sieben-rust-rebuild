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
		"Change type" => "Check the values before converting. Date opens Clean dates. Groups opens Recode.",
		"DEFINE" => "Permanent variables live in permanent-variables.json.",
		"DELETE" | "UNDELETE" => "On read-only sources, changes last for the session.",
		"DIALOG" => "Input masks are ignored. DBVIEWS lists project forms.",
		"RECODE" => "For a short list, name each value. An empty box keeps the old value. Give values the same name to join them. ORDER=ON keeps text groups in rule order. WRITE saves the names but not their order.",
		"TABLE1" => "Write (Education) to count each code. TABLE1 summarises the selected records without weights. BY adds group columns and drops records with a missing group. Numbers show mean (SD) by default or median [Q1, Q3] with STATISTIC=MEDIAN. Dates show median [Q1, Q3]. Category percentages use non-missing values. PVALUE uses Welch’s t-test for two means, one-way ANOVA for more than two means, and Kruskal–Wallis for medians and dates. For categories it uses Fisher’s exact test if any expected count is below 5 and Pearson’s chi-square without continuity correction otherwise. If Fisher’s test exceeds its work limit, TABLE1 shows the chi-square p-value with a footnote.",
		"KEEP" | "DROP" => "Use * to match any part of a variable name. READ restores the source variables. At least one variable must remain.",
		"RENAME" => "Choose a name that is unused in the current dataset. READ restores the original names.",
		"RESHAPE" => "LONG moves same-type variables into one value column and carries the other variables along. WIDE makes one record per ID and one column per BY value. It reports duplicate ID and BY pairs and lists dropped variables. WIDE keeps an existing value prefix, so Temp_D0 from LONG comes back as Temp_D0. Use WRITE to save the result.",
		"DESCRIBE" => "List variable names to summarise just those variables. Add BY and a variable name to summarise each group. DESCRIBE uses the selected records and ignores weights.",
		"DISPLAY" => "First values previews up to five selected records per variable (printed only; OUTTABLE keeps its Epi Info 7 columns).",
		"IF" => "In a row-by-row IF, use ASSIGN, DEFINE, RECODE or a nested IF. As in Epi Info 7, a comparison with a missing value is not true, so that record goes to ELSE (and SELECT NOT keeps it). Output says how many. Ask about missing values first with (.), as in IF Age = (.) THEN.",
		"KMSURVIVAL" => "OUTTABLE saves the life table.",
		"MEANS" => "OUTTABLE saves group summaries. ANOVA output includes eta-squared. CHECKS=ON adds Levene, Welch and Games–Howell, and two plots.",
		"TTEST" => "Reports the paired mean difference with its 95% CI and Cohen's dz. CHECKS=ON adds Shapiro–Wilk, the Wilcoxon signed-rank test and a plot.",
		"CORRELATE" => "Pearson and Spearman use complete records for each pair. Two variables also give a scatter plot.",
		"ROUTEOUT" => "To keep results by hand, click Save report… above Output. ROUTEOUT is for a saved program that writes its results to the same file each time, such as a weekly report. A new READ does not end it, as it does in Epi Info 7: use CLOSEOUT.",
		"CLOSEOUT" => "Ends ROUTEOUT. A new READ does not.",
		"QUIT" => "The Analysis window stays open.",
		"READ" => "Dates written 05/02/2026 in CSV files and Excel text cells follow Display > Typing dates, unless a date in the column (25/12/2026) works only one way. Output says how they were read when it matters. Use a CSV export for REDCap. SQL Server, MySQL, MongoDB and Web Survey are unavailable.",
		"RUNPGM" => "Reads programs saved in Epi Info 7 projects. Sieben saves new programs as files.",
		"SET" => "STATISTICS changes the detail shown by FREQ and TABLES. SET TIMING = ON shows elapsed time after each command. SET TIMING = OFF hides it (the default).",
		"TYPEOUT" => "Text styles appear in saved HTML. The window shows plain text.",
		"WRITE" => "Access files are read-only. Write to CSV, Excel, SQLite or PostgreSQL.",
		"COXPH" => "Write (Education) for groups or (Education, REF=2) to compare with group 2. By default the first group is the reference. Time functions such as AGE :LN(STIME): fit an extended Cox model. CHECKS=ON checks the event count, proportional hazards, curvature, overlap and influential records. It draws up to six plots of scaled Schoenfeld residuals. It works with STRATAVAR but not with WEIGHTVAR or time functions.",
		"FREQ" => "Code tables show labels by default.",
		"MAP (areas)" => "For rates, use COUNT or SUM with POPULATION=\"attr\", where attr is a population field in the boundary file. PER sets the scale (100, 1000, 10000 or 100000, with 1000 as the default). SMOOTH applies global empirical Bayes smoothing. Choose POPULATION or DENOMINATOR.",
		"MAP (points)" => "Add FACILITIES={facilities.csv} RADIUS=2 to draw a 2 km ring around each facility and count records inside each ring. Choose FACILITIES or RADIUSGROUP.",
		"CLUSTERS" => "Cases can link through other cases. MINCASES defaults to 2.",
		"NEAREST" => "The facility name output and name field are optional.",
		"MATCH" => "Shows exact and mid-p values and keeps zero or infinite odds ratios.",
		"LOGISTIC" => "Write (Education) for groups or (Education, REF=2) to compare with group 2. By default the first group is the reference. CHECKS=ON checks event counts, separation, curvature, overlap between predictors, influential records, fit and the area under the ROC curve. It draws mean residuals and Cook’s distance. Use it without MATCHVAR or WEIGHTVAR. With NOINTERCEPT, the first categorical predictor keeps every level.",
		"REGRESS" => "Write (Education) for groups or (Education, REF=2) to compare with group 2. By default the first group is the reference. CHECKS=ON draws the six plots of R's plot(lm(), which = 1:6) and tests what the model assumes; it does not work with WEIGHTVAR or NOINTERCEPT. With NOINTERCEPT, the first categorical predictor keeps every level. One-predictor output includes a Spearman bootstrap CI (2,000 resamples, seed 20261215) for up to 20,000 records.",
		"LOGISTIC (matched)" => "Handles more than one case in a matched set. REF chooses the comparison group.",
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

/// The "In R:" line of a command: the R function that does the same work, or
/// nothing.
fn r_line(label: &str) -> String {
	let name = label.split(',').next().unwrap();
	let equivalent = match name {
		"READ" | "Combine files" => "dplyr::bind_rows() or purrr::map_dfr(.id = …) to stack files.",
		"RELATE" => "dplyr::left_join(), or inner_join() with MATCHING. The left_join() relationship = \"many-to-one\" check is similar to UNIQUE, which also checks lookup keys with no match.",
		"MERGE" => "dplyr::rows_upsert() by default, rows_update() for UPDATE or rows_insert() for APPEND. APPEND skips keys that already exist.",
		"CLEANNAMES" => "janitor::clean_names().",
		"REMOVE EMPTY" => "janitor::remove_empty().",
		"DUPLICATES" => "janitor::get_dupes().",
		"EXCELDATE" => "janitor::excel_numeric_to_date().",
		"ROUND" => "janitor::round_half_up() uses the same midpoint rule. Base R round() rounds halves to even, so round(2.5) gives 2.",
		"Change type" => "as.numeric(), as.character(), as.logical(), as.Date(), factor().",
		"DEFINE" | "ASSIGN" => "dplyr::mutate().",
		"RECODE" => "dplyr::case_when() or cut().",
		"SELECT" => "dplyr::filter().",
		"SORT" => "dplyr::arrange().",
		"KEEP" | "DROP" => "dplyr::select().",
		"RENAME" => "dplyr::rename().",
		"RESHAPE" => "tidyr::pivot_longer() or tidyr::pivot_wider().",
		"SUMMARIZE" => "dplyr::group_by() then summarise().",
		"FREQ" => "dplyr::count() or table().",
		"TABLES" => "table() with chisq.test(), or epitools for measures such as risk ratios.",
		"MEANS" => "dplyr::group_by() then summarise(mean(…)), t.test() or aov().",
		"CORRELATE" => "cor.test().",
		"DESCRIBE" => "skimr::skim().",
		"TABLE1" => "gtsummary::tbl_summary().",
		"REGRESS" => "lm().",
		"LOGISTIC" => "glm(…, family = binomial).",
		"KMSURVIVAL" => "survival::survfit().",
		"COXPH" => "survival::coxph(ties = \"breslow\"), survival::cox.zph().",
		name if name.starts_with("GRAPH ") => "ggplot2.",
		"MAP (areas)" => "spdep::localG() for HOTSPOTS and spdep::EBest() for SMOOTH.",
		"DMY" => "lubridate::dmy().",
		"MDY" => "lubridate::mdy().",
		"YMD" => "lubridate::ymd().",
		"FLOORDATE" => "lubridate::floor_date().",
		"ADDMONTHS" => "lubridate’s %m+% with months().",
		"WEEKDAY" => "lubridate::wday().",
		"TRIM" => "stringr::str_squish().",
		"PROPERCASE" => "stringr::str_to_title().",
		"REPLACE" => "stringr::str_replace_all() with fixed().",
		"QUARTER" => "lubridate::quarter().",
		"YEAR" => "lubridate::year().",
		"MONTH" => "lubridate::month().",
		"DAY" => "lubridate::day().",
		"EPIWEEK" => "lubridate::epiweek().",
		"DAYS" | "MONTHS" | "YEARS" => "Use lubridate::interval() and %/% to count whole units.",
		"SYSTEMDATE" => "Sys.Date().",
		"NUMTODATE" => "lubridate::make_date().",
		"FORMAT" => "format(), using R patterns such as %d %b %Y for dates.",
		name if name.starts_with("Arithmetic") => "Add days with a Date expression such as Onset + 7.",
		_ => return String::new(),
	};
	format!("<p>In R: {}</p>", escape(equivalent))
}

fn row(html: &mut String, label: &str, guide: &str, description: &str, example: &str, note: &str) {
	let example = escape(example).replace('\n', "&#10;");
	let r = r_line(label);
	writeln!(html, "<tr><th scope=\"row\">{}</th><td>{guide}</td><td>{}<pre>{example}</pre>{}{r}</td></tr>", escape(label), escape(description), escape(note)).unwrap();
}

/// For the commands Epi Info 7 lacks or does differently: how to write it, what
/// it does, and how it differs from Epi Info 7.
fn data_details(label: &str) -> Option<(&'static str, &'static str, &'static str)> {
	Some(match label {
		"REMOVE EMPTY" => (
			"REMOVE EMPTY",
			"Checks the entire working dataset for records and variables whose values are all missing. Reports both counts. Changes last until the next READ. Use WRITE to save them.",
			"Epi Info 7 has no REMOVE EMPTY command.",
		),
		"DUPLICATES" => (
			"DUPLICATES variable [variable ...] | DUPLICATES *",
			"Checks the selected records. Use * to compare all variables. Missing values match other missing values in the same variable. The report groups repeat records and shows each group size in DupeCount. If the data already contain DupeCount, its heading gets a numeric suffix in the report.",
			"Epi Info 7 has no DUPLICATES command.",
		),
		"ROUND" => (
			"ROUND(number [, decimals])",
			"Omit decimals to round to a whole number. Midpoints round away from zero: ROUND(2.5) gives 3 and ROUND(-2.5) gives -3.",
			"Same midpoint rule as Epi Info 7 Classic Analysis. The CDC Rule_Round implementation uses Math.Round with MidpointRounding.AwayFromZero.",
		),
		"EXCELDATE" => (
			"EXCELDATE(number)",
			"Uses the Excel 1900 date system. Serial 1 is 1900-01-01, 59 is 1900-02-28 and 61 is 1900-03-01. Serial 60 (the fictitious 1900-02-29), missing and invalid numbers return missing. The fractional part is time of day and is discarded.",
			"Epi Info 7 has no EXCELDATE function.",
		),
		"Change a value" => (
			"IF ID = value THEN\n  variable = new value\nEND",
			"The window under Clean writes this for you. Choose the record by a column that is different for every record; the window shows the record and its value now. It refuses when no record or more than one has the value, because IF would change them all. The note above the command keeps the old value. If no column is different for every record, Number the records adds one with GROUPROWINDEX(). The file itself is not changed: use WRITE to save the corrected data.",
			"Epi Info 7 has the IF command but not this window.",
		),
		"CLEANDATE" => (
			"CLEANDATE variable TO new_variable [FIRSTYEAR=year] [BEFORE=later_date [DAYS=n] [SWAP]]",
			"Reads typed dates (25/12/2024, 25-12-2024, 2024-12-25, 18-Dec-17, December 25, 2024) and Excel day numbers (45545), also mixed in one column, as dates. 0 and text that is not a date become missing, and Output lists the text. A date with a two-digit year, such as 09-28-93, is read only with FIRSTYEAR, the first of the hundred years it can mean: with FIRSTYEAR=1927, 93 is 1993, 26 is 2026 and 27 is 1927. Output says so; without FIRSTYEAR, 18-Dec-17 is read as Excel does, 1930 to 2029. BEFORE names a date that comes on the same day or later, such as the visit after an onset. It adds a second variable, new_variable + Check, with OK, No date, After ..., Over n days before (only with DAYS), or Day and month swapped? when the date fits only the other way round. SWAP makes that swap. The old variable stays as it is.",
			"Epi Info 7 has no CLEANDATE command.",
		),
		"Trim and capitals" => (
			"ASSIGN variable = TRIM(variable)\nASSIGN variable = UPPERCASE(TRIM(variable))\nASSIGN variable = LOWERCASE(TRIM(variable))\nASSIGN variable = PROPERCASE(TRIM(variable))",
			"The window under Clean lists the text variables with the number of records that will change, and writes one line for each that you tick. TRIM takes away spaces before and after and makes repeated spaces inside one. PROPERCASE writes North Hill; McDonald becomes Mcdonald and DC becomes Dc, so look at names and codes afterwards. The values are changed in the program, not in the file: use WRITE to save them. To correct single words, use Clean text.",
			"Epi Info 7 has UPPERCASE, but not TRIM, LOWERCASE, PROPERCASE or this window.",
		),
		"CLEANTEXT" => (
			"CLEANTEXT variable TO new_variable\n  \"old\" = \"new\"\n  \"old\" = (.)\nEND",
			"Removes extra spaces and gives words that differ only in capitals their most frequent spelling. The lines are your corrections; (.) means missing. Without corrections, leave out END. Output lists every change and the words that look almost the same, which it does not change. In the window, Standard list compares the words with a CSV or Excel file of right names; the command keeps only your corrections. The old variable stays as it is.",
			"Epi Info 7 has no CLEANTEXT command.",
		),
		"CLEANNAMES" => (
			"CLEANNAMES [STYLE=PASCAL|SNAKE]",
			"Read a dataset first. PASCAL writes PatientLastName, as the Epi Info 7 User Guide advises for field names; N goes before a leading digit. SNAKE writes patient_last_name, as is usual in R and REDCap; x goes before a leading digit. CLEANNAMES alone means SNAKE, so older programs give the same names. Only the letters A to Z, digits and underscores are used. Repeated names receive suffixes such as _2. The output lists the old and new names. READ restores the source names. WRITE saves the new names.",
			"Epi Info 7 has no CLEANNAMES command.",
		),
		"READ" | "Combine files" => (
			"READ {file}[:sheet] [ {file}[:sheet] ... ] [SOURCE=column] [FILL] [PROBLEMS=OUT|IN|STOP]\nREAD {file}[:sheet] HEADER=row",
			"HEADER=5 takes the headings of one CSV or Excel file from row 5, as the spreadsheet numbers it, and leaves out the rows above. Without it no row is left out, and the output suggests a row when another looks like the headings. A heading used twice gets a number, such as Type_2. List CSV and Excel files in record order, or use * and ? in a file name to take matching files in name order. SOURCE gives each row the file name without its extension. Headings match by name, ignoring case and extra spaces. FILL allows missing columns and converts conflicting types to text. Completely empty rows and columns, title rows above the headings, repeated headings, totals and remarks under the table are left out and reported. A total is a row whose first filled cell says Total, Subtotal, Grand total or Sum, or an unnamed last row that is the sum of the rows above. OUT leaves problem rows out, IN keeps them with a Problem column, and STOP ends the read. Use READ Problems to inspect them.",
			"Epi Info 7 lacks file patterns and lists in READ, SOURCE, FILL, PROBLEMS and the Combine files dialog.",
		),
		"TABLES" => (
			"TABLES exposure outcome [STRATAVAR=variable] [WEIGHTVAR=variable] [PSUVAR=variable] [EXACT=ON]",
			"A 2 by 2 table keeps its usual order so ORDER=ON cannot reverse a risk or odds ratio. Missing strata are skipped. Fisher and chi-square p-values can differ. When the adjusted exact calculation would exceed 320 million convolution pairs, the report gives Mantel–Haenszel limits and a note.",
			"Sieben reports Cramér's V and adds EXACT=ON to request the exact adjusted limits even when the work limit is exceeded.",
		),
		"MERGE" => (
			"MERGE {file}[:table] [HEADER=row] current_key::other_key [AND current_key::other_key ...] [APPEND|UPDATE]",
			"Use READ to open the main data. Give the key in each file, with the current key first. Use AND between key pairs when all pairs must match. APPEND adds records whose keys are absent from the current data and reports skipped keys. UPDATE copies non-missing values into matching records. HEADER=5 takes the other file's headings from row 5 (CSV or Excel). Omit both options to update matches and add new records. Output reports how many records were updated and added. Use WRITE to save the result.",
			"Epi Info 7 changes the table opened by READ. Sieben merges in memory. Use WRITE to save the result. Sieben lists the keys skipped by APPEND and can merge CSV, Excel and SQLite data.",
		),
		"RELATE" => (
			"RELATE {file}[:table] [HEADER=row] current_key::other_key [AND current_key::other_key ...] [ALL|MATCHING] [ONCE|UNIQUE] [FOUND=new_variable]",
			"Use READ to open the main data. Key names may differ between files. Use AND between key pairs when all pairs must match. By default or with ALL, unmatched current records stay and their lookup values are missing. MATCHING leaves them out. A repeated lookup key repeats each matching record. ONCE links each record once and leaves out the fields that differ between the rows of one key. UNIQUE stops if a lookup key repeats. HEADER=5 takes the other file's headings from row 5 (CSV or Excel). FOUND adds a Yes/No variable: Yes where the key was found. Lookup key columns are omitted. If a lookup field name is already in use, Sieben adds the table or sheet name (or filename without the extension) and a dot, as in villages.Site. Run another RELATE to add fields from another table. Use WRITE to save the combined data.",
			"Sieben accepts CSV, Excel and SQLite sources, warns about repeated lookup keys, lists unmatched keys, and adds ONCE, UNIQUE and FOUND. Sieben keeps unmatched current records by default. Epi Info 7 Classic Analysis relates Epi Info 7 projects, needs ALL to keep unmatched current records and uses sequence numbers for duplicate field names.",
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
	let r = r_line(label);
	writeln!(html, "<tr><th scope=\"row\">{}</th><td>{guide}</td><td><b>Description</b><p>{description}</p><b>Syntax</b><pre>{syntax}</pre><b>Comments</b><p>{comments}</p><b>Example</b><pre>{example}</pre><b>Difference from Epi Info 7</b><p>{difference}</p>{r}</td></tr>", escape(label)).unwrap();
	true
}

fn function_example(name: &str) -> String {
	let args = match name {
		"AND, OR, XOR, NOT" => return "Age >= 18 AND Ill = (+)".into(),
		n if n.starts_with("Arithmetic") => return "Weight / Height ^ 2\nOnset + 7".into(),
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

/// The table of functions and operators, made from the feature list in
/// docs/chapter-14.md so the two cannot disagree.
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
			"TXTTODATE" => "Invalid date text gives a missing value, and Output lists it.",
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
		("TRIM", "TRIM(Village)", "Removes spaces at both ends and makes repeated spaces inside one. Use it with UPPERCASE to make a key for RELATE."),
		("PROPERCASE", "PROPERCASE(Village)", "Writes each word with a capital: North Hill. Ng'ombe stays Ng'ombe; McDonald becomes Mcdonald."),
		("REPLACE", "REPLACE(Phone, \"-\", \"\")", "Changes every \"-\" in the text; \"\" takes it out. Capitals count. If nothing is left, the value is missing."),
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

/// The whole command reference as one web page, in the look of the user guide.
/// It fails when a command has no page in docs/chapter-13.md.
fn reference() -> String {
	let style = GUIDE.split_once("<style>").unwrap().1.split_once("</style>").unwrap().0;
	let mut html = format!("<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>Classic Analysis reference · Epi Info Sieben</title><style>{style}pre {{ white-space: pre-wrap; overflow-wrap: anywhere; }} td, th {{ vertical-align: top; }}\n</style></head><body><h1>Classic Analysis reference</h1>\n<p>Commands and functions work as they do in Epi Info 7. The page number opens the same command in CDC's Epi Info 7 user guide. Where Sieben differs, the last column says how.</p>\n");
	let mut pages = std::collections::HashMap::new();
	for line in CH13.lines().filter(|line| line.starts_with("| 13-")) {
		let mut cells = line.trim_matches('|').split('|').map(str::trim);
		let page = cells.next().unwrap();
		pages.insert(cells.next().unwrap(), page);
	}
	for (group, commands) in COMMANDS {
		table(&mut html, group, "Command");
		for &(label, description, example, _) in *commands {
			if label == "EXCELDATE" {
				continue; // Documented under functions.
			}
			let page = pages.get(guide_name(label, group)).copied();
			assert!(
				page.is_some()
					|| matches!(
						label,
						"HEADER" | "MATCH"
							| "MAP (areas)" | "MAP (points)" | "NEAREST"
							| "CLUSTERS" | "TTEST" | "CORRELATE" | "DESCRIBE"
							| "TABLE1" | "RESHAPE" | "KEEP" | "DROP" | "RENAME"
							| "Combine files" | "CLEANNAMES" | "DUPLICATES"
							| "REMOVE EMPTY" | "Change type" | "CLEANAGE"
							| "CLEANDATE" | "CLEANTEXT" | "Trim and capitals"
							| "Change a value"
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
			let example = match label {
				"RELATE" => "READ {patients.csv}\nRELATE {villages.csv} VillageID::VillageID",
				"MERGE" => "READ {patients.csv}\nMERGE {updates.csv} PatientID::PatientID UPDATE",
				_ => example,
			};
			if !data_row(&mut html, label, &link, description, example) {
				row(&mut html, label, &link, description, example, note);
			}
		}
		html.push_str("</tbody></table>\n");
	}
	table(&mut html, "Named commands", "Command");
	row(
		&mut html,
		"CMD / CALL",
		"—",
		"CMD stores a block for the session. CALL runs it by name.",
		"CMD Demo\n  TYPEOUT \"called\"\nEND\nCALL Demo",
		"Unknown names and recursive calls report errors.",
	);
	html.push_str("</tbody></table>\n");
	functions(&mut html);
	html.push_str("</body></html>\n");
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
