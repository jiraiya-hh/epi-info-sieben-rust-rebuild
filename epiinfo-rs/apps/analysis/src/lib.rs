//! Epi Info Analysis, rebuilt in Rust with egui.
//!
//! The window of Epi Info's "Classic Analysis": a command list on the left
//! (click to insert a template), the program editor below, and the output
//! above it — results as Epi Info lays them out, graphs drawn in place.
//! The current dataset's variables are listed under the commands; clicking
//! one inserts its name at the cursor.
//!
//! Programs run with the same interpreter as `epi run`
//! (`epi_analysis::program`). Run with Ctrl+Enter.
//!
//!   epi-info epi-analysis [program.pgm] [--run] [--theme light|dark] [--screenshot out.png]
//!                         [--dialog COMMAND] (e.g. LOGISTIC or SAVE for Save report)
//!                         [--save-output]      (with --run: also save the output as a web page)

mod panels;
mod program_file;
mod report;
mod results;
mod running;
mod view;

use panels::*;
use program_file::*;
use results::*;

use eframe::egui;
use epi_ui::icons::{self, Icon};
use epi_ui::lang::tr;

mod dialogs;
mod join_dialog;
mod stack_dialog;
use dialogs::{Dialog, Variable, Vars};
use epi_analysis::program::interp::ReadPreview;

type PreviewResult = Result<(Vars, String, ReadPreview), String>;
use epi_analysis::program::{parse, Ask, AskKind, Asker, Progress, RunError, Session, Stmt};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[cfg(test)]
mod command_ref;

/// Command templates, in the folders and order of Epi Info 7's Classic
/// Analysis command tree (user guide ch. 9). CAPITALS are
/// for the user to replace.
type Command<'a> = (&'a str, &'a str, &'a str, &'a str);

const ADDED_IN_SIEBEN: &str = "Not in Epi Info 7 — added in Sieben";

const NOT_IN_EPI_INFO_7: &[(&str, &str)] = &[
	(stack_dialog::LABEL, ADDED_IN_SIEBEN),
	("Remove empty records and variables", ADDED_IN_SIEBEN),
	("Find duplicates", ADDED_IN_SIEBEN),
	("Clean names", ADDED_IN_SIEBEN),
	("Change a value", ADDED_IN_SIEBEN),
	("Clean ages", ADDED_IN_SIEBEN),
	("Clean dates", ADDED_IN_SIEBEN),
	("Clean text", ADDED_IN_SIEBEN),
	("Trim and capitals", ADDED_IN_SIEBEN),
	("Read", "In Epi Info 7, with new: file patterns, file lists, SOURCE=, FILL and PROBLEMS=."),
	("Relate", "In Epi Info 7, with new: ONCE, UNIQUE, FOUND=, repeated-key warnings and the names that did not match."),
	("Merge", "In Epi Info 7, with new: APPEND lists keys it skipped."),
	("Reshape", ADDED_IN_SIEBEN),
	("Keep variables", ADDED_IN_SIEBEN),
	("Drop variables", ADDED_IN_SIEBEN),
	("Rename variable", ADDED_IN_SIEBEN),
	(dialogs::variables::CHANGE_TYPE, ADDED_IN_SIEBEN),
	("Describe", ADDED_IN_SIEBEN),
	("Table 1", ADDED_IN_SIEBEN),
	("Hide", "Not in Epi Info 7 — added in Sieben. Hides variables from wildcard output."),
	("Unhide", "Not in Epi Info 7 — added in Sieben. Restores variables to wildcard output."),
	("Box Plot", ADDED_IN_SIEBEN),
	("Normal Q-Q", ADDED_IN_SIEBEN),
	("T-Test", "Not in Epi Info 7 — added in Sieben. One window for two groups (it writes MEANS) and for paired measurements (TTEST)."),
	("Correlation", "Not in Epi Info 7 — added in Sieben. Pearson and Spearman for two or more numbers."),
	("Nearest", ADDED_IN_SIEBEN),
	("Space-time clusters", ADDED_IN_SIEBEN),
	("Map (Points)", "Not in Epi Info 7 — added in Sieben. Plots coordinates with optional group rings or facility buffers."),
	("Display", "In Epi Info 7, with new: a preview of the first five selected values per variable."),
	("Tables", "In Epi Info 7, with new: Cramér's V and EXACT=ON for large stratified tables."),
	("Means", "In Epi Info 7, with new: eta-squared, 95% confidence intervals per group, group names in t-tests, Shapiro–Wilk tests and Tukey HSD comparisons."),
	("Match", "In Epi Info 7, with new: matched-pair and matched-set analysis in Classic Analysis."),
	("Map (Areas)", "In Epi Info 7, with new: rates from boundary population attributes with custom scales, empirical Bayes smoothing, hotspots and facility overlays."),
	("Linear Regression", "In Epi Info 7, with new: CHECKS=ON to check the model, RESIDUALS diagnostic plots and one-predictor Spearman bootstrap confidence intervals."),
	("Logistic Regression", "In Epi Info 7, with new: coefficients for every level of the first categorical predictor with NOINTERCEPT."),
	("Logistic Regression (Matched)", "In Epi Info 7, with new: exact conditional logistic regression for matched sets with multiple cases."),
	("Kaplan-Meier Survival", "In Epi Info 7, with new: OUTTABLE saves a life table for use in later commands."),
	("Cox Proportional Hazards", "In Epi Info 7, with new: extended Cox models with time-dependent covariates."),
	("Settings", "In Epi Info 7, with new: SET TIMING shows the time for each command."),
	("Ask a question", "In Epi Info 7, with new: DATETIMEFORMAT and TIMEFORMAT input for DIALOG."),
];

const COMMANDS: &[(&str, &[Command<'_>])] = &[
	(
		"Data",
		&[
			("READ", "Open a dataset.", "READ {data.csv}", "READ {data.csv}"),
			("RELATE", "Link records from another table.", "RELATE {lab.csv} ID::CaseID UNIQUE", "RELATE {lab.csv} <key>::<related_key>"),
			("WRITE", "Save variables and records to a file.", "WRITE REPLACE \"Text\" {out.csv} *", "WRITE REPLACE \"Text\" {out.csv} *"),
			("MERGE", "Combine records that share a key.", "MERGE {other.csv} ID::ID APPEND", "MERGE {other.csv} <key>::<key>"),
			("DELETE", "Mark matching records as deleted.", "DELETE Age < 0", "DELETE <variable> < 0"),
			("UNDELETE", "Restore deleted records.", "UNDELETE *", "UNDELETE *"),
			("RESHAPE", "Move repeated measurements between columns and rows.", "RESHAPE LONG Temp_D0 Temp_D3 Temp_D7 TO Day Temp ID=PatientID\nRESHAPE WIDE Temp BY Day ID=PatientID", "RESHAPE LONG <variables> TO <name> <value> ID=<id>"),
			(stack_dialog::LABEL, "Put the records of several files with the same columns into one table.", "READ {clinic_*.csv} SOURCE=Clinic FILL PROBLEMS=OUT", "READ {clinic_*.csv}"),
		],
	),
	(
		"Clean",
		&[
			("CLEANNAMES", "Standardise variable names.", "CLEANNAMES", "CLEANNAMES"),
			("Trim and capitals", "Take away extra spaces, and write capitals one way, in several variables at once.", "ASSIGN Village = PROPERCASE(TRIM(Village))", "ASSIGN <variable> = TRIM(<variable>)"),
			("CLEANTEXT", "Give each word one spelling: capitals, spaces and your own corrections.", "CLEANTEXT Sex TO SexClean\n  \"Female\" = \"F\"\n  \"Male\" = \"M\"\n  \"9\" = (.)\nEND", "CLEANTEXT <variable> TO <new_variable>"),
			("CLEANDATE", "Read typed dates and Excel day numbers as dates, and check them beside a later date.", "CLEANDATE Onset TO OnsetDate BEFORE=VisitDate DAYS=14", "CLEANDATE <variable> TO <new_variable>"),
			("CLEANAGE", "Read ages written as text (8 MONTH, 1yr 3months, 18/12, Miezi 8) as years.", "CLEANAGE AgeText TO AgeYears\nCLEANAGE AgeText TO AgeMonths MONTHS", "CLEANAGE <variable> TO <new_variable>"),
			("Change a value", "Correct one value of one record.", "IF ID = 3 THEN\n  Age = 40\nEND", "IF <ID> = 3 THEN\n  <variable> = 40\nEND"),
			("DUPLICATES", "List records that share the same variable values.", "DUPLICATES PatientID VisitDate", "DUPLICATES variable [variable ...] | DUPLICATES *"),
			("REMOVE EMPTY", "Remove entirely missing records and variables.", "REMOVE EMPTY", "REMOVE EMPTY"),
		],
	),
	(
		"Variables",
		&[
			("DISPLAY", "Show the variables in the dataset.", "DISPLAY DBVARIABLES", "DISPLAY DBVARIABLES"),
			(dialogs::variables::CHANGE_TYPE, "Read a variable as number, text, yes/no, date or groups.", "DEFINE WeightKg NUMERIC\nASSIGN WeightKg = TXTTONUM(WeightText)", "DEFINE <new_variable> NUMERIC\nASSIGN <new_variable> = TXTTONUM(<variable>)"),
			("RECODE", "Group values into new categories.", "RECODE Age TO AgeGroup\n  LOVALUE - 14 = \"Child\"\n  15 - HIVALUE = \"Adult\"\nEND", "RECODE <variable> TO <new_group>\n  LOVALUE - 14 = \"Child\"\n  15 - HIVALUE = \"Adult\"\nEND"),
			("DEFINE", "Create a variable.", "DEFINE Adult NUMERIC", "DEFINE <new_variable> NUMERIC"),
			("ASSIGN", "Set a variable from a calculation.", "ASSIGN AgeInMonths = Age * 12", "ASSIGN <new_variable> = <variable> * 2"),
			("RENAME", "Give a variable a new name.", "RENAME FeverTemp TO Fever", "RENAME <variable> TO <new_name>"),
			("KEEP", "Keep only the specified variables.", "KEEP Age Sex ILL\nKEEP Temp_*", "KEEP <variables>"),
			("DROP", "Remove the specified variables.", "DROP Email HomePhone\nDROP *_D0", "DROP <variables>"),
		],
	),
	(
		"Select/If",
		&[
			("SELECT", "Keep records that meet a condition.", "SELECT Age > 18", "SELECT <variable> > 18"),
			("IF", "Run commands when a condition is true.", "IF Age >= 15 THEN\n  ASSIGN Adult = (+)\nELSE\n  ASSIGN Adult = (-)\nEND", "IF <variable> >= 15 THEN\n  ASSIGN <new_variable> = (+)\nELSE\n  ASSIGN <new_variable> = (-)\nEND"),
			("SORT", "Order the records by a variable.", "SORT Age", "SORT <variable>"),
			("CANCEL SORT", "Return to the original record order.", "CANCEL SORT", "CANCEL SORT"),
		],
	),
	(
		"Graphs",
		&[
			("GRAPH Epi Curve", "Plot cases by date of onset.", "GRAPH ONSET GRAPHTYPE=\"Epi Curve\" INTERVAL=\"1 Days\"", "GRAPH ONSET GRAPHTYPE=\"Epi Curve\" INTERVAL=\"1 Days\""),
			("GRAPH Column", "Compare groups with vertical bars.", "GRAPH Age * Sex GRAPHTYPE=\"Column\"", "GRAPH <variable> * GROUP GRAPHTYPE=\"Column\""),
			("GRAPH Bar", "Compare counts with horizontal bars.", "GRAPH Age GRAPHTYPE=\"Bar\"", "GRAPH <variable> GRAPHTYPE=\"Bar\""),
			("GRAPH Line", "Connect values with a line.", "GRAPH Age GRAPHTYPE=\"Line\"", "GRAPH <variable> GRAPHTYPE=\"Line\""),
			("GRAPH Pie", "Show each category as a share of the total.", "GRAPH Age GRAPHTYPE=\"Pie\"", "GRAPH <variable> GRAPHTYPE=\"Pie\""),
			("GRAPH Scatter", "Plot pairs of measurements.", "GRAPH X Y GRAPHTYPE=\"Scatter\"", "GRAPH X Y GRAPHTYPE=\"Scatter\""),
			("GRAPH Box Plot", "Show the spread of a variable.", "GRAPH Age GRAPHTYPE=\"Box Plot\"", "GRAPH <variable> GRAPHTYPE=\"Box Plot\""),
			("GRAPH Normal Q-Q", "Check whether a number follows a normal curve.", "GRAPH Age GRAPHTYPE=\"Normal Q-Q\"", "GRAPH <variable> GRAPHTYPE=\"Normal Q-Q\""),
		],
	),
	(
		"Maps",
		&[
			("MAP (areas)", "Shade areas by their counts.", "MAP COUNT(ID) District :: {~/Documents/EpiInfo/districts.kml} : Name", "MAP COUNT(<key>) <area> :: {~/Documents/EpiInfo/districts.kml} : <map_key>"),
			("MAP (points)", "Plot locations on a map.", "MAP POINTS Latitude Longitude * Village", "MAP POINTS <latitude> <longitude> * <group>"),
			("NEAREST", "Save the straight-line distance in km to the nearest facility.", r#"NEAREST DistKm NearestFacility = LAT LON :: {facilities.csv} FACILITYNAME="name""#, "NEAREST <distance> [<name>] = <latitude> <longitude> :: {facilities.csv} [FACILITYNAME=\"field\"]"),
			("CLUSTERS", "Save a cluster number for cases linked by distance and date.", "CLUSTERS ClusterID = LAT LON ONSETDATE KM=1 DAYS=14", "CLUSTERS <output> = <latitude> <longitude> <date> KM=<km> DAYS=<days> [MINCASES=<count>]"),
		],
	),
	(
		"Statistics",
		&[
			("LIST", "Show the records and their values.", "LIST *", "LIST *"),
			("FREQ", "Count the records for each value.", "FREQ Age", "FREQ <variable>"),
			("DESCRIBE", "Summarise every variable: missing values, spread and top values.", "DESCRIBE *\nDESCRIBE Age Weight BY Sex", "DESCRIBE *"),
			("TABLE1", "Summarise selected variables in a Table 1.", "TABLE1 Age Sex Occupation FeverTemp BY ILL\nTABLE1 Age Sex BY ILL STATISTIC=MEDIAN PVALUE", "TABLE1 <variable> BY <group>"),
			("SUMMARIZE", "Write summary counts to a table.", "SUMMARIZE N::COUNT() TO Summary", "SUMMARIZE N::COUNT() TO Summary"),
			("TABLES", "Compare an exposure with an outcome.", "TABLES Milk Ill", "TABLES <exposure> OUTCOME"),
			("MATCH", "Analyse matched cases and controls.", "MATCH Milk Ill MATCHVAR = Pair", "MATCH <exposure> <case> MATCHVAR = <matched_set>"),
			("MEANS", "Compare group averages. Add CHECKS=ON to see what the comparison assumes, and what to use instead.", "MEANS Age Sex", "MEANS <variable> GROUP"),
			("TTEST", "Compare two measurements on the same records. Add CHECKS=ON to see what the test assumes, and what to use instead.", "TTEST Before After", "TTEST <first> <second>"),
			("CORRELATE", "See whether two or more numbers move together.", "CORRELATE Age Weight", "CORRELATE <first> <second>"),
		],
	),
	(
		"Advanced Statistics",
		&[
			("REGRESS", "Fit a linear regression. Add CHECKS=ON to check the model: the six plots of R, tests, adjusted means and robust limits. RESIDUALS draws two plots only. One-predictor output includes a seeded Spearman bootstrap CI.", "REGRESS Weight = Age", "REGRESS OUTCOME = PREDICTOR"),
			("LOGISTIC", "Model the odds of an outcome. Add CHECKS=ON to check the fit and see two plots.", "LOGISTIC Ill = Milk Age", "LOGISTIC OUTCOME = <exposure> <variable>"),
			("LOGISTIC (matched)", "Model the odds within matched sets.", "LOGISTIC Ill = Milk MATCHVAR=Pair", "LOGISTIC <case> = <exposure> MATCHVAR=<matched_set>"),
			("KMSURVIVAL", "Estimate survival over time by group.", "KMSURVIVAL Days = Sex * Event (1)", "KMSURVIVAL TIME = GROUP * STATUS (1)"),
			("COXPH", "Model the hazard of an event over time. Add CHECKS=ON to see whether effects change over time.", "COXPH Days = Age * Event (1)", "COXPH TIME = TERM * STATUS (1)"),
		],
	),
	(
		"Output",
		&[
			("HEADER", "Set the report heading.", "HEADER 1 \"Report title\"", "HEADER 1 \"Report title\""),
			("TYPEOUT", "Add a note to the output.", "TYPEOUT \"Note\"", "TYPEOUT \"Note\""),
			("ROUTEOUT", "Send output to a report file.", "ROUTEOUT {~/Documents/EpiInfo/report.html} REPLACE", "ROUTEOUT {~/Documents/EpiInfo/report.html} REPLACE"),
			("CLOSEOUT", "Close the report file.", "CLOSEOUT", "CLOSEOUT"),
		],
	),
	(
		"Hide or Undefine",
		&[
			("HIDE", "Hide a variable from the output.", "HIDE Age", "HIDE <variable>"),
			("UNHIDE", "Show hidden variables again.", "UNHIDE *", "UNHIDE *"),
			("UNDEFINE", "Remove a defined variable.", "UNDEFINE Adult", "UNDEFINE <new_variable>"),
		],
	),
	(
		"User-Defined Commands",
		&[
			("RUNPGM", "Run a saved program.", "RUNPGM {other.pgm}", "RUNPGM {other.pgm}"),
		],
	),
	(
		"User Interaction",
		&[
			("DIALOG", "Ask for a value while the program runs.", "DIALOG \"Oldest age to include?\" MAXAGE NUMERIC TITLETEXT=\"Filter\"\nSELECT Age <= MAXAGE", "DIALOG \"Oldest age to include?\" MAXAGE NUMERIC TITLETEXT=\"Filter\"\nSELECT <variable> <= MAXAGE"),
			("QUIT", "Stop the program.", "QUIT", "QUIT"),
		],
	),
	(
		"Options",
		&[
			("SET", "Choose how Analysis handles records and output.", "SET PROCESS = UNDELETED MISSING = OFF PERCENTS = ON STATISTICS = COMPLETE YN = \"Yes\", \"No\", \"(.)\"", "SET PROCESS = UNDELETED MISSING = OFF PERCENTS = ON STATISTICS = COMPLETE YN = \"Yes\", \"No\", \"(.)\""),
		],
	),
];

/// A piece of output: text, an error, or graph `n` of the last run.
#[derive(Clone)]
enum Block {
	Text(String),
	Timing(String),
	Frequency(epi_analysis::report::FrequencyOutput, String),
	/// A TYPEOUT with formatting: the styled web-page fragment, plus the
	/// plain text for the window.
	Typeout {
		html: String,
		plain: String,
	},
	/// A quiet marker, e.g. "Ran lines 3–4".
	Note(String),
	/// The command whose output follows, e.g. "FREQ Q3Sex".
	Heading(String),
	Error(String),
	Graph(usize),
}

/// A structured piece of output waiting to be placed in the right order.
enum Piece {
	/// The command's line and its text.
	Heading(usize, String),
	Freq(epi_analysis::report::FrequencyOutput),
	Typeout(String),
	Timing,
}

struct RunInfo {
	id: u64,
	/// When the run started, in the computer's local time.
	started: epi_data::DateTime,
	first_command: String,
	source: String,
}

impl RunInfo {
	fn title(&self) -> String {
		let (h, m, s) = self.started.time();
		format!("{} {h:02}:{m:02}:{s:02}  ·  {}", self.started.date(), self.first_command)
	}
}

struct PastOutput {
	run: RunInfo,
	blocks: Vec<Block>,
	graphs: Vec<epi_graph::Chart>,
}

struct App {
	program: String,
	/// The program as last opened or saved: anything else is unsaved work.
	saved_program: String,
	/// The text last written to the recovery file.
	autosaved: String,
	/// The recovery file is this window's: written or read back here, so
	/// it may be removed once the work is saved.
	owns_recovery: bool,
	/// Closing waits for an answer: save, don't save, or cancel.
	ask_close: bool,
	/// The window closes once the chosen file is saved.
	close_after_save: bool,
	cleared: Option<(String, String)>,
	/// The program file (open / save), as typed.
	path: String,
	output: Vec<Block>,
	graphs: Vec<epi_graph::Chart>,
	/// Increases with every run, so graph images are never served stale.
	run_id: u64,
	latest_run: Option<RunInfo>,
	history: Vec<PastOutput>,
	history_example: bool,
	viewed_run: usize,
	/// Runs marked to come back to (their ids), listed first in History.
	bookmarks: std::collections::BTreeSet<u64>,
	/// The program as Run all last ran it, to find what is new in it.
	last_full_run: Option<String>,
	/// A block of the viewed run to scroll to: a new result, or the one
	/// chosen under Output's Jump to.
	jump_to: Option<usize>,
	/// "Oswego: 75 records, 22 variables" and the variables, after a run.
	dataset: Option<(String, Vec<Variable>)>,
	status: String,
	/// The open command dialog, if any.
	dialog: Option<Dialog>,
	/// What the dialogs offer: the dataset's variables and values.
	vars: Vars,
	preview: Option<Receiver<PreviewResult>>,
	read_preview: Option<ReadPreview>,
	/// The last file READ, for the next READ dialog.
	last_read: String,
	vars_from_session: bool,
	/// The session of the last run: running a selection continues it
	/// (data read, records selected, sorted), as in Epi Info.
	session: Option<Session>,
	/// Filter for the variables list.
	var_filter: String,
	/// The "Save report" window, while it is open.
	save_as: Option<report::SaveReport>,
	/// The page saved last, for Open page / Open folder.
	last_saved: Option<PathBuf>,
	/// Keep print pages available to the browser until Analysis closes.
	print_pages: Vec<tempfile::TempPath>,
	shot: Option<epi_ui::shot::Shot>,
	/// A program running in the background (DIALOG can pause it).
	running: Option<Running>,
	/// A DIALOG box waiting for the user.
	asking: Option<Asking>,
	/// For waking the window from the running program.
	ctx: Option<egui::Context>,
	/// The system's Open / Save window.
	files: epi_ui::files::FileWindow,
}

/// Which result Output shows when a run ends.
#[derive(Clone, Copy)]
enum Opens {
	Top,
	/// The command on this line of the program (from 1).
	AtLine(usize),
	/// What this run added after the results already there.
	AtBlock(usize),
}

struct Running {
	opens: Opens,
	done: Receiver<RunResult>,
	questions: Receiver<(Ask, Sender<Option<String>>)>,
	before: usize,
	progress: Arc<Progress>,
	started: Instant,
}

struct RunResult {
	session: Session,
	result: Result<(), RunError>,
	failed_lines: Option<(usize, usize)>,
	vars: Option<Vars>,
	elapsed: Duration,
}

impl Running {
	fn status(&self) -> String {
		let seconds = format!("{:.1}", self.started.elapsed().as_secs_f64());
		let status = match self.progress.current() {
			_ if self.progress.stop.load(Ordering::Relaxed) => {
				tr("Stopping… {seconds} s").into()
			}
			Some((command, line, _)) => {
				tr("Running {command} (line {line})… {seconds} s")
					.replace("{command}", command)
					.replace("{line}", &line.to_string())
			}
			None => tr("Running… {seconds} s").into(),
		};
		status.replace("{seconds}", &seconds)
	}

	fn final_status(&self, result: &RunResult) -> String {
		let completed = self.progress.completed.load(Ordering::Relaxed);
		let status = match &result.result {
			Ok(()) => {
				let message = if completed == 1 {
					tr("Ran 1 command in {seconds} s")
				} else {
					tr("Ran {count} commands in {seconds} s")
				};
				message.replace("{count}", &completed.to_string())
			}
			Err(error) if error.is_stopped() => {
				let total = self.progress.total.load(Ordering::Relaxed);
				tr("Stopped after {count} of {total} commands, {seconds} s")
					.replace("{count}", &completed.to_string())
					.replace("{total}", &total.to_string())
			}
			Err(_) => tr("Stopped at an error after {seconds} s.").into(),
		};
		status.replace("{seconds}", &format!("{:.2}", result.elapsed.as_secs_f64()))
	}
}

struct Asking {
	ask: Ask,
	reply: Sender<Option<String>>,
	answer: String,
}

#[test]
fn saved_program_removes_database_passwords() {
	let source = "READ {postgresql://staff:secret@clinic.example/cases?sslmode=verify-full}:Cases\nREAD \"postgresql://clinic.example/cases?password=secret\"\nLIST *\n";
	assert_eq!(
		program_for_storage(source),
		"READ {postgresql://staff@clinic.example/cases?sslmode=verify-full}:Cases\nREAD \"postgresql://clinic.example/cases?sslmode=require\"\nLIST *\n"
	);
}

fn new_session(base: PathBuf) -> Session {
	let defaults = epi_ui::settings::Defaults::load();
	let mut session = Session::new(base);
	session.timing = defaults.timing;
	session.settings.yes = defaults.yes;
	session.settings.no = defaults.no;
	session.settings.missing = defaults.missing;
	session.settings.percents = defaults.percents;
	session.settings.include_missing = defaults.include_missing;
	use epi_analysis::report::StatisticsLevel;
	session.settings.statistics = match defaults.statistics.as_str() {
		"None" => StatisticsLevel::None,
		"Minimal" => StatisticsLevel::Minimal,
		"Intermediate" => StatisticsLevel::Intermediate,
		_ => StatisticsLevel::Complete,
	};
	use epi_data::sqlite::Scope;
	session.settings.process = match defaults.records.as_str() {
		"Deleted" => Scope::Deleted,
		"All" => Scope::Both,
		_ => Scope::Undeleted,
	};
	session
}

/// The editor's id, stable across frames (to read its cursor).
fn editor_id() -> egui::Id {
	egui::Id::unique("program-editor")
}

impl App {
	/// Start with the program or data file given, or else with the program left
	/// unsaved last time.
	fn new(file: Option<PathBuf>, shot: Option<PathBuf>) -> App {
		let mut app = App {
			program: String::new(),
			saved_program: String::new(),
			autosaved: String::new(),
			owns_recovery: false,
			ask_close: false,
			close_after_save: false,
			cleared: None,
			path: String::new(),
			output: Vec::new(),
			graphs: Vec::new(),
			run_id: 0,
			latest_run: None,
			history: Vec::new(),
			history_example: false,
			viewed_run: 0,
			bookmarks: Default::default(),
			last_full_run: None,
			jump_to: None,
			dataset: None,
			status:
				tr("Write a program below, or pick a command from the menus. Choose Run all to run it.")
					.into(),
			dialog: None,
			vars: Vars::default(),
			preview: None,
			read_preview: None,
			last_read: String::new(),
			vars_from_session: false,
			session: None,
			var_filter: String::new(),
			save_as: None,
			last_saved: None,
			print_pages: Vec::new(),
			shot: shot.map(epi_ui::shot::Shot::new),
			running: None,
			asking: None,
			ctx: None,
			files: Default::default(),
		};
		if let Some(f) = file {
			if !is_data_file(&f) {
				app.path = f.display().to_string();
				app.open();
			} else {
				// a project or data file (from the start window): read it
				if !cfg!(test) {
					epi_ui::recent::add(&f);
				}
				// a project with several forms: start with the first; the
				// status names the others
				let parts = epi_data::parts(&f).unwrap_or_default();
				app.program = match parts.first() {
					Some(form) if parts.len() > 1 => {
						format!("READ {{{}}}:{form}\n", f.display())
					}
					_ => format!("READ {{{}}}\n", f.display()),
				};
				app.status = if parts.len() > 1 {
					format!(
						"Choose Run all to read the data. Other forms here: {}.",
						parts[1..].join(", ")
					)
				} else {
					"Choose Run all to read the data, then add commands below."
						.into()
				};
			}
		}
		app.saved_program.clone_from(&app.program);
		app.autosaved.clone_from(&app.program);
		if app.program.trim().is_empty() && !cfg!(test) && app.shot.is_none() {
			app.recover();
		}
		app
	}

	fn screenshot_step(&mut self, ctx: &egui::Context) {
		let ready = self.running.is_none();
		if let Some(shot) = &mut self.shot {
			shot.step(ctx, 12, ready);
		}
	}
}

/// How wide graphs and maps may grow in Output: Small, Medium (the old
/// fixed size), Large, or the whole pane.
const GRAPH_SIZES: [(&str, f32); 4] =
	[("Small", 600.0), ("Medium", 900.0), ("Large", 1400.0), ("Full width", f32::INFINITY)];

fn graph_size_id() -> egui::Id {
	egui::Id::unique("graph-size")
}

/// The lines a selection touches (chars `a..b` of `program`), whole, with
/// blank lines in front so the parser numbers them as the editor does; and
/// a label ("line 3", "lines 3–5"). `None` when they are empty.
fn needs_data(stmt: &epi_analysis::program::Stmt) -> bool {
	use epi_analysis::program::Stmt::*;
	matches!(
		stmt,
		Select(Some(_))
			| Assign { .. } | If { .. }
			| Recode { .. } | Freq { .. }
			| Tables { .. } | Means { .. }
			| Correlate(_) | CsFreq { .. }
			| CsTables { .. } | CsMeans { .. }
			| Logistic { .. } | KmSurvival { .. }
			| Graph(_) | Display { .. }
			| Hide { .. } | MapAreas { .. }
			| MapPoints { .. } | Match { .. }
			| Delete { .. } | Undelete(_)
			| Summarize { .. } | Merge { .. }
			| Relate { .. } | CleanDate { .. }
			| CleanText { .. } | Write { .. }
			| CoxPh { .. } | Regress { .. }
			| List { .. } | Sort { .. }
			| Table1 { .. }
	)
}

fn selected_lines(program: &str, a: usize, b: usize) -> Option<(String, String)> {
	let chars: Vec<char> = program.chars().collect();
	let (a, b) = (a.min(b).min(chars.len()), a.max(b).min(chars.len()));
	// a selection ending at the start of a line does not take that line
	let b = if b > a && chars.get(b - 1) == Some(&'\n') { b - 1 } else { b };
	let start = chars[..a].iter().rposition(|c| *c == '\n').map_or(0, |i| i + 1);
	let end = chars[b..].iter().position(|c| *c == '\n').map_or(chars.len(), |i| b + i);
	let lines: String = chars[start..end].iter().collect();
	if lines.trim().is_empty() {
		return None;
	}
	let first = chars[..start].iter().filter(|c| **c == '\n').count();
	let count = lines.split('\n').count();
	let label = if count == 1 {
		format!("line {}", first + 1)
	} else {
		format!("lines {}–{}", first + 1, first + count)
	};
	Some((format!("{}{lines}", "\n".repeat(first)), label))
}

/// Open a file or folder with the desktop's default application
/// (`xdg-open` on Linux, `open` on macOS, `explorer` on Windows).
fn open_with_desktop(path: &std::path::Path) -> String {
	let program = if cfg!(target_os = "macos") {
		"open"
	} else if cfg!(target_os = "windows") {
		"explorer"
	} else {
		"xdg-open"
	};
	match std::process::Command::new(program)
		.arg(path)
		.stdin(std::process::Stdio::null())
		.stdout(std::process::Stdio::null())
		.stderr(std::process::Stdio::null())
		.spawn()
	{
		Ok(_) => format!("Opened {}", path.display()),
		Err(e) => format!("Could not open {} ({program}: {e})", path.display()),
	}
}

#[cfg(test)]
#[test]
fn variable_search_matches_the_name_and_form_prompt() {
	let mut column = epi_data::Column::new("Q9Onset", epi_data::ColumnData::Date(Vec::new()));
	let plain = variable_of(&column);
	assert!(plain.matches("q9onset"));
	assert!(!plain.matches("date of onset"));
	column.prompt = Some(" If yes, date of onset ".into());
	let variable = variable_of(&column);
	assert_eq!(variable.prompt.as_deref(), Some("If yes, date of onset"));
	assert!(variable.matches("date of onset"));
	assert!(!variable.matches("date of interview"));
}

impl eframe::App for App {
	fn persist_egui_memory(&self) -> bool {
		self.shot.is_none()
	}

	#[cfg(target_os = "macos")]
	fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
		epi_ui::lifecycle::close_shortcuts(ctx);
	}

	/// One frame of the window. Work finished in the background (a chosen file, a
	/// preview, a run) is taken in first, then the panels are drawn.
	fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
		epi_ui::options::windows(ui.ctx(), true);
		let mut view = false;
		epi_ui::report::bar(ui, "analysis");
		self.files.set_parent(frame);
		let ctx = ui.ctx().clone();
		self.ctx = Some(ctx.clone());
		self.take_file_choice();
		self.closing(&ctx);
		self.autosave();
		if let Some(result) = self.preview.as_ref().and_then(|rx| rx.try_recv().ok()) {
			self.preview = None;
			match result {
				Ok((vars, status, preview)) => {
					self.read_preview = Some(preview);
					self.vars = vars;
					self.vars_from_session = false;
					self.status = status;
				}
				Err(message) => self.status = message,
			}
		}
		self.poll_run();
		if self.running.is_some() {
			ctx.request_repaint_after(Duration::from_millis(100));
			self.stop_shortcut(&ctx);
		}
		self.dialog_box(&ctx);
		self.screenshot_step(&ctx);
		// Ctrl+Shift+Enter: run the selection; Ctrl+Enter: run all
		if ctx.input_mut(|i| {
			i.consume_key(
				egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
				egui::Key::Enter,
			)
		}) {
			self.run_selection(&ctx);
		} else if ctx
			.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter))
		{
			self.run();
		}

		egui::Panel::top("app-bar").show(ui, |ui| {
			ui.add_space(6.0);
			epi_ui::app_bar_with_tools(
				ui,
				"Analysis",
				|ui| {
					if let Some((source, _)) = &self.dataset {
						ui.label(source);
						view = ui
							.button(tr("View data"))
							.on_hover_text(tr("Look around in your browser: sort, filter, search. Nothing is changed."))
							.clicked();
					}
				},
				|ui| timing_option(ui, &mut self.status),
			);
			ui.add_space(4.0);
		});
		if view {
			self.view_data();
		}
		self.command_bar(ui, &ctx);
		self.variables_panel(ui, &ctx);

		self.editor_panel(ui, &ctx);

		self.dialog_window(&ctx);
		self.report_window(&ctx);

		self.output_panel(ui);
	}
}

/// File types handled by READ.
fn is_data_file(path: &std::path::Path) -> bool {
	path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| {
		epi_ui::files::DATA.1.iter().any(|kind| kind.eq_ignore_ascii_case(ext))
	})
}

#[cfg(test)]
#[test]
fn detects_read_file_extensions() {
	for name in [
		"data.DB",
		"data.sqlite",
		"data.SQLite3",
		"data.mdb",
		"data.accdb",
		"data.prj",
		"data.csv",
		"data.txt",
		"data.xlsx",
		"data.xls",
		"data.xlsb",
		"data.xlsm",
		"data.ods",
	] {
		assert!(is_data_file(std::path::Path::new(name)), "{name}");
	}
	for name in ["data.csv.pgm", "script", "data.json", "data.sav", "data.dta"] {
		assert!(!is_data_file(std::path::Path::new(name)), "{name}");
	}
}

pub fn run(mut args: impl Iterator<Item = String>) -> eframe::Result {
	let portable = epi_ui::portable::setup();
	epi_ui::crash::install("analysis");
	let mut history_example = false;
	let (mut file, mut run, mut shot, mut theme, mut dialog, mut save_output) =
		(None, false, None, None, None, false);
	while let Some(a) = args.next() {
		match a.as_str() {
			"--run" => run = true,
			"--history-example" => history_example = true,
			"--dialog" => dialog = args.next(),
			"--save-output" => save_output = true,
			"--screenshot" => shot = args.next().map(PathBuf::from),
			"--theme" => theme = epi_ui::fonts::theme_option(args.next().as_deref()),
			f => file = Some(PathBuf::from(f)),
		}
	}
	let options = eframe::NativeOptions {
		viewport: epi_ui::dock::viewport(epi_ui::dock::Tool::Classic)
			.with_title("Analysis — Epi Info Sieben")
			.with_inner_size([1280.0, 800.0])
			.with_min_inner_size([900.0, 600.0]),
		persist_window: shot.is_none(),
		persistence_path: epi_ui::portable::settings(&portable, "analysis"),
		..epi_ui::lifecycle::native_options()
	};
	eframe::run_native(
		"EpiInfoAnalysis",
		options,
		Box::new(move |cc| {
			epi_ui::fonts::install(&cc.egui_ctx);
			epi_ui::lifecycle::started(&cc.egui_ctx);
			egui_extras::install_image_loaders(&cc.egui_ctx);
			if let Some(t) = theme {
				cc.egui_ctx.set_theme(t);
			}
			let mut app = App::new(file, shot);
			app.ctx = Some(cc.egui_ctx.clone());
			if run {
				app.run();
			}
			if history_example && app.shot.is_some() && !run {
				app.run_history_example("TYPEOUT \"First report\"");
				app.run_history_example("TYPEOUT \"Updated report\"");
				app.viewed_run = 0;
				app.history_example = true;
			}
			app.dialog = dialog.as_deref().and_then(Dialog::for_command);
			if dialog.as_deref() == Some("SAVE") {
				app.save_as = Some(app.new_report());
			}
			if save_output {
				let p = app.suggested_output_path();
				app.save_output_to(&p);
				eprintln!("{}", app.status);
			}
			Ok(Box::new(app))
		}),
	)?;
	epi_ui::report::clean_exit("analysis");
	Ok(())
}

/// The DIALOG box's answer part: Yes/No buttons, a list of choices, or a
/// box to type in (with "Choose…" for files). Returns (the answer when a
/// button gave one, Enter pressed in the box).
fn ask_body(
	ui: &mut egui::Ui,
	a: &mut Asking,
	files: &mut epi_ui::files::FileWindow,
) -> (Option<Option<String>>, bool) {
	let mut done = None;
	let mut enter = false;
	match &a.ask.kind {
		AskKind::Message => {}
		AskKind::YesNo => {
			if let Some(v) = yes_no_buttons(ui) {
				done = Some(Some(v));
			}
		}
		AskKind::Choice(c) => {
			egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
				for v in c {
					ui.radio_value(&mut a.answer, v.clone(), v);
				}
			});
		}
		k => {
			let hint = ask_hint(k);
			ui.horizontal(|ui| {
				let r = ui.add(egui::TextEdit::singleline(&mut a.answer)
					.hint_text(hint.as_str())
					.desired_width(240.0));
				r.request_focus();
				enter = r.lost_focus()
					&& ui.input(|i| i.key_pressed(egui::Key::Enter));
				if let AskKind::File { write, extensions } = k {
					choose_file(
						ui,
						files,
						(a.ask.title.as_str(), a.answer.as_str()),
						write,
						extensions,
					);
				}
			});
		}
	}
	(done, enter)
}

/// Groups shown together under one "More" menu, each under its own
/// Epi Info 7 heading: they hold a few commands each, not needed every day.
const MORE_GROUPS: &[&str] =
	&["Output", "Hide or Undefine", "User-Defined Commands", "User Interaction", "Options"];

/// The "Common" menu: what a first look at an outbreak needs, in the order
/// of the work, after Read data. Each is also in its own menu.
const COMMON: [&str; 12] = [
	"LIST",
	"FREQ",
	"CLEANTEXT",
	"CLEANDATE",
	"DEFINE",
	"ASSIGN",
	"RECODE",
	"SELECT",
	"TABLES",
	"MEANS",
	"GRAPH Epi Curve",
	"WRITE",
];

/// Where a thin line parts the Common menu: look, prepare, compare, save.
const COMMON_BREAKS: &[&str] = &["CLEANTEXT", "TABLES", "WRITE"];

const VARIABLES_BREAKS: &[&str] = &["DEFINE", "RENAME"];

/// Where a thin line parts the Statistics menu: describe, compare
/// proportions, compare means, relate numbers.
const STATISTICS_BREAKS: &[&str] = &["TABLES", "MEANS", "CORRELATE"];

/// The commands of the "Common" menu.
fn common_commands() -> Vec<Command<'static>> {
	let find = |label: &&str| {
		COMMANDS.iter().flat_map(|(_, commands)| *commands).find(|c| c.0 == *label).copied()
	};
	COMMON.iter().filter_map(find).collect()
}

/// The DIALOG box's Yes and No; returns the one clicked.
fn yes_no_buttons(ui: &mut egui::Ui) -> Option<String> {
	let mut clicked = None;
	ui.horizontal(|ui| {
		for v in ["Yes", "No"] {
			if ui.button(v).clicked() {
				clicked = Some(v.to_string());
			}
		}
	});
	clicked
}

/// The hint shown in an empty DIALOG answer box.
fn ask_hint(k: &AskKind) -> String {
	match k {
		AskKind::Number => "a number".to_string(),
		AskKind::Date => "YYYY-MM-DD".to_string(),
		AskKind::DateTime => "YYYY-MM-DD HH:MM".to_string(),
		AskKind::Time => "HH:MM".to_string(),
		AskKind::File { write: true, extensions } => {
			if extensions.is_empty() {
				"file to write, e.g. ~/Documents/EpiInfo/out.csv".to_string()
			} else {
				format!("file to write ({})", extensions.join(", "))
			}
		}
		AskKind::File { write: false, extensions } => {
			if extensions.is_empty() {
				"file to read, e.g. ~/Documents/EpiInfo/data.csv".to_string()
			} else {
				format!("file to read ({})", extensions.join(", "))
			}
		}
		_ => String::new(),
	}
}

/// The DIALOG box's "Choose…" button: open the file window for a file answer.
fn choose_file(
	ui: &mut egui::Ui,
	files: &mut epi_ui::files::FileWindow,
	(title, answer): (&str, &str),
	write: &bool,
	extensions: &[String],
) {
	if ui.button(tr("Choose…")).on_hover_text(tr("Open the file window")).clicked() {
		let exts: Vec<&str> = if extensions.is_empty() {
			(if *write { epi_ui::files::OUTPUT.1 } else { epi_ui::files::DATA.1 })
				.to_vec()
		} else {
			extensions.iter().map(String::as_str).collect()
		};
		let label = if *write { "Files to write" } else { "Data files" };
		let name = if *write {
			Some(epi_ui::files::file_name(answer, "out.csv"))
		} else {
			None
		};
		files.show(
			ui.ctx(),
			"dialog",
			title,
			epi_ui::files::start_dir(answer),
			(label, &exts),
			name.as_deref(),
		);
	}
}

#[cfg(test)]
mod tests;
