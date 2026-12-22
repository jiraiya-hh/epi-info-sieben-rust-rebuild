// a window program on Windows: no console window beside it
#![cfg_attr(windows, windows_subsystem = "windows")]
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
//!   epi-analysis [program.pgm] [--run] [--theme light|dark] [--screenshot out.png]
//!                [--dialog COMMAND]   (open a command's dialog at start, e.g. LOGISTIC; SAVE: the save box)
//!                [--save-output]      (with --run: also save the output as a web page)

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
use std::sync::atomic::{AtomicBool, Ordering};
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
	("Convert Excel dates", ADDED_IN_SIEBEN),
	("Clean names", ADDED_IN_SIEBEN),
	("Clean ages", ADDED_IN_SIEBEN),
	("Read", "In Epi Info 7, with new: file patterns, file lists, SOURCE=, FILL and PROBLEMS=."),
	("Relate", "In Epi Info 7, with new: UNIQUE, repeated-key warnings and a list of unmatched keys."),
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
	("T-Test", "Not in Epi Info 7 — added in Sieben. Compares paired measurements."),
	("Nearest", ADDED_IN_SIEBEN),
	("Space-time clusters", ADDED_IN_SIEBEN),
	("Map (Points)", "Not in Epi Info 7 — added in Sieben. Plots coordinates with optional group rings or facility buffers."),
	("Display", "In Epi Info 7, with new: a preview of the first five selected values per variable."),
	("Tables", "In Epi Info 7, with new: Cramér's V and EXACT=ON for large stratified tables."),
	("Means", "In Epi Info 7, with new: eta-squared, 95% confidence intervals per group, group names in t-tests, Shapiro–Wilk tests and Tukey HSD comparisons."),
	("Match", "In Epi Info 7, with new: matched-pair and matched-set analysis in Classic Analysis."),
	("Map (Areas)", "In Epi Info 7, with new: rates from boundary population attributes with custom scales, empirical Bayes smoothing, hotspots and facility overlays."),
	("Linear Regression", "In Epi Info 7, with new: RESIDUALS diagnostic plots and one-predictor Spearman bootstrap confidence intervals."),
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
			(stack_dialog::LABEL, "Stack records from CSV or Excel files in order.", "READ {clinic_*.csv} SOURCE=Clinic FILL PROBLEMS=OUT", "READ {clinic_*.csv}"),
		],
	),
	(
		"Clean",
		&[
			("REMOVE EMPTY", "Remove entirely missing records and variables.", "REMOVE EMPTY", "REMOVE EMPTY"),
			("DUPLICATES", "List records that share the same variable values.", "DUPLICATES PatientID VisitDate", "DUPLICATES variable [variable ...] | DUPLICATES *"),
			("ROUND", "Round a number to a chosen number of decimal places.", "DEFINE RoundedWeight NUMERIC\nASSIGN RoundedWeight = ROUND(Weight, 1)", "DEFINE RoundedWeight NUMERIC\nASSIGN RoundedWeight = ROUND(Weight, 1)"),
			("EXCELDATE", "Convert an Excel serial number to a date.", "DEFINE VisitDate DATEFORMAT\nASSIGN VisitDate = EXCELDATE(VisitSerial)", "DEFINE VisitDate DATEFORMAT\nASSIGN VisitDate = EXCELDATE(VisitSerial)"),
			("CLEANNAMES", "Standardise variable names.", "CLEANNAMES", "CLEANNAMES"),
			("CLEANAGE", "Read ages written as text (8 MONTH, 1yr 3months, 18/12, Miezi 8) as years.", "CLEANAGE AgeText TO AgeYears\nCLEANAGE AgeText TO AgeMonths MONTHS", "CLEANAGE <variable> TO <new_variable>"),
			("RESHAPE", "Move repeated measurements between columns and rows.", "RESHAPE LONG Temp_D0 Temp_D3 Temp_D7 TO Day Temp ID=PatientID\nRESHAPE WIDE Temp BY Day ID=PatientID", "RESHAPE LONG <variables> TO <name> <value> ID=<id>"),
		],
	),
	(
		"Variables",
		&[
			("DEFINE", "Create a variable.", "DEFINE Adult NUMERIC", "DEFINE <new_variable> NUMERIC"),
			("UNDEFINE", "Remove a defined variable.", "UNDEFINE Adult", "UNDEFINE <new_variable>"),
			("ASSIGN", "Set a variable from a calculation.", "ASSIGN AgeInMonths = Age * 12", "ASSIGN <new_variable> = <variable> * 2"),
			("RECODE", "Group values into new categories.", "RECODE Age TO AgeGroup\n  LOVALUE - 14 = \"Child\"\n  15 - HIVALUE = \"Adult\"\nEND", "RECODE <variable> TO <new_group>\n  LOVALUE - 14 = \"Child\"\n  15 - HIVALUE = \"Adult\"\nEND"),
			("DISPLAY", "Show the variables in the dataset.", "DISPLAY DBVARIABLES", "DISPLAY DBVARIABLES"),
			("DESCRIBE", "Summarise every variable: missing values, spread and top values.", "DESCRIBE *\nDESCRIBE Age Weight BY Sex", "DESCRIBE *"),
			("KEEP", "Keep only the specified variables.", "KEEP Age Sex ILL\nKEEP Temp_*", "KEEP <variables>"),
			("DROP", "Remove the specified variables.", "DROP Email HomePhone\nDROP *_D0", "DROP <variables>"),
			("RENAME", "Give a variable a new name.", "RENAME FeverTemp TO Fever", "RENAME <variable> TO <new_name>"),
			(dialogs::variables::CHANGE_TYPE, "Read a text column as dates or numbers (e.g. Excel's 18-Dec-17).", "DEFINE OnsetDate DATEFORMAT\nASSIGN OnsetDate = TXTTODATE(OnsetText)", "DEFINE <new_variable> DATEFORMAT\nASSIGN <new_variable> = TXTTODATE(<variable>)"),
			("HIDE", "Hide a variable from the output.", "HIDE Age", "HIDE <variable>"),
			("UNHIDE", "Show hidden variables again.", "UNHIDE *", "UNHIDE *"),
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
			("TABLES", "Compare an exposure with an outcome.", "TABLES Milk Ill", "TABLES <exposure> OUTCOME"),
			("MEANS", "Compare group averages.", "MEANS Age Sex", "MEANS <variable> GROUP"),
			("SUMMARIZE", "Write summary counts to a table.", "SUMMARIZE N::COUNT() TO Summary", "SUMMARIZE N::COUNT() TO Summary"),
			("MATCH", "Analyse matched cases and controls.", "MATCH Milk Ill MATCHVAR = Pair", "MATCH <exposure> <case> MATCHVAR = <matched_set>"),
			("TTEST", "Compare two measurements on the same records.", "TTEST Before After", "TTEST <first> <second>"),
		],
	),
	(
		"Advanced Statistics",
		&[
			("REGRESS", "Fit a linear regression. Add RESIDUALS to plot model diagnostics. One-predictor output includes a seeded Spearman bootstrap CI.", "REGRESS Weight = Age", "REGRESS OUTCOME = PREDICTOR"),
			("LOGISTIC", "Model the odds of an outcome.", "LOGISTIC Ill = Milk Age", "LOGISTIC OUTCOME = <exposure> <variable>"),
			("LOGISTIC (matched)", "Model the odds within matched sets.", "LOGISTIC Ill = Milk MATCHVAR=Pair", "LOGISTIC <case> = <exposure> MATCHVAR=<matched_set>"),
			("KMSURVIVAL", "Estimate survival over time by group.", "KMSURVIVAL Days = Sex * Event (1)", "KMSURVIVAL TIME = GROUP * STATUS (1)"),
			("COXPH", "Model the hazard of an event over time.", "COXPH Days = Age * Event (1)", "COXPH TIME = TERM * STATUS (1)"),
		],
	),
	(
		"Output",
		&[
			("HEADER", "Set the report heading.", "HEADER 1 \"Report title\"", "HEADER 1 \"Report title\""),
			("TYPEOUT", "Add a note to the output.", "TYPEOUT \"Note\"", "TYPEOUT \"Note\""),
			("ROUTEOUT", "Send output to a report file.", "ROUTEOUT {~/Documents/EpiInfo/report.html} REPLACE", "ROUTEOUT {~/Documents/EpiInfo/report.html} REPLACE"),
			("CLOSEOUT", "Close the report file.", "CLOSEOUT", "CLOSEOUT"),
			("TABLE1", "Summarise selected variables in a Table 1.", "TABLE1 Age Sex Occupation FeverTemp BY ILL\nTABLE1 Age Sex BY ILL STATISTIC=MEDIAN PVALUE", "TABLE1 <variable> BY <group>"),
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
	Heading(String),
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
	/// A heading of the viewed run to scroll to (Output's Jump to).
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
	/// The "Save as web page" box, open with this file name.
	save_as: Option<String>,
	/// The page saved last, for Open page / Open folder.
	last_saved: Option<PathBuf>,
	/// Keep print pages available to the browser until Analysis closes.
	print_pages: Vec<tempfile::TempPath>,
	shot: Option<Screenshot>,
	/// A program running in the background (DIALOG can pause it).
	running: Option<Running>,
	/// A DIALOG box waiting for the user.
	asking: Option<Asking>,
	/// For waking the window from the running program.
	ctx: Option<egui::Context>,
	/// The system's Open / Save window.
	files: epi_ui::files::FileWindow,
}

struct Running {
	done: Receiver<RunResult>,
	questions: Receiver<(Ask, Sender<Option<String>>)>,
	before: usize,
	progress: Arc<Progress>,
	started: Instant,
}

struct RunResult {
	session: Session,
	result: Result<(), RunError>,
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

struct Screenshot {
	path: PathBuf,
	frames: u32,
	requested: bool,
	done: Arc<AtomicBool>,
}

/// Keep credentials out of saved and recovery programs. READ and the other
/// file commands accept addresses in braces or double quotes.
fn program_for_storage(program: &str) -> String {
	let mut saved = String::new();
	let mut rest = program;
	while let Some(start) = rest.find(['{', '"']) {
		let close = if rest.as_bytes()[start] == b'{' { '}' } else { '"' };
		saved.push_str(&rest[..=start]);
		rest = &rest[start + 1..];
		if !epi_data::db::is_url(rest) {
			continue;
		}
		let end = rest.find([close, '\r', '\n']).unwrap_or(rest.len());
		saved.push_str(&epi_data::postgres_security::stored_address(&rest[..end]));
		rest = &rest[end..];
	}
	saved.push_str(rest);
	saved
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
			jump_to: None,
			dataset: None,
			status:
				tr("Write a program below, or pick a command on the left. Choose Run all to run it.")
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
			shot: shot.map(|path| Screenshot {
				path,
				frames: 0,
				requested: false,
				done: Arc::new(AtomicBool::new(false)),
			}),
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

	fn base_dir(&self) -> PathBuf {
		let p = PathBuf::from(self.path.trim());
		match p.parent() {
			Some(d) if !self.path.trim().is_empty() && !d.as_os_str().is_empty() => {
				d.to_path_buf()
			}
			_ => std::env::current_dir().unwrap_or_default(),
		}
	}

	fn open(&mut self) {
		match std::fs::read_to_string(self.path.trim()) {
			Ok(s) => {
				self.cleared = None;
				self.saved_program.clone_from(&s);
				self.program = s;
				self.status = format!("Opened {}", self.path.trim());
			}
			Err(e) => self.status = format!("Could not open {}: {e}", self.path.trim()),
		}
	}

	fn save(&mut self) -> bool {
		if self.path.trim().is_empty() {
			self.status =
				"Type a file name (e.g. outbreak.pgm) in the box first.".into();
			return false;
		}
		match std::fs::write(self.path.trim(), program_for_storage(&self.program)) {
			Ok(()) => {
				self.status = format!("Saved {}", self.path.trim());
				self.saved_program.clone_from(&self.program);
				true
			}
			Err(e) => {
				self.status = format!("Could not save {}: {e}", self.path.trim());
				false
			}
		}
	}

	/// Typed work not yet saved to a file.
	fn unsaved(&self) -> bool {
		self.program.trim() != self.saved_program.trim()
	}

	/// The recovery file: unsaved work is kept here as it is typed, so a
	/// crash or a hasty close loses nothing.
	fn recovery_file() -> Option<PathBuf> {
		epi_ui::settings::dir().map(|d| d.join("analysis-unsaved.pgm7"))
	}

	fn keeps_recovery(&self) -> bool {
		self.unsaved() && !self.program.trim().is_empty()
	}

	/// The text changed, or it was saved or given up ("Don't save") since the
	/// recovery file was written.
	fn autosave_due(&self) -> bool {
		self.autosaved != self.program || (self.owns_recovery && !self.keeps_recovery())
	}

	/// Keep the recovery file in step with the editor (none when saved).
	fn autosave(&mut self) {
		if cfg!(test) || self.shot.is_some() || !self.autosave_due() {
			return;
		}
		self.autosaved.clone_from(&self.program);
		let Some(file) = Self::recovery_file() else { return };
		if self.keeps_recovery() {
			if let Some(dir) = file.parent() {
				let _ = std::fs::create_dir_all(dir);
			}
			self.owns_recovery =
				std::fs::write(&file, program_for_storage(&self.program)).is_ok();
		} else if std::mem::take(&mut self.owns_recovery) {
			let _ = std::fs::remove_file(&file);
		}
	}

	/// The program left unsaved last time, put back in the editor.
	fn recover(&mut self) {
		let Some(text) = Self::recovery_file()
			.and_then(|f| std::fs::read_to_string(f).ok())
			.filter(|t| !t.trim().is_empty())
		else {
			return;
		};
		self.program = text;
		self.autosaved.clone_from(&self.program);
		self.owns_recovery = true;
		self.status =
			tr("Your unsaved program from last time is back. Save it, or Clear it.")
				.into();
	}

	/// Close asked: with unsaved work, ask first.
	fn closing(&mut self, ctx: &egui::Context) {
		if self.shot.is_none()
			&& ctx.input(|i| i.viewport().close_requested())
			&& self.unsaved() && !self.program.trim().is_empty()
		{
			ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
			self.ask_close = true;
		}
		if !self.ask_close {
			return;
		}
		let mut answer = None;
		egui::Modal::new(egui::Id::unique("analysis-close")).show(ctx, |ui| {
			ui.heading(tr("Save changes to the program?"));
			ui.label(tr(
				"If you don't save, the program is gone when Analysis closes.",
			));
			ui.add_space(8.0);
			ui.horizontal(|ui| {
				if ui.button(tr("Save")).clicked() {
					answer = Some(1);
				}
				if ui.button(tr("Don't save")).clicked() {
					answer = Some(2);
				}
				if ui.button(tr("Cancel")).clicked()
					|| ui.input(|i| i.key_pressed(egui::Key::Escape))
				{
					answer = Some(0);
				}
			});
		});
		match answer {
			Some(1) => {
				self.ask_close = false;
				if self.path.trim().is_empty() {
					self.close_after_save = true;
					self.files.show(
						ctx,
						"save",
						"Save the program",
						epi_ui::files::start_dir(""),
						epi_ui::files::PROGRAM,
						Some("analysis.pgm"),
					);
				} else if self.save() {
					self.close_now(ctx);
				}
			}
			Some(2) => {
				self.ask_close = false;
				self.saved_program.clone_from(&self.program);
				self.autosave();
				self.close_now(ctx);
			}
			Some(_) => self.ask_close = false,
			None => {}
		}
	}

	fn close_now(&mut self, ctx: &egui::Context) {
		self.saved_program.clone_from(&self.program);
		self.autosave();
		ctx.send_viewport_cmd(egui::ViewportCommand::Close);
	}

	/// Run the whole program in a fresh session (output cleared).
	fn run(&mut self) {
		let src = self.program.clone();
		self.execute(&src, true, None);
	}

	/// Run a small, non-interactive program for the history example.
	fn run_history_example(&mut self, source: &str) {
		self.program = source.into();
		self.run();
		let worker = self.running.take().expect("example program started");
		let result = worker.done.recv().expect("example program finished");
		self.finish(worker, result);
	}

	/// Run the selected lines (or the cursor's line) in the current session,
	/// adding to the output. The lines keep their numbers in error messages.
	fn run_selection(&mut self, ctx: &egui::Context) {
		let chars = self.program.chars().count();
		let (a, b) = egui::text_edit::TextEditState::load(ctx, editor_id())
			.and_then(|s| s.cursor.char_range())
			.map(|r| {
				let (x, y) = (
					r.primary.index.0.min(chars),
					r.secondary.index.0.min(chars),
				);
				(x.min(y), x.max(y))
			})
			.unwrap_or((chars, chars));
		let Some((src, label)) = selected_lines(&self.program, a, b) else {
			self.status = "Nothing to run on this line; select some commands.".into();
			return;
		};
		let needs_read = self.session.as_ref().is_none_or(|s| s.data.is_none())
			&& parse(&src)
				.is_ok_and(|p| p.first().is_some_and(|cmd| needs_data(&cmd.stmt)));
		if needs_read {
			if let Some(read) = self.program.lines().find(|l| parse(l).is_ok_and(|p| matches!(p.as_slice(), [cmd] if matches!(cmd.stmt, epi_analysis::program::Stmt::Read { .. } | epi_analysis::program::Stmt::ReadStack(_))))) {
				self.execute(&format!("{read}\n{src}"), false, Some(format!("the first READ, then {label}")));
				return;
			}
		}
		self.execute(&src, false, Some(label));
	}

	fn execute(&mut self, src: &str, fresh: bool, label: Option<String>) {
		if self.running.is_some() {
			self.status = "Still running the last program…".into();
			return;
		}
		let started = Instant::now();
		self.preview = None;
		self.archive_output(!fresh);
		if fresh {
			self.session = None;
			self.vars_from_session = false;
		}
		self.run_id += 1;
		let program = parse(src);
		let first_line = program
			.as_ref()
			.ok()
			.and_then(|commands| commands.first())
			.and_then(|command| src.lines().nth(command.line.saturating_sub(1)))
			.or_else(|| src.lines().find(|line| !line.trim().is_empty()));
		self.latest_run = Some(RunInfo {
			id: self.run_id,
			started: epi_data::DateTime::local_now(),
			first_command: first_line.map_or_else(
				|| "Empty program".into(),
				|line| program_for_storage(line).trim().chars().take(100).collect(),
			),
			source: program_for_storage(src),
		});
		let program = match program {
			Ok(p) => p,
			Err(e) => {
				self.output.push(Block::Error(format!(
					"{e}. No commands ran in this run."
				)));
				self.status = tr("Syntax error after {seconds} s. See Output.")
					.replace(
						"{seconds}",
						&format!("{:.2}", started.elapsed().as_secs_f64()),
					);
				return;
			}
		};
		let base = self.base_dir();
		let mut session = self.session.take().unwrap_or_else(|| new_session(base));
		if let Some(ctx) = &self.ctx {
			session.display_date_order = epi_ui::fonts::date_order(ctx);
		}
		if let Some(l) = &label {
			self.output.push(Block::Note(format!("Ran {l}")));
		}
		session.read_preview = self.read_preview.take();
		session.command_context = Some(epi_ui::crash::replace_command);
		session.frequency_output = Some(Vec::new());
		session.typeout_output = Some(Vec::new());
		session.timing_output = Some(Vec::new());
		session.command_output = Some(Vec::new());
		let before = session.output.len();
		// DIALOG questions come to the window; the program waits for the answer
		let (qtx, qrx) = channel::<(Ask, Sender<Option<String>>)>();
		let wake = self.ctx.clone();
		session.asker = Some(Asker(Box::new(move |q: &Ask| {
			let (tx, rx) = channel();
			qtx.send((q.clone(), tx)).ok()?;
			if let Some(c) = &wake {
				c.request_repaint();
			}
			rx.recv().ok().flatten()
		})));
		let (dtx, drx) = channel();
		let wake = self.ctx.clone();
		// These commands leave column names, types and source values unchanged.
		let reuse_vars = self.vars_from_session
			&& program.iter().all(|cmd| {
				matches!(
					cmd.stmt,
					Stmt::Freq { .. }
						| Stmt::Select(_) | Stmt::Sort { .. } | Stmt::Tables(
						epi_analysis::program::TablesSpec { .. }
					) | Stmt::Means { .. }
				)
			});
		let cached = reuse_vars.then(|| self.vars.clone());
		let progress = Arc::new(Progress::default());
		session.set_progress(progress.clone());
		std::thread::spawn(move || {
			let result = session.run(&program);
			let elapsed = started.elapsed();
			let vars = cached.or_else(|| session.data.as_ref().map(vars_of));
			let _ = dtx.send(RunResult { session, result, vars, elapsed });
			if let Some(c) = wake {
				c.request_repaint();
			}
		});
		self.running =
			Some(Running { done: drx, questions: qrx, before, progress, started });
	}

	/// Pick up a question or the end of the running program.
	fn poll_run(&mut self) {
		let Some(run) = &self.running else { return };
		if self.asking.is_none() {
			if let Ok((ask, reply)) = run.questions.try_recv() {
				let answer = match &ask.kind {
					AskKind::Choice(c) => {
						c.first().cloned().unwrap_or_default()
					}
					_ => String::new(),
				};
				self.asking = Some(Asking { ask, reply, answer });
			}
		}
		let Ok(result) = run.done.try_recv() else { return };
		// the file read: offered next time, and on the start window's list
		if let Some(f) = result.session.source_file() {
			self.last_read =
				epi_data::postgres_security::stored_address(&f.to_string_lossy());
			if !cfg!(test) {
				epi_ui::recent::add(f);
			}
		}
		let run = self.running.take().expect("running");
		self.asking = None;
		self.finish(run, result);
	}

	fn stop_shortcut(&self, ctx: &egui::Context) {
		let Some(run) = &self.running else { return };
		if self.asking.is_some()
			|| self.dialog.is_some()
			|| self.ask_close || self.save_as.is_some()
			|| self.files.is_open()
			|| epi_ui::options::windows_open(ctx)
			|| egui::Popup::is_any_open(ctx)
		{
			return;
		}
		if ctx.input_mut(|i| {
			i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
				|| i.consume_key(egui::Modifiers::CTRL, egui::Key::Period)
		}) {
			run.progress.stop.store(true, Ordering::Relaxed);
		}
	}

	/// The DIALOG box.
	fn dialog_box(&mut self, ctx: &egui::Context) {
		let Some(a) = &mut self.asking else { return };
		let mut done: Option<Option<String>> = None;
		egui::Window::new(a.ask.title.clone())
			.collapsible(false)
			.resizable(false)
			.anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
			.show(ctx, |ui| {
				ui.label(&a.ask.prompt);
				ui.add_space(6.0);
				let (answered, enter) = ask_body(ui, a, &mut self.files);
				if answered.is_some() {
					done = answered;
				}
				ui.add_space(6.0);
				ui.horizontal(|ui| {
					if !matches!(a.ask.kind, AskKind::YesNo)
						&& (ui.button(tr("OK")).clicked() || enter)
					{
						done = Some(Some(a.answer.clone()));
					}
					if !matches!(a.ask.kind, AskKind::Message)
						&& ui.button(tr("Cancel")).clicked()
					{
						done = Some(None);
					}
				});
			});
		if let Some(answer) = done {
			let a = self.asking.take().expect("asking");
			let _ = a.reply.send(answer);
		}
	}

	/// Show what a finished run printed and drew.
	fn finish(&mut self, run: Running, result: RunResult) {
		self.status = run.final_status(&result);
		let RunResult { mut session, result, vars, .. } = result;
		self.vars_from_session = vars.is_some();
		if let Some(vars) = vars {
			self.vars = vars;
		}
		session.asker = None;
		// "[graph n: title]" lines mark where each graph goes; FREQ, MEANS and
		// TYPEOUT ranges carry their own richer pieces, in the order they ran.
		let mut start = run.before;
		let mut pieces: Vec<(std::ops::Range<usize>, Piece)> = Vec::new();
		for table in session.frequency_output.take().unwrap_or_default() {
			let range = table.range.clone();
			pieces.push((range, Piece::Freq(table)));
		}
		for typed in session.typeout_output.take().unwrap_or_default() {
			let range = typed.range.clone();
			pieces.push((range, Piece::Typeout(typed.html)));
		}
		pieces.extend(session
			.timing_output
			.take()
			.unwrap_or_default()
			.into_iter()
			.map(|range| (range, Piece::Timing)));
		let source = self.latest_run.as_ref().map(|r| r.source.clone()).unwrap_or_default();
		pieces.extend(
			command_headings(&session.output, start, &session.command_output.take().unwrap_or_default(), &source)
				.into_iter()
				.map(|(at, text)| (at..at, Piece::Heading(text))),
		);
		// a heading comes before anything else starting at the same place
		pieces.sort_by_key(|a| (a.0.start, !matches!(a.1, Piece::Heading(_))));
		for (range, piece) in pieces {
			append_output(&mut self.output, &session.output[start..range.start]);
			match piece {
				Piece::Heading(text) => self.output.push(Block::Heading(text)),
				Piece::Freq(table) => {
					let plain = session.output[range.clone()].to_owned();
					self.output.push(Block::Frequency(table, plain));
				}
				Piece::Timing => self.output.push(Block::Timing(
					session.output[range.clone()].to_owned(),
				)),
				Piece::Typeout(html) => {
					let plain = session.output[range.clone()].to_owned();
					self.output.push(Block::Typeout { html, plain });
				}
			}
			start = range.end;
		}
		append_output(&mut self.output, &session.output[start..]);
		self.graphs = session.graphs.clone();
		self.dataset = session.data.as_ref().map(|d| {
			let vars = d
				.columns
				.iter()
				.map(variable_of)
				.collect();
			let records = match &session.selected {
				Some(mask) => format!(
					"{} of {} records selected",
					mask.iter().filter(|v| **v).count(),
					d.rows()
				),
				None => format!("{} records", d.rows()),
			};
			(
				format!(
					"{}{records}, {} variables",
					session.data_name
						.as_ref()
						.map(|s| format!("{s} · "))
						.unwrap_or_default(),
					d.columns.len()
				),
				vars,
			)
		});
		if let Err(error) = result {
			if !error.is_stopped() {
				self.output.push(Block::Error(error.to_string()));
			}
		}
		self.session = Some(session);
	}

	/// Keep the displayed results before a new run or Clear changes them.
	fn archive_output(&mut self, append: bool) {
		let blocks =
			if append { self.output.clone() } else { std::mem::take(&mut self.output) };
		let graphs =
			if append { self.graphs.clone() } else { std::mem::take(&mut self.graphs) };
		if let Some(run) = self.latest_run.take() {
			self.history.push(PastOutput { run, blocks, graphs });
		}
		self.viewed_run = self.history.len();
	}

	fn viewed_output(&self) -> (&[Block], &[epi_graph::Chart], Option<&RunInfo>) {
		self.history
			.get(self.viewed_run)
			.map_or((&self.output, &self.graphs, self.latest_run.as_ref()), |page| {
				(&page.blocks, &page.graphs, Some(&page.run))
			})
	}

	/// Save the output (results and graphs) as a web page that opens in any
	/// browser and prints: next to the program, or in the working folder.
	/// Where saved output goes by default, always the same folder so it is
	/// easy to find: ~/Documents/EpiInfo/<program>-output.html.
	fn suggested_output_path(&self) -> String {
		let stem = PathBuf::from(self.path.trim())
			.file_stem()
			.map(|s| s.to_string_lossy().to_string())
			.filter(|s| !s.is_empty());
		epi_ui::settings::Defaults::load()
			.working_folder()
			.join(format!("{}-output.html", stem.as_deref().unwrap_or("analysis")))
			.to_string_lossy()
			.into_owned()
	}

	/// Print the output shown: its web page, opened to print in the browser.
	fn print_output(&mut self) {
		use std::io::Write;
		let (blocks, graphs, run) = self.viewed_output();
		let html = output_html(
			"Analysis output",
			blocks,
			graphs,
			run.map_or("", |run| &run.source),
		)
		.replacen("<body>", "<body onload=\"window.print()\">", 1);
		let page = tempfile::Builder::new()
			.prefix("sieben-output-")
			.suffix(".html")
			.tempfile_in(epi_data::temp_dir())
			.and_then(|mut f| {
				f.write_all(html.as_bytes()).map(|()| f.into_temp_path())
			});
		match page {
			Ok(page) => {
				self.status = open_with_desktop(&page);
				self.print_pages.push(page);
			}
			Err(e) => {
				self.status =
					format!("Could not prepare the output for printing: {e}")
			}
		}
	}

	/// Save the output as a web page at `written` (as typed: ~ allowed,
	/// ".html" added when missing, folders created).
	fn save_output_to(&mut self, written: &str) -> bool {
		if self.viewed_output().0.is_empty() {
			self.status = "Nothing to save yet: run something first.".into();
			return false;
		}
		let file = output_file(&self.base_dir(), written);
		if let Some(dir) = file.parent() {
			if let Err(e) = std::fs::create_dir_all(dir) {
				self.status =
					format!("Could not make the folder {}: {e}", dir.display());
				return false;
			}
		}
		let title = file
			.file_stem()
			.map(|s| s.to_string_lossy().trim_end_matches("-output").to_string())
			.unwrap_or_else(|| "Analysis output".into());
		let (blocks, graphs, run) = self.viewed_output();
		let html = output_html(&title, blocks, graphs, run.map_or("", |run| &run.source));
		match std::fs::write(&file, html) {
			Ok(()) => {
				self.status = format!("Output saved to {}", file.display());
				self.last_saved = Some(file);
				true
			}
			Err(e) => {
				self.status = format!("Could not save the output: {e}");
				false
			}
		}
	}

	/// The "Save as web page" box: an editable file name, Save / Cancel.
	fn save_window(&mut self, ctx: &egui::Context) {
		let Some(mut written) = self.save_as.take() else { return };
		let (mut keep, mut save) = (true, false);
		egui::Window::new(tr("Save as web page"))
			.collapsible(false)
			.resizable(false)
			.min_width(520.0)
			.anchor(egui::Align2::CENTER_CENTER, [0.0, -40.0])
			.show(ctx, |ui| {
				ui.label(tr(
					"File name (results, graphs and the program in one .html):",
				));
				let r = ui.add(egui::TextEdit::singleline(&mut written)
					.desired_width(500.0));
				if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
					save = true;
				}
				let file = output_file(&self.base_dir(), &written);
				ui.label(egui::RichText::new(format!(
					"Saves to {}",
					file.display()
				))
				.small()
				.weak());
				if file.exists() {
					ui.label(
						egui::RichText::new(tr("A file with this name exists and will be replaced."))
							.small()
							.color(ui.visuals().warn_fg_color),
					);
				}
				ui.add_space(6.0);
				ui.horizontal(|ui| {
					if ui.add_enabled(
						!written.trim().is_empty(),
						egui::Button::new("Save"),
					)
					.clicked()
					{
						save = true;
					}
					if ui.button(tr("Cancel")).clicked()
						|| ui.input(|i| i.key_pressed(egui::Key::Escape))
					{
						keep = false;
					}
				});
			});
		if save && !written.trim().is_empty() {
			keep = !self.save_output_to(&written); // stay open if it failed
		}
		if keep {
			self.save_as = Some(written);
		}
	}

	/// Insert text at the editor's cursor (or at the end); a command on a
	/// line of its own after the cursor's line.
	fn insert(&mut self, ctx: &egui::Context, text: &str, own_line: bool) {
		// a command added from a menu shows the program it went into
		ctx.data_mut(|d| d.insert_persisted(egui::Id::unique("program-folded"), false));
		let id = editor_id();
		let state = egui::text_edit::TextEditState::load(ctx, id);
		let at = state
			.as_ref()
			.and_then(|s| s.cursor.char_range())
			.map_or(self.program.chars().count(), |r| {
				r.primary.index.0.min(self.program.chars().count())
			});
		let mut byte =
			self.program.char_indices().nth(at).map_or(self.program.len(), |(b, _)| b);
		// a command goes after the cursor's line, never splitting a word
		if own_line {
			byte = self.program[byte..]
				.find('\n')
				.map_or(self.program.len(), |n| byte + n + 1);
		}
		let at = self.program[..byte].chars().count();
		let mut piece = text.to_string();
		if own_line {
			if byte > 0 && !self.program[..byte].ends_with('\n') {
				piece.insert(0, '\n');
			}
			piece.push('\n');
		}
		self.cleared = None;
		self.program.insert_str(byte, &piece);
		if let Some(mut s) = state {
			let new = at + piece.chars().count();
			s.cursor.set_char_range(Some(egui::text::CCursorRange::one(
				egui::text::CCursor::new(new),
			)));
			s.store(ctx, id);
		}
		ctx.memory_mut(|m| m.request_focus(id));
	}

	/// A new READ dialog starts from the last file read.
	fn start_read_from_last(&mut self) {
		if let Some(Dialog::Read(r)) = &mut self.dialog {
			if r.path.is_empty() {
				r.path.clone_from(&self.last_read);
			}
		}
	}

	fn preview_read(&mut self, ctx: &egui::Context, r: &dialogs::ReadD) {
		let path = epi_data::resolve(&self.base_dir(), &r.path);
		let part = r.part.clone();
		let (tx, rx) = channel();
		let wake = ctx.clone();
		let order = epi_ui::fonts::date_order(ctx);
		std::thread::spawn(move || {
			let what = (!part.is_empty()).then_some(part);
			let preview = ReadPreview::open(path.clone(), what, order)
				.map(|preview| {
					let data = &preview.data;
					let status = format!(
						"{}: {} records, {} variables",
						path.display(),
						data.rows(),
						data.columns.len()
					);
					(vars_of(data), status, preview)
				})
				.map_err(|e| format!("Could not read it: {e}"));
			let _ = tx.send(preview);
			wake.request_repaint();
		});
		self.read_preview = None;
		self.preview = Some(rx);
		self.status = "Reading variables…".into();
	}

	/// The open command dialog: fields, the command it writes, and Insert /
	/// Insert & Run / Cancel.
	fn dialog_window(&mut self, ctx: &egui::Context) {
		let Some(mut d) = self.dialog.take() else { return };
		let (mut keep, mut insert, mut run) = (true, false, false);
		egui::Window::new(tr(d.title()))
			.collapsible(false)
			.resizable(false)
			.anchor(egui::Align2::CENTER_CENTER, [0.0, -40.0])
			.show(ctx, |ui| {
				if self.vars.list.is_empty() && d.needs_data() {
					ui.label(
						egui::RichText::new(
							tr("No data yet: READ a file and run, or type variable names."),
						)
						.weak(),
					);
					ui.add_space(4.0);
				}
				let base = self.base_dir();
				match &mut d {
					Dialog::Join(join) => join.ui(ui, &base, &self.vars),
					Dialog::Stack(stack) => {
						// OK stays on screen however long the lists are
						let room = ctx.content_rect().height() - 260.0;
						egui::ScrollArea::vertical()
							.id_salt("combine-body")
							.max_height(room.max(160.0))
							.show(ui, |ui| {
								stack.ui(ui, &mut self.files, &base)
							});
					}
					_ => d.ui(ui, &self.vars),
				}
				self.dialog_picker(ui.ctx(), &mut d);
				ui.add_space(8.0);
				ui.separator();
				let cmd = d.command();
				match &cmd {
					Ok(c) => {
						egui::ScrollArea::vertical()
							.id_salt("dialog-command")
							.max_height(72.0)
							.show(ui, |ui| {
								ui.label(egui::RichText::new(c)
									.monospace());
							});
					}
					Err(e) => {
						ui.label(egui::RichText::new(format!(
							"To finish: {e}"
						))
						.weak());
					}
				}
				ui.add_space(6.0);
				ui.horizontal(|ui| {
					let ok = cmd.is_ok();
					let stack = matches!(d, Dialog::Stack(_));
					if !stack
						&& ui.add_enabled(ok, egui::Button::new("Insert"))
							.clicked()
					{
						insert = true;
					}
					let action = if stack { tr("OK") } else { "Insert & Run" };
					if ui.add_enabled(ok, egui::Button::new(action)).clicked() {
						insert = true;
						run = true;
					}
					if ui.button(tr("Cancel")).clicked()
						|| ui.input(|i| i.key_pressed(egui::Key::Escape))
					{
						keep = false;
					}
				});
			});
		if matches!(&d, Dialog::Read(read) if read.several) {
			self.dialog = Dialog::for_command(stack_dialog::LABEL);
			return;
		}
		if insert {
			if let Ok(c) = d.command() {
				match &d {
					Dialog::Read(r) if !run => self.preview_read(ctx, r),
					_ => {}
				}
				self.insert(ctx, &c, true);
				if run {
					self.run();
				}
			}
			keep = false;
		}
		if keep {
			self.dialog = Some(d);
		}
	}

	fn dialog_picker(&mut self, ctx: &egui::Context, d: &mut Dialog) {
		if let Dialog::Vars(v) = d {
			if let Some((title, kinds)) = v.0.take_browse() {
				self.files.show(ctx, "vars-file", tr(title), self.base_dir(), kinds, None);
			}
			return;
		}
		match d {
			Dialog::Read(r) if r.browse => {
				r.browse = false;
				self.files.show(
					ctx,
					"read",
					"Choose the data",
					epi_ui::files::start_dir(&r.path),
					epi_ui::files::DATA,
					None,
				);
			}
			Dialog::Join(join) if join.browse => {
				join.browse = false;
				let base = self.base_dir();
				self.files.show(
					ctx,
					"join",
					tr("Choose the other file"),
					base,
					epi_ui::files::DATA,
					None,
				);
			}
			Dialog::Write(w) if w.browse => {
				w.browse = false;
				let name = epi_ui::files::file_name(&w.path, "out.csv");
				self.files.show(
					ctx,
					"write",
					"Write the data to",
					epi_ui::files::start_dir(&w.path),
					epi_ui::files::OUTPUT,
					Some(&name),
				);
			}
			_ => {}
		}
	}

	fn screenshot_step(&mut self, ctx: &egui::Context) {
		let Some(shot) = &mut self.shot else { return };
		if shot.done.load(Ordering::SeqCst) {
			ctx.send_viewport_cmd(egui::ViewportCommand::Close);
			return;
		}
		shot.frames += 1;
		// a few frames for the graphs to load
		if shot.frames >= 12 && !shot.requested && self.running.is_none() {
			shot.requested = true;
			let (path, done, ctx2) =
				(shot.path.clone(), shot.done.clone(), ctx.clone());
			ctx.request_screenshot(move |img| {
				let [w, h] = img.size;
				let bytes: Vec<u8> =
					img.pixels.iter().flat_map(|c| c.to_array()).collect();
				match image::save_buffer(
					&path,
					&bytes,
					w as u32,
					h as u32,
					image::ColorType::Rgba8,
				) {
					Ok(()) => eprintln!("saved {}", path.display()),
					Err(e) => {
						eprintln!("could not save {}: {e}", path.display())
					}
				}
				done.store(true, Ordering::SeqCst);
				ctx2.request_repaint();
			});
		}
		ctx.request_repaint();
	}

	fn graph_image(
		ui: &egui::Ui,
		n: usize,
		chart: &epi_graph::Chart,
		run_id: u64,
	) -> egui::Image<'static> {
		let dark = ui.visuals().dark_mode;
		let theme = if dark { epi_graph::Theme::Dark } else { epi_graph::Theme::Light };
		let uri = format!(
			"bytes://graph-{}-{n}-{}.svg",
			run_id,
			if dark { "dark" } else { "light" }
		);
		// built once: a map with its street tiles is large
		if ui.ctx().try_load_bytes(&uri).is_ok() {
			return egui::Image::new(uri);
		}
		let svg = epi_graph::svg(chart, theme, 900.0, 480.0);
		egui::Image::from_bytes(uri, svg.into_bytes())
	}
}

/// How wide graphs and maps may grow in Output: Small, Medium (the old
/// fixed size), Large, or the whole pane.
const GRAPH_SIZES: [(&str, f32); 4] =
	[("Small", 600.0), ("Medium", 900.0), ("Large", 1400.0), ("Full width", f32::INFINITY)];

fn graph_size_id() -> egui::Id {
	egui::Id::unique("graph-size")
}

/// The chosen size (an index into GRAPH_SIZES), remembered between runs.
fn graph_size(ctx: &egui::Context) -> usize {
	ctx.data_mut(|d| *d.get_persisted_mut_or::<usize>(graph_size_id(), 1)).min(GRAPH_SIZES.len() - 1)
}

/// A graph's width in an Output pane this wide, at a size of GRAPH_SIZES.
fn graph_width(pane: f32, size: usize) -> f32 {
	(pane - 24.0).min(GRAPH_SIZES[size].1).max(240.0)
}

/// The Output bar's Graph size menu: one button, so the bar stays short.
fn graph_size_menu(ui: &mut egui::Ui) {
	let now = graph_size(ui.ctx());
	ui.menu_button(tr("Graph size"), |ui| {
		for (i, (label, _)) in GRAPH_SIZES.iter().enumerate() {
			if ui.selectable_label(i == now, tr(label)).clicked() {
				ui.ctx().data_mut(|d| d.insert_persisted(graph_size_id(), i));
				ui.close();
			}
		}
	})
	.response
	.on_hover_text(tr("How wide graphs and maps are drawn in Output"));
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
			| CsFreq { .. } | CsTables { .. }
			| CsMeans { .. } | Logistic { .. }
			| KmSurvival { .. } | Graph(_)
			| Display { .. } | Hide { .. }
			| MapAreas { .. } | MapPoints { .. }
			| Match { .. } | Delete { .. }
			| Undelete(_) | Summarize { .. }
			| Merge { .. } | Relate { .. }
			| Write { .. } | CoxPh { .. }
			| Regress { .. } | List { .. }
			| Sort { .. } | Table1 { .. }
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

/// The output file for a typed name: ~ expanded, relative to `base`, and
/// ".html" added unless it already ends in .html/.htm.
fn output_file(base: &std::path::Path, written: &str) -> PathBuf {
	let p = epi_data::resolve(base, written);
	let ext = p.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
	if matches!(ext.as_deref(), Some("html") | Some("htm")) {
		p
	} else {
		PathBuf::from(format!("{}.html", p.display()))
	}
}

fn esc(t: &str) -> String {
	t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn program_print_page(program: &str, path: &str) -> std::io::Result<tempfile::TempPath> {
	use std::io::Write;
	let name = epi_ui::files::file_name(path, "Analysis program");
	let mut page = tempfile::Builder::new()
		.prefix("sieben-program-")
		.suffix(".html")
		.tempfile_in(epi_data::temp_dir())?;
	write!(
		page,
		r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>{0}</title>
<style>body {{ font: 11pt sans-serif }} h1 {{ font-size: 14pt }}
pre {{ white-space: pre-wrap; overflow-wrap: anywhere; tab-size: 4 }}</style>
</head><body onload="window.print()"><h1>{0}</h1><pre><code>{1}</code></pre></body></html>"#,
		esc(&name),
		esc(program)
	)?;
	Ok(page.into_temp_path())
}

/// The output as a standalone web page: results, graphs (light theme) and
/// the program at the end.
/// On paper: a table, a listing or a graph is kept whole on one page when it
/// fits; a heading or a "Ran lines" note stays with what follows it; the
/// hidden plain-text copies and the program are left off.
const PRINT_CSS: &str = "@media print {\n  body { background:#fff; max-width:none; margin:0; padding:0; }\n  pre { overflow:visible; white-space:pre-wrap; }\n  pre, table, figure, .out, tr { break-inside:avoid; page-break-inside:avoid; }\n  h1, h2, h3, h4, .note { break-after:avoid; page-break-after:avoid; }\n  figure svg { max-height:23cm; }\n  details { display:none; }\n}\n";

fn output_html(
	title: &str,
	blocks: &[Block],
	graphs: &[epi_graph::Chart],
	program: &str,
) -> String {
	let mut body = String::new();
	for b in blocks {
		match b {
			Block::Frequency(t, plain) => {
				if !t.web_table {
					body.push_str(&format!(
						"<pre>{}</pre>\n",
						esc(plain.trim_end())
					));
					continue;
				}
				body.push_str("<div class=\"out\">");
				body.push_str(&t.html_table());
				body.push_str(&format!(
					"</div><details><summary>Plain text</summary><pre>{}</pre></details>",
					esc(plain)
				));
			}
			Block::Text(t) => {
				body.push_str(&format!("<pre>{}</pre>\n", esc(t.trim_end())))
			}
			Block::Timing(t) => body.push_str(&format!(
				"<pre class=\"timing\">{}</pre>\n",
				esc(t.trim_end())
			)),
			Block::Typeout { html, .. } => body.push_str(&format!("{html}\n")),
			Block::Note(t) => {
				body.push_str(&format!("<p class=\"note\">{}</p>\n", esc(t)))
			}
			Block::Heading(t) => body.push_str(&format!("<h3>{}</h3>\n", esc(t))),
			Block::Error(e) => body
				.push_str(&format!("<p class=\"error\">Error: {}</p>\n", esc(e))),
			Block::Graph(n) => {
				if let Some(c) = graphs.get(*n) {
					body.push_str(&format!(
						"<figure>{}</figure>\n",
						epi_graph::svg(
							c,
							epi_graph::Theme::Light,
							900.0,
							480.0
						)
					));
				}
			}
		}
	}
	let (title, program) = (esc(title), esc(program.trim_end()));
	format!(
		"<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{title}</title>\n<style>\nbody {{ background:#fcfcfb; color:#0b0b0b; font-family: 'Noto Sans', sans-serif; max-width: 980px; margin: 24px auto; padding: 0 16px; }}\nh1 {{ font-family: 'Noto Sans', sans-serif; font-weight:600; font-size: 22px; }}\npre {{ font-size: 13px; line-height: 1.35; overflow-x: auto; }}\nfigure {{ margin: 12px 0; }} figure svg {{ max-width: 100%; height: auto; }}\n.note {{ color:#66645e; font-size: 12px; border-top: 1px solid #e1e0d9; padding-top: 6px; }}\n.timing {{ color:#66645e; }}\n.error {{ color:#c0392b; }}\ndetails {{ color:#52514e; margin-top: 24px; }}\n{PRINT_CSS}</style></head><body>\n<h1>{title}</h1>\n{body}<details><summary>Program</summary><pre>{program}</pre></details>\n</body></html>\n"
	)
}

/// A column's first 30 distinct values (as labels), sorted.
fn first_values(c: &epi_data::Column, rows: usize) -> Vec<String> {
	let mut v: Vec<String> = Vec::new();
	for l in (0..rows).filter_map(|i| c.label(i)) {
		if v.contains(&l) {
			continue;
		}
		v.push(l);
		if v.len() >= 30 {
			break;
		}
	}
	v.sort();
	v
}

/// Variables and their first distinct values, for the dialogs.
fn vars_of(d: &epi_data::Dataset) -> Vars {
	Vars {
		list: d.columns.iter().map(variable_of).collect(),
		values: d
			.columns
			.iter()
			.map(|c| (c.name.clone(), first_values(c, d.rows())))
			.collect(),
	}
}

fn variable_of(column: &epi_data::Column) -> Variable {
	Variable {
		name: column.name.clone(),
		kind: kind_name(&column.data),
		prompt: column.prompt.as_deref().map(str::trim).filter(|p| !p.is_empty()).map(str::to_owned),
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

fn kind_name(d: &epi_data::ColumnData) -> &'static str {
	use epi_data::ColumnData::*;
	match d {
		Number(_) => "number",
		Text(_) => "text",
		YesNo(_) => "yes/no",
		Date(_) => "date",
		DateTime(_) => "date-time",
	}
}

/// The Analysis window, one panel at a time.
impl App {
	fn take_file_choice(&mut self) {
		if let Some((tag, paths)) = self.files.take_paths() {
			if tag.starts_with("stack-") {
				if let Some(Dialog::Stack(d)) = &mut self.dialog {
					d.accept(&tag, paths);
				}
			} else if let Some(path) = paths.into_iter().next() {
				self.file_chosen(tag, path);
			}
		}
	}

	/// A file was chosen in the file window; `tag` says what for.
	fn file_chosen(&mut self, tag: String, p: PathBuf) {
		let path = p.display().to_string();
		match tag.as_str() {
			"open" if is_data_file(&p) => {
				if let Some(Dialog::Read(mut read)) = Dialog::for_command("READ") {
					read.path = path;
					read.from_program_picker = true;
					read.look();
					self.dialog = Some(Dialog::Read(read));
				}
			}
			"open" => {
				self.preview = None;
				self.read_preview = None;
				self.path = path;
				self.open();
			}
			"save" => {
				self.path = if p.extension().is_none() {
					format!("{path}.pgm")
				} else {
					path
				};
				if self.save() && std::mem::take(&mut self.close_after_save) {
					if let Some(ctx) = self.ctx.clone() {
						self.close_now(&ctx);
					}
				}
			}
			"read" => {
				if let Some(Dialog::Read(r)) = &mut self.dialog {
					r.path = path;
					r.look();
				}
			}
			"join" => {
				let base = self.base_dir();
				if let Some(Dialog::Join(join)) = &mut self.dialog {
					join.path = path;
					join.look(&base);
				}
			}
			"write" => {
				if let Some(Dialog::Write(w)) = &mut self.dialog {
					w.path = path;
					w.follow_ending();
				}
			}
			"vars-file" => {
				if let Some(Dialog::Vars(d)) = &mut self.dialog {
					d.0.set_file(path);
				}
			}
			"dialog" => {
				if let Some(a) = &mut self.asking {
					a.answer = path;
				}
			}
			_ => {}
		}
	}

	/// Top: Read and the command menus, in a row that wraps when narrow.
	fn command_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
		egui::Panel::top("command-bar").show(ui, |ui| {
			ui.add_space(epi_ui::fonts::SPACE_S);
			let mut insert = None;
			let was_open = self.dialog.is_some();
			ui.horizontal_wrapped(|ui| command_menus(ui, &mut self.dialog, &mut insert));
			if !was_open {
				self.start_read_from_last();
			}
			if let Some((t, own_line)) = insert {
				self.insert(ctx, &t, own_line);
			}
			ui.add_space(epi_ui::fonts::SPACE_S);
		});
	}

	/// Left: the dataset's variables, the whole height. ◂ folds them to a
	/// thin strip so wide output gets the room (remembered); ▸ opens again.
	fn variables_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
		let fold_id = egui::Id::unique("fields-folded");
		let folded = ctx.data_mut(|d| *d.get_persisted_mut_or_default::<bool>(fold_id));
		let mut toggle = false;
		if folded {
			egui::Panel::left("fields-strip").resizable(false).exact_size(28.0).show(ui, |ui| {
				ui.add_space(8.0);
				toggle = ui
					.add(egui::Button::new("▸").frame(false))
					.on_hover_text(tr("Show the variables"))
					.clicked();
			});
		} else {
			egui::Panel::left("commands").resizable(true).default_size(240.0).show(ui, |ui| {
				ui.add_space(4.0);
				ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
					toggle = ui
						.add(egui::Button::new("◂").frame(false))
						.on_hover_text(tr("Fold the variables away"))
						.clicked();
				});
				if let Some((name, own_line)) = self.variables_list(ui) {
					self.insert(ctx, &name, own_line);
				}
			});
		}
		if toggle {
			ctx.data_mut(|d| d.insert_persisted(fold_id, !folded));
		}
	}

	fn clear_program(&mut self) {
		self.cleared =
			Some((std::mem::take(&mut self.program), std::mem::take(&mut self.path)));
		self.preview = None;
		self.read_preview = None;
	}

	fn undo_clear(&mut self) {
		if let Some(saved) = self.cleared.take() {
			(self.program, self.path) = saved;
		}
	}

	/// The program's file and editing buttons.
	fn file_buttons(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
		if ui.button(tr("Open program…"))
			.on_hover_text(tr("Open a saved program (.pgm): commands you saved to run again"))
			.clicked()
		{
			self.files.show(
				ctx,
				"open",
				tr("Open program…"),
				epi_ui::files::start_dir(&self.path),
				epi_ui::files::PROGRAM,
				None,
			);
		}
		if ui.button(tr("Save"))
			.on_hover_text(if self.path.trim().is_empty() {
				"Choose where to save".to_string()
			} else {
				format!("Save to {}", self.path.trim())
			})
			.clicked()
		{
			self.close_after_save = false;
			if self.path.trim().is_empty() {
				self.files.show(
					ctx,
					"save",
					"Save the program",
					epi_ui::files::start_dir(""),
					epi_ui::files::PROGRAM,
					Some("analysis.pgm"),
				);
			} else {
				self.save();
			}
		}
		if ui.add_enabled(
			!self.program.trim().is_empty(),
			egui::Button::new(tr("Print Program")),
		)
		.on_hover_text(tr("Print the current editor text in your browser"))
		.clicked()
		{
			match program_print_page(&program_for_storage(&self.program), &self.path) {
				Ok(page) => {
					self.status = open_with_desktop(&page);
					self.print_pages.push(page);
				}
				Err(e) => {
					self.status = format!(
						"Could not prepare the program for printing: {e}"
					)
				}
			}
		}
		if ui.add_enabled(!self.program.is_empty(), egui::Button::new(tr("Clear")))
			.on_hover_text(tr("Empty the program (Undo brings it back)"))
			.clicked()
		{
			self.clear_program();
		}
		ui.menu_button(tr("More"), |ui| {
			if ui.button(tr("Save as…")).clicked() {
				let name = epi_ui::files::file_name(&self.path, "analysis.pgm");
				self.files.show(
					ctx,
					"save",
					"Save the program",
					epi_ui::files::start_dir(&self.path),
					epi_ui::files::PROGRAM,
					Some(&name),
				);
			}
			ui.add(egui::TextEdit::singleline(&mut self.path)
				.hint_text(tr("no file yet"))
				.desired_width(220.0));
		});
	}

	fn program_status(&mut self, ui: &mut egui::Ui) {
		if let Some(run) = &self.running {
			ui.label(egui::RichText::new(run.status()).weak());
			let can_stop = !run.progress.stop.load(Ordering::Relaxed);
			if ui.add_enabled(can_stop, egui::Button::new(tr("Stop"))).clicked() {
				run.progress.stop.store(true, Ordering::Relaxed);
			}
		} else if self.cleared.is_some() {
			ui.label(egui::RichText::new(tr("Program cleared.")).small().weak());
			if ui.link(tr("Undo")).clicked() {
				self.undo_clear();
			}
		} else {
			ui.label(egui::RichText::new(&self.status).weak());
		}
	}

	/// Bottom: the toolbar and the program editor.
	fn editor_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
		// folded: just the Program bar, so Output gets the room (remembered)
		let fold_id = egui::Id::unique("program-folded");
		let mut folded = ctx.data_mut(|d| *d.get_persisted_mut_or_default::<bool>(fold_id));
		let panel = if folded {
			egui::Panel::bottom("editor-folded").resizable(false)
		} else {
			egui::Panel::bottom("editor").resizable(true).default_size(260.0)
		};
		panel.show(ui, |ui| {
			ui.add_space(6.0);
			ui.horizontal_wrapped(|ui| {
				let arrow = if folded { "▸" } else { "▾" };
				if ui
					.add(egui::Button::new(arrow).frame(false))
					.on_hover_text(if folded { tr("Show the program") } else { tr("Fold the program away") })
					.clicked()
				{
					folded = !folded;
					ctx.data_mut(|d| d.insert_persisted(fold_id, folded));
				}
				epi_ui::section(ui, tr("Program"));
				if ui.add(icons::button(ui, Icon::Play, tr("Run all")))
					.on_hover_text(if cfg!(target_os = "macos") {
						"Run the whole program (⌘+Return)"
					} else {
						"Run the whole program (Ctrl+Enter)"
					})
					.clicked()
				{
					self.run();
				}
				if ui.add(icons::button(
					ui,
					Icon::TextCursorInput,
					tr("Run selection"),
				))
				.on_hover_text(if cfg!(target_os = "macos") {
					"Run the selection or current line (⌘+Shift+Return)"
				} else {
					"Run the selection or current line (Ctrl+Shift+Enter)"
				})
				.clicked()
				{
					self.run_selection(ctx);
				}
				ui.separator();
				self.file_buttons(ui, ctx);
			});
			if folded {
				ui.add_space(4.0);
				return;
			}
			ui.horizontal_wrapped(|ui| self.program_status(ui));
			ui.add_space(4.0);
			egui::ScrollArea::vertical().id_salt("editor-scroll").show(ui, |ui| {
				if ui.add(egui::TextEdit::multiline(&mut self.program)
					.id(editor_id())
					.code_editor()
					.desired_width(f32::INFINITY)
					.desired_rows(10)
					.hint_text(
						"READ {oswego.csv}\nFREQ ILL\nTABLES VANILLA ILL",
					))
				.changed()
				{
					self.cleared = None;
				}
			});
		});
	}

	/// The dataset's variables; returns the one clicked, to insert.
	fn variables_list(&mut self, ui: &mut egui::Ui) -> Option<(String, bool)> {
		let mut insert = None;
		// the dataset's variables first: what the commands work on
		if let Some((summary, vars)) = &self.dataset {
			ui.add_space(8.0);
			egui::CollapsingHeader::new(
				egui::RichText::new(
					tr("Fields ({n})").replace("{n}", &vars.len().to_string()),
				)
				.strong(),
			)
			.id_salt("vars")
			.default_open(true)
			.show(ui, |ui| {
				ui.label(egui::RichText::new(summary).small().weak());
				if vars.len() > 12 {
					ui.add(egui::TextEdit::singleline(&mut self.var_filter)
						.hint_text(tr("find a variable"))
						.desired_width(f32::INFINITY));
				}
				let f = self.var_filter.to_lowercase();
				insert = egui::ScrollArea::vertical()
					.id_salt("vars-scroll")
					.max_height(ui.available_height())
					.show(ui, |ui| variable_rows(ui, vars, &f))
					.inner
					.map(|name| (name, false));
			});
		} else {
			ui.add_space(8.0);
			ui.label(egui::RichText::new(tr(
				"No data yet. Use Read data… to open a file; its variables appear here.",
			))
			.small()
			.weak());
			ui.add_space(epi_ui::fonts::SPACE);
			if ui.button(tr("Read data…")).clicked() {
				self.dialog = Dialog::for_command("READ");
				self.start_read_from_last();
			}
		}
		insert
	}

	/// One block of output: text, a table, a note, an error or a graph.
	fn show_block(ui: &mut egui::Ui, b: &Block, graphs: &[epi_graph::Chart], run_id: u64) {
		match b {
			Block::Text(t) => wide_or_plain_text(ui, t),
			// drawn by the Output panel, which can scroll to it
			Block::Heading(t) => {
				ui.label(egui::RichText::new(t).monospace().strong());
			}
			Block::Timing(t) => {
				ui.label(egui::RichText::new(t.trim_end()).monospace().weak());
			}
			Block::Typeout { html: _, plain } => {
				ui.add(egui::Label::new(
					egui::RichText::new(plain.trim_end()).monospace(),
				)
				.extend());
			}
			Block::Frequency(t, plain) => {
				ui.push_id(t.range.start, |ui| {
					epi_ui::report(
						ui,
						&t.rows,
						t.missing,
						plain,
						&t.header_rows,
						tr(&t.tail),
						&t.statistic,
					)
				});
			}
			Block::Error(e) => {
				ui.colored_label(
					ui.visuals().error_fg_color,
					format!("Error: {e}"),
				);
			}
			Block::Note(t) => {
				ui.add_space(4.0);
				ui.separator();
				ui.label(egui::RichText::new(t).small().weak());
			}
			Block::Graph(n) => {
				if let Some(chart) = graphs.get(*n) {
					let img = Self::graph_image(ui, *n, chart, run_id);
					// the visible pane, not the scrollable width, up to the
					// size chosen in the Output bar
					let w = graph_width(ui.clip_rect().width(), graph_size(ui.ctx()));
					let response = ui.add(img.fit_to_exact_size(egui::vec2(
						w,
						w * 480.0 / 900.0,
					)));
					epi_ui::map::facility_hover(response, chart);
				}
			}
		}
	}

	/// "Output", then Save as web page and Clear, then links to the last
	/// saved page and its folder.
	fn output_header(&mut self, ui: &mut egui::Ui) {
		epi_ui::section(ui, tr("Output"));
		let latest = self.history.len();
		if ui.add_enabled(self.viewed_run > 0, egui::Button::new(tr("Back"))).clicked() {
			self.viewed_run -= 1;
		}
		if ui.add_enabled(self.viewed_run < latest, egui::Button::new(tr("Next"))).clicked()
		{
			self.viewed_run += 1;
		}
		let history_button = ui.button(tr("History"));
		let mut popup = egui::Popup::menu(&history_button);
		if self.history_example {
			popup = popup.open(true);
		}
		popup.show(|ui| {
			egui::ScrollArea::vertical()
				.max_height(320.0)
				.show(ui, |ui| self.history_items(ui));
		});
		if let Some(id) = self.viewed_output().2.map(|run| run.id) {
			let marked = self.bookmarks.contains(&id);
			if ui.button(if marked { "★" } else { "☆" })
				.on_hover_text(if marked {
					"Remove the bookmark"
				} else {
					"Bookmark this output: it stays at the top of History"
				})
				.clicked() && !self.bookmarks.remove(&id)
			{
				self.bookmarks.insert(id);
			}
		}
		let headings: Vec<String> = self
			.viewed_output()
			.0
			.iter()
			.filter_map(|b| match b {
				Block::Heading(t) => Some(t.clone()),
				_ => None,
			})
			.collect();
		if headings.len() > 1 {
			ui.menu_button(tr("Jump to"), |ui| {
				for (k, h) in headings.iter().enumerate() {
					if ui.button(egui::RichText::new(h).monospace()).clicked() {
						self.jump_to = Some(k);
						ui.close();
					}
				}
			})
			.response
			.on_hover_text(tr("Go to one command's result in this run"));
		}
		if self.viewed_output().0.iter().any(|b| matches!(b, Block::Graph(_))) {
			graph_size_menu(ui);
		}
		if !self.viewed_output().0.is_empty() {
			if ui.button(tr("Print"))
				.on_hover_text(tr("Results and graphs, printed from your browser"))
				.clicked()
			{
				self.print_output();
			}
			if ui.button(tr("Save as web page"))
				.on_hover_text(tr(
					"Results and graphs as an .html file, next to the program",
				))
				.clicked()
			{
				self.save_as = Some(self.suggested_output_path());
			}
			if ui.add_enabled(self.running.is_none(), egui::Button::new(tr("Clear")))
				.clicked()
			{
				self.archive_output(false);
			}
		}
		if let Some(f) = self.last_saved.clone() {
			ui.separator();
			let name = f
				.file_name()
				.map(|n| n.to_string_lossy().to_string())
				.unwrap_or_default();
			ui.label(egui::RichText::new(format!("Saved: {name}")).small().weak())
				.on_hover_text(f.display().to_string());
			if ui.small_button(tr("Open page"))
				.on_hover_text(tr("Open it in the web browser"))
				.clicked()
			{
				self.status = open_with_desktop(&f);
			}
			if ui.small_button(tr("Open folder"))
				.on_hover_text(
					f.parent()
						.map(|p| p.display().to_string())
						.unwrap_or_default(),
				)
				.clicked()
			{
				self.status = open_with_desktop(f.parent().unwrap_or(&f));
			}
		}
	}

	fn history_items(&mut self, ui: &mut egui::Ui) {
		let runs = self
			.history
			.iter()
			.map(|page| &page.run)
			.enumerate()
			.chain(self.latest_run.iter().map(|run| (self.history.len(), run)));
		if self.history.is_empty() && self.latest_run.is_none() {
			ui.label(tr("No runs yet."));
		}
		// bookmarked first, then newest first
		let mut runs: Vec<_> = runs.rev().collect();
		runs.sort_by_key(|(_, run)| !self.bookmarks.contains(&run.id));
		let mut chosen = None;
		for (index, run) in runs {
			let star = if self.bookmarks.contains(&run.id) { "★ " } else { "" };
			if ui.selectable_label(
				index == self.viewed_run,
				format!("{star}{}", run.title()),
			)
			.clicked()
			{
				chosen = Some(index);
			}
		}
		if let Some(index) = chosen {
			self.viewed_run = index;
			ui.close();
		}
	}

	/// Centre: the output.
	fn output_panel(&mut self, ui: &mut egui::Ui) {
		egui::CentralPanel::default().show(ui, |ui| {
			ui.horizontal(|ui| self.output_header(ui));
			ui.separator();
			ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
			let jump = self.jump_to.take();
			let (blocks, graphs, run) = self.viewed_output();
			let run_id = run.map_or(0, |run| run.id);
			// each run opens at its first result (not scrolled past it)
			egui::ScrollArea::both()
				.id_salt(run_id)
				.auto_shrink(false)
				.show(ui, |ui| {
					if blocks.is_empty() {
						ui.label(
						egui::RichText::new(tr("Results appear here when the program runs.")).weak(),
					);
					}
					let mut heading = 0;
					for b in blocks {
						if let Block::Heading(text) = b {
							ui.add_space(epi_ui::fonts::SPACE_L);
							let r = ui.label(egui::RichText::new(text).monospace().strong());
							if jump == Some(heading) {
								r.scroll_to_me(Some(egui::Align::Min));
							}
							heading += 1;
							continue;
						}
						Self::show_block(ui, b, graphs, run_id);
					}
				});
		});
	}
}

impl eframe::App for App {
	fn persist_egui_memory(&self) -> bool {
		self.shot.is_none()
	}

	#[cfg(target_os = "macos")]
	fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
		epi_ui::lifecycle::close_shortcuts(ctx);
	}

	fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
		epi_ui::options::windows(ui.ctx(), true);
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
					}
				},
				|ui| timing_option(ui, &mut self.status),
			);
			ui.add_space(4.0);
		});
		self.command_bar(ui, &ctx);
		self.variables_panel(ui, &ctx);

		self.editor_panel(ui, &ctx);

		self.dialog_window(&ctx);
		self.save_window(&ctx);

		self.output_panel(ui);
	}
}

fn timing_option(ui: &mut egui::Ui, status: &mut String) {
	let mut defaults = epi_ui::settings::Defaults::load();
	if !ui.checkbox(&mut defaults.timing, tr("Show time per command")).changed() {
		return;
	}
	if let Err(error) = defaults.save() {
		*status = tr("Could not save defaults: {error}")
			.replace("{error}", &error.to_string());
	}
}

/// A result wider than the window (LIST of many columns) gets a box of its
/// own with its scroll bars right under it: drag the rows or use
/// Shift+wheel to move sideways, instead of hunting for the bar under
/// thousands of rows. Narrow results stay as plain text.
fn wide_or_plain_text(ui: &mut egui::Ui, t: &str) {
	let char_w = ui.fonts_mut(|f| {
		f.glyph_width(&egui::TextStyle::Monospace.resolve(ui.style()), '0')
	});
	let widest = t.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f32 * char_w;
	if widest <= ui.available_width() {
		mono_text(ui, t);
		return;
	}
	ui.label(
		egui::RichText::new(tr("Wide result: drag it, or use Shift+wheel, to see the columns on the right."))
			.small()
			.weak(),
	);
	let height = (ui.ctx().content_rect().height() * 0.6).max(200.0);
	egui::Frame::group(ui.style()).show(ui, |ui| {
		egui::ScrollArea::both()
			.id_salt(("wide-result", t.as_ptr() as usize))
			.max_height(height)
			.auto_shrink([false, true])
			.show(ui, |ui| {
				// plain text here, so a drag moves the result instead of selecting
				ui.style_mut().interaction.selectable_labels = false;
				mono_text(ui, t);
			});
	});
}

/// Monospace output. A long result (a LIST of every record) is drawn
/// 200 lines at a time, and only the parts on screen: the rest just keep
/// their place, so the window stays quick to scroll.
fn mono_text(ui: &mut egui::Ui, t: &str) {
	const CHUNK: usize = 200;
	let t = t.trim_end();
	let label = |ui: &mut egui::Ui, s: &str| {
		ui.add(egui::Label::new(egui::RichText::new(s).monospace()).extend());
	};
	if t.len() < 20_000 {
		label(ui, t);
		return;
	}
	let row = ui.text_style_height(&egui::TextStyle::Monospace);
	ui.vertical(|ui| {
		ui.spacing_mut().item_spacing.y = 0.0;
		let mut rest = t;
		while !rest.is_empty() {
			let end = rest
				.match_indices('\n')
				.nth(CHUNK - 1)
				.map_or(rest.len(), |(i, _)| i);
			let (chunk, tail) = rest.split_at(end);
			rest = tail.strip_prefix('\n').unwrap_or(tail);
			let h = chunk.split('\n').count() as f32 * row;
			let place = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(1.0, h));
			if ui.is_rect_visible(place) {
				label(ui, chunk);
			} else {
				ui.allocate_space(egui::vec2(1.0, h));
			}
		}
	});
}

/// Where each command's output starts and its heading (the command's first
/// line, as written): only commands that printed something, so DEFINE or
/// ASSIGN add no empty headings. Offsets before `from` (earlier runs) are
/// skipped.
fn command_headings(
	output: &str,
	from: usize,
	starts: &[(usize, usize)],
	source: &str,
) -> Vec<(usize, String)> {
	let mut out = Vec::new();
	for (k, &(at, line)) in starts.iter().enumerate() {
		let end = starts.get(k + 1).map_or(output.len(), |n| n.0);
		if at < from || output.get(at..end).is_none_or(|t| t.trim().is_empty()) {
			continue;
		}
		let text: String = source
			.lines()
			.nth(line.saturating_sub(1))
			.unwrap_or_default()
			.trim()
			.chars()
			.take(80)
			.collect();
		if !text.is_empty() {
			out.push((at, text));
		}
	}
	out
}

fn append_output(blocks: &mut Vec<Block>, output: &str) {
	let mut text = String::new();
	for line in output.lines() {
		let n = line
			.trim()
			.strip_prefix("[graph ")
			.and_then(|r| r.split(':').next())
			.and_then(|n| n.parse::<usize>().ok());
		match n {
			Some(n) if n > 0 => {
				if !text.trim().is_empty() {
					blocks.push(Block::Text(std::mem::take(&mut text)));
				}
				text.clear();
				blocks.push(Block::Graph(n - 1));
			}
			_ => {
				text.push_str(line);
				text.push('\n');
			}
		}
	}
	if !text.trim().is_empty() {
		blocks.push(Block::Text(text));
	}
}

/// File types handled by READ.
fn is_data_file(path: &std::path::Path) -> bool {
	path.extension()
		.and_then(|ext| ext.to_str())
		.is_some_and(|ext| epi_ui::files::DATA.1.iter().any(|kind| kind.eq_ignore_ascii_case(ext)))
}

#[cfg(test)]
#[test]
fn detects_read_file_extensions() {
	for name in ["data.DB", "data.sqlite", "data.SQLite3", "data.mdb", "data.accdb",
		"data.prj", "data.csv", "data.txt", "data.xlsx", "data.xls", "data.xlsb",
		"data.xlsm", "data.ods"]
	{
		assert!(is_data_file(std::path::Path::new(name)), "{name}");
	}
	for name in ["data.csv.pgm", "script", "data.json", "data.sav", "data.dta"] {
		assert!(!is_data_file(std::path::Path::new(name)), "{name}");
	}
}

fn main() -> eframe::Result {
	// portable (portable.txt beside the program): everything in Data/
	let portable = epi_ui::portable::setup();
	// a stop on a bug is written to logs/analysis.log in the settings folder
	epi_ui::crash::install("analysis");
	let mut args = std::env::args().skip(1);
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
			"--theme" => {
				theme = match args.next().as_deref() {
					Some("light") => Some(egui::ThemePreference::Light),
					Some("dark") => Some(egui::ThemePreference::Dark),
					_ => None,
				}
			}
			f => file = Some(PathBuf::from(f)),
		}
	}
	let options = eframe::NativeOptions {
		viewport: epi_ui::viewport()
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
				app.save_as = Some(app.suggested_output_path());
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
/// Epi Info 7 heading: they hold only one or two commands each.
const MORE_GROUPS: &[&str] = &["User-Defined Commands", "User Interaction", "Options"];

/// The command bar: Read first (every analysis starts with it), then one
/// menu per Epi Info 7 command folder, named in words (Frequencies, Linear
/// Regression…). Graphs has a menu of its own, one entry per chart type;
/// Clean and Maps gather commands Sieben adds. The commands themselves stay
/// in capitals, in the dialogs and the program.
fn command_menus(
	ui: &mut egui::Ui,
	dialog: &mut Option<Dialog>,
	insert: &mut Option<(String, bool)>,
) {
	if epi_ui::primary_button(ui, tr("Read data…"))
		.on_hover_text(tr("Open a data file (READ). Ctrl+O"))
		.clicked()
		|| (dialog.is_none()
			&& ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::O)))
	{
		*dialog = Dialog::for_command("READ");
	}
	ui.add_space(epi_ui::fonts::SPACE_S);
	for (group, cmds) in COMMANDS.iter().filter(|(g, _)| !MORE_GROUPS.contains(g)) {
		ui.menu_button(tr(group), |ui| command_group(ui, cmds, dialog, insert));
	}
	ui.menu_button(tr("More"), |ui| {
		for (i, (group, cmds)) in
			COMMANDS.iter().filter(|(g, _)| MORE_GROUPS.contains(g)).enumerate()
		{
			if i > 0 {
				ui.separator();
			}
			ui.label(egui::RichText::new(tr(group)).strong());
			command_group(ui, cmds, dialog, insert);
		}
	});
}

/// What Epi Info 7's command tree calls a command (user guide ch. 9).
fn tree_name(label: &str) -> &str {
	match label {
		"READ" => "Read",
		"RELATE" => "Relate",
		"WRITE" => "Write (Export)",
		"MERGE" => "Merge",
		"DELETE" => "Delete Records",
		"UNDELETE" => "Undelete Records",
		"DEFINE" => "Define",
		"UNDEFINE" => "Undefine",
		"ASSIGN" => "Assign",
		"RECODE" => "Recode",
		"DISPLAY" => "Display",
		"DESCRIBE" => "Describe",
		"TABLE1" => "Table 1",
		"HIDE" => "Hide",
		"UNHIDE" => "Unhide",
		"SELECT" => "Select",
		"IF" => "If",
		"SORT" => "Sort",
		"CANCEL SORT" => "Cancel Sort",
		"LIST" => "List",
		"FREQ" => "Frequencies",
		"TABLES" => "Tables",
		"MEANS" => "Means",
		"TTEST" => "T-Test",
		"REMOVE EMPTY" => "Remove empty records and variables",
		"DUPLICATES" => "Find duplicates",
		"ROUND" => "Round numbers",
		"EXCELDATE" => "Convert Excel dates",
		"CLEANNAMES" => "Clean names",
		"CLEANAGE" => "Clean ages",
		"RESHAPE" => "Reshape",
		"KEEP" => "Keep variables",
		"DROP" => "Drop variables",
		"RENAME" => "Rename variable",
		"SUMMARIZE" => "Summarize",
		"MATCH" => "Match",
		"MAP (areas)" => "Map (Areas)",
		"MAP (points)" => "Map (Points)",
		"NEAREST" => "Nearest",
		"CLUSTERS" => "Space-time clusters",
		"LOGISTIC" => "Logistic Regression",
		"LOGISTIC (matched)" => "Logistic Regression (Matched)",
		"REGRESS" => "Linear Regression",
		"KMSURVIVAL" => "Kaplan-Meier Survival",
		"COXPH" => "Cox Proportional Hazards",
		"HEADER" => "Heading",
		"TYPEOUT" => "Note (text line)",
		"ROUTEOUT" => "Save output to a file",
		"CLOSEOUT" => "Stop saving to the file",
		"RUNPGM" => "Run another program",
		"DIALOG" => "Ask a question",
		"QUIT" => "Stop the program",
		"SET" => "Settings",
		// "GRAPH Epi Curve" → "Epi Curve"
		other => other.strip_prefix("GRAPH ").unwrap_or(other),
	}
}

/// One command menu: a click opens the command's dialog, or inserts its
/// template when it has none. Commands Sieben adds carry a NEW mark;
/// Epi Info 7 commands Sieben extends say so in their hover help.
fn command_group(
	ui: &mut egui::Ui,
	cmds: &[Command<'_>],
	dialog: &mut Option<Dialog>,
	insert: &mut Option<(String, bool)>,
) {
	ui.set_min_width(240.0);
	for (label, help, example, template) in cmds {
		let name = tree_name(label);
		let note = NOT_IN_EPI_INFO_7.iter().find(|(n, _)| *n == name).map(|(_, h)| *h);
		let added = note.is_some_and(|h| h.starts_with(ADDED_IN_SIEBEN));
		let row = ui.add(egui::Button::selectable(false, menu_label(ui, tr(name), added)))
			.on_hover_ui(|ui| {
				ui.label(tr(help));
				ui.monospace(*example);
				if let Some(note) = note {
					ui.label(egui::RichText::new(tr(note)).small().weak());
				}
			});
		if row.clicked() {
			match Dialog::for_command(label) {
				Some(d) => *dialog = Some(d),
				None => *insert = Some((template.to_string(), true)),
			}
			ui.close();
		}
	}
}

/// A menu row's text, with a small NEW mark after commands Sieben adds.
fn menu_label(ui: &egui::Ui, name: &str, added: bool) -> egui::text::LayoutJob {
	let mut job = egui::text::LayoutJob::default();
	let body = egui::TextStyle::Body.resolve(ui.style());
	job.append(name, 0.0, egui::TextFormat::simple(body.clone(), ui.visuals().text_color()));
	if added {
		let mut font = body;
		font.size *= 0.75;
		font.family = egui::FontFamily::Name(epi_ui::fonts::BOLD.into());
		let format = egui::TextFormat {
			valign: egui::Align::Center,
			..egui::TextFormat::simple(font, ui.visuals().hyperlink_color)
		};
		job.append(tr("NEW"), epi_ui::fonts::SPACE_S, format);
	}
	job
}

/// The fields matching the search, one per row. Returns the name clicked.
fn variable_rows(ui: &mut egui::Ui, vars: &[Variable], filter: &str) -> Option<String> {
	let mut clicked = None;
	ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
	for var in vars.iter().filter(|v| v.matches(filter)) {
		let label = var.label(ui);
		let r = ui.selectable_label(false, label).on_hover_text(
			var.prompt.as_ref().map_or_else(
				|| format!("{} — click to insert", var.kind),
				|prompt| format!("{prompt}\n{} — click to insert", var.kind),
			),
		);
		if r.clicked() {
			clicked = Some(var.name.clone());
		}
	}
	clicked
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
mod tests {
	use super::*;

	#[test]
	fn describe_follows_display_and_new_badges_match_tree_rows() {
		let (_, variables) =
			COMMANDS.iter().find(|(group, _)| *group == "Variables").unwrap();
		let display = variables.iter().position(|command| command.0 == "DISPLAY").unwrap();
		let (label, _, _, template) = variables[display + 1];
		assert_eq!((tree_name(label), template), ("Describe", "DESCRIBE *"));
		for (label, _) in NOT_IN_EPI_INFO_7 {
			assert_eq!(
				COMMANDS.iter()
					.flat_map(|(_, commands)| commands.iter())
					.filter(|command| tree_name(command.0) == *label)
					.count(),
				1,
				"{label}"
			);
		}
	}

	#[test]
	fn headings_only_for_commands_that_printed() {
		let source = "READ {a.csv}\nDEFINE X NUMERIC\nFREQ ILL\n";
		let output = "old run\nREAD a.csv: 4 records\nILL counts\n";
		let from = "old run\n".len();
		let read = from;
		let define = output.find("ILL").unwrap();
		let starts = [(0, 1), (read, 1), (define, 2), (define, 3)];
		let got = command_headings(output, from, &starts, source);
		assert_eq!(got, vec![(read, "READ {a.csv}".to_string()), (define, "FREQ ILL".to_string())]);
	}

	#[test]
	fn giving_up_a_program_removes_its_recovery_file() {
		let mut app = App::new(None, None);
		app.program = "READ {a.csv}".into();
		assert!(app.autosave_due(), "typed text is kept");
		app.autosaved.clone_from(&app.program);
		app.owns_recovery = true;
		assert!(!app.autosave_due(), "nothing new to keep");
		// what "Don't save" and Save do
		app.saved_program.clone_from(&app.program);
		assert!(app.autosave_due() && !app.keeps_recovery());
	}

	#[test]
	fn typed_program_counts_as_unsaved_until_saved() {
		let mut app = App::new(None, None);
		assert!(!app.unsaved());
		app.program = "FREQ ILL".into();
		assert!(app.unsaved());
		let dir = tempfile::tempdir().unwrap();
		app.path = dir.path().join("p.pgm").display().to_string();
		assert!(app.save());
		assert!(!app.unsaved());
	}

	#[test]
	fn output_history_keeps_prior_runs_when_browsing_and_running_again() {
		let mut app = App::new(None, None);
		app.run_history_example("TYPEOUT \"First report\"");
		app.run_history_example("TYPEOUT \"Second report\"");
		assert_eq!(app.history.len(), 1);
		assert_eq!(app.viewed_run, 1);
		app.viewed_run = 0;
		let (blocks, _, run) = app.viewed_output();
		assert!(
			matches!(blocks, [Block::Heading(h), Block::Typeout { plain, .. }]
				if h == "TYPEOUT \"First report\"" && plain.contains("First report"))
		);
		assert_eq!(run.unwrap().first_command, "TYPEOUT \"First report\"");
		app.run_history_example("TYPEOUT \"Third report\"");
		assert_eq!(app.viewed_run, 2);
		assert_eq!(app.history[1].run.source, "TYPEOUT \"Second report\"");
		assert_eq!(app.viewed_output().2.unwrap().source, app.program);
	}

	#[test]
	fn graphs_grow_to_the_chosen_size_and_never_past_the_pane() {
		let widths = |pane| [0, 1, 2, 3].map(|size| graph_width(pane, size));
		assert_eq!(widths(2324.0), [600.0, 900.0, 1400.0, 2300.0]);
		assert_eq!(widths(824.0), [600.0, 800.0, 800.0, 800.0]);
		assert_eq!(widths(100.0), [240.0; 4]);
	}

	#[test]
	fn undo_clear_restores_program_and_path() {
		let mut app = App::new(None, None);
		app.program = "LIST AGE".into();
		app.path = "survey.pgm".into();
		app.clear_program();
		assert!(app.program.is_empty() && app.path.is_empty());
		app.undo_clear();
		assert_eq!(app.program, "LIST AGE");
		assert_eq!(app.path, "survey.pgm");
		assert!(app.cleared.is_none());
	}

	#[test]
	fn tree_uses_epi_info_7_names_and_graph_opens_its_dialog() {
		for (group, commands) in COMMANDS.iter().filter(|(g, _)| *g != "Graphs") {
			for (label, ..) in *commands {
				let name = tree_name(label);
				assert!(
					name != *label || !label.chars().all(|c| !c.is_lowercase()),
					"{group}: {label} has no Epi Info 7 name"
				);
			}
		}
		assert_eq!(tree_name("FREQ"), "Frequencies");
		assert_eq!(tree_name("REGRESS"), "Linear Regression");
		let (_, graphs) = COMMANDS.iter().find(|(g, _)| *g == "Graphs").unwrap();
		for (label, ..) in *graphs {
			assert!(Dialog::for_command(label).is_some(), "{label}");
			assert!(!tree_name(label).starts_with("GRAPH"), "{label}");
		}
		assert_eq!(tree_name("GRAPH Box Plot"), "Box Plot");
	}

	#[test]
	fn help_examples_parse() {
		for (_, commands) in COMMANDS {
			for (label, _, example, _) in *commands {
				parse(example).unwrap_or_else(|e| panic!("{label}: {e:?}"));
			}
		}
	}

	const PROG: &str = "READ {a.csv}\nFREQ ILL\nTABLES A B\n\nMEANS AGE";

	#[test]
	fn cursor_runs_its_line() {
		// cursor inside "FREQ ILL" (line 2), no selection
		let at = PROG.find("ILL").unwrap();
		let (src, label) = selected_lines(PROG, at, at).unwrap();
		assert_eq!(label, "line 2");
		assert_eq!(src, "\nFREQ ILL");
	}

	#[test]
	fn selection_widens_to_whole_lines() {
		let a = PROG.find("ILL").unwrap();
		let b = PROG.find(" B").unwrap();
		let (src, label) = selected_lines(PROG, b, a).unwrap(); // either direction
		assert_eq!(label, "lines 2–3");
		assert_eq!(src, "\nFREQ ILL\nTABLES A B");
		// parsed, the commands keep the editor's line numbers
		let p = epi_analysis::program::parse(&src).unwrap();
		assert_eq!(p.iter().map(|l| l.line).collect::<Vec<_>>(), [2, 3]);
	}

	/// A command clicked on the left goes after the cursor's line, not
	/// into the middle of a word.
	#[test]
	fn command_goes_after_the_cursor_line() {
		let ctx = egui::Context::default();
		let mut app = App::new(None, None);
		app.program = "DEFINE ratio NUMERIC\nLIST".into();
		let mut s = egui::text_edit::TextEditState::default();
		s.cursor.set_char_range(Some(egui::text::CCursorRange::one(
			egui::text::CCursor::new(9),
		)));
		s.store(&ctx, editor_id());
		app.insert(&ctx, "TYPEOUT \"Note\"", true);
		assert_eq!(app.program, "DEFINE ratio NUMERIC\nTYPEOUT \"Note\"\nLIST");
		// at the very end, without a final newline
		app.program = "FREQ ILL".into();
		app.insert(&ctx, "LIST", true);
		assert!(app.program.starts_with("FREQ ILL\nLIST"), "{:?}", app.program);
	}

	#[test]
	fn selection_ending_at_a_line_start_stops_before_it() {
		let a = 0;
		let b = PROG.find("FREQ").unwrap(); // start of line 2
		assert_eq!(selected_lines(PROG, a, b).unwrap().1, "line 1");
	}

	#[test]
	fn blank_line_runs_nothing() {
		let at = PROG.find("\n\n").unwrap() + 1;
		assert!(selected_lines(PROG, at, at).is_none());
	}

	#[test]
	fn output_file_names() {
		let base = std::path::Path::new("/work");
		assert_eq!(output_file(base, "report"), PathBuf::from("/work/report.html"));
		assert_eq!(
			output_file(base, "out/Oswego.HTML"),
			PathBuf::from("/work/out/Oswego.HTML")
		);
		let home = PathBuf::from(std::env::var_os("HOME").unwrap());
		assert_eq!(
			output_file(base, "~/Documents/EpiInfo/a"),
			home.join("Documents/EpiInfo/a.html")
		);
	}

	#[test]
	fn print_page_preserves_the_current_program_as_literal_text() {
		let program = "\n  TYPEOUT \"</code><script>& é\"\n\tFREQ Age\n";
		let page = program_print_page(program, "Cases & visits.pgm").unwrap();
		let html = std::fs::read_to_string(&page).unwrap();
		assert!(html.contains("<title>Cases &amp; visits.pgm</title>"));
		assert!(html.contains("<pre><code>\n  TYPEOUT \"&lt;/code&gt;&lt;script&gt;&amp; é\"\n\tFREQ Age\n</code></pre>"));
		assert!(html.contains("window.print()"));
	}

	#[test]
	fn output_page_has_results_graphs_and_program() {
		let chart = epi_graph::Chart {
			title: "Onset".into(),
			x_title: String::new(),
			y_title: String::new(),
			kind: epi_graph::Kind::Pie { slices: vec![("A".into(), 1.0)] },
		};
		let blocks = [
			Block::Note("Ran line 2".into()),
			Block::Text("ILL  <Yes>\n".into()),
			Block::Graph(0),
			Block::Error("x".into()),
		];
		let html = output_html("oswego", &blocks, &[chart], "FREQ ILL");
		assert!(html.starts_with("<!doctype html>"));
		assert!(html.contains("<pre>ILL  &lt;Yes&gt;</pre>"));
		assert!(html.contains("<figure><svg"));
		assert!(html.contains("<p class=\"error\">Error: x</p>"));
		assert!(html.contains("<summary>Program</summary><pre>FREQ ILL</pre>"));
	}

	#[test]
	fn stopping_keeps_completed_output() {
		let mut app = App::new(None, None);
		app.program = "TYPEOUT \"Kept\"\nDIALOG \"Continue?\" TARGET TEXTINPUT\nTYPEOUT \"Skipped\"".into();
		app.run();
		let run = app.running.take().unwrap();
		let (_, reply) = run.questions.recv_timeout(Duration::from_secs(5)).unwrap();
		assert!(run.status().starts_with("Running DIALOG (line 2)… "));
		run.progress.stop.store(true, Ordering::Relaxed);
		reply.send(Some("yes".into())).unwrap();
		let result = run.done.recv_timeout(Duration::from_secs(5)).unwrap();
		app.finish(run, result);
		assert!(app.status.starts_with("Stopped after 2 of 3 commands, "));
		let html = output_html("Stopped", &app.output, &[], "");
		assert!(html.contains("Kept"));
		assert!(!html.contains("Skipped"));
	}

	#[test]
	fn timing_is_kept_in_saved_output() {
		let mut app = App::new(None, None);
		app.run_history_example("SET TIMING = ON\nTYPEOUT \"Summary\"");
		assert!(app.status.starts_with("Ran 2 commands in "));
		let html = output_html("Timing", &app.output, &[], "");
		assert_eq!(html.matches("<pre class=\"timing\">  (").count(), 2);
	}

	#[test]
	fn output_page_keeps_typeout_styling() {
		let blocks = [Block::Typeout {
			html: "<FONT SIZE=\"12\" COLOR=\"RED\"><B>Hi</B></FONT><BR/>".into(),
			plain: "Hi".into(),
		}];
		let html = output_html("t", &blocks, &[], "");
		assert!(
			html.contains("<FONT SIZE=\"12\" COLOR=\"RED\"><B>Hi</B></FONT><BR/>"),
			"{html}"
		);
	}

	#[test]
	fn table1_output_page_uses_a_table() {
		let cases = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../crates/epi-analysis/tests/cases.csv");
		let mut app = App::new(None, None);
		app.run_history_example(&format!(
			"READ {{{}}}\nSELECT AGE >= 18\nTABLE1 VILLAGE BY ILL PVALUE",
			cases.display()
		));
		let html = output_html("Table 1", &app.output, &[], "");
		assert!(html.contains("<table><tr><th>Variable</th>"), "{html}");
		assert!(html.contains("<th>Overall</th><th>p-value</th>"), "{html}");
		assert!(html.contains("<tr><td>VILLAGE</td>"), "{html}");
		assert!(html.contains("<tr><td>N</td><td>1</td><td>2</td><td>3</td>"), "{html}");
	}

	#[test]
	fn output_page_keeps_means_as_plain_text() {
		let table = epi_analysis::report::FrequencyOutput {
			range: 0..0,
			rows: Vec::new(),
			header_rows: Vec::new(),
			missing: 0,
			tail: String::new(),
			statistic: String::new(),
			web_table: false,
		};
		let blocks = [Block::Frequency(table, "AGE\n  Mean < 40\n".into())];
		let html = output_html("t", &blocks, &[], "");
		assert!(html.contains("<pre>AGE\n  Mean &lt; 40</pre>"), "{html}");
		assert!(!html.contains("<table>"));
	}

	#[test]
	fn dialog_waits_for_the_answer() {
		let cases = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../crates/epi-analysis/tests/cases.csv");
		let mut app = App::new(None, None);
		app.program = format!("READ {{{}}}\nDIALOG \"Which village?\" V DBVALUES cases VILLAGE\nSELECT VILLAGE = V\nLIST NAME\n", cases.display());
		let ctx = egui::Context::default();
		let frame = |app: &mut App| {
			let mut out = ctx.run_ui(Default::default(), |ui| {
				app.ctx = Some(ui.ctx().clone());
				app.poll_run();
				app.dialog_box(ui.ctx());
			});
			out.textures_delta.clear();
		};
		let wait_for = |app: &mut App, ready: fn(&App) -> bool, message: &str| {
			let deadline = Instant::now() + Duration::from_secs(10);
			while !ready(app) {
				assert!(Instant::now() < deadline, "{message}");
				frame(app);
				if !ready(app) {
					std::thread::sleep(Duration::from_millis(5));
				}
			}
		};
		app.run();
		wait_for(&mut app, |app| app.asking.is_some(), "the dialog did not appear");
		let a = app.asking.as_ref().unwrap();
		assert_eq!(a.ask.kind, AskKind::Choice(vec!["Demoso".into(), "Loikaw".into()]));
		// The program stays suspended across frames and until we send a reply.
		for _ in 0..30 {
			frame(&mut app);
		}
		assert!(app.asking.is_some() && app.running.is_some());
		assert!(matches!(
			app.running.as_ref().unwrap().done.recv_timeout(Duration::from_millis(150)),
			Err(std::sync::mpsc::RecvTimeoutError::Timeout)
		));
		let a = app.asking.take().unwrap();
		a.reply.send(Some("Loikaw".into())).unwrap();
		wait_for(&mut app, |app| app.running.is_none(), "the program did not finish");
		let text: String = app
			.output
			.iter()
			.filter_map(
				|b| if let Block::Text(t) = b { Some(t.as_str()) } else { None },
			)
			.collect();
		assert!(
			text.contains("V = Loikaw")
				&& text.contains("Daw Mya") && !text.contains("Ko Aung"),
			"{text}"
		);
		// the session goes on: running a selection uses V
		assert!(app.session.as_ref().unwrap().data.as_ref().unwrap().column("V").is_some());
	}
}
