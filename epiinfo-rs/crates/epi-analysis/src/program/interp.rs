//! Run Analysis programs on a dataset.
//!
//! Semantics follow Epi Info: arithmetic with a missing value is missing; a
//! comparison with a missing value is false, except `x = (.)` / `x <> (.)`;
//! text comparisons ignore case; SELECT narrows the current selection and
//! SELECT alone cancels it; ASSIGN and RECODE change only selected records
//! (and, inside IF, only the records of that branch). One leniency: ASSIGN to
//! a variable that was never DEFINEd creates it (Epi Info stops instead).

mod display;
mod doubts;
mod eval;
mod files;
mod functions;
mod graphs;
mod output;
mod records;
mod stats;
mod tidy;
mod variables;
mod vb_format;
mod written;

pub use eval::*;
pub(super) use functions::excel_serial_date;
use functions::*;
use graphs::*;
use output::*;
use stats::*;
use variables::*;
use vb_format::*;

use super::parser::NameStyle;
use super::parser::{
	BinOp, ClustersSpec, CoxPhSpec, DefineScope, DisplayFilter, Expr, KmSurvivalSpec, Located,
	LogisticSpec, MapAreasSpec, MapPointsSpec, NearestSpec, RecodeFrom, RunPgm, Source, Stmt,
	TablesSpec, TypeoutStyle, WriteSpec,
};
use super::permanent::{load_permanents, save_permanent_file};
use crate::report;
use crate::{crosstab, crosstab_strata, freq, means, paired_means, FreqOptions};
use epi_data::db::{Db, Val as DbVal};
use epi_data::{Column, ColumnData, Dataset, Date, DateOrder, DateTime};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Progress for one top-level run. Only the worker writes the current command.
#[derive(Debug, Default)]
pub struct Progress {
	current: Mutex<Option<(&'static str, usize, usize)>>,
	pub total: AtomicUsize,
	pub completed: AtomicUsize,
	pub stop: Arc<AtomicBool>,
}

impl Progress {
	pub fn current(&self) -> Option<(&'static str, usize, usize)> {
		self.current.try_lock().ok().and_then(|current| *current)
	}
}

pub fn elapsed_seconds(elapsed: Duration) -> String {
	let seconds = elapsed.as_secs_f64();
	let precision = if seconds < 10.0 { 2 } else { 1 };
	format!("{seconds:.precision$}")
}

/// A value during evaluation.
#[derive(Debug, Clone, PartialEq)]
pub enum Val {
	Missing,
	Num(f64),
	Text(String),
	Bool(bool),
	Date(Date),
	DateTime(DateTime),
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunError {
	pub line: usize,
	pub message: String,
}

impl RunError {
	fn stopped() -> Self {
		Self { line: 0, message: "Stopped".into() }
	}

	fn check_stop() -> Result<(), Self> {
		if epi_stats::cancel::requested() {
			return Err(Self::stopped());
		}
		Ok(())
	}

	pub fn is_stopped(&self) -> bool {
		self.line == 0 && self.message == "Stopped"
	}
}

impl std::fmt::Display for RunError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		write!(f, "line {}: {}", self.line, self.message)
	}
}

/// A source the current READ can write back to. Everything else (Access,
/// project .prj files, CSV and Excel) stays read-only here.
enum WriteTarget {
	Project { file: PathBuf, form: String },
	Table { file: PathBuf, table: String },
}

/// A READ dialog preview, moved into the session when its source still matches.
#[derive(Debug, Clone)]
pub struct ReadPreview {
	path: PathBuf,
	table: Option<String>,
	/// The row with the headings, when it was chosen.
	heading: Option<usize>,
	modified: Option<std::time::SystemTime>,
	/// The date order it was read with.
	order: DateOrder,
	pub data: Dataset,
}

impl ReadPreview {
	fn modified(path: &Path) -> Option<std::time::SystemTime> {
		let ext = path.extension()?.to_str()?.to_ascii_lowercase();
		// A PRJ points at another file. SQLite may have newer pages in its WAL.
		if ext == "prj" {
			return None;
		}
		if matches!(ext.as_str(), "db" | "sqlite" | "sqlite3") {
			let mut wal = path.as_os_str().to_owned();
			wal.push("-wal");
			if Path::new(&wal).exists() {
				return None;
			}
		}
		path.metadata().ok()?.modified().ok()
	}

	pub fn open(
		path: PathBuf,
		table: Option<String>,
		heading: Option<usize>,
		order: DateOrder,
	) -> Result<Self, epi_data::DataError> {
		epi_data::date::set_typing(order);
		let modified = Self::modified(&path);
		let data = match heading {
			Some(row) => epi_data::heading::open_from(&path, table.as_deref(), row)?,
			None => epi_data::open(&path, table.as_deref())?,
		};
		Ok(Self { path, table, heading, modified, order, data })
	}

	/// Keep the raw data for Dashboard refresh. Each run may recode its own copy.
	pub fn for_refresh(
		cache: &mut Option<Self>,
		path: PathBuf,
		table: Option<String>,
		heading: Option<usize>,
		order: DateOrder,
	) -> Result<Option<Self>, epi_data::DataError> {
		if !cache.as_ref().is_some_and(|r| r.matches(&path, &table, heading, order)) {
			*cache = None;
			if Self::modified(&path).is_some() {
				*cache = Some(Self::open(path, table, heading, order)?);
			}
		}
		Ok(cache.clone())
	}

	fn matches(
		&self,
		path: &Path,
		table: &Option<String>,
		heading: Option<usize>,
		order: DateOrder,
	) -> bool {
		self.path == path
			&& self.heading == heading
			&& self.order == order
			&& self.table == *table
			&& self.modified.is_some()
			&& self.modified == Self::modified(path)
	}
}

/// The state of an Analysis session.
#[derive(Debug, Default)]
pub struct Session {
	/// Blocks kept by CMD, by name in capitals.
	commands: std::collections::BTreeMap<String, Arc<[Located]>>,
	/// The CALLs running now, outermost first, to stop one that calls itself.
	calls: Vec<String>,
	objects: super::portable::Objects,
	groups: std::collections::BTreeMap<String, Vec<String>>,
	/// Folder that relative READ paths start from (the program's folder).
	pub base_dir: PathBuf,
	pub data: Option<Dataset>,
	pub read_preview: Option<ReadPreview>,
	pub data_name: Option<String>,
	/// Selected records; `None` = all.
	pub selected: Option<Vec<bool>>,
	/// Record order after SORT; `None` = as read.
	pub order: Option<Vec<usize>>,
	/// Kinds declared with DEFINE but not yet assigned.
	defined: Vec<(String, Option<String>)>,
	/// Text output so far.
	pub output: String,
	pub timing: bool,
	/// Windows opt in to the byte ranges of the timing lines.
	pub timing_output: Option<Vec<std::ops::Range<usize>>>,
	/// Windows opt in to where each top-level command's output starts:
	/// (byte offset in `output`, the command's line in the program).
	pub command_output: Option<Vec<(usize, usize)>>,
	progress: Option<Arc<Progress>>,
	/// Windows opt in to structured FREQ and MEANS tables alongside the plain report.
	pub frequency_output: Option<Vec<report::FrequencyOutput>>,
	/// Windows opt in to TYPEOUT formatting alongside the plain report.
	pub typeout_output: Option<Vec<TypeoutOutput>>,
	/// Dashboard opts in to the first 50 LIST rows as structured cells.
	pub list_output: Option<ListOutput>,
	/// Charts drawn so far (GRAPH, KMSURVIVAL), in order.
	pub graphs: Vec<epi_graph::Chart>,
	/// Tables made in this session (SUMMARIZE ... TO name), for READ name.
	pub tables: Vec<(String, Dataset)>,
	/// Records marked by DELETE (left out like unselected ones).
	deleted: Option<Vec<bool>>,
	/// The conditions behind `selected`, for records that MERGE adds.
	conditions: Vec<Expr>,
	/// Variables left out of `*` lists (HIDE).
	hidden: Vec<String>,
	/// The fields the data came with (UNDEFINE removes only others).
	read_names: Vec<String>,
	/// The file last READ (DISPLAY TABLES).
	source_file: Option<PathBuf>,
	/// The project a RUNPGM {project}:Name program came from, while it runs:
	/// relative READs also try EI7's folder layout around that project.
	runpgm_project: Option<PathBuf>,
	/// ROUTEOUT: output is also written to this file.
	route: Option<PathBuf>,
	/// Why the ROUTEOUT file could not be written; stops the program.
	route_error: Option<String>,
	/// QUIT was run.
	quit: bool,
	/// RUNPGM nesting (guards against a program running itself).
	depth: usize,
	/// SET options.
	pub settings: Settings,
	pub display_date_order: epi_data::DateOrder,
	/// The dates written in the program that runs.
	written: written::Written,
	/// The last READ (path, form), to read again when SET PROCESS changes.
	last_read: Option<(String, Option<String>, Option<usize>)>,
	/// The files (or patterns) the last combining READ named.
	stack_patterns: Vec<PathBuf>,
	/// The files this program writes, with their lines.
	writes: Vec<(usize, PathBuf)>,
	/// Answers DIALOG questions (the Analysis window shows a box); without
	/// it, DIALOG messages are printed and questions stop the program.
	pub asker: Option<Asker>,
	pub command_context: Option<fn(&'static str) -> &'static str>,
	/// Values DIALOG set: kept as variables across READs.
	globals: Vec<(String, Val)>,
	/// Declared kinds for GLOBAL / PERMANENT variables, kept beside `globals`.
	global_kinds: Vec<(String, Option<String>)>,
	/// Names of GLOBAL / PERMANENT variables kept in permanent-variables.json.
	permanent: Vec<String>,
}

/// Preview of a LIST report for the Dashboard web page.
#[derive(Debug, Clone, Default)]
pub struct ListOutput {
	pub headings: Vec<String>,
	pub rows: Vec<Vec<String>>,
	pub omitted: usize,
}

/// A DIALOG question, for the window to show.
#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
	pub title: String,
	pub prompt: String,
	pub kind: AskKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AskKind {
	/// OK only.
	Message,
	Text,
	Number,
	YesNo,
	/// "YYYY-MM-DD", "YYYY-MM-DD HH:MM", "HH:MM".
	Date,
	DateTime,
	Time,
	Choice(Vec<String>),
	/// A file path (to save to, if `write`), with the extensions the file
	/// window offers (empty: the window's usual data/output files).
	File {
		write: bool,
		extensions: Vec<String>,
	},
}

/// One group of built-in functions: Some(value) if it knows the name.
type CallGroup = fn(&Call) -> Result<Option<Val>, String>;

/// What answers DIALOG: given the question, the answer as typed, or None
/// when the user cancels (the program stops).
pub struct Asker(pub Box<AskFn>);

/// The function behind an [`Asker`].
pub type AskFn = dyn FnMut(&Ask) -> Option<String> + Send;

impl std::fmt::Debug for Asker {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.write_str("Asker")
	}
}

/// A TYPEOUT with formatting, for the saved web page; the plain text stays
/// in [`Session::output`].
#[derive(Debug, Clone, PartialEq)]
pub struct TypeoutOutput {
	/// Where the TYPEOUT's plain text sits in [`Session::output`].
	pub range: std::ops::Range<usize>,
	/// EI7's HTML for it (`<B>`, `<I>`, `<U>`, and/or `<FONT ...>`).
	pub html: String,
}

/// What SET changes.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
	/// Which records READ takes from an Epi Info project.
	pub process: epi_data::sqlite::Scope,
	/// FREQ counts missing values as a "(.)" row.
	pub include_missing: bool,
	/// How yes, no and missing are printed (SET YN, (+), (-), (.)).
	pub yes: String,
	pub no: String,
	pub missing: String,
	/// TABLES: row and column percents.
	pub percents: bool,
	/// FREQ and TABLES detail (SET STATISTICS = NONE/MINIMAL/INTERMEDIATE/COMPLETE).
	pub statistics: report::StatisticsLevel,
}

impl Default for Settings {
	fn default() -> Settings {
		Settings {
			process: Default::default(),
			include_missing: false,
			yes: "Yes".into(),
			no: "No".into(),
			missing: "(.)".into(),
			percents: true,
			statistics: report::StatisticsLevel::Complete,
		}
	}
}

impl Settings {
	fn show(&self) -> report::Show {
		report::Show {
			percents: self.percents,
			statistics: self.statistics.enabled(),
			level: self.statistics,
		}
	}

	/// Yes/No/missing labels as SET asked (the defaults stay as they are).
	fn yn(&self, label: &mut String) {
		match label.as_str() {
			"Yes" => *label = self.yes.clone(),
			"No" => *label = self.no.clone(),
			"(.)" => *label = self.missing.clone(),
			_ => {}
		}
	}

	fn text(&self) -> String {
		let process = match self.process {
			epi_data::sqlite::Scope::Undeleted => "UNDELETED",
			epi_data::sqlite::Scope::Deleted => "DELETED",
			epi_data::sqlite::Scope::Both => "BOTH",
		};
		let on = |b: bool| if b { "ON" } else { "OFF" };
		format!(
			"\n  SET  PROCESS = {process}   MISSING = {}   PERCENTS = {}   STATISTICS = {}   YN = \"{}\", \"{}\", \"{}\"\n",
			on(self.include_missing),
			on(self.percents),
			self.statistics.name(),
			self.yes,
			self.no,
			self.missing
		)
	}
}

/// The folder above `Projects` for a project laid out as
/// `<root>/Projects/<name>/<name>.mdb` (or `.prj`): returns `<root>`.
fn projects_root(proj: &Path) -> Option<PathBuf> {
	let project_dir = proj.parent()?; // <root>/Projects/<name>
	let projects_dir = project_dir.parent()?; // <root>/Projects
	projects_dir
		.file_name()
		.and_then(|n| n.to_str())
		.filter(|n| n.eq_ignore_ascii_case("Projects"))?;
	projects_dir.parent().map(Path::to_path_buf)
}

impl Session {
	pub fn new(base_dir: impl Into<PathBuf>) -> Session {
		let mut s = Session { base_dir: base_dir.into(), ..Default::default() };
		for (name, (kind, value)) in load_permanents() {
			s.global_kinds.push((name.clone(), kind));
			s.globals.push((name.clone(), value));
			s.permanent.push(name);
		}
		s
	}

	/// Resolve a READ path: the program's folder first; then, when the file is
	/// not there, EI7's folder layout — the folder above `Projects` for a
	/// project library program, then the project file's parent folders.
	fn read_path(&self, path: &str) -> PathBuf {
		let p = epi_data::resolve(&self.base_dir, path);
		if p.exists() || epi_data::db::is_url(path) || Path::new(path).is_absolute() {
			return p;
		}
		if let Some(proj) = &self.runpgm_project {
			if let Some(root) = projects_root(proj) {
				let candidate = epi_data::resolve(&root, path);
				if candidate.exists() {
					return candidate;
				}
			}
		}
		// `.\Projects\Sample\Sample.prj` where the Projects folder has another
		// name here: also try the path without its leading `Projects`.
		let norm = path.replace('\\', "/");
		let trimmed = norm.trim_start_matches("./");
		let without_projects = trimmed
			.split_once('/')
			.filter(|(first, _)| first.eq_ignore_ascii_case("Projects"))
			.map(|(_, rest)| rest.to_string());
		for proj in [self.runpgm_project.as_ref(), self.source_file.as_ref()]
			.into_iter()
			.flatten()
		{
			let tries: Vec<&str> =
				std::iter::once(path).chain(without_projects.as_deref()).collect();
			if let Some(found) = find_upwards(proj, &tries) {
				return found;
			}
		}
		p
	}

	/// Show the names in the current data, which may have changed since READ.
	fn suggest_name(&self, error: &mut RunError) {
		let Some(data) = &self.data else { return };
		let Some(name) = error
			.message
			.strip_prefix("there is no variable called \"")
			.and_then(|s| s.strip_suffix('"'))
		else {
			return;
		};
		let names = data.names();
		if names.is_empty() {
			return;
		}
		let wanted = name.to_lowercase();
		let letters: Vec<_> = wanted.chars().collect();
		// two wrong letters in a short name make another word
		let most = (letters.len() / 3).clamp(1, 2);
		let mut closest = None;
		let mut best = most + 1;
		let mut prefixes = Vec::new();
		for &column in &names {
			let lower = column.to_lowercase();
			if lower.starts_with(&wanted) {
				prefixes.push(column);
			}
			let other: Vec<_> = lower.chars().collect();
			if letters.len().abs_diff(other.len()) > most {
				continue;
			}
			let Some(n) = super::tidy::edits(&letters, &other, most) else { continue };
			if n <= best {
				// A tie gives no reason to pick one spelling over the other.
				closest = (n < best).then_some(column);
				best = n;
			}
		}
		error.message.push('.');
		let only = (prefixes.len() == 1).then(|| prefixes[0]);
		if let Some(column) = closest.or(only) {
			let column = super::name_ref(column);
			error.message.push_str(&format!(" Did you mean {column}?"));
		}
		error.message.push_str(" The variables now are: ");
		let shown: Vec<_> =
			names.iter().take(8).map(|name| super::name_ref(name)).collect();
		error.message.push_str(&shown.join(", "));
		if names.len() > 8 {
			error.message.push_str(&format!(", and {} more", names.len() - 8));
		}
		error.message.push('.');
	}

	pub fn set_progress(&mut self, progress: Arc<Progress>) {
		self.progress = Some(progress);
	}

	/// Run statements; stops at the first error or at a requested stop.
	pub fn run(&mut self, program: &[Located]) -> Result<(), RunError> {
		DATE_ORDER.with(|o| o.set(Some(self.display_date_order)));
		epi_data::date::set_typing(self.display_date_order);
		match self.progress.clone().filter(|_| self.depth == 0 && self.calls.is_empty()) {
			Some(progress) => {
				epi_stats::cancel::with_stop(progress.stop.clone(), || {
					self.run_statements(program)
				})
			}
			None => self.run_statements(program),
		}
	}

	/// Run a program's statements in order until QUIT, an error or Stop. The
	/// outermost run also tells the window how far it is and which part of the
	/// output belongs to which command.
	fn run_statements(&mut self, program: &[Located]) -> Result<(), RunError> {
		let top_level = self.depth == 0 && self.calls.is_empty();
		if top_level {
			self.written = written::Written::default();
			self.writes = program
				.iter()
				.filter_map(|s| match &s.stmt {
					Stmt::Write(spec) => {
						Some((s.line, write_target(&self.base_dir, spec)))
					}
					_ => None,
				})
				.collect();
		}
		let progress = self.progress.clone().filter(|_| top_level);
		if let Some(p) = &progress {
			p.total.store(program.len(), Relaxed);
			p.completed.store(0, Relaxed);
			*p.current.lock().unwrap() = None;
		}
		for (index, s) in program.iter().enumerate() {
			if self.quit {
				break;
			}
			RunError::check_stop()?;
			if let Some(p) = &progress {
				*p.current.lock().unwrap() =
					Some((command_name(&s.stmt), s.line, index + 1));
			}
			let started = top_level.then(Instant::now);
			if top_level {
				let at = self.output.len();
				if let Some(starts) = &mut self.command_output {
					starts.push((at, s.line));
				}
			}
			self.check_dates(s)?;
			let all = self.selection();
			if let Err(mut error) = self.exec(s, &all) {
				RunError::check_stop()?;
				self.suggest_name(&mut error);
				return Err(error);
			}
			if let Some(message) = self.route_error.take() {
				return Err(RunError { line: s.line, message });
			}
			if let Some(started) = started.filter(|_| self.timing) {
				let offset = self.output.len();
				self.say(format!("  ({} s)\n", elapsed_seconds(started.elapsed())));
				if let Some(ranges) = &mut self.timing_output {
					ranges.push(offset..self.output.len());
				}
			}
			if let Some(p) = &progress {
				p.completed.store(index + 1, Relaxed);
			}
		}
		Ok(())
	}

	/// Parse and run one program's text, with the RUNPGM depth guard.
	fn run_program_src(&mut self, src: &str, label: &str, line: usize) -> Result<(), RunError> {
		if self.depth >= 10 {
			return Err(RunError {
				line,
				message: "RUNPGM goes more than 10 programs deep (does a program run itself?)"
					.into(),
			});
		}
		let prog = super::parse(src)
			.map_err(|e| RunError { line, message: format!("{label}: {e}") })?;
		self.say(format!("\n  RUNPGM {label}\n"));
		self.depth += 1;
		let r = self.run(&prog);
		self.depth -= 1;
		r.map_err(|e| RunError {
			line,
			message: format!("{label} line {}: {}", e.line, e.message),
		})
	}

	/// The text of the program `name` saved in `project`, if any.
	fn project_program(
		project: &std::path::Path,
		name: &str,
	) -> Result<Option<String>, String> {
		let programs = epi_data::programs(project)
			.map_err(|e| format!("{}: {e}", project.display()))?;
		Ok(programs.into_iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, c)| c))
	}

	fn data(&self, line: usize) -> Result<&Dataset, RunError> {
		self.data
			.as_ref()
			.ok_or(RunError { line, message: "no data: use READ first".into() })
	}

	fn rows(&self) -> usize {
		self.data.as_ref().map_or(0, Dataset::rows)
	}

	/// The records in use, as a mask: selected and not deleted.
	pub fn selection(&self) -> Vec<bool> {
		let mut sel = self.selected.clone().unwrap_or_else(|| vec![true; self.rows()]);
		if let Some(del) = &self.deleted {
			for (s, d) in sel.iter_mut().zip(del) {
				*s &= !d;
			}
		}
		sel
	}

	/// Whether an expression reads a record's data (a source field or a
	/// STANDARD variable). GLOBAL / PERMANENT variables and DIALOG answers
	/// have one value for the run, so they do not count; nor do the
	/// constant SYSTEMDATE / SYSTEMTIME pseudo-functions.
	fn uses_data_field(&self, e: &Expr) -> bool {
		match e {
			Expr::Var(name) => {
				!self.globals.iter().any(|(n, _)| n.eq_ignore_ascii_case(name))
					&& !name.eq_ignore_ascii_case("SYSTEMDATE")
					&& !name.eq_ignore_ascii_case("SYSTEMTIME")
			}
			Expr::Neg(x) | Expr::Not(x) => self.uses_data_field(x),
			Expr::Bin(_, l, r) => self.uses_data_field(l) || self.uses_data_field(r),
			Expr::Call(_, args) => args.iter().any(|a| self.uses_data_field(a)),
			Expr::Num(_) | Expr::Str(_) | Expr::Missing | Expr::Yes | Expr::No => false,
		}
	}

	/// Evaluate a condition that uses no data fields (so its value is the
	/// same for every record). With no READ, GLOBAL / PERMANENT values still
	/// count as the one record Epi Info runs.
	fn eval_once(&self, cond: &Expr, line: usize) -> Result<Val, RunError> {
		let result = if let Some(data) = &self.data {
			eval(cond, data, 0)
		} else {
			let one = self.constant_record();
			eval(cond, &one, 0)
		};
		result.map_err(|m| RunError { line, message: m })
	}

	/// A one-row dataset holding the GLOBAL / PERMANENT values, for evaluating
	/// a condition before any READ.
	fn constant_record(&self) -> Dataset {
		Dataset {
			columns: self
				.globals
				.iter()
				.map(|(name, v)| {
					let kind = self
						.global_kind(name)
						.and_then(|k| kind_from_define(&k))
						.unwrap_or_else(|| val_kind(v));
					let data = build(kind, std::slice::from_ref(v))
						.unwrap_or_else(|_| {
							ColumnData::Text(vec![Some(show(v))])
						});
					Column::new(name.clone(), data)
				})
				.collect(),
		}
	}

	/// What LIST * shows: the variables that are not hidden, and the records
	/// in use in SORT order.
	pub fn shown(&self) -> Option<(Vec<&Column>, Vec<usize>)> {
		let data = self.data.as_ref()?;
		let names = self.star_names(data);
		let columns = names.iter().filter_map(|name| data.column(name)).collect();
		Some((columns, self.current_rows().collect()))
	}

	/// Names for `*` (all variables except hidden ones).
	fn star_names(&self, d: &Dataset) -> Vec<String> {
		d.names()
			.iter()
			.filter(|n| !self.hidden.iter().any(|h| h.eq_ignore_ascii_case(n)))
			.map(|n| n.to_string())
			.collect()
	}

	fn freq_names(&self, data: &Dataset, vars: &[String], except: &[String]) -> Vec<String> {
		if vars.is_empty() || vars.iter().any(|v| v == "*") {
			let excluded = self.group_members(except);
			self.star_names(data)
				.into_iter()
				.filter(|v| !excluded.iter().any(|e| e.eq_ignore_ascii_case(v)))
				.collect()
		} else {
			self.group_members(vars)
		}
	}

	fn group_members(&self, names: &[String]) -> Vec<String> {
		let mut fields: Vec<String> = Vec::new();
		for name in names {
			let members = self
				.groups
				.get(&name.to_ascii_uppercase())
				.map(Vec::as_slice)
				.unwrap_or_else(|| std::slice::from_ref(name));
			for member in members {
				if !fields.iter().any(|f| f.eq_ignore_ascii_case(member)) {
					fields.push(member.clone());
				}
			}
		}
		fields
	}

	/// A new dataset is in use: reset what referred to the old records.
	fn new_data(&mut self, d: Dataset) {
		self.groups.clear();
		self.read_names = d.names().iter().map(|s| s.to_string()).collect();
		self.data = Some(d);
		self.selected = None;
		self.conditions.clear();
		self.order = None;
		self.deleted = None;
		// GLOBAL and PERMANENT values (and DIALOG answers) stay
		for (name, _) in self.globals.clone() {
			if self.data.as_ref().is_some_and(|d| d.column(&name).is_none()) {
				if let Err(e) = self.store_global(&name) {
					self.say(format!(
						"  Not carried over to these records: {e}\n"
					));
				}
			}
		}
	}

	/// Selected records in output order, as a dataset of their own.
	fn current(&self, line: usize) -> Result<Dataset, RunError> {
		let d = self.data(line)?;
		let rows: Vec<_> = self.current_rows().collect();
		Ok(subset(d, &rows))
	}

	/// As [`current`](Self::current), with only the variables a command
	/// uses (names that are not columns are skipped; the command reports them).
	fn current_of(&self, line: usize, vars: &[Option<&str>]) -> Result<Dataset, RunError> {
		let d = self.data(line)?;
		let rows: Vec<_> = self
			.current_rows()
			.enumerate()
			.take_while(|(i, _)| !epi_stats::cancel::checkpoint(*i))
			.map(|(_, row)| row)
			.collect();
		RunError::check_stop()?;
		let names: Vec<&str> = vars.iter().flatten().copied().collect();
		Ok(d.take(&names, &rows))
	}

	fn current_rows(&self) -> impl Iterator<Item = usize> + '_ {
		(0..self.rows()).map(|i| self.order.as_ref().map_or(i, |order| order[i])).filter(
			|&i| {
				self.selected.as_ref().is_none_or(|rows| rows[i])
					&& self.deleted.as_ref().is_none_or(|rows| !rows[i])
			},
		)
	}

	/// CMD keeps its commands for the session; CALL runs them.
	fn cmd_command(&mut self, name: &str, body: &[Located]) {
		self.commands.insert(name.to_ascii_uppercase(), Arc::from(body));
	}

	/// CALL runs a block kept by CMD. A block that calls itself would never
	/// end, so that is an error.
	fn cmd_call(&mut self, line: usize, name: &str) -> Result<(), RunError> {
		let key = name.to_ascii_uppercase();
		let fail = |message| RunError { line, message };
		if self.calls.contains(&key) {
			return Err(fail(format!("Command {name} calls itself.")));
		}
		if self.calls.len() >= 32 {
			return Err(fail("CALL goes more than 32 commands deep.".into()));
		}
		let body = self
			.commands
			.get(&key)
			.cloned()
			.ok_or_else(|| fail(format!("Unknown command {name}.")))?;
		self.calls.push(key);
		let result = self.run_statements(&body);
		self.calls.pop();
		result
	}

	fn exec(&mut self, s: &Located, mask: &[bool]) -> Result<(), RunError> {
		RunError::check_stop()?;
		if self.quit {
			return Ok(());
		}
		let Some(context) = self.command_context else {
			return self.exec_statement(s, mask);
		};
		let previous = context(command_name(&s.stmt));
		let result = self.exec_statement(s, mask);
		context(previous);
		result
	}

	/// Run one command. `mask` says which records an ASSIGN inside IF may change.
	fn exec_statement(&mut self, s: &Located, mask: &[bool]) -> Result<(), RunError> {
		use Stmt::*;
		let line = s.line;
		let fail = |message: String| RunError { line, message };
		match &s.stmt {
			Read { path, what, heading, .. } => {
				self.cmd_read(line, path, what, *heading)?
			}
			Command { name, body } => self.cmd_command(name, body),
			Call(name) => self.cmd_call(line, name)?,
			ReadStack(spec) => self.cmd_read_stack(line, spec)?,
			Select(e) => self.cmd_select(line, e.as_ref())?,
			Execute(launch) => self.cmd_execute(line, launch)?,
			PrintOut(path) => self.cmd_print(line, path.as_deref())?,
			Beep => self.cmd_beep(),
			DefineGroup { name, fields } => {
				self.cmd_define_group(line, name, fields)?
			}
			DefineObject { name, class } => {
				self.objects.define(name, class).map_err(fail)?
			}
			Define { name, kind, scope, expr } => {
				self.cmd_define(line, mask, name, kind, scope, expr)?
			}
			Assign { name, expr } => self.cmd_assign(line, mask, name, expr)?,
			If { cond, then, otherwise } => {
				self.cmd_if(line, mask, cond, then, otherwise)?
			}
			Recode { from, to, rules, ordered } => {
				self.cmd_recode(line, mask, from, to, rules, *ordered)?
			}
			Freq { vars, except, strata, weight } => {
				self.cmd_freq(line, vars, except, strata, weight)?
			}
			Tables(spec) => self.cmd_tables(line, mask, spec)?,
			ReadTable(_)
			| SelectColumns { .. }
			| CleanNames(_)
			| CleanAge { .. }
			| CleanDate { .. }
			| CleanText { .. }
			| RemoveEmpty
			| CsFreq { .. }
			| CsTables { .. }
			| CsMeans { .. }
			| Duplicates(_)
			| RenameColumn { .. }
			| ReshapeLong { .. }
			| ReshapeWide { .. }
			| Summarize { .. }
			| Merge { .. }
			| Relate { .. }
			| Write(_)
			| Delete { .. }
			| Undelete(_)
			| Table1 { .. }
			| Describe { .. }
			| List { .. }
			| Sort { .. }
			| CancelSort => self.exec_dataset_statement(s)?,
			Means { .. } | TTest { .. } | Correlate(_) => {
				self.exec_means_statement(s)?
			}
			Logistic(spec) => self.cmd_logistic(line, spec)?,
			KmSurvival(spec) => self.cmd_km_survival(line, spec)?,
			Graph(g) => self.cmd_graph(line, g)?,
			CoxPh(spec) => self.cmd_cox_ph(line, spec)?,
			Regress { .. } => self.cmd_regress_statement(s)?,
			Typeout { text, style } => self.cmd_typeout(text, style),
			Quit => self.cmd_quit(),
			Header { level, text } => self.cmd_header(*level, text),
			TypeoutFile { path, style } => self.cmd_typeout_file(line, path, style)?,
			RouteOut { path, append } => self.cmd_route_out(line, path, *append)?,
			CloseOut => self.cmd_close_out(),
			RunPgm(which) => self.cmd_run_pgm(line, which)?,
			DeleteFile(pattern, silent) => {
				self.cmd_delete_file(line, pattern, silent)?
			}
			DeleteTable { path, name, silent, keep } => {
				self.cmd_delete_table(line, path, name, silent, keep)?
			}
			MapAreas(spec) => self.cmd_map_areas(line, spec)?,
			MapPoints(spec) => self.cmd_map_points(line, spec)?,
			Nearest(spec) => self.cmd_nearest(line, mask, spec)?,
			Clusters(spec) => self.cmd_clusters(line, mask, spec)?,
			Match { exposure, outcome, match_vars } => {
				self.cmd_match(line, exposure, outcome, match_vars)?
			}
			Dialog { prompt, var, kind, title } => {
				self.dialog(prompt, var.as_deref(), kind, title.as_deref())
					.map_err(&fail)?;
			}
			Set(opts) => self.cmd_set(line, opts)?,
			Hide { vars, except, hide } => self.cmd_hide(line, vars, except, hide)?,
			Undefine(names) => self.cmd_undefine(line, names)?,
			Display { what, filter, file, out_table } => {
				self.cmd_display(line, what, filter, file, out_table)?
			}
			Unsupported { command, .. } => self.unsupported(command),
		}
		Ok(())
	}

	/// The commands of [`Self::exec_statement`] that compare means
	/// or relate numbers.
	fn exec_means_statement(&mut self, s: &Located) -> Result<(), RunError> {
		match &s.stmt {
			Stmt::Means { var, by, weight, strata, out, checks } => {
				self.cmd_means(s.line, var, by, (weight, strata), out, *checks)
			}
			Stmt::TTest { first, second, checks } => {
				self.cmd_ttest(s.line, first, second, *checks)
			}
			Stmt::Correlate(vars) => self.cmd_correlate(s.line, vars),
			_ => unreachable!("only MEANS, TTEST and CORRELATE come here"),
		}
	}

	/// The commands of [`Self::exec_statement`] that work on the whole dataset.
	fn exec_dataset_statement(&mut self, s: &Located) -> Result<(), RunError> {
		use Stmt::*;
		let line = s.line;
		match &s.stmt {
			List { vars, except } => self.cmd_list(line, vars, except)?,
			Describe { vars, by } => self.cmd_describe(line, vars, by.as_deref())?,
			Table1 { vars, by, median, pvalue } => {
				self.cmd_table1(line, vars, by.as_deref(), *median, *pvalue)?
			}
			CsFreq { vars, except, design } => {
				self.cmd_cs_freq(line, vars, except, design)?
			}
			CsTables { exposure, outcome, design } => {
				self.cmd_cs_tables(line, exposure, outcome, design)?
			}
			CsMeans { var, by, design } => {
				self.cmd_cs_means(line, var, by.as_deref(), design)?
			}
			ReadTable(name) => self.cmd_read_table(line, name)?,
			SelectColumns { patterns, keep } => {
				self.cmd_select_columns(line, patterns, *keep)?
			}
			Duplicates(vars) => self.cmd_duplicates(line, vars)?,
			RemoveEmpty => self.cmd_remove_empty(line)?,
			CleanNames(style) => self.cmd_clean_names(line, *style)?,
			CleanAge { from, to, months } => {
				self.cmd_clean_age(line, from, to, *months)?
			}
			CleanDate { from, to, first_year, limit } => {
				self.cmd_clean_date(line, from, to, *first_year, limit.as_ref())?
			}
			CleanText { from, to, fixes } => {
				self.cmd_clean_text(line, from, to, fixes)?
			}
			RenameColumn { from, to } => self.cmd_rename_column(line, from, to)?,
			ReshapeLong { vars, names, values, id } => {
				let data = self.current(line)?;
				let result = super::reshape::long(&data, vars, names, values, id)
					.map_err(|message| RunError { line, message })?;
				self.use_reshape("LONG", result);
			}
			ReshapeWide { value, by, id } => {
				let data = self.current(line)?;
				let result = super::reshape::wide(&data, value, by, id)
					.map_err(|message| RunError { line, message })?;
				let dropped = data
					.names()
					.into_iter()
					.filter(|name| {
						![id, by, value]
							.iter()
							.any(|keep| name.eq_ignore_ascii_case(keep))
					})
					.collect::<Vec<_>>();
				self.use_reshape("WIDE", result);
				if !dropped.is_empty() {
					self.say(format!(
						"  Dropped variables: {}\n",
						dropped.join(", ")
					));
				}
			}
			Summarize { aggs, to, strata, weight } => {
				self.cmd_summarize(line, aggs, to, strata, weight)?
			}
			Merge { source, keys, mode } => self.cmd_merge(line, source, keys, mode)?,
			Relate { source, keys, how } => self.cmd_relate(line, source, keys, how)?,
			Write(spec) => self.cmd_write(line, spec)?,
			Delete { cond, permanent, silent, savedata: _ } => {
				self.cmd_delete(line, cond, permanent, silent)?
			}
			Undelete(cond) => self.cmd_undelete(line, cond)?,
			Sort { keys } if keys.is_empty() => self.cancel_sort(),
			Sort { keys } => self.cmd_sort(line, keys)?,
			CancelSort => self.cancel_sort(),
			_ => unreachable!("expected a dataset command"),
		}
		Ok(())
	}

	fn cancel_select(&mut self) {
		self.selected = None;
		self.conditions.clear();
		self.say(format!("\n  SELECT cancelled: {} records\n", self.rows()));
	}

	fn cancel_sort(&mut self) {
		self.order = None;
		self.say("\n  SORT cancelled: records in their original order\n");
	}

	fn cmd_select(&mut self, line: usize, e: Option<&Expr>) -> Result<(), RunError> {
		let Some(e) = e else {
			self.cancel_select();
			return Ok(());
		};
		let fail = |message: String| RunError { line, message };
		let d = self.data(line)?;
		let mut sel = self.selection();
		for (i, keep) in sel.iter_mut().enumerate() {
			if *keep {
				*keep = truthy(&eval(e, d, i).map_err(&fail)?);
			}
		}
		let n = sel.iter().filter(|x| **x).count();
		let note = doubts::condition_note(e, d);
		self.selected = Some(sel);
		self.conditions.push(e.clone());
		self.say(format!("\n  SELECT: {n} of {} records\n{note}", self.rows()));
		Ok(())
	}

	/// Sort command (one arm of `exec`).
	fn cmd_sort(&mut self, line: usize, keys: &[(String, bool)]) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let d = self.data(line)?;
		let cols: Vec<(&Column, bool)> = keys
			.iter()
			.map(|(k, desc)| {
				d.column(k).map(|c| (c, *desc)).ok_or_else(|| {
					fail(format!("there is no variable called \"{k}\""))
				})
			})
			.collect::<Result<_, _>>()?;
		let mut order: Vec<usize> = (0..d.rows()).collect();
		order.sort_by(|&a, &b| {
			for (c, desc) in &cols {
				let o = order_key(c, a, b);
				let o = if *desc { o.reverse() } else { o };
				if o.is_ne() {
					return o;
				}
			}
			std::cmp::Ordering::Equal
		});
		self.order = Some(order);
		Ok(())
	}
}

fn listed_keys(keys: &[String], total: usize) -> String {
	let mut text = keys.join(", ");
	if total > keys.len() {
		text += &format!(", ...and {} more", total - keys.len());
	}
	text
}

/// The EI7 command a statement came from, for error messages.
fn command_name(s: &Stmt) -> &'static str {
	match s {
		Stmt::Read { .. } | Stmt::ReadStack(_) => "READ",
		Stmt::Select(_) => "SELECT",
		Stmt::Execute(_) => "EXECUTE",
		Stmt::DeleteFile(..) => "DELETE FILE",
		Stmt::DeleteTable { .. } => "DELETE TABLES",
		Stmt::PrintOut(_) => "PRINTOUT",
		Stmt::Beep => "BEEP",
		Stmt::DefineGroup { .. } => "DEFINE GROUPVAR",
		Stmt::DefineObject { .. } => "DEFINE DLLOBJECT",
		Stmt::Define { .. } => "DEFINE",
		Stmt::Assign { .. } => "ASSIGN",
		Stmt::If { .. } => "IF",
		Stmt::Command { .. } => "CMD",
		Stmt::Call(_) => "CALL",
		Stmt::Recode { .. } => "RECODE",
		Stmt::Freq { .. } => "FREQ",
		Stmt::Tables(TablesSpec { .. }) => "TABLES",
		Stmt::Means { .. } => "MEANS",
		Stmt::Describe { .. } => "DESCRIBE",
		Stmt::Table1 { .. } => "TABLE1",
		Stmt::TTest { .. } => "TTEST",
		Stmt::Correlate(_) => "CORRELATE",
		Stmt::CsFreq { .. } => "FREQ",
		Stmt::CsTables { .. } => "TABLES",
		Stmt::CsMeans { .. } => "MEANS",
		Stmt::Logistic(LogisticSpec { .. }) => "LOGISTIC",
		Stmt::KmSurvival(KmSurvivalSpec { .. }) => "KMSURVIVAL",
		Stmt::Graph(_) => "GRAPH",
		Stmt::Display { .. } => "DISPLAY",
		Stmt::Undefine(_) => "UNDEFINE",
		Stmt::Hide { .. } => "HIDE",
		Stmt::SelectColumns { keep: true, .. } => "KEEP",
		Stmt::SelectColumns { keep: false, .. } => "DROP",
		Stmt::Duplicates(_) => "DUPLICATES",
		Stmt::RemoveEmpty => "REMOVE EMPTY",
		Stmt::CleanNames(_) => "CLEANNAMES",
		Stmt::CleanAge { .. } => "CLEANAGE",
		Stmt::CleanDate { .. } => "CLEANDATE",
		Stmt::CleanText { .. } => "CLEANTEXT",
		Stmt::RenameColumn { .. } => "RENAME",
		Stmt::MapAreas(MapAreasSpec { .. }) => "MAP",
		Stmt::MapPoints(MapPointsSpec { .. }) => "MAP",
		Stmt::Nearest(_) => "NEAREST",
		Stmt::Clusters(_) => "CLUSTERS",
		Stmt::Match { .. } => "MATCH",
		Stmt::Set(_) => "SET",
		Stmt::Dialog { .. } => "DIALOG",
		Stmt::RouteOut { .. } => "ROUTEOUT",
		Stmt::CloseOut => "CLOSEOUT",
		Stmt::Header { .. } => "HEADER",
		Stmt::TypeoutFile { .. } => "TYPEOUT",
		Stmt::RunPgm(_) => "RUNPGM",
		Stmt::Quit => "QUIT",
		Stmt::CancelSort => "CANCEL SORT",
		Stmt::Delete { .. } => "DELETE",
		Stmt::Undelete(_) => "UNDELETE",
		Stmt::ReadTable(_) => "READ",
		Stmt::Summarize { .. } => "SUMMARIZE",
		Stmt::ReshapeLong { .. } | Stmt::ReshapeWide { .. } => "RESHAPE",
		Stmt::Merge { .. } => "MERGE",
		Stmt::Relate { .. } => "RELATE",
		Stmt::Write(WriteSpec { .. }) => "WRITE",
		Stmt::CoxPh(CoxPhSpec { .. }) => "COXPH",
		Stmt::Regress { .. } => "REGRESS",
		Stmt::List { .. } => "LIST",
		Stmt::Sort { .. } => "SORT",
		Stmt::Typeout { .. } => "TYPEOUT",
		Stmt::Unsupported { .. } => "UNSUPPORTED",
	}
}

/// The file a WRITE makes, with the ending its format needs.
fn write_target(base: &Path, spec: &WriteSpec) -> PathBuf {
	let mut file = epi_data::resolve(base, &spec.path);
	let format = spec.format.to_ascii_lowercase().replace(' ', "");
	let ending = file.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
	let ending = ending.as_deref();
	if format == "text" && !matches!(ending, Some("csv" | "txt")) {
		file.set_extension("csv");
	} else if (format.starts_with("epi7") || format.starts_with("sqlite"))
		&& file.extension().is_none()
	{
		file.set_extension("db");
	} else if (format.starts_with("excel") || format == "xlsx") && ending != Some("xlsx") {
		file.set_extension("xlsx");
	}
	file
}

/// A DISPLAY DBVARIABLES row: name, type, values, missing, notes, first values.
type VarRow = (String, String, String, String, String, String);

/// How a value prints (as Epi Info: Yes/No, ISO dates).
pub fn show(v: &Val) -> String {
	match v {
		Val::Missing => "(.)".into(),
		Val::Num(x) => {
			if x.fract() == 0.0 && x.abs() < 1e15 {
				format!("{}", *x as i64)
			} else {
				format!("{x}")
			}
		}
		Val::Text(s) => s.clone(),
		Val::Bool(b) => if *b { "Yes" } else { "No" }.into(),
		Val::Date(d) => d.to_string(),
		Val::DateTime(t) => t.to_string(),
	}
}

/// An Epi Info function call: its name and values, for checks and messages.
struct Call<'a> {
	f: &'a str,
	a: &'a [Val],
}

thread_local! {
	/// How the person writes dates (Display setting), for TXTTODATE's
	/// 1/12/2024: set when a program runs.
	static DATE_ORDER: std::cell::Cell<Option<epi_data::DateOrder>> =
		const { std::cell::Cell::new(None) };
}

#[cfg(test)]
mod like_tests;
