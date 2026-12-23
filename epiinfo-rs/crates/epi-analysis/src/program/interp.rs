//! Run Analysis programs on a dataset.
//!
//! Semantics follow Epi Info: arithmetic with a missing value is missing; a
//! comparison with a missing value is false, except `x = (.)` / `x <> (.)`;
//! text comparisons ignore case; SELECT narrows the current selection and
//! SELECT alone cancels it; ASSIGN and RECODE change only selected records
//! (and, inside IF, only the records of that branch). One leniency: ASSIGN to
//! a variable that was never DEFINEd creates it (Epi Info stops instead).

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
		order: DateOrder,
	) -> Result<Self, epi_data::DataError> {
		epi_data::date::set_typing(order);
		let modified = Self::modified(&path);
		let data = epi_data::open(&path, table.as_deref())?;
		Ok(Self { path, table, modified, order, data })
	}

	/// Keep the raw data for Dashboard refresh. Each run may recode its own copy.
	pub fn for_refresh(
		cache: &mut Option<Self>,
		path: PathBuf,
		table: Option<String>,
		order: DateOrder,
	) -> Result<Option<Self>, epi_data::DataError> {
		if !cache.as_ref().is_some_and(|r| r.matches(&path, &table, order)) {
			*cache = None;
			if Self::modified(&path).is_some() {
				*cache = Some(Self::open(path, table, order)?);
			}
		}
		Ok(cache.clone())
	}

	fn matches(&self, path: &Path, table: &Option<String>, order: DateOrder) -> bool {
		self.path == path
			&& self.order == order
			&& self.table == *table
			&& self.modified.is_some()
			&& self.modified == Self::modified(path)
	}
}

/// The state of an Analysis session.
#[derive(Debug, Default)]
pub struct Session {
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
	/// The last READ (path, form), to read again when SET PROCESS changes.
	last_read: Option<(String, Option<String>)>,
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

	/// "there is no variable called X": add "Did you mean Y?" when exactly
	/// one variable starts with X.
	fn suggest_name(&self, error: &mut RunError) {
		let Some(data) = &self.data else { return };
		let Some(name) = error
			.message
			.strip_prefix("there is no variable called \"")
			.and_then(|s| s.strip_suffix('"'))
		else {
			return;
		};
		let prefix = name.to_lowercase();
		let mut matches =
			data.columns.iter().filter(|c| c.name.to_lowercase().starts_with(&prefix));
		if let (Some(column), None) = (matches.next(), matches.next()) {
			error.message.push_str(&format!(". Did you mean {}?", column.name));
		}
	}

	pub fn set_progress(&mut self, progress: Arc<Progress>) {
		self.progress = Some(progress);
	}

	/// Run statements; stops at the first error or at a requested stop.
	pub fn run(&mut self, program: &[Located]) -> Result<(), RunError> {
		DATE_ORDER.with(|o| o.set(Some(self.display_date_order)));
		epi_data::date::set_typing(self.display_date_order);
		match self.progress.clone().filter(|_| self.depth == 0) {
			Some(progress) => {
				epi_stats::cancel::with_stop(progress.stop.clone(), || {
					self.run_statements(program)
				})
			}
			None => self.run_statements(program),
		}
	}

	fn run_statements(&mut self, program: &[Located]) -> Result<(), RunError> {
		let top_level = self.depth == 0;
		if top_level {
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

	/// The current selection as a mask.
	fn selection(&self) -> Vec<bool> {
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

	fn confirm_delete(&mut self, target: String, silent: bool) -> Result<(), String> {
		if silent {
			return Ok(());
		}
		let ask = Ask {
			title: "Confirm deletion".into(),
			prompt: target,
			kind: AskKind::YesNo,
		};
		match self.asker.as_mut().and_then(|a| (a.0)(&ask)) {
			Some(v) if matches!(
				v.to_ascii_lowercase().as_str(),
				"yes" | "y" | "1" | "(+)" | "true"
			) =>
			{
				Ok(())
			}
			_ => Err("Deletion cancelled.".into()),
		}
	}

	/// Where DELETE / UNDELETE may write: a SQLite or PostgreSQL Epi Info
	/// project form, or a plain SQLite table. `None` keeps the session-only
	/// behaviour (read-only sources).
	fn write_target(&self) -> Option<WriteTarget> {
		let file = self.source_file.clone()?;
		let loc = file.to_string_lossy().to_string();
		let ext = file
			.extension()
			.and_then(|e| e.to_str())
			.unwrap_or("")
			.to_ascii_lowercase();
		let is_sqlite = matches!(ext.as_str(), "db" | "sqlite" | "sqlite3");
		if !is_sqlite && !epi_data::db::is_url(&loc) {
			return None;
		}
		let what = self.last_read.as_ref().and_then(|(_, w)| w.clone());
		let forms = epi_data::sqlite::list_forms(&file).ok()?;
		let is_form = what
			.as_ref()
			.is_some_and(|w| forms.iter().any(|f| f.eq_ignore_ascii_case(w)))
			|| (what.is_none() && forms.len() == 1);
		if is_form {
			let form = what.or_else(|| forms.first().cloned())?;
			return Some(WriteTarget::Project { file, form });
		}
		// Plain tables are written only for SQLite files; a PostgreSQL
		// database without an Epi Info project stays read-only here.
		if !is_sqlite {
			return None;
		}
		let tables = epi_data::sqlite::list_tables(&file).ok()?;
		let is_table = what
			.as_ref()
			.is_some_and(|w| tables.iter().any(|t| t.eq_ignore_ascii_case(w)))
			|| (what.is_none() && tables.len() == 1);
		if is_table {
			let table = what.or_else(|| tables.first().cloned())?;
			return Some(WriteTarget::Table { file, table });
		}
		None
	}

	/// The `UniqueKey` of each record `hit` selects (project forms only).
	fn project_keys(&self, d: &Dataset, hit: &[bool]) -> Result<Vec<i64>, String> {
		let Some(col) = d.column("UniqueKey") else {
			return Err(
				"the open data has no UniqueKey column to match records by".into()
			);
		};
		let ColumnData::Number(v) = &col.data else {
			return Err("the UniqueKey column is not numeric".into());
		};
		let mut out = Vec::new();
		for (i, keep) in hit.iter().enumerate() {
			if *keep {
				out.push(v[i].map(|x| x as i64).ok_or_else(|| {
					"a record is missing its UniqueKey".to_string()
				})?);
			}
		}
		Ok(out)
	}

	/// `(row, UniqueKey)` for every record `cond` matches (UNDELETE).
	fn row_keys_matching(
		&self,
		d: &Dataset,
		cond: &Option<Expr>,
	) -> Result<Vec<(usize, i64)>, String> {
		let Some(col) = d.column("UniqueKey") else {
			return Err(
				"the open data has no UniqueKey column to match records by".into()
			);
		};
		let ColumnData::Number(v) = &col.data else {
			return Err("the UniqueKey column is not numeric".into());
		};
		let mut out = Vec::new();
		for i in 0..d.rows() {
			let ok = match cond {
				None => true,
				Some(e) => truthy(&eval(e, d, i)?),
			};
			if ok {
				out.push((
					i,
					v[i].map(|x| x as i64).ok_or_else(|| {
						"a record is missing its UniqueKey".to_string()
					})?,
				));
			}
		}
		Ok(out)
	}

	/// The SQLite `rowid` of each record `hit` selects, in the same full-table
	/// scan order `epi_data::sqlite::read_table` used.
	fn table_rowids(
		&self,
		file: &Path,
		table: &str,
		d: &Dataset,
		hit: &[bool],
	) -> Result<Vec<i64>, String> {
		let db = Db::sqlite(file).map_err(|e| e.to_string())?;
		let actual = db.table(table).map_err(|e| e.to_string())?.ok_or("Unknown table.")?;
		let rows = db
			.rows(&format!("SELECT rowid FROM {}", super::delete::quote(&actual)), &[])
			.map_err(|e| e.to_string())?;
		if rows.len() != d.rows() {
			return Err(
				"the table changed since READ; READ it again before DELETE".into()
			);
		}
		let mut out = Vec::new();
		for (i, keep) in hit.iter().enumerate() {
			if *keep {
				out.push(rows[i][0]
					.int()
					.ok_or_else(|| "a row is missing its rowid".to_string())?);
			}
		}
		Ok(out)
	}

	fn mark_session(&mut self, hit: &[bool]) {
		let n = self.data.as_ref().map_or(0, |d| d.rows());
		let mut del = self.deleted.clone().unwrap_or_else(|| vec![false; n]);
		for (x, keep) in del.iter_mut().zip(hit) {
			*x |= *keep;
		}
		self.deleted = Some(del);
	}

	/// Keep every record `hit` did not remove, as the current data.
	fn apply_permanent(&mut self, d: &Dataset, hit: &[bool]) {
		let keep: Vec<usize> = (0..d.rows()).filter(|&i| !hit[i]).collect();
		let kept = d.take_rows(&keep);
		let names = self.read_names.clone();
		self.new_data(kept);
		self.read_names = names;
	}

	/// Back up before a permanent project delete: the whole SQLite file, or
	/// the rows about to go as CSVs under the settings folder for PostgreSQL.
	fn backup_before_delete(
		&self,
		file: &Path,
		proj: &epi_data::project::Project,
		plan: &epi_data::project::CascadePlan,
	) -> Result<String, String> {
		if proj.is_shared() {
			let dir = super::permanent::settings_dir()
				.map(|d| d.join("backups"))
				.ok_or_else(|| {
					"no settings folder to write the backup into".to_string()
				})?;
			let rows = proj.cascade_backup_rows(plan).map_err(|e| e.to_string())?;
			let files = super::delete::backup_csvs(&dir, &rows)?;
			Ok(files.iter()
				.map(|p| p.display().to_string())
				.collect::<Vec<_>>()
				.join(", "))
		} else {
			Ok(super::delete::backup_sqlite(file)?.display().to_string())
		}
	}

	/// A new dataset is in use: reset what referred to the old records.
	fn new_data(&mut self, d: Dataset) {
		self.groups.clear();
		self.read_names = d.names().iter().map(|s| s.to_string()).collect();
		self.data = Some(d);
		self.selected = None;
		self.order = None;
		self.deleted = None;
		// GLOBAL and PERMANENT values (and DIALOG answers) stay
		for (name, _) in self.globals.clone() {
			if self.data.as_ref().is_some_and(|d| d.column(&name).is_none()) {
				if let Err(e) = self.store_global(&name) {
					self.say(format!("  Not carried over to these records: {e}\n"));
				}
			}
		}
	}

	/// DIALOG: ask (or show), and put the answer in the variable.
	fn dialog(
		&mut self,
		prompt: &str,
		var: Option<&str>,
		kind: &super::parser::DialogKind,
		title: Option<&str>,
	) -> Result<(), String> {
		use super::parser::DialogKind as D;
		let ask_kind = match kind {
			D::Message => AskKind::Message,
			D::Number => AskKind::Number,
			D::Text => AskKind::Text,
			D::YesNo => AskKind::YesNo,
			D::Date => AskKind::Date,
			D::DateTime => AskKind::DateTime,
			D::Time => AskKind::Time,
			D::Choice(c) => AskKind::Choice(c.clone()),
			D::Variables => AskKind::Choice(self.variable_names()),
			D::Values { table, variable } => {
				let d = self.source(&Source {
					path: table.clone(),
					what: None,
					file: false,
				})?;
				let c = d.column(variable).ok_or_else(|| {
					format!("there is no variable called \"{variable}\"")
				})?;
				let mut vals: Vec<String> =
					(0..d.rows()).filter_map(|i| c.data.display(i)).collect();
				vals.sort();
				vals.dedup();
				AskKind::Choice(vals)
			}
			D::Forms => {
				let f = self
					.source_file
					.as_ref()
					.ok_or("DIALOG DBVIEWS needs a project: READ one first")?;
				AskKind::Choice(
					epi_data::sqlite::list_forms(f)
						.map_err(|e| e.to_string())?,
				)
			}
			D::File { write, extensions } => {
				AskKind::File { write: *write, extensions: extensions.clone() }
			}
		};
		let ask = Ask {
			title: title.unwrap_or("Epi Info").to_string(),
			prompt: prompt.to_string(),
			kind: ask_kind.clone(),
		};
		let answer = match &mut self.asker {
			Some(a) => (a.0)(&ask).ok_or("cancelled at the DIALOG box; the program stopped")?,
			None if ask_kind == AskKind::Message => {
				self.say(format!("\n  {}\n", prompt));
				return Ok(());
			}
			None => {
				return Err(
					"DIALOG asks the user a question: run the program in the Analysis window"
						.into(),
				)
			}
		};
		let Some(var) = var else { return Ok(()) };
		let t = answer.trim();
		let v = if t.is_empty() {
			Val::Missing
		} else {
			match ask_kind {
				AskKind::Number => Val::Num(
					t.parse()
						.map_err(|_| format!("\"{t}\" is not a number"))?,
				),
				AskKind::YesNo => Val::Bool(matches!(
					t.to_ascii_lowercase().as_str(),
					"yes" | "y" | "(+)" | "1" | "true"
				)),
				AskKind::Date => Val::Date(self.display_date_order.parse_one(t).ok_or_else(|| {
					format!("\"{t}\" is not a date ({})", self.display_date_order.label())
				})?),
				AskKind::DateTime => {
					Val::DateTime(self.display_date_order.parse_one_time(t).ok_or_else(|| {
						format!("\"{t}\" is not a date and time")
					})?)
				}
				_ => Val::Text(t.to_string()),
			}
		};
		self.say(format!("\n  DIALOG: {var} = {}\n", if t.is_empty() { "(.)" } else { t }));
		self.defined.retain(|(n, _)| !n.eq_ignore_ascii_case(var));
		self.globals.retain(|(n, _)| !n.eq_ignore_ascii_case(var));
		self.globals.push((var.to_string(), v.clone()));
		if let Some(n) = self.data.as_ref().map(|d| d.rows()) {
			// a new value replaces the old (its kind may differ)
			if let Some(d) = self.data.as_mut() {
				d.columns.retain(|c| !c.name.eq_ignore_ascii_case(var));
			}
			self.store(var, vec![Some(v); n])?;
		}
		Ok(())
	}

	/// The variables DBVARIABLES offers: the current data's fields, the
	/// STANDARD variables DEFINE made, and GLOBAL / PERMANENT values.
	fn variable_names(&self) -> Vec<String> {
		let mut names: Vec<String> = Vec::new();
		let mut add = |n: &str| {
			if !names.iter().any(|x| x.eq_ignore_ascii_case(n)) {
				names.push(n.to_string());
			}
		};
		if let Some(d) = &self.data {
			for n in d.names() {
				add(n);
			}
		}
		for (n, _) in &self.defined {
			add(n);
		}
		for (n, _) in &self.globals {
			add(n);
		}
		for (n, _) in &self.global_kinds {
			add(n);
		}
		for n in &self.permanent {
			add(n);
		}
		names
	}

	/// The text and tidy session-table listing for a DISPLAY command.
	fn display_listing(
		&self,
		what: &str,
		filter: &DisplayFilter,
		file: Option<&str>,
	) -> Result<(String, Dataset), String> {
		match what {
			"DBVARIABLES" => self.display_variables(filter),
			_ => Ok(self.display_tables(file)),
		}
	}

	/// One DISPLAY DBVARIABLES row: name, type, values, missing, notes, first values.
	fn variable_row(
		&self,
		d: &Dataset,
		name: String,
		filter: &DisplayFilter,
	) -> Result<VarRow, String> {
		if let Some(c) = d.column(&name) {
			let missing = (0..d.rows()).filter(|&i| c.data.is_missing(i)).count();
			let mut notes = Vec::new();
			if c.labels.is_some() {
				notes.push("value labels");
			}
			if !self.read_names.iter().any(|r| r.eq_ignore_ascii_case(&c.name)) {
				notes.push("made here");
			}
			if self.hidden.iter().any(|h| h.eq_ignore_ascii_case(&c.name)) {
				notes.push("hidden");
			}
			Ok((
				name,
				column_kind(&c.data).to_string(),
				format!("{}", d.rows() - missing),
				format!("{missing}"),
				notes.join(", "),
				first_values(&c.data, self.current_rows(), self.display_date_order),
			))
		} else if matches!(filter, DisplayFilter::Define) {
			let kind = self
				.global_kind(&name)
				.and_then(|k| kind_from_define(&k))
				.map(kind_label)
				.unwrap_or("Text")
				.to_string();
			let note = if self.is_permanent(&name) { "permanent" } else { "global" }
				.to_string();
			Ok((name, kind, "-".to_string(), "-".to_string(), note, String::new()))
		} else {
			Err(format!("there is no variable called \"{name}\""))
		}
	}

	/// DISPLAY DBVARIABLES: variable details, and the same rows as a table.
	fn display_variables(&self, filter: &DisplayFilter) -> Result<(String, Dataset), String> {
		let d = self.data.as_ref().ok_or_else(|| "no data: use READ first".to_string())?;
		let names: Vec<String> = match filter {
			DisplayFilter::All => d.names().iter().map(|s| s.to_string()).collect(),
			DisplayFilter::Define => {
				let mut names: Vec<String> = Vec::new();
				for (n, _) in &self.defined {
					if !names.iter().any(|x| x.eq_ignore_ascii_case(n.as_str()))
					{
						names.push(n.clone());
					}
				}
				for (n, _) in &self.globals {
					if !names.iter().any(|x| x.eq_ignore_ascii_case(n.as_str()))
					{
						names.push(n.clone());
					}
				}
				for (n, _) in &self.global_kinds {
					if !names.iter().any(|x| x.eq_ignore_ascii_case(n.as_str()))
					{
						names.push(n.clone());
					}
				}
				for n in &self.permanent {
					if !names.iter().any(|x| x.eq_ignore_ascii_case(n.as_str()))
					{
						names.push(n.clone());
					}
				}
				names
			}
			DisplayFilter::FieldVar => self.read_names.clone(),
			DisplayFilter::List(vars) => vars.clone(),
		};
		let rows = names
			.into_iter()
			.map(|name| self.variable_row(d, name, filter))
			.collect::<Result<Vec<_>, _>>()?;
		let width = rows.iter().map(|r| r.0.chars().count() + 1).max().unwrap_or(0).max(24);
		let note_width = rows.iter().map(|r| r.4.chars().count()).max().unwrap_or(0);
		let mut text = format!(
			"\n  {:<width$}{:<11}{:>8}{:>9}  {:note_width$}  First values\n",
			"Variable", "Type", "Values", "Missing", ""
		);
		for (n, k, v, m, note, first) in &rows {
			text.push_str(&format!(
				"  {:<width$}{:<11}{:>8}{:>9}  {note:<note_width$}  {first}\n",
				n, k, v, m
			));
		}
		let table = Dataset {
			columns: vec![
				Column::new(
					"Variable",
					ColumnData::Text(
						rows.iter().map(|r| Some(r.0.clone())).collect(),
					),
				),
				Column::new(
					"Type",
					ColumnData::Text(
						rows.iter().map(|r| Some(r.1.clone())).collect(),
					),
				),
				Column::new(
					"Values",
					ColumnData::Text(
						rows.iter().map(|r| Some(r.2.clone())).collect(),
					),
				),
				Column::new(
					"Missing",
					ColumnData::Text(
						rows.iter().map(|r| Some(r.3.clone())).collect(),
					),
				),
				Column::new(
					"Note",
					ColumnData::Text(
						rows.iter().map(|r| Some(r.4.clone())).collect(),
					),
				),
			],
		};
		Ok((text, table))
	}

	/// DISPLAY DBVIEWS / DISPLAY TABLES: the forms/tables of one file (or the
	/// source READ), with CDC's cheap columns: name, type, field count.
	fn display_tables(&self, file: Option<&str>) -> (String, Dataset) {
		let path = file
			.map(|f| epi_data::resolve(&self.base_dir, f))
			.or_else(|| self.source_file.clone());
		let mut lines = Vec::new();
		let mut rows: Vec<(String, String, f64)> = Vec::new();
		if let Some(f) = path {
			match epi_data::parts(&f) {
				Ok(parts) if !parts.is_empty() => {
					lines.push(format!(
						"  {:<24}{:<9}{:>6}",
						"Table", "Type", "Fields"
					));
					for name in &parts {
						let count = epi_data::open(&f, Some(name))
							.map(|d| d.columns.len())
							.unwrap_or(0);
						lines.push(format!(
							"  {:<24}{:<9}{:>6}",
							name,
							table_type(name),
							count
						));
						rows.push((
							name.clone(),
							table_type(name).to_string(),
							count as f64,
						));
					}
				}
				Ok(_) => {
					lines.push(format!("  {} is one table", f.display()));
					let count = epi_data::open(&f, None)
						.map(|d| d.columns.len())
						.unwrap_or(0);
					rows.push((
						f.display().to_string(),
						"Data".to_string(),
						count as f64,
					));
				}
				Err(e) => lines.push(format!("  {}: {e}", f.display())),
			}
		}
		if !self.tables.is_empty() {
			lines.push(format!(
				"  Made in this session: {}",
				self.tables
					.iter()
					.map(|(n, d)| format!("{n} ({} rows)", d.rows()))
					.collect::<Vec<_>>()
					.join(", ")
			));
		}
		if lines.is_empty() {
			lines.push("  No file read and no tables made yet".into());
		}
		let table = Dataset {
			columns: vec![
				Column::new(
					"Table",
					ColumnData::Text(
						rows.iter().map(|r| Some(r.0.clone())).collect(),
					),
				),
				Column::new(
					"Type",
					ColumnData::Text(
						rows.iter().map(|r| Some(r.1.clone())).collect(),
					),
				),
				Column::new(
					"Fields",
					ColumnData::Number(
						rows.iter().map(|r| Some(r.2)).collect(),
					),
				),
			],
		};
		(format!("\n{}\n", lines.join("\n")), table)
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

	/// The file the data were last READ from, if any.
	pub fn source_file(&self) -> Option<&Path> {
		self.source_file.as_deref()
	}

	/// The records of a MERGE / RELATE source.
	fn source(&self, src: &super::parser::Source) -> Result<Dataset, String> {
		if src.file {
			let p = epi_data::resolve(&self.base_dir, &src.path);
			epi_data::open(&p, src.what.as_deref()).map_err(|e| e.to_string())
		} else if let Some((_, d)) =
			self.tables.iter().find(|(n, _)| n.eq_ignore_ascii_case(&src.path))
		{
			Ok(d.clone())
		} else {
			// another form of the project read
			let form = self.source_file.as_ref().map(|f| epi_data::open(f, Some(&src.path)));
			let why = match form {
				Some(Ok(d)) => return Ok(d),
				Some(Err(e)) => format!(" ({e})"),
				None => String::new(),
			};
			Err(format!(
				"there is no table or form called \"{}\"{why}; give a file in braces, e.g. {{lab.csv}}",
				src.path
			))
		}
	}

	/// Keep a chart and note it in the output.
	fn add_graph(&mut self, chart: epi_graph::Chart) {
		self.graphs.push(chart);
		let n = self.graphs.len();
		self.say(format!("  [graph {n}: {}]\n", self.graphs[n - 1].title));
	}

	fn say(&mut self, text: impl AsRef<str>) {
		self.say_with_html(text.as_ref(), None);
	}

	fn say_with_html(&mut self, text: &str, html_fragment: Option<&str>) {
		self.output.push_str(text);
		if let Some(p) = &self.route {
			use std::io::Write;
			let html = matches!(
				p.extension()
					.and_then(|e| e.to_str())
					.map(str::to_ascii_lowercase)
					.as_deref(),
				Some("html" | "htm")
			);
			let chunk = if html {
				html_fragment.map_or_else(
					|| {
						format!(
							"<pre>{}</pre>\n",
							text.replace('&', "&amp;")
								.replace('<', "&lt;")
								.replace('>', "&gt;")
						)
					},
					str::to_owned,
				)
			} else {
				text.to_owned()
			};
			let written = std::fs::OpenOptions::new()
				.create(true)
				.append(true)
				.open(p)
				.and_then(|mut f| f.write_all(chunk.as_bytes()));
			if let Err(e) = written {
				self.route_error = Some(format!(
					"ROUTEOUT: could not write to {}: {e}",
					p.display()
				));
				self.route = None;
			}
		}
	}

	fn print_frequency(&mut self, mut t: crate::FreqTable) {
		for r in &mut t.rows {
			self.settings.yn(&mut r.label);
		}
		let start = self.output.len();
		let show = self.settings.show();
		self.say(report::freq_with(&t, show));
		if let Some(tables) = &mut self.frequency_output {
			tables.push(report::FrequencyOutput::new(
				start..self.output.len(),
				&t,
				show.statistics,
			));
		}
	}

	fn exec(&mut self, s: &Located, mask: &[bool]) -> Result<(), RunError> {
		let Some(context) = self.command_context else {
			return self.exec_statement(s, mask);
		};
		let previous = context(command_name(&s.stmt));
		let result = self.exec_statement(s, mask);
		context(previous);
		result
	}

	fn exec_statement(&mut self, s: &Located, mask: &[bool]) -> Result<(), RunError> {
		use Stmt::*;
		let line = s.line;
		let fail = |message: String| RunError { line, message };
		match &s.stmt {
			Read { path, what, .. } => self.cmd_read(line, path, what)?,
			ReadStack(spec) => self.cmd_read_stack(line, spec)?,
			Select(None) => self.cancel_select(),
			Select(Some(e)) => self.cmd_select(line, e)?,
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
			Recode { from, to, rules } => {
				self.cmd_recode(line, mask, from, to, rules)?
			}
			Freq { vars, except, strata, weight } => {
				self.cmd_freq(line, vars, except, strata, weight)?
			}
			Tables(spec) => self.cmd_tables(line, mask, spec)?,
			ReadTable(_)
			| SelectColumns { .. }
			| CleanNames
			| CleanAge { .. }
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
			Means { var, by, weight, strata, out } => {
				self.cmd_means(line, var, by, weight, strata, out)?
			}
			TTest { first, second } => self.cmd_ttest(line, first, second)?,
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
			CleanNames => self.cmd_clean_names(line)?,
			CleanAge { from, to, months } => {
				self.cmd_clean_age(line, from, to, *months)?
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
			Relate { source, keys, all, unique } => {
				self.cmd_relate(line, source, keys, *all, *unique)?
			}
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

	fn cmd_beep(&mut self) {
		if let Err(err) = crate::desktop::beep() {
			self.say(format!("BEEP: {err}\n"));
		}
	}

	fn cmd_close_out(&mut self) {
		if let Some(p) = self.route.take() {
			self.say(format!("\n  CLOSEOUT: {} closed\n", p.display()));
		}
	}

	fn cmd_quit(&mut self) {
		self.quit = true;
		self.say("\n  QUIT: the rest of the program is not run\n");
	}

	fn unsupported(&mut self, command: &str) {
		self.say(format!("\n  ({command} is not supported yet; skipped)\n"));
	}

	fn cmd_typeout(&mut self, text: &str, style: &TypeoutStyle) {
		for note in &style.notes {
			self.say(format!("\n  (TYPEOUT: {note})\n"));
		}
		let start = self.output.len();
		self.say(format!("\n  {text}\n"));
		if let Some(out) = &mut self.typeout_output {
			out.push(TypeoutOutput {
				range: start..self.output.len(),
				html: typeout_html(text, style),
			});
		}
	}

	fn cmd_header(&mut self, level: u32, text: &str) {
		let rule = if level <= 1 { '=' } else { '-' };
		self.say(format!(
			"\n  {text}\n  {}\n",
			rule.to_string().repeat(text.chars().count())
		));
	}

	fn cmd_print(&mut self, line: usize, path: Option<&str>) -> Result<(), RunError> {
		let file = path.map(|p| epi_data::resolve(&self.base_dir, p));
		crate::desktop::print_report(file.as_deref(), &self.output)
			.map_err(|err| RunError { line, message: format!("PRINTOUT: {err}") })?;
		self.say("Opened in your browser - use Print (Ctrl+P) there.\n");
		Ok(())
	}

	fn cancel_select(&mut self) {
		self.selected = None;
		self.say(format!("\n  SELECT cancelled: {} records\n", self.rows()));
	}

	fn cancel_sort(&mut self) {
		self.order = None;
		self.say("\n  SORT cancelled: records in their original order\n");
	}

	fn cmd_select(&mut self, line: usize, e: &Expr) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let d = self.data(line)?;
		let mut sel = self.selection();
		for (i, keep) in sel.iter_mut().enumerate() {
			if *keep {
				*keep = truthy(&eval(e, d, i).map_err(&fail)?);
			}
		}
		let n = sel.iter().filter(|x| **x).count();
		self.selected = Some(sel);
		self.say(format!("\n  SELECT: {n} of {} records\n", self.rows()));
		Ok(())
	}

	fn cmd_cs_freq(
		&mut self,
		line: usize,
		vars: &[String],
		except: &[String],
		design: &crate::complex::SurveySpec,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let cur = self.current(line)?;
		let names = self.freq_names(&cur, vars, except);
		for v in &names {
			let r = crate::complex::cs_freq(&cur, v, design, 0.95)
				.map_err(|e| fail(e.to_string()))?;
			self.say(report::cs_freq(&r, 0.95));
		}
		Ok(())
	}

	fn cmd_cs_means(
		&mut self,
		line: usize,
		var: &str,
		by: Option<&str>,
		design: &crate::complex::SurveySpec,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let cur = self.current(line)?;
		let r = crate::complex::cs_means(&cur, var, by, design, 0.95)
			.map_err(|e| fail(e.to_string()))?;
		self.say(report::cs_means(&r, 0.95));
		Ok(())
	}

	fn cmd_cs_tables(
		&mut self,
		line: usize,
		exposure: &str,
		outcome: &str,
		design: &crate::complex::SurveySpec,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let cur = self.current(line)?;
		let r = crate::complex::cs_tables(&cur, exposure, outcome, design, 0.95)
			.map_err(|e| fail(e.to_string()))?;
		self.say(report::cs_tables(&r, 0.95));
		Ok(())
	}

	fn cmd_list(
		&mut self,
		line: usize,
		vars: &[String],
		except: &[String],
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let names = self.freq_names(self.data(line)?, vars, except);
		let wanted: Vec<_> = names.iter().map(|n| Some(n.as_str())).collect();
		let cur = self.current_of(line, &wanted)?;
		let cols: Vec<&Column> = names
			.iter()
			.map(|v| {
				cur.column(v).ok_or_else(|| {
					fail(format!("there is no variable called \"{v}\""))
				})
			})
			.collect::<Result<_, _>>()?;
		if let Some(out) = &mut self.list_output {
			*out = ListOutput {
				headings: cols.iter().map(|c| c.name.clone()).collect(),
				rows: (0..cur.rows().min(50))
					.map(|i| table_row(&cols, i, self.display_date_order))
					.collect(),
				omitted: cur.rows().saturating_sub(50),
			};
		}
		self.say(table_text(&cur, &cols, self.display_date_order));
		Ok(())
	}

	fn cmd_route_out(&mut self, line: usize, path: &str, append: bool) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let p = epi_data::resolve(&self.base_dir, path);
		if let Some(dir) = p.parent().filter(|d| !d.as_os_str().is_empty()) {
			std::fs::create_dir_all(dir).map_err(|e| fail(e.to_string()))?;
		}
		if !append {
			std::fs::write(&p, "")
				.map_err(|e| fail(format!("{}: {e}", p.display())))?;
		}
		self.say(format!("\n  ROUTEOUT: output also goes to {}\n", p.display()));
		self.route = Some(p);
		Ok(())
	}

	fn cmd_match(
		&mut self,
		line: usize,
		exposure: &str,
		outcome: &str,
		match_vars: &[String],
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let mut vars = vec![Some(exposure), Some(outcome)];
		vars.extend(match_vars.iter().map(|m| Some(m.as_str())));
		let cur = self.current_of(line, &vars)?;
		let r = crate::matched::match_analysis(&cur, exposure, outcome, match_vars)
			.map_err(&fail)?;
		self.say(report::matched(&r));
		Ok(())
	}

	fn cmd_display(
		&mut self,
		line: usize,
		what: &str,
		filter: &DisplayFilter,
		file: &Option<String>,
		out_table: &Option<String>,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let (out, listing) =
			self.display_listing(what, filter, file.as_deref()).map_err(fail)?;
		self.say(out);
		if let Some(to) = out_table {
			let rows = listing.rows();
			self.tables.retain(|(n, _)| !n.eq_ignore_ascii_case(to));
			self.tables.push((to.clone(), listing));
			self.say(format!(
				"\n  OUTTABLE: {rows} row(s) to {to} (READ {to} to use it)\n"
			));
		}
		Ok(())
	}

	/// How dates written 05/02/2026 were read, under the READ line.
	fn say_date_notes(&mut self, d: &Dataset) {
		for note in d.date_notes() {
			self.say(format!("  {note}\n"));
		}
	}

	/// Read command (one arm of `exec`).
	fn cmd_read(
		&mut self,
		line: usize,
		path: &str,
		what: &Option<String>,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let p = self.read_path(path);
		let preview = self.read_preview.take().filter(|r| {
			self.settings.process == epi_data::sqlite::Scope::Undeleted
				&& r.matches(&p, what, self.display_date_order)
		});
		let d = match preview {
			Some(r) => r.data,
			None => epi_data::open_scoped(&p, what.as_deref(), self.settings.process)
				.map_err(|e| fail(e.to_string()))?,
		};
		let shown = epi_data::postgres_security::saved_address(path);
		self.say(format!(
			"\n  READ {shown}{}: {} records, {} variables\n",
			what.as_ref().map(|w| format!(":{w}")).unwrap_or_default(),
			d.rows(),
			d.columns.len()
		));
		self.say_date_notes(&d);
		self.last_read = Some((path.to_string(), what.clone()));
		self.new_data(d);
		let shown = Path::new(&shown);
		let file = shown.file_name().unwrap_or(shown.as_os_str()).to_string_lossy();
		self.data_name = Some(match what {
			Some(part) => format!("{file} › {part}"),
			None => file.into_owned(),
		});
		self.source_file = Some(p);
		self.defined.clear();
		Ok(())
	}

	fn cmd_read_stack(
		&mut self,
		line: usize,
		spec: &crate::stack::StackSpec,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		self.stack_patterns = spec
			.files
			.iter()
			.map(|(path, _)| epi_data::resolve(&self.base_dir, path))
			.collect();
		// never count this program's own earlier result as one more input
		let made_before = |file: &PathBuf| {
			self.writes.iter().any(|(at, made)| *at < line && made == file)
		};
		if let Some((_, own)) = self.writes.iter().find(|(at, w)| {
			*at > line
				&& w.exists() && !made_before(w)
				&& self.stack_patterns
					.iter()
					.any(|p| crate::stack::pattern_takes(p, w))
		}) {
			let name = own.file_name().unwrap_or_default().to_string_lossy();
			return Err(fail(format!("{name} is in the folder being combined, but this program also writes it, so its records would be counted twice. Change WRITE to another folder, and move {name} out of this one.")));
		}
		let result = crate::stack::read(spec, &self.base_dir).map_err(fail)?;
		let differences = result
			.files
			.iter()
			.flat_map(|f| &f.differences)
			.cloned()
			.collect::<Vec<_>>();
		if !spec.fill && !differences.is_empty() {
			return Err(fail(differences.join("; ")));
		}
		let problem_count = result.problems.rows();
		self.tables.retain(|(name, _)| !name.eq_ignore_ascii_case("Problems"));
		self.tables.push(("Problems".into(), result.problems));
		for note in differences.iter().chain(result.files.iter().flat_map(|f| &f.notes)) {
			self.say(format!("  {note}\n"));
		}
		if problem_count > 0 && spec.problems == crate::stack::Problems::Stop {
			return Err(fail(format!("READ stopped: {problem_count} problem row(s). Use READ Problems to see them.")));
		}
		if problem_count > 0 {
			let action = if spec.problems == crate::stack::Problems::In {
				"kept"
			} else {
				"left out"
			};
			self.say(format!("  {problem_count} problem row(s) {action}. Use READ Problems to see them.\n"));
		}
		let counts = result
			.files
			.iter()
			.map(|f| {
				let stem = Path::new(&f.file)
					.file_stem()
					.unwrap_or(f.file.as_ref())
					.to_string_lossy();
				format!("{stem} {}", vb_group(f.records as f64, 0))
			})
			.collect::<Vec<_>>()
			.join(", ");
		let file_count = result.files.len();
		let label = if file_count == 1 { "file" } else { "files" };
		self.say(format!(
			"\n  READ {file_count} {label}: {} records ({counts})\n",
			vb_group(result.data.rows() as f64, 0)
		));
		for note in crate::stack::date_notes(&result.files) {
			self.say(format!("  {note}\n"));
		}
		self.new_data(result.data);
		self.data_name = Some("Combined files".into());
		self.source_file = None;
		self.last_read = None;
		self.defined.clear();
		Ok(())
	}

	/// Execute command (one arm of `exec`).
	fn cmd_execute(
		&mut self,
		line: usize,
		launch: &crate::desktop::Launch,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let question = Ask {
			title: "Run external program?".into(),
			prompt: launch.description(),
			kind: AskKind::YesNo,
		};
		let yes = self.asker.as_mut().and_then(|ask| (ask.0)(&question)).is_some_and(|s| {
			matches!(
				s.to_ascii_lowercase().as_str(),
				"yes" | "y" | "1" | "(+)" | "true"
			)
		});
		if !yes {
			return Err(fail(
				"EXECUTE cancelled. Run in Analysis to approve the program.".into(),
			));
		}
		launch.run(&self.base_dir).map_err(|err| fail(format!("EXECUTE: {err}")))?;
		Ok(())
	}

	/// DefineGroup command (one arm of `exec`).
	fn cmd_define_group(
		&mut self,
		line: usize,
		name: &str,
		fields: &[String],
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		if self.data(line)?.column(name).is_some() {
			return Err(fail(format!("{name} already names a field or variable.")));
		}
		let members = self.group_members(fields);
		for member in &members {
			if !self.read_names.iter().any(|f| f.eq_ignore_ascii_case(member)) {
				return Err(fail(format!(
					"{member} must be a source field or an existing group."
				)));
			}
		}
		self.groups.insert(name.to_ascii_uppercase(), members);
		Ok(())
	}

	/// Define command (one arm of `exec`).
	fn cmd_define(
		&mut self,
		line: usize,
		mask: &[bool],
		name: &str,
		kind: &Option<String>,
		scope: &DefineScope,
		expr: &Option<Expr>,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		// STANDARD works on the current data; GLOBAL / PERMANENT live in
		// the memory region and need no record.
		if *scope == DefineScope::Standard {
			self.data(line)?;
		}
		if self.groups.contains_key(&name.to_ascii_uppercase())
			|| self.data.as_ref().is_some_and(|d| d.column(name).is_some())
		{
			return Err(fail(format!("\"{name}\" already exists")));
		}
		match (scope, expr) {
			(DefineScope::Standard, Some(e)) => {
				self.defined.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
				self.defined.push((name.to_string(), kind.clone()));
				let mut e = e.clone();
				self.objects.bind(&mut e).map_err(fail)?;
				let (vals, notes) = {
					let d = self.data(line)?;
					let sel = self.selection();
					let rows = (0..d.rows()).map(|i| sel[i] && mask[i]);
					eval_rows(&e, d, rows).map_err(fail)?
				};
				self.store(name, vals).map_err(fail)?;
				for message in notes {
					self.say(format!("{name}: {message}\n"));
				}
			}
			(DefineScope::Standard, None) => {
				self.defined.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
				self.defined.push((name.to_string(), kind.clone()));
				// an empty column of the declared kind
				let n = self.rows();
				let data = empty_column(kind.as_deref(), n);
				self.data
					.as_mut()
					.expect("checked")
					.set_column(Column::new(name.to_string(), data));
			}
			(DefineScope::Global | DefineScope::Permanent, Some(e)) => {
				self.global_kinds.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
				self.global_kinds.push((name.to_string(), kind.clone()));
				self.globals.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
				self.globals.push((name.to_string(), Val::Missing));
				if *scope == DefineScope::Permanent {
					self.permanent.retain(|n| !n.eq_ignore_ascii_case(name));
					self.permanent.push(name.to_string());
				}
				self.assign_global(name, e, mask).map_err(fail)?;
			}
			(DefineScope::Global | DefineScope::Permanent, None) => {
				self.global_kinds.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
				self.global_kinds.push((name.to_string(), kind.clone()));
				self.globals.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
				self.globals.push((name.to_string(), Val::Missing));
				if *scope == DefineScope::Permanent {
					self.permanent.retain(|n| !n.eq_ignore_ascii_case(name));
					self.permanent.push(name.to_string());
					self.save_permanents().map_err(fail)?;
				}
				self.store_global(name).map_err(fail)?;
			}
		}
		Ok(())
	}

	/// Assign command (one arm of `exec`).
	fn cmd_assign(
		&mut self,
		line: usize,
		mask: &[bool],
		name: &str,
		expr: &Expr,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		if self.groups.contains_key(&name.to_ascii_uppercase()) {
			return Err(fail(format!("{name} is a field group.")));
		}
		if self.globals.iter().any(|(n, _)| n.eq_ignore_ascii_case(name)) {
			self.assign_global(name, expr, mask).map_err(fail)?;
			return Ok(());
		}
		let mut expr = expr.clone();
		self.objects.bind(&mut expr).map_err(fail)?;
		let d = self.data(line)?;
		let sel = self.selection();
		// in SORT order when sorted, so "previous record" is the one listed before
		let order: Vec<usize> = match &self.order {
			Some(o) if o.len() == d.rows() => o.clone(),
			_ => (0..d.rows()).collect(),
		};
		let rows: Vec<usize> = order.into_iter().filter(|&i| sel[i] && mask[i]).collect();
		// LAGVALUE / GROUPROWINDEX look at the previous record ASSIGN
		// processes (CDC's PreceedingDataRow): worked out in one pass
		let with_previous = previous_row_columns(&mut expr, d, &rows).map_err(fail)?;
		let d = with_previous.as_ref().unwrap_or(d);
		let mut notes = std::collections::BTreeSet::new();
		let mut vals: Vec<Option<Val>> = vec![None; d.rows()];
		for &i in &rows {
			vals[i] = Some(eval_with_notes(&expr, d, i, &mut |s| {
				notes.insert(s.to_owned());
			})
			.map_err(&fail)?);
		}
		self.store(name, vals).map_err(fail)?;
		let more = notes.len().saturating_sub(10);
		for message in notes.iter().take(10) {
			self.say(format!("{name}: {message}\n"));
		}
		if more > 0 {
			self.say(format!("{name}: {more} more notes like these.\n"));
		}
		Ok(())
	}

	/// If command (one arm of `exec`).
	fn cmd_if(
		&mut self,
		line: usize,
		mask: &[bool],
		cond: &Expr,
		then: &[Located],
		otherwise: &[Located],
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		if self.uses_data_field(cond) {
			// The condition varies by record: split the current mask
			// and run each branch only on its own records.
			let d = self.data(line)?;
			let mut t_mask = vec![false; d.rows()];
			let mut f_mask = vec![false; d.rows()];
			for i in (0..d.rows()).filter(|&i| mask[i]) {
				if truthy(&eval(cond, d, i).map_err(&fail)?) {
					t_mask[i] = true;
				} else {
					f_mask[i] = true;
				}
			}
			let note = (!otherwise.is_empty())
				.then(|| missing_note(cond, d, &f_mask))
				.flatten();
			if let Some(note) = note {
				self.say(note);
			}
			for (block, m) in [(then, &t_mask), (otherwise, &f_mask)] {
				for st in block {
					per_record_command(st)?;
					self.exec(st, m)?;
				}
			}
		} else {
			// The condition has no data field, so it is the same for
			// every record: run the chosen branch once and allow any
			// command, as Epi Info does for a constant condition.
			if self.data.is_none() || mask.iter().any(|&m| m) {
				let v = self.eval_once(cond, line)?;
				let block = if truthy(&v) { then } else { otherwise };
				for st in block {
					self.exec(st, mask)?;
				}
			}
		}
		Ok(())
	}

	/// Recode command (one arm of `exec`).
	fn cmd_recode(
		&mut self,
		line: usize,
		mask: &[bool],
		from: &str,
		to: &str,
		rules: &[(RecodeFrom, Expr)],
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let d = self.data(line)?;
		let col = d
			.column(from)
			.ok_or_else(|| fail(format!("there is no variable called \"{from}\"")))?;
		let sel = self.selection();
		let same = from.eq_ignore_ascii_case(to);
		let mut vals: Vec<Option<Val>> = vec![None; d.rows()];
		for i in 0..d.rows() {
			if !(sel[i] && mask[i]) {
				continue;
			}
			let v = value_of(&col.data, i);
			let mut out = None;
			for (lhs, rhs) in rules {
				let hit = match lhs {
					RecodeFrom::Else => !matches!(v, Val::Missing),
					RecodeFrom::Value(e) => {
						equal(&v, &eval(e, d, i).map_err(&fail)?)
							.unwrap_or(false)
					}
					RecodeFrom::Range(lo, hi) => {
						let ge = match lo {
							Some(e) => compare(
								&v,
								&eval(e, d, i).map_err(&fail)?,
							)
							.is_some_and(|o| o.is_ge()),
							None => !matches!(v, Val::Missing),
						};
						let le = match hi {
							Some(e) => compare(
								&v,
								&eval(e, d, i).map_err(&fail)?,
							)
							.is_some_and(|o| o.is_le()),
							None => !matches!(v, Val::Missing),
						};
						ge && le
					}
				};
				if hit {
					out = Some(eval(rhs, d, i).map_err(&fail)?);
					break;
				}
			}
			// Unmatched values stay as they were when recoding in place.
			vals[i] = Some(out.unwrap_or(if same { v } else { Val::Missing }));
		}
		self.store(to, vals).map_err(fail)?;
		Ok(())
	}

	/// Freq command (one arm of `exec`).
	fn cmd_freq(
		&mut self,
		line: usize,
		vars: &[String],
		except: &[String],
		strata: &Option<String>,
		weight: &Option<String>,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let names = self.freq_names(self.data(line)?, vars, except);
		let opts = FreqOptions {
			include_missing: self.settings.include_missing,
			..FreqOptions::default()
		};
		if weight.is_none() && strata.is_none() {
			for v in names {
				let table = crate::freq::freq_rows(
					self.data(line)?,
					&v,
					&opts,
					self.current_rows(),
				)
				.map_err(|e| fail(e.to_string()))?;
				self.print_frequency(table);
			}
			return Ok(());
		}
		let mut vars: Vec<Option<&str>> = names.iter().map(|n| Some(n.as_str())).collect();
		vars.extend([strata.as_deref(), weight.as_deref()]);
		let cur = self.current_of(line, &vars)?;
		let before = cur.rows();
		let cur = weighted(cur, weight).map_err(&fail)?;
		if let Some(n) = weight_note(before, weight, cur.rows()) {
			self.say(n);
		}
		let groups = strata_groups(cur, strata.as_deref()).map_err(&fail)?;
		for (label, part) in groups {
			if let Some(l) = label {
				self.say(format!(
					"\n  {} = {}\n",
					strata.as_deref().unwrap_or(""),
					l
				));
			}
			for v in &names {
				let t = freq(&part, v, &opts).map_err(|e| fail(e.to_string()))?;
				self.print_frequency(t);
			}
		}
		Ok(())
	}

	/// Tables command (one arm of `exec`).
	fn cmd_tables(
		&mut self,
		line: usize,
		mask: &[bool],
		spec: &TablesSpec,
	) -> Result<(), RunError> {
		let TablesSpec { exposure, outcome, strata, weight, more, force_exact } = spec;
		let fail = |message: String| RunError { line, message };
		if !more.is_empty() {
			for e in std::iter::once(exposure.as_str())
				.chain(more.iter().map(String::as_str))
			{
				self.exec(
					&Located {
						line,
						stmt: Stmt::Tables(TablesSpec {
							force_exact: *force_exact,
							exposure: e.to_string(),
							outcome: outcome.to_string(),
							strata: strata.clone(),
							weight: weight.clone(),
							more: Vec::new(),
						}),
					},
					mask,
				)?;
			}
			if strata.is_none() {
				let all: Vec<&str> = std::iter::once(exposure.as_str())
					.chain(more.iter().map(String::as_str))
					.collect();
				self.attack_rate_table(line, &all, outcome, weight)?;
			}
			return Ok(());
		}
		if self.groups.contains_key(&exposure.to_ascii_uppercase())
			|| self.groups.contains_key(&outcome.to_ascii_uppercase())
		{
			for e in self.group_members(std::slice::from_ref(exposure)) {
				for o in self.group_members(std::slice::from_ref(outcome)) {
					self.exec(
						&Located {
							line,
							stmt: Stmt::Tables(TablesSpec {
								force_exact: *force_exact,
								exposure: e.clone(),
								outcome: o,
								strata: strata.clone(),
								weight: weight.clone(),
								more: Vec::new(),
							}),
						},
						mask,
					)?;
				}
			}
			return Ok(());
		}
		let vars = [
			Some(exposure.as_str()),
			Some(outcome),
			strata.as_deref(),
			weight.as_deref(),
		];
		let cur = self.current_of(line, &vars)?;
		let before = cur.rows();
		let cur = weighted(cur, weight).map_err(&fail)?;
		if let Some(n) = weight_note(before, weight, cur.rows()) {
			self.say(n);
		}
		let output = match strata {
			Some(sv) => {
				let mut st = crosstab_strata(&cur, exposure, outcome, sv)
					.map_err(|e| fail(e.to_string()))?;
				for (l, t) in &mut st.strata {
					self.settings.yn(l);
					t.row_labels
						.iter_mut()
						.chain(t.col_labels.iter_mut())
						.for_each(|x| self.settings.yn(x));
				}
				report::strata_with_exact(&st, self.settings.show(), *force_exact)
			}
			None => {
				let mut t = crosstab(&cur, exposure, outcome, None)
					.map_err(|e| fail(e.to_string()))?;
				t.row_labels
					.iter_mut()
					.chain(t.col_labels.iter_mut())
					.for_each(|x| self.settings.yn(x));
				report::crosstab_with(&t, self.settings.show())
			}
		};
		RunError::check_stop()?;
		self.say(output);
		Ok(())
	}

	/// After TABLES with several exposures: one attack-rate table for all
	/// of them (the food-specific table of an outbreak), each line from the
	/// same 2x2 table as above.
	fn attack_rate_table(
		&mut self,
		line: usize,
		exposures: &[&str],
		outcome: &str,
		weight: &Option<String>,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let mut vars: Vec<Option<&str>> = exposures.iter().map(|e| Some(*e)).collect();
		vars.extend([Some(outcome), weight.as_deref()]);
		let cur = weighted(self.current_of(line, &vars)?, weight).map_err(&fail)?;
		let (mut rows, mut left_out, mut ill) = (Vec::new(), Vec::new(), String::new());
		for e in exposures {
			let mut t = crosstab(&cur, e, outcome, None)
				.map_err(|x| fail(x.to_string()))?;
			if !t.is_two_by_two() {
				left_out.push(e.to_string());
				continue;
			}
			t.row_labels
				.iter_mut()
				.chain(t.col_labels.iter_mut())
				.for_each(|x| self.settings.yn(x));
			let Ok(crate::tables::TableStats::TwoByTwo(r)) = t.stats(0.95) else {
				continue;
			};
			let c = &t.counts;
			ill.clone_from(&t.col_labels[0]);
			rows.push(report::AttackRow {
				exposure: e.to_string(),
				exposed: t.row_labels[0].clone(),
				ill_exposed: c[0][0],
				total_exposed: c[0][0] + c[0][1],
				ill_unexposed: c[1][0],
				total_unexposed: c[1][0] + c[1][1],
				risk_ratio: r.risk_ratio,
				p: r.exact.map_or(r.chi_uncorrected.p, |x| x.fisher_p_two_tailed),
			});
		}
		if !rows.is_empty() {
			self.say(report::attack_rates(outcome, &ill, &rows, &left_out, 0.95));
		}
		Ok(())
	}

	/// ReadTable command (one arm of `exec`).
	fn cmd_read_table(&mut self, line: usize, name: &str) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let d = self
			.tables
			.iter()
			.find(|(n, _)| n.eq_ignore_ascii_case(name))
			.map(|(_, d)| d.clone())
			.ok_or_else(|| fail(format!("there is no table called \"{name}\" in this session (make one with SUMMARIZE ... TO {name}, or READ a file in braces)")))?;
		self.say(format!(
			"\n  READ {name}: {} records, {} variables\n",
			d.rows(),
			d.columns.len()
		));
		self.new_data(d);
		self.data_name = Some(name.to_string());
		if name.eq_ignore_ascii_case("Problems") {
			self.source_file = None;
			self.last_read = None;
			self.defined.clear();
		}
		Ok(())
	}

	fn use_reshape(&mut self, direction: &str, data: Dataset) {
		self.say(format!(
			"\n  RESHAPE {direction}: {} records, {} variables\n",
			data.rows(),
			data.columns.len()
		));
		self.new_data(data);
		self.data_name = Some(format!("RESHAPE {direction}"));
		self.source_file = None;
		self.last_read = None;
		self.defined.clear();
	}

	/// Summarize command (one arm of `exec`).
	fn cmd_summarize(
		&mut self,
		line: usize,
		aggs: &[crate::combine::Aggregate],
		to: &str,
		strata: &[String],
		weight: &Option<String>,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let cur = weighted(self.current(line)?, weight).map_err(&fail)?;
		let t = crate::combine::summarize(&cur, aggs, strata).map_err(fail)?;
		let note = if strata.is_empty() {
			String::new()
		} else {
			format!(" by {}", strata.join(", "))
		};
		self.say(format!(
			"\n  SUMMARIZE{note}: {} row(s) to {to} (READ {to} to use it)\n{}",
			t.rows(),
			table_text(
				&t,
				&t.columns.iter().collect::<Vec<_>>(),
				epi_data::DateOrder::YearMonthDay
			)
		));
		self.tables.retain(|(n, _)| !n.eq_ignore_ascii_case(to));
		self.tables.push((to.to_string(), t));
		Ok(())
	}

	/// Merge command (one arm of `exec`).
	fn cmd_merge(
		&mut self,
		line: usize,
		source: &Source,
		keys: &[(String, String)],
		mode: &crate::combine::MergeMode,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let other = self.source(source).map_err(&fail)?;
		let cur = self.data(line)?.clone();
		let (d, r) = crate::combine::merge(&cur, &other, keys, *mode).map_err(fail)?;
		let mut note = format!(
			"\n  MERGE: {} record(s) updated, {} added; now {} records, {} variables\n",
			r.updated,
			r.appended,
			d.rows(),
			d.columns.len()
		);
		for (f, n) in &r.not_converted {
			note += &format!(
				"  ({n} value(s) of {f} did not fit the field's kind and were left as they were)\n"
			);
		}
		if r.skipped > 0 {
			let fields = keys
				.iter()
				.map(|(name, _)| name.as_str())
				.collect::<Vec<_>>()
				.join(" / ");
			let values = listed_keys(&r.skipped_keys, r.skipped);
			note += &format!("  {} record(s) skipped: their {fields} is already in the data ({values})\n", r.skipped);
		}
		self.say(note);
		let keep = self.read_names.clone();
		self.new_data(d);
		self.read_names.extend(keep);
		Ok(())
	}

	/// Relate command (one arm of `exec`).
	fn cmd_relate(
		&mut self,
		line: usize,
		source: &Source,
		keys: &[(String, String)],
		all: bool,
		unique: bool,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let other = self.source(source).map_err(&fail)?;
		let prefix = std::path::Path::new(&source.path)
			.file_stem()
			.map(|s| s.to_string_lossy().to_string())
			.unwrap_or_else(|| "related".into());
		let prefix = source.what.clone().unwrap_or(prefix);
		let cur = self.data(line)?.clone();
		let (d, r) =
			crate::combine::relate_checked(&cur, &other, keys, all, &prefix, unique)
				.map_err(|message| fail(format!("{}: {message}", source.path)))?;
		self.say(format!(
			"\n  RELATE: {} record(s) matched, {} without a match{}; now {} records, {} variables\n",
			r.matched,
			r.unmatched,
			if all { " (kept)" } else { " (left out: MATCHING)" },
			r.rows,
			d.columns.len()
		));
		if r.unmatched > 0 {
			self.say(format!(
				"  {} without a match: {}\n",
				r.unmatched,
				listed_keys(&r.unmatched_keys, r.unmatched)
			));
		}
		let fields =
			keys.iter().map(|(_, name)| name.as_str()).collect::<Vec<_>>().join(" / ");
		let file = Path::new(&source.path)
			.file_name()
			.unwrap_or(source.path.as_ref())
			.to_string_lossy();
		let without_repeats = r.matched + if all { r.unmatched } else { 0 };
		for duplicate in r.duplicates {
			let frequency = if duplicate.occurrences == 2 {
				"twice".into()
			} else {
				format!("{} times", duplicate.occurrences)
			};
			self.say(format!("  {fields} {} appears {} times in {file}; {} record(s) now appear {frequency} ({} -> {} records).\n",
				duplicate.value, duplicate.occurrences, duplicate.matched_records, without_repeats, r.rows));
		}
		let keep = self.read_names.clone();
		self.new_data(d);
		self.read_names.extend(keep);
		Ok(())
	}

	/// Write command (one arm of `exec`).
	fn cmd_write(&mut self, line: usize, spec: &WriteSpec) -> Result<(), RunError> {
		let WriteSpec { mode, format, table, vars, except, .. } = spec;
		let fail = |message: String| RunError { line, message };
		let cur = self.current(line)?;
		let except = self.group_members(except);
		// which columns: *, a list, * EXCEPT a list
		let mut cols: Vec<String> = if vars.iter().any(|v| v == "*") {
			self.star_names(&cur)
		} else {
			self.group_members(vars)
		};
		for v in cols.iter().chain(except.iter()) {
			if cur.column(v).is_none() {
				return Err(fail(format!("there is no variable called \"{v}\"")));
			}
		}
		cols.retain(|c| !except.iter().any(|e| e.eq_ignore_ascii_case(c)));
		let out = Dataset {
			columns: cols.iter().filter_map(|c| cur.column(c).cloned()).collect(),
		};
		let mode = match mode.as_deref() {
			Some("REPLACE") => epi_data::write::WriteMode::Replace,
			Some("APPEND") => epi_data::write::WriteMode::Append,
			_ => epi_data::write::WriteMode::New,
		};
		let file = write_target(&self.base_dir, spec);
		let fmt = format.to_ascii_lowercase().replace(' ', "");
		let written = if fmt == "text" {
			epi_data::write::write_csv(&file, &out, mode)
		} else if fmt.starts_with("epi7") || fmt.starts_with("sqlite") {
			let t = table.clone().ok_or_else(|| fail("WRITE to a database needs a table: {file.db}:TableName".into()))?;
			epi_data::write::write_sqlite(&file, &t, &out, mode)
		} else if fmt.starts_with("excel") || fmt == "xlsx" {
			epi_data::write::write_xlsx(&file, table.as_deref(), &out, mode)
		} else {
			return Err(fail(format!("WRITE in format \"{format}\" is not supported yet; use \"Text\" (CSV), \"Excel\" (.xlsx) or \"Epi7\" (a .db database)")));
		}
		.map_err(|e| fail(e.to_string()))?;
		let target = match table {
			Some(t) if fmt != "text" && !fmt.starts_with("excel") && fmt != "xlsx" => {
				format!("{}:{t}", file.display())
			}
			_ => file.display().to_string(),
		};
		self.say(format!(
			"\n  WRITE: {written} records, {} variables to {target}\n",
			out.columns.len()
		));
		if let Some(pattern) =
			self.stack_patterns.iter().find(|p| crate::stack::pattern_takes(p, &file))
		{
			let pattern = pattern.display().to_string();
			self.say(format!("  Note: READ {{{pattern}}} would read this file too and count its records twice. Write it to another folder.\n"));
		}
		Ok(())
	}

	fn cmd_table1(
		&mut self,
		line: usize,
		vars: &[String],
		by: Option<&str>,
		median: bool,
		pvalue: bool,
	) -> Result<(), RunError> {
		let names: Vec<_> = vars.iter().map(|v| Some(v.as_str())).chain([by]).collect();
		let data = self.current_of(line, &names)?;
		let table = crate::table1::summarize(
			&data,
			vars,
			by,
			median,
			pvalue,
			self.display_date_order,
		)
		.map_err(|message| RunError { line, message })?;
		self.say("\nTable 1\n");
		let mut output = report::FrequencyOutput::table1(self.output.len(), &table);
		let mut plain =
			output.rows.iter().map(|row| row.join("\t")).collect::<Vec<_>>().join("\n")
				+ "\n";
		if !output.tail.is_empty() {
			plain.push_str(&output.tail);
			plain.push('\n');
		}
		let routed_html = self.route.as_ref().map(|_| output.html_table());
		self.say_with_html(&plain, routed_html.as_deref());
		output.range.end = self.output.len();
		if let Some(tables) = &mut self.frequency_output {
			tables.push(output);
		}
		Ok(())
	}

	fn cmd_describe(
		&mut self,
		line: usize,
		vars: &[String],
		by: Option<&str>,
	) -> Result<(), RunError> {
		let data = self.current(line)?;
		let text = crate::describe::describe(&data, vars, by, self.display_date_order)
			.map_err(|message| RunError { line, message })?;
		self.say(text);
		Ok(())
	}

	/// Means command (one arm of `exec`).
	fn cmd_means(
		&mut self,
		line: usize,
		var: &str,
		by: &Option<String>,
		weight: &Option<String>,
		strata: &Option<String>,
		out: &Option<String>,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		// a GROUP name runs MEANS for each member (one OUTTABLE for all)
		let fields = self
			.groups
			.get(&var.to_ascii_uppercase())
			.cloned()
			.unwrap_or_else(|| vec![var.to_string()]);
		let mut vars: Vec<Option<&str>> = fields.iter().map(|f| Some(f.as_str())).collect();
		vars.extend([by.as_deref(), weight.as_deref(), strata.as_deref()]);
		let cur = self.current_of(line, &vars)?;
		let before = cur.rows();
		let cur = weighted(cur, weight).map_err(&fail)?;
		if let Some(n) = weight_note(before, weight, cur.rows()) {
			self.say(n);
		}
		let mut results = Vec::new();
		for field in &fields {
			// STRATAVAR: one report per stratum, as FREQ does
			for (label, part) in
				strata_groups(cur.clone(), strata.as_deref()).map_err(&fail)?
			{
				if let Some(l) = &label {
					self.say(format!(
						"\n  {} = {}\n",
						strata.as_deref().unwrap_or(""),
						l
					));
				}
				let m = means(&part, field, by.as_deref())
					.map_err(|e| fail(e.to_string()))?;
				RunError::check_stop()?;
				let start = self.output.len();
				self.say(report::means(&m));
				if let Some(tables) = &mut self.frequency_output {
					tables.push(report::FrequencyOutput::means(
						start..self.output.len(),
						&m,
					));
				}
				results.push((m, label));
			}
		}
		RunError::check_stop()?;
		if let Some(to) = out {
			let parts: Vec<_> = results.iter().map(|(m, l)| (m, l.clone())).collect();
			let t = crate::means::means_table(&parts, strata.as_deref());
			self.say(format!(
				"\n  OUTTABLE: {} row(s) to {to} (READ {to} to use it)\n",
				t.rows()
			));
			self.tables.retain(|(n, _)| !n.eq_ignore_ascii_case(to));
			self.tables.push((to.clone(), t));
		}
		Ok(())
	}

	fn cmd_ttest(&mut self, line: usize, first: &str, second: &str) -> Result<(), RunError> {
		let cur = self.current_of(line, &[Some(first), Some(second)])?;
		let result = paired_means(&cur, first, second)
			.map_err(|e| RunError { line, message: e.to_string() })?;
		self.say(report::paired_ttest(&result));
		Ok(())
	}

	/// Logistic command (one arm of `exec`).
	fn cmd_logistic(&mut self, line: usize, spec: &LogisticSpec) -> Result<(), RunError> {
		let LogisticSpec { outcome, terms, confidence, match_var, weight, intercept } =
			spec;
		let fail = |message: String| RunError { line, message };
		let cur = self.current(line)?;
		let r = match (match_var, weight) {
			(Some(_), Some(_)) => return Err(fail(
				"MATCHVAR with WEIGHTVAR is not supported; use one or the other"
					.into(),
			)),
			// a matched (conditional) model has no constant anyway
			(Some(m), None) => {
				crate::logistic_matched(&cur, outcome, terms, m, *confidence)
			}
			(None, w) if !*intercept => crate::logistic_no_intercept(
				&cur,
				outcome,
				terms,
				w.as_deref(),
				*confidence,
			),
			(None, w) => crate::logistic_weighted(
				&cur,
				outcome,
				terms,
				w.as_deref(),
				*confidence,
			),
		}
		.map_err(|e| fail(e.to_string()))?;
		RunError::check_stop()?;
		if let Some(w) = weight {
			self.say(format!("\n  (WEIGHTVAR={w}: frequency weights)"));
		}
		self.say(report::logistic(&r, *confidence));
		Ok(())
	}

	/// KmSurvival command (one arm of `exec`).
	fn cmd_km_survival(&mut self, line: usize, spec: &KmSurvivalSpec) -> Result<(), RunError> {
		let KmSurvivalSpec { time, group, status, failure, weight, out } = spec;
		let fail = |message: String| RunError { line, message };
		let vars = [Some(time.as_str()), Some(group), Some(status), weight.as_deref()];
		let cur = self.current_of(line, &vars)?;
		let before = cur.rows();
		let cur = weighted(cur, weight).map_err(&fail)?;
		if let Some(n) = weight_note(before, weight, cur.rows()) {
			self.say(n);
		}
		let r = crate::kmsurvival(&cur, time, Some(group), status, failure, 0.95)
			.map_err(|e| fail(e.to_string()))?;
		self.say(report::kmsurvival(&r, 0.95));
		self.add_graph(crate::graph::km_chart(&r));
		if let Some(to) = out {
			let t = crate::kmsurvival::km_table(&r);
			self.say(format!(
				"\n  OUTTABLE: {} row(s) to {to} (READ {to} to use it)\n",
				t.rows()
			));
			self.tables.retain(|(n, _)| !n.eq_ignore_ascii_case(to));
			self.tables.push((to.clone(), t));
		}
		Ok(())
	}

	/// GRAPH ... GRAPHTYPE="Scatter": X against Y.
	fn graph_scatter(
		&mut self,
		line: usize,
		g: &super::parser::GraphSpec,
		cur: &Dataset,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let y = g.more.first().or(g.by.as_ref()).ok_or_else(|| {
			fail(
				"a scatter needs two variables, e.g. GRAPH AGE WEIGHT GRAPHTYPE=\"Scatter\""
					.into(),
			)
		})?;
		let (mut chart, missing) =
			crate::graph::scatter(cur, &g.var, y).map_err(|e| fail(e.to_string()))?;
		if let Some(t) = &g.title {
			chart.title = t.clone();
		}
		if let Some(t) = &g.x_title {
			chart.x_title = t.clone();
		}
		if let Some(t) = &g.y_title {
			chart.y_title = t.clone();
		}
		let n = match &chart.kind {
			epi_graph::Kind::Scatter { points, .. } => points.len(),
			_ => 0,
		};
		let note = if missing > 0 {
			format!(" ({missing} with a missing value left out)")
		} else {
			String::new()
		};
		self.say(format!("\n  {}\n  {n} records plotted{note}\n", chart.title));
		self.add_graph(chart);
		Ok(())
	}

	/// Normal Q–Q plots, with optional groups and one graph per stratum.
	fn graph_qq(
		&mut self,
		line: usize,
		g: &super::parser::GraphSpec,
		cur: &Dataset,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let parts = match &g.strata {
			None => vec![(String::new(), cur.clone())],
			Some(sv) => graph_strata(line, cur, sv)?,
		};
		for (stratum, data) in parts {
			let (charts, missing) =
				crate::graph::normal_qq(&data, &g.var, g.by.as_deref())
					.map_err(|e| fail(e.to_string()))?;
			for mut chart in charts {
				let n = match &chart.kind {
					epi_graph::Kind::Scatter { points, .. } => points.len(),
					_ => 0,
				};
				if let Some(t) = &g.title {
					chart.title = t.clone();
				}
				if !stratum.is_empty() {
					chart.title = format!("{} ({stratum})", chart.title);
				}
				if let Some(t) = &g.x_title {
					chart.x_title = t.clone();
				}
				if let Some(t) = &g.y_title {
					chart.y_title = t.clone();
				}
				let note = if missing > 0 {
					format!(" ({missing} with a missing value left out)")
				} else {
					String::new()
				};
				self.say(format!(
					"\n  {}\n  {n} records plotted{note}\n",
					chart.title
				));
				self.add_graph(chart);
			}
		}
		Ok(())
	}

	/// Graph command (one arm of `exec`).
	fn cmd_graph(&mut self, line: usize, g: &super::parser::GraphSpec) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let cur = self.current(line)?;
		// WEIGHTVAR: frequency weights, as for FREQ and TABLES
		let cur = weighted(cur, &g.weight).map_err(&fail)?;
		use crate::graph::CountChart;
		let kind = g.kind.to_ascii_lowercase().replace([' ', '-', '–'], "");
		let count_chart = match kind.as_str() {
			"column" => Some(CountChart::Column),
			"stackedcolumn" => Some(CountChart::StackedColumn),
			"bar" => Some(CountChart::Bar),
			"line" => Some(CountChart::Line),
			"area" => Some(CountChart::Area),
			"pie" => Some(CountChart::Pie),
			_ => None,
		};
		if matches!(kind.as_str(), "normalqq" | "qq" | "qqplot") {
			return self.graph_qq(line, g, &cur);
		}
		if kind == "growthchart" {
			let (chart, note) = crate::graph::growth_chart(&cur, g).map_err(fail)?;
			self.say(format!("\n  {}\n  {note}\n", chart.title));
			self.add_graph(chart);
			return Ok(());
		}
		if kind == "scatter" {
			return self.graph_scatter(line, g, &cur);
		}
		if count_chart.is_none()
			&& !matches!(kind.as_str(), "epicurve" | "histogram" | "boxplot")
		{
			self.say(format!(
				"\n  (GRAPH type \"{}\" is not drawn yet; skipped)\n",
				g.kind
			));
			return Ok(());
		}
		let interval = match &g.interval {
			Some(i) => {
				Some(crate::graph::Interval::parse(i).ok_or_else(|| {
					fail(format!("INTERVAL=\"{i}\" needs a count and unit, e.g. \"6 Hours\""))
				})?)
			}
			None => None,
		};
		// a box plot by STRATAVAR alone: the groups side by side in one
		// chart, easier to compare than one chart each
		if kind == "boxplot" && g.by.is_none() && g.strata.is_some() {
			let side = super::parser::GraphSpec {
				by: g.strata.clone(),
				strata: None,
				..g.clone()
			};
			return self.cmd_graph(line, &side);
		}
		// one graph per stratum
		let parts: Vec<(String, Dataset)> = match &g.strata {
			None => vec![(String::new(), cur)],
			Some(sv) => graph_strata(line, &cur, sv)?,
		};
		for (stratum, d) in parts {
			let made = if kind == "boxplot" {
				crate::graph::box_plot(&d, &g.var, g.by.as_deref())
			} else if matches!(kind.as_str(), "epicurve" | "histogram") {
				crate::graph::epi_curve(
					&d,
					&g.var,
					g.by.as_deref(),
					interval,
					g.start.as_deref(),
				)
			} else {
				crate::graph::counts(
					&d,
					&g.var,
					g.by.as_deref(),
					count_chart.expect("checked"),
				)
			};
			let mut gr = made.map_err(|e| fail(e.to_string()))?;
			if let Some(t) = &g.title {
				gr.chart.title = t.clone();
			}
			if !stratum.is_empty() {
				gr.chart.title = format!("{} ({stratum})", gr.chart.title);
			}
			if let Some(t) = &g.x_title {
				gr.chart.x_title = t.clone();
			}
			if let Some(t) = &g.y_title {
				gr.chart.y_title = t.clone();
			}
			self.say(format!("\n  {}\n{}", gr.chart.title, crate::graph::table(&gr)));
			self.add_graph(gr.chart);
		}
		Ok(())
	}

	/// CoxPh command (one arm of `exec`).
	fn cmd_cox_ph(&mut self, line: usize, spec: &CoxPhSpec) -> Result<(), RunError> {
		let CoxPhSpec {
			time,
			terms,
			time_fns,
			status,
			failure,
			strata,
			confidence,
			weight,
		} = spec;
		let fail = |message: String| RunError { line, message };
		let cur = self.current(line)?;
		let r = crate::coxph_extended(
			&cur,
			time,
			terms,
			time_fns,
			status,
			failure,
			crate::CoxOptions {
				strata,
				weight: weight.as_deref(),
				confidence: *confidence,
			},
		)
		.map_err(|e| fail(e.to_string()))?;
		if time_fns.iter().any(Option::is_some) {
			self.say("\n  (Extended Cox model: a term with a time function is multiplied by it at each failure time.)");
		}
		if let Some(w) = weight {
			self.say(format!("\n  (WEIGHTVAR={w}: frequency weights)"));
		}
		self.say(report::coxph(&r, *confidence));
		Ok(())
	}

	fn cmd_regress_statement(&mut self, s: &Located) -> Result<(), RunError> {
		let Stmt::Regress { outcome, terms, confidence, weight, intercept, residuals } =
			&s.stmt
		else {
			unreachable!("REGRESS dispatch")
		};
		self.cmd_regress(
			s.line,
			outcome,
			terms,
			confidence,
			weight,
			(*intercept, *residuals),
		)
	}

	/// Regress command (one arm of `exec`).
	fn cmd_regress(
		&mut self,
		line: usize,
		outcome: &str,
		terms: &[crate::TermSpec],
		confidence: &f64,
		weight: &Option<String>,
		flags: (bool, bool),
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let (intercept, residuals) = flags;
		let cur = self.current(line)?;
		let r = if intercept {
			crate::regress_weighted(
				&cur,
				outcome,
				terms,
				weight.as_deref(),
				*confidence,
			)
		} else {
			crate::regress_no_intercept(
				&cur,
				outcome,
				terms,
				weight.as_deref(),
				*confidence,
			)
		}
		.map_err(|e| fail(e.to_string()))?;
		RunError::check_stop()?;
		if let Some(w) = weight {
			self.say(format!("\n  (WEIGHTVAR={w}: frequency weights)"));
		}
		self.say(report::regress(&r, *confidence));
		if residuals {
			self.draw_residuals(&r, weight.is_some());
		}
		Ok(())
	}

	fn draw_residuals(&mut self, result: &crate::RegressResult, weighted: bool) {
		if weighted {
			self.say("Residual plots are not drawn with WEIGHTVAR.\n");
			return;
		}
		for chart in result.residual_plots() {
			self.add_graph(chart);
		}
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
				let o = order_key(&c.data, a, b);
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

	/// TypeoutFile command (one arm of `exec`).
	fn cmd_typeout_file(
		&mut self,
		line: usize,
		path: &str,
		style: &TypeoutStyle,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let p = epi_data::resolve(&self.base_dir, path);
		let t = std::fs::read_to_string(&p)
			.map_err(|e| fail(format!("{}: {e}", p.display())))?;
		for note in &style.notes {
			self.say(format!("\n  (TYPEOUT: {note})\n"));
		}
		let start = self.output.len();
		self.say(format!("\n{t}\n"));
		if let Some(out) = &mut self.typeout_output {
			out.push(TypeoutOutput {
				range: start..self.output.len(),
				html: typeout_html(&t, style),
			});
		}
		Ok(())
	}

	/// RunPgm command (one arm of `exec`).
	fn cmd_run_pgm(&mut self, line: usize, which: &RunPgm) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		match which {
			RunPgm::File(path) => {
				let p = epi_data::resolve(&self.base_dir, path);
				match std::fs::read_to_string(&p) {
					Ok(src) => self.run_program_src(
						&src,
						&p.display().to_string(),
						line,
					)?,
					Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
						// Epi Info: RUNPGM "Name" runs a program saved
						// in the project READ.
						let Some(proj) = self.source_file.clone() else {
							return Err(fail(format!(
								"{}: {e}",
								p.display()
							)));
						};
						match Self::project_program(&proj, path) {
							Ok(Some(src)) => self.run_program_src(
								&src,
								&format!(
									"{path} in {}",
									proj.display()
								),
								line,
							)?,
							Ok(None) => {
								return Err(fail(format!(
									"{}: {e}",
									p.display()
								)))
							}
							Err(msg) => return Err(fail(msg)),
						}
					}
					Err(e) => {
						return Err(fail(format!("{}: {e}", p.display())))
					}
				}
			}
			RunPgm::Project { project, name } => {
				let p = epi_data::resolve(&self.base_dir, project);
				let src = Self::project_program(&p, name)
					.map_err(fail)?
					.ok_or_else(|| {
						fail(format!(
							"{}: no program called \"{name}\"",
							p.display()
						))
					})?;
				let prev = self.runpgm_project.replace(p.clone());
				let r = self.run_program_src(
					&src,
					&format!("{name} in {}", p.display()),
					line,
				);
				self.runpgm_project = prev;
				r?;
			}
		}
		Ok(())
	}

	/// DeleteFile command (one arm of `exec`).
	fn cmd_delete_file(
		&mut self,
		line: usize,
		pattern: &str,
		silent: &bool,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let paths =
			super::delete::files(&self.base_dir, pattern, self.source_file.as_deref())
				.map_err(fail)?;
		self.confirm_delete(
			paths.iter()
				.map(|p| p.display().to_string())
				.collect::<Vec<_>>()
				.join("\n"),
			*silent,
		)
		.map_err(fail)?;
		for path in paths {
			std::fs::remove_file(&path)
				.map_err(|err| fail(format!("{}: {err}", path.display())))?;
			self.say(format!("Deleted {}\n", path.display()));
		}
		Ok(())
	}

	/// DeleteTable command (one arm of `exec`).
	fn cmd_delete_table(
		&mut self,
		line: usize,
		path: &Option<String>,
		name: &str,
		silent: &bool,
		keep: &bool,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		if path.is_none() && self.tables.iter().any(|(t, _)| t.eq_ignore_ascii_case(name)) {
			if self.data_name.as_ref().is_some_and(|n| n.eq_ignore_ascii_case(name)) {
				return Err(fail("Table is in use.".into()));
			}
			if *keep {
				return Err(fail("SAVEDATA needs a stored table.".into()));
			}
			self.confirm_delete(name.to_string(), *silent).map_err(fail)?;
			self.tables.retain(|(t, _)| !t.eq_ignore_ascii_case(name));
			self.say(format!("DELETE TABLES {name} completed.\n"));
		} else {
			let db = path
				.as_ref()
				.map(|p| epi_data::resolve(&self.base_dir, p))
				.or_else(|| self.source_file.clone())
				.ok_or_else(|| fail("Choose a database file.".into()))?;
			// CDC's DELETE TABLES drops the named table with no guard
			// against it being the source currently open in Analysis
			// (Rule_Delete_Table_Long), so follow it here.
			if *keep {
				self.confirm_delete(
					format!(
						"{}: {name} (keep rows, remove RECSTATUS)",
						db.display()
					),
					*silent,
				)
				.map_err(fail)?;
				let out = super::delete::table(&db, name, *keep).map_err(fail)?;
				self.say(format!("DELETE TABLES {} completed.\n", out.name));
			} else {
				let info = super::delete::table_info(&db, name).map_err(fail)?;
				self.confirm_delete(format!("DELETE TABLES will permanently remove {} ({} records) from {}. A backup is saved first. Delete?", info.name, info.records, db.display()), *silent).map_err(fail)?;
				let out = super::delete::table(&db, name, *keep).map_err(fail)?;
				self.say(format!(
					"DELETE TABLES removed {} ({} records) from {}. Backup: {}\n",
					out.name,
					out.records,
					db.display(),
					out.backup
				));
			}
		}
		Ok(())
	}

	/// Delete command (one arm of `exec`).
	fn cmd_delete(
		&mut self,
		line: usize,
		cond: &Option<Expr>,
		permanent: &bool,
		silent: &bool,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let d = self.data(line)?.clone();
		let n = d.rows();
		let sel = self.selection();
		let hit: Vec<bool> = match cond {
			None => sel.clone(),
			Some(e) => (0..n)
				.map(|i| Ok(sel[i] && truthy(&eval(e, &d, i)?)))
				.collect::<Result<_, String>>()
				.map_err(&fail)?,
		};
		let count = hit.iter().filter(|x| **x).count();
		match self.write_target() {
			Some(WriteTarget::Project { file, form }) => {
				let keys = self.project_keys(&d, &hit).map_err(fail)?;
				let mut proj = epi_data::project::Project::open(&file)
					.map_err(|e| fail(e.to_string()))?;
				let f = proj.form(&form).map_err(|e| fail(e.to_string()))?;
				let display =
					self.data_name.clone().unwrap_or_else(|| form.clone());
				if *permanent {
					let plan = proj
						.cascade_plan(&f, &keys)
						.map_err(|e| fail(e.to_string()))?;
					let (nrec, nrel) = (plan.records, plan.related);
					if nrec > 0 {
						self.confirm_delete(format!("DELETE will permanently remove {nrec} record(s) from {display} (and {nrel} related record(s)). A backup is saved first. Delete?"), *silent).map_err(fail)?;
						let backup = self
							.backup_before_delete(&file, &proj, &plan)
							.map_err(fail)?;
						proj.cascade_execute(&plan)
							.map_err(|e| fail(e.to_string()))?;
						self.apply_permanent(&d, &hit);
						self.say(format!("\n  DELETE PERMANENT: removed {nrec} record(s) from {display} (and {nrel} related record(s)). Backup: {backup}\n"));
					} else {
						self.say(format!(
							"\n  DELETE PERMANENT: 0 record(s) removed from {display}\n"
						));
					}
				} else {
					if keys.is_empty() {
						self.say(format!("\n  DELETE: 0 record(s) marked deleted in {form} (UNDELETE restores them)\n"));
					} else {
						self.confirm_delete(format!("mark {count} record(s) as deleted in {form}? UNDELETE restores them"), *silent).map_err(fail)?;
						proj.set_deleted_keys(&f, &keys, true)
							.map_err(|e| fail(e.to_string()))?;
						self.mark_session(&hit);
						self.say(format!("\n  DELETE: {count} record(s) marked deleted in {form} (UNDELETE restores them)\n"));
					}
				}
			}
			Some(WriteTarget::Table { file, table }) => {
				let display = self
					.data_name
					.clone()
					.unwrap_or_else(|| format!("{}:{table}", file.display()));
				if *permanent {
					let rowids = self
						.table_rowids(&file, &table, &d, &hit)
						.map_err(fail)?;
					if rowids.is_empty() {
						self.say(format!(
							"\n  DELETE PERMANENT: 0 record(s) removed from {display}\n"
						));
					} else {
						self.confirm_delete(format!("DELETE will permanently remove {} record(s) from {display}. A backup is saved first. Delete?", rowids.len()), *silent).map_err(fail)?;
						let backup = super::delete::backup_sqlite(&file)
							.map_err(fail)?;
						delete_rowids(&file, &table, &rowids)
							.map_err(fail)?;
						self.apply_permanent(&d, &hit);
						self.say(format!("\n  DELETE PERMANENT: removed {} record(s) from {display}. Backup: {}\n", rowids.len(), backup.display()));
					}
				} else {
					self.mark_session(&hit);
					self.say(format!("\n  DELETE: {count} record(s) marked deleted in this session (the table has no RECSTATUS column); use PERMANENT to remove them from the file\n"));
				}
			}
			None => {
				if *permanent {
					let keep: Vec<usize> =
						(0..n).filter(|&i| !hit[i]).collect();
					let kept = d.take_rows(&keep);
					let names = self.read_names.clone();
					self.new_data(kept);
					self.read_names = names;
					self.say(format!("\n  DELETE PERMANENT: {count} record(s) removed from this session's data ({} left)\n  this file type is read-only here; use WRITE to save the change\n", n - count));
				} else {
					self.mark_session(&hit);
					self.say(format!("\n  DELETE: {count} record(s) marked deleted in this session\n  this file type is read-only here; use WRITE to save the change\n"));
				}
			}
		}
		Ok(())
	}

	/// Undelete command (one arm of `exec`).
	fn cmd_undelete(&mut self, line: usize, cond: &Option<Expr>) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let d = self.data(line)?.clone();
		let n = d.rows();
		match self.write_target() {
			Some(WriteTarget::Project { file, form }) => {
				let pairs = self.row_keys_matching(&d, cond).map_err(fail)?;
				let mut proj = epi_data::project::Project::open(&file)
					.map_err(|e| fail(e.to_string()))?;
				let f = proj.form(&form).map_err(|e| fail(e.to_string()))?;
				let keys: Vec<i64> = pairs.iter().map(|(_, k)| *k).collect();
				let marked = proj
					.marked_deleted_keys(&f, &keys)
					.map_err(|e| fail(e.to_string()))?;
				if !marked.is_empty() {
					proj.set_deleted_keys(&f, &marked, false)
						.map_err(|e| fail(e.to_string()))?;
				}
				let marked: std::collections::HashSet<i64> =
					marked.into_iter().collect();
				let mut del =
					self.deleted.clone().unwrap_or_else(|| vec![false; n]);
				for (i, k) in &pairs {
					if marked.contains(k) {
						del[*i] = false;
					}
				}
				self.deleted = Some(del);
				self.say(format!(
					"\n  UNDELETE: {} record(s) back\n",
					marked.len()
				));
			}
			target => {
				let mut del =
					self.deleted.clone().unwrap_or_else(|| vec![false; n]);
				let mut count = 0;
				for i in 0..n {
					if del[i]
						&& cond.as_ref()
							.map_or(Ok(true), |e| {
								eval(e, &d, i).map(|v| truthy(&v))
							})
							.map_err(&fail)?
					{
						del[i] = false;
						count += 1;
					}
				}
				self.deleted = Some(del);
				self.say(format!("\n  UNDELETE: {count} record(s) back\n"));
				if target.is_none() {
					self.say(
						"\n  this file type is read-only here; use WRITE to save the change\n",
					);
				}
			}
		}
		Ok(())
	}

	/// MapAreas command (one arm of `exec`).
	fn cmd_map_areas(&mut self, line: usize, spec: &MapAreasSpec) -> Result<(), RunError> {
		let MapAreasSpec {
			agg,
			var,
			key,
			shapes,
			feature_key,
			denominator,
			dot_value,
			title,
			background,
			facilities,
			facility_name,
			points,
			..
		} = spec;
		let fail = |message: String| RunError { line, message };
		let cur = self.current(line)?;
		let path = if shapes == epi_map::COUNTRIES {
			shapes.into()
		} else {
			epi_data::resolve(&self.base_dir, shapes)
		};
		let a = crate::map::Agg::parse(agg).expect("checked by the parser");
		let join = crate::map::AreaJoin { key, shapes: &path, feature_key };
		let look = crate::map::MapLook {
			title: title.as_deref(),
			background: *background,
			..Default::default()
		};
		let look = crate::map::MapLook { hotspots: spec.hotspots, ..look };
		let result = match dot_value {
			Some(n) => crate::map_extras::dot_map(&cur, var, *n, join, look),
			None => crate::map::area_map_with_rate(
				&cur,
				a,
				var,
				denominator.as_deref(),
				spec.population.as_deref().map(|attribute| {
					crate::map::PopulationRate {
						attribute,
						per: spec.per,
						smooth: spec.smooth,
					}
				}),
				join,
				look,
			),
		};
		let (mut chart, sum) = result.map_err(&fail)?;
		// a second layer: the records as points on top
		if let Some((la, lo, g)) = points {
			let (top, _) = crate::map::point_map(
				&cur,
				la,
				lo,
				g.as_deref(),
				None,
				crate::map::MapLook::default(),
				false,
			)
			.map_err(fail)?;
			crate::map::add_points(&mut chart, top);
		}
		if let Some(file) = facilities {
			let features = epi_map::read(&path).map_err(&fail)?;
			if !epi_map::geographic(&features) {
				return Err(fail("the map file is not in longitude/latitude, so facilities cannot be placed on it".into()));
			}
			self.add_facilities(line, &mut chart, file, facility_name.as_deref())?;
		}
		if let Some(table) = sum.hotspots {
			self.add_graph(chart);
			self.say(table);
		} else {
			self.say(area_summary(&chart.title, &sum, key));
			self.add_graph(chart);
		}
		Ok(())
	}

	/// MapPoints command (one arm of `exec`).
	fn cmd_map_points(&mut self, line: usize, spec: &MapPointsSpec) -> Result<(), RunError> {
		let MapPointsSpec {
			lat,
			lon,
			group,
			shapes,
			title,
			background,
			cluster,
			radius,
			radius_group,
			group_rings,
			facilities,
			facility_name,
		} = spec;
		let fail = |message: String| RunError { line, message };
		let cur = self.current(line)?;
		let path = shapes.as_ref().map(|s| {
			if s == epi_map::COUNTRIES {
				s.into()
			} else {
				epi_data::resolve(&self.base_dir, s)
			}
		});
		let look = crate::map::MapLook {
			title: title.as_deref(),
			background: *background,
			..Default::default()
		};
		let result = match radius.filter(|_| facilities.is_none()) {
			Some(km) => crate::map_extras::radius_map(
				&cur,
				lat,
				lon,
				group.as_deref(),
				path.as_deref(),
				look,
				crate::map_extras::RadiusOptions {
					km,
					group: radius_group.as_deref(),
					cluster: *cluster,
				},
			),
			None => crate::map::point_map(
				&cur,
				lat,
				lon,
				group.as_deref(),
				path.as_deref(),
				look,
				*cluster,
			),
		};
		let (mut chart, mut sum) = result.map_err(fail)?;
		if let Some(file) = facilities {
			let (sites, skipped) =
				self.facility_sites(line, file, facility_name.as_deref())?;
			if let Some(km) = radius {
				crate::map_extras::facility_buffers(
					&mut chart, &cur, lat, lon, &sites, *km, &mut sum,
				);
			}
			crate::map::add_facilities(&mut chart, sites, skipped);
		}
		self.say(point_summary(&chart, sum.missing, *cluster));
		if let Some(group) = group.as_deref().filter(|_| *group_rings) {
			let k = crate::map_extras::group_rings(&mut chart, &cur, lat, lon, group);
			self.say(format!("  {k} groups ringed\n"));
		}
		if let Some(km) = radius.filter(|_| facilities.is_some()) {
			self.say(facility_buffer_table(km, &sum.values));
		}
		self.add_graph(chart);
		Ok(())
	}

	fn add_facilities(
		&self,
		line: usize,
		chart: &mut epi_graph::Chart,
		file: &str,
		name: Option<&str>,
	) -> Result<(), RunError> {
		let (sites, skipped) = self.facility_sites(line, file, name)?;
		crate::map::add_facilities(chart, sites, skipped);
		Ok(())
	}

	fn facility_sites(
		&self,
		line: usize,
		file: &str,
		name: Option<&str>,
	) -> Result<(Vec<crate::facilities::Site>, usize), RunError> {
		let path = epi_data::resolve(&self.base_dir, file);
		crate::facilities::read_sites_with_skipped(&path, name)
			.map_err(|message| RunError { line, message })
	}

	fn cmd_nearest(
		&mut self,
		line: usize,
		mask: &[bool],
		spec: &NearestSpec,
	) -> Result<(), RunError> {
		use crate::facilities::{coordinate, nearest_site, read_sites, valid_location};
		use crate::map::num_at;

		let fail = |message| RunError { line, message };
		let path = epi_data::resolve(&self.base_dir, &spec.file);
		let sites = read_sites(&path, spec.name_field.as_deref()).map_err(fail)?;
		let data = self.data(line)?;
		let column = |name: &str| {
			data.column(name).ok_or_else(|| {
				fail(format!("there is no variable called \"{name}\""))
			})
		};
		let (lat, lon) = (column(&spec.lat)?, column(&spec.lon)?);
		let outputs = std::iter::once(spec.distance.as_str()).chain(spec.name.as_deref());
		for name in outputs {
			self.check_record_output(line, name, "NEAREST")?;
		}
		let previous_distance = data.column(&spec.distance);
		let previous_name = spec.name.as_ref().and_then(|name| data.column(name));
		let mut distances: Vec<_> = (0..data.rows())
			.map(|i| previous_distance.and_then(|c| num_at(&c.data, i)))
			.collect();
		let mut names: Option<Vec<_>> = spec.name.as_ref().map(|_| {
			(0..data.rows())
				.map(|i| previous_name.and_then(|c| c.data.display(i)))
				.collect()
		});
		for i in self.current_rows().filter(|&i| mask[i]) {
			let nearest = coordinate(&lat.data, i)
				.zip(coordinate(&lon.data, i))
				.filter(|&(lat, lon)| valid_location(lat, lon))
				.and_then(|point| nearest_site(point, &sites));
			distances[i] = nearest.map(|(km, _)| (km * 100.0).round() / 100.0);
			if let Some(names) = &mut names {
				names[i] = nearest.map(|(_, site)| site.name.clone());
			}
		}
		self.set_record_output(&spec.distance, ColumnData::Number(distances), "NUMERIC");
		if let (Some(name), Some(values)) = (&spec.name, names) {
			self.set_record_output(name, ColumnData::Text(values), "TEXT");
		}
		Ok(())
	}

	fn cmd_clusters(
		&mut self,
		line: usize,
		mask: &[bool],
		spec: &ClustersSpec,
	) -> Result<(), RunError> {
		use crate::case_clusters::{groups, summary, Case};
		use crate::facilities::{coordinate, valid_location};
		use crate::map::num_at;

		self.check_record_output(line, &spec.output, "CLUSTERS")?;
		let data = self.data(line)?;
		let column = |name: &str| {
			data.column(name).ok_or_else(|| RunError {
				line,
				message: format!("there is no variable called \"{name}\""),
			})
		};
		let (lat, lon, date) =
			(column(&spec.lat)?, column(&spec.lon)?, column(&spec.date)?);
		let previous = data.column(&spec.output);
		let mut ids: Vec<_> = (0..data.rows())
			.map(|i| previous.and_then(|c| num_at(&c.data, i)))
			.collect();
		let mut records = Vec::new();
		let mut selected = 0;
		for row in self.current_rows().filter(|&i| mask[i]) {
			selected += 1;
			ids[row] = None;
			let point = coordinate(&lat.data, row)
				.zip(coordinate(&lon.data, row))
				.filter(|&(lat, lon)| valid_location(lat, lon));
			if let (Some(point), Some(date)) = (point, cluster_date(&date.data, row)) {
				records.push(Case { row, date, point });
			}
		}
		let groups = groups(&mut records, spec.km, spec.days, spec.min_cases);
		for (i, group) in groups.iter().enumerate() {
			for case in group {
				ids[case.row] = Some((i + 1) as f64);
			}
		}
		self.set_record_output(&spec.output, ColumnData::Number(ids), "NUMERIC");
		self.say(summary(&groups, selected, spec.km, spec.days));
		Ok(())
	}

	fn check_record_output(
		&self,
		line: usize,
		name: &str,
		command: &str,
	) -> Result<(), RunError> {
		if self.groups.contains_key(&name.to_ascii_uppercase())
			|| self.global_kinds.iter().any(|(n, _)| n.eq_ignore_ascii_case(name))
			|| self.globals.iter().any(|(n, _)| n.eq_ignore_ascii_case(name))
		{
			return Err(RunError {
				line,
				message: format!(
					"\"{name}\" cannot be a {command} output variable"
				),
			});
		}
		Ok(())
	}

	fn set_record_output(&mut self, name: &str, values: ColumnData, kind: &str) {
		self.defined.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
		self.defined.push((name.to_string(), Some(kind.to_string())));
		self.data.as_mut().expect("checked").set_column(Column::new(name, values));
	}

	/// Set command (one arm of `exec`).
	fn cmd_set(&mut self, line: usize, opts: &[(String, Vec<String>)]) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let before = self.settings.process;
		let mut notes = Vec::new();
		for (key, vals) in opts {
			let v = vals.first().map(|v| v.to_ascii_uppercase()).unwrap_or_default();
			let onoff = |what: &str| match v.as_str() {
				"ON" | "YES" | "TRUE" => Ok(true),
				"OFF" | "NO" | "FALSE" => Ok(false),
				_ => Err(fail(format!("SET {what} is ON or OFF"))),
			};
			use epi_data::sqlite::Scope;
			match key.as_str() {
				"PROCESS" => {
					self.settings.process = match v.as_str() {
						"UNDELETED" => Scope::Undeleted,
						"DELETED" => Scope::Deleted,
						"BOTH" => Scope::Both,
						_ => return Err(fail("SET PROCESS is UNDELETED, DELETED or BOTH".into())),
					}
				}
				"DELETED" => {
					self.settings.process = match v.as_str() {
						"NO" | "OFF" => Scope::Undeleted,
						"ONLY" => Scope::Deleted,
						"YES" | "ON" => Scope::Both,
						_ => return Err(fail("SET DELETED is YES, NO or ONLY".into())),
					}
				}
				"MISSING" => self.settings.include_missing = onoff("MISSING")?,
				"TIMING" => self.timing = onoff("TIMING")?,
				"PERCENTS" => self.settings.percents = onoff("PERCENTS")?,
				"STATISTICS" => {
					self.settings.statistics = match v.as_str() {
						"NONE" => report::StatisticsLevel::None,
						"MINIMAL" => report::StatisticsLevel::Minimal,
						"INTERMEDIATE" => report::StatisticsLevel::Intermediate,
						"COMPLETE" => report::StatisticsLevel::Complete,
						_ => return Err(fail("SET STATISTICS is NONE, MINIMAL, INTERMEDIATE or COMPLETE".into())),
					}
				}
				"YN" => {
					for (slot, val) in [&mut self.settings.yes, &mut self.settings.no, &mut self.settings.missing].into_iter().zip(vals) {
						*slot = val.clone();
					}
				}
				"(+)" => self.settings.yes = vals[0].clone(),
				"(-)" => self.settings.no = vals[0].clone(),
				"(.)" => self.settings.missing = vals[0].clone(),
				"IGNORE" | "SELECT" | "FREQGRAPH" | "HYPERLINKS" | "SHOWPROMPTS" | "TABLES" | "USEBROWSER" => {
					onoff(key)?;
					notes.push(key.clone());
				}
				_ => return Err(fail(format!("SET has no option {key} (PROCESS, DELETED, MISSING, PERCENTS, STATISTICS, YN, (+), (-), (.))"))),
			}
		}
		self.say(self.settings.text());
		if !notes.is_empty() {
			self.say(format!(
				"  ({} changes nothing in this version)\n",
				notes.join(", ")
			));
		}
		// a project form is read again with the records now asked for
		if self.settings.process != before {
			if let Some((path, what)) = self.last_read.clone() {
				let p = self.read_path(&path);
				let d = epi_data::open_scoped(
					&p,
					what.as_deref(),
					self.settings.process,
				)
				.map_err(|e| fail(e.to_string()))?;
				self.data_name = Some(what.map_or_else(
					|| path.clone(),
					|part| format!("{path} › {part}"),
				));
				self.say(format!("  READ again: {} records\n", d.rows()));
				self.say_date_notes(&d);
				self.new_data(d);
				self.defined.clear();
			}
		}
		Ok(())
	}

	fn cmd_select_columns(
		&mut self,
		line: usize,
		patterns: &[String],
		keep: bool,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let data = self.data(line)?;
		let mut indices = Vec::new();
		let mut matched = std::collections::HashSet::new();
		for pattern in patterns {
			let lower = pattern.to_ascii_lowercase();
			let wildcard = pattern.contains('*');
			let mut found = false;
			for (i, col) in data.columns.iter().enumerate() {
				let matches = if wildcard {
					like(&col.name.to_ascii_lowercase(), &lower)
				} else {
					col.name.eq_ignore_ascii_case(pattern)
				};
				found |= matches;
				if matches && matched.insert(i) {
					indices.push(i);
				}
			}
			if !found {
				return Err(fail(format!("no variable matches {pattern}")));
			}
		}
		if !keep {
			indices =
				(0..data.columns.len()).filter(|i| !matched.contains(i)).collect();
		}
		if indices.is_empty() {
			return Err(fail("keep at least one variable in the dataset".into()));
		}
		let data = self.data.as_mut().unwrap();
		let mut columns: Vec<_> =
			std::mem::take(&mut data.columns).into_iter().map(Some).collect();
		data.columns = indices.into_iter().map(|i| columns[i].take().unwrap()).collect();
		self.read_names.retain(|n| data.column(n).is_some());
		self.defined.retain(|(n, _)| data.column(n).is_some());
		self.groups.retain(|_, members| {
			members.retain(|n| data.column(n).is_some());
			!members.is_empty()
		});
		Ok(())
	}

	fn cmd_duplicates(&mut self, line: usize, vars: &[String]) -> Result<(), RunError> {
		let data = self.data(line)?;
		let result = super::clean::duplicates(data, vars, self.current_rows())
			.map_err(|message| RunError { line, message })?;
		let columns = result.columns.iter().collect::<Vec<_>>();
		self.say(format!("\n  DUPLICATES: {} repeated record(s).\n", result.rows()));
		self.say(table_text(&result, &columns, self.display_date_order));
		Ok(())
	}

	fn cmd_remove_empty(&mut self, line: usize) -> Result<(), RunError> {
		let data = self.data(line)?;
		let (kept, rows, removed_vars) = super::clean::remove_empty(data);
		let old_rows = data.rows();
		let removed_rows = old_rows - rows.len();
		if removed_rows != 0 {
			for mask in [&mut self.selected, &mut self.deleted].into_iter().flatten() {
				*mask = rows.iter().map(|&i| mask[i]).collect();
			}
			if let Some(order) = &mut self.order {
				let mut new_index = vec![None; old_rows];
				for (new, &old) in rows.iter().enumerate() {
					new_index[old] = Some(new);
				}
				*order = order.iter().filter_map(|&i| new_index[i]).collect();
			}
		}
		let keep = |name: &str| !removed_vars.contains(&name.to_ascii_lowercase());
		self.read_names.retain(|n| keep(n));
		self.hidden.retain(|n| keep(n));
		self.defined.retain(|(n, _)| keep(n));
		self.groups.retain(|_, members| {
			members.retain(|n| keep(n));
			!members.is_empty()
		});
		self.data = Some(kept);
		if removed_rows != 0 || !removed_vars.is_empty() {
			self.source_file = None;
			self.last_read = None;
		}
		self.say(format!(
			"\n  REMOVE EMPTY: {removed_rows} empty record(s) and {} empty variable(s) removed.\n",
			removed_vars.len()
		));
		Ok(())
	}

	/// CLEANAGE: read each age as years (or months), report how each was
	/// written and list the values that could not be read.
	fn cmd_clean_age(
		&mut self,
		line: usize,
		from: &str,
		to: &str,
		months: bool,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let data = self.data(line)?;
		let source = data
			.column(from)
			.ok_or_else(|| fail(format!("there is no variable called \"{from}\"")))?;
		if data.column(to).is_some() {
			return Err(fail(format!("\"{to}\" already exists: choose another name")));
		}
		self.check_record_output(line, to, "CLEANAGE")?;
		let mut counts = std::collections::BTreeMap::new();
		let mut unread: Vec<(String, usize)> = Vec::new();
		let values: Vec<Option<f64>> = (0..data.rows())
			.map(|i| {
				let text = source.data.display(i)?;
				match super::age::years(&text) {
					Some((y, form)) => {
						*counts.entry(form).or_insert(0usize) += 1;
						Some(if months { y * 12.0 } else { y })
					}
					None => {
						match unread.iter_mut().find(|(t, _)| *t == text) {
							Some((_, n)) => *n += 1,
							None => unread.push((text, 1)),
						}
						None
					}
				}
			})
			.collect();
		let mut report = String::new();
		let unit = if months { "months" } else { "years" };
		report.push_str(&format!("  {to}: age in {unit}, from {from}\n\n"));
		for (form, n) in &counts {
			report.push_str(&format!("  {:<26}{n:>7}\n", form.label()));
		}
		let missing: usize = unread.iter().map(|(_, n)| n).sum();
		report.push_str(&format!("  {:<26}{missing:>7}\n", "Could not read (missing)"));
		if !unread.is_empty() {
			unread.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
			let shown: Vec<String> = unread
				.iter()
				.take(30)
				.map(|(t, n)| if *n > 1 { format!("{t} ({n})") } else { t.clone() })
				.collect();
			let more = unread.len().saturating_sub(30);
			report.push_str(&format!(
				"\n  Not read: {}{}\n  Fix them with RECODE or ASSIGN, then run CLEANAGE again.\n",
				shown.join(", "),
				if more > 0 { format!(" and {more} more") } else { String::new() }
			));
		}
		self.say(report);
		self.set_record_output(to, ColumnData::Number(values), "NUMERIC");
		Ok(())
	}

	fn cmd_clean_names(&mut self, line: usize) -> Result<(), RunError> {
		let data = self.data(line)?;
		let reserved = self
			.globals
			.iter()
			.map(|(name, _)| name.as_str())
			.chain(self.global_kinds.iter().map(|(name, _)| name.as_str()))
			.chain(self.groups.keys().map(String::as_str));
		let names = super::clean::names(data, reserved);
		let old = data.columns.iter().map(|c| c.name.clone()).collect::<Vec<_>>();
		let mapping: std::collections::HashMap<_, _> =
			old.iter().zip(&names).map(|(a, b)| (a.to_ascii_lowercase(), b)).collect();
		let rename = |name: &mut String| {
			if let Some(new) = mapping.get(&name.to_ascii_lowercase()) {
				name.clone_from(new);
			}
		};
		for (col, name) in self.data.as_mut().unwrap().columns.iter_mut().zip(&names) {
			col.name.clone_from(name);
		}
		self.read_names.iter_mut().chain(&mut self.hidden).for_each(rename);
		self.defined.iter_mut().for_each(|(name, _)| rename(name));
		self.groups.values_mut().flatten().for_each(rename);
		let report = Dataset {
			columns: [("Old name", old), ("New name", names)]
				.into_iter()
				.map(|(name, values)| {
					Column::new(
						name,
						ColumnData::Text(
							values.into_iter().map(Some).collect(),
						),
					)
				})
				.collect(),
		};
		self.say(table_text(
			&report,
			&report.columns.iter().collect::<Vec<_>>(),
			self.display_date_order,
		));
		Ok(())
	}

	fn cmd_rename_column(&mut self, line: usize, from: &str, to: &str) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let data = self.data(line)?;
		let index = data
			.columns
			.iter()
			.position(|col| col.name.eq_ignore_ascii_case(from))
			.ok_or_else(|| fail(format!("unknown variable {from}")))?;
		if self.variable_names().iter().any(|name| name.eq_ignore_ascii_case(to))
			|| self.groups.keys().any(|name| name.eq_ignore_ascii_case(to))
		{
			return Err(fail(format!("variable {to} already exists")));
		}
		let rename = |name: &mut String| {
			if name.eq_ignore_ascii_case(from) {
				*name = to.to_string();
			}
		};
		rename(&mut self.data.as_mut().unwrap().columns[index].name);
		self.read_names.iter_mut().chain(&mut self.hidden).for_each(rename);
		self.defined.iter_mut().for_each(|(name, _)| rename(name));
		self.groups.values_mut().flatten().for_each(rename);
		Ok(())
	}

	/// Hide command (one arm of `exec`).
	fn cmd_hide(
		&mut self,
		line: usize,
		vars: &[String],
		except: &bool,
		hide: &bool,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let d = self.data(line)?;
		for v in vars {
			if d.column(v).is_none() {
				return Err(fail(format!("there is no variable called \"{v}\"")));
			}
		}
		let all: Vec<String> = d.names().iter().map(|s| s.to_string()).collect();
		let targets: Vec<String> = if *except {
			all.into_iter()
				.filter(|n| !vars.iter().any(|v| v.eq_ignore_ascii_case(n)))
				.collect()
		} else {
			vars.to_vec()
		};
		if *hide {
			for t in targets {
				if !self.hidden.iter().any(|h| h.eq_ignore_ascii_case(&t)) {
					self.hidden.push(t);
				}
			}
		} else {
			self.hidden.retain(|h| !targets.iter().any(|t| t.eq_ignore_ascii_case(h)));
		}
		self.say(format!(
			"\n  {} hidden from * lists\n",
			if self.hidden.is_empty() {
				"No variables".to_string()
			} else {
				self.hidden.join(", ")
			}
		));
		Ok(())
	}

	/// Undefine command (one arm of `exec`).
	fn cmd_undefine(&mut self, line: usize, names: &[String]) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let targets = {
			let d = self
				.data
				.as_mut()
				.ok_or_else(|| fail("no data: use READ first".into()))?;
			let made: Vec<String> = d
				.names()
				.iter()
				.filter(|n| {
					!self.read_names.iter().any(|r| r.eq_ignore_ascii_case(n))
				})
				.map(|s| s.to_string())
				.collect();
			let targets: Vec<String> = if names.iter().any(|n| n == "*") {
				made.clone()
			} else {
				names.to_vec()
			};
			for t in &targets {
				if self.read_names.iter().any(|r| r.eq_ignore_ascii_case(t)) {
					return Err(fail(format!("{t} is a field of the data, not a variable made here; use HIDE {t} to keep it out of lists")));
				}
				let is_global =
					self.globals.iter().any(|(n, _)| n.eq_ignore_ascii_case(t));
				if d.column(t).is_none()
					&& !self.defined
						.iter()
						.any(|(n, _)| n.eq_ignore_ascii_case(t))
					&& !is_global
				{
					return Err(fail(format!(
						"there is no variable called \"{t}\""
					)));
				}
			}
			d.columns.retain(|c| {
				!targets.iter().any(|t| t.eq_ignore_ascii_case(&c.name))
			});
			targets
		};
		self.defined.retain(|(n, _)| !targets.iter().any(|t| t.eq_ignore_ascii_case(n)));
		let mut removed_permanent = false;
		for t in &targets {
			self.globals.retain(|(n, _)| !n.eq_ignore_ascii_case(t));
			self.global_kinds.retain(|(n, _)| !n.eq_ignore_ascii_case(t));
			if self.permanent.iter().any(|n| n.eq_ignore_ascii_case(t)) {
				removed_permanent = true;
			}
			self.permanent.retain(|n| !n.eq_ignore_ascii_case(t));
		}
		if removed_permanent {
			self.save_permanents().map_err(fail)?;
		}
		self.say(format!(
			"\n  UNDEFINE: {}\n",
			if targets.is_empty() {
				"nothing to remove".to_string()
			} else {
				targets.join(", ")
			}
		));
		Ok(())
	}

	/// Write values into variable `name` (creating it if needed). `None`
	/// entries keep the current value.
	fn store(&mut self, name: &str, vals: Vec<Option<Val>>) -> Result<(), String> {
		let d = self.data.as_mut().expect("checked by caller");
		let existing = d.column(name).cloned();
		let declared = self
			.defined
			.iter()
			.find(|(n, _)| n.eq_ignore_ascii_case(name))
			.and_then(|(_, k)| k.clone());
		let n = d.rows();
		let current =
			|i: usize| existing.as_ref().map_or(Val::Missing, |c| value_of(&c.data, i));
		let merged: Vec<Val> = vals
			.into_iter()
			.enumerate()
			.map(|(i, v)| v.unwrap_or_else(|| current(i)))
			.collect();
		// The column's kind: as declared, else as it was, else from the values.
		let kind = match (&existing, declared.as_deref()) {
			(_, Some(k)) if kind_from_define(k).is_some() => {
				kind_from_define(k).unwrap()
			}
			(Some(c), _)
				if !matches!(c.data, ColumnData::Text(_))
					|| merged.iter().all(|v| {
						matches!(v, Val::Missing | Val::Text(_))
					}) =>
			{
				c.data.kind()
			}
			_ => merged
				.iter()
				.find(|v| !matches!(v, Val::Missing))
				.map_or(epi_data::Kind::Text, val_kind),
		};
		let data = build(kind, &merged).map_err(|e| format!("\"{name}\": {e}"))?;
		let (labels, prompt) = existing.map(|c| (c.labels, c.prompt)).unwrap_or_default();
		d.set_column(Column { name: name.to_string(), data, labels, prompt, dates: None });
		debug_assert_eq!(d.column(name).unwrap().data.len(), n);
		Ok(())
	}

	/// ASSIGN to a GLOBAL / PERMANENT variable: one value for the run, taken
	/// from the first selected record and written into every row.
	fn assign_global(&mut self, name: &str, expr: &Expr, mask: &[bool]) -> Result<(), String> {
		let mut expr = expr.clone();
		self.objects.bind(&mut expr)?;
		let (v, notes) = match self.data.as_ref() {
			Some(d) => {
				let sel = self.selection();
				let Some(i) = (0..d.rows()).find(|&i| sel[i] && mask[i]) else {
					return Ok(());
				};
				let mut notes = std::collections::BTreeSet::new();
				let v = eval_with_notes(&expr, d, i, &mut |s| {
					notes.insert(s.to_owned());
				})?;
				(v, notes)
			}
			None => {
				// No record to evaluate against: constants (and functions of
				// them) have a value; a field reference still needs READ.
				let d = Dataset { columns: Vec::new() };
				let mut notes = std::collections::BTreeSet::new();
				let v = eval_with_notes(&expr, &d, 0, &mut |s| {
					notes.insert(s.to_owned());
				})
				.map_err(|e| {
					if e.starts_with("there is no variable called") {
						"no data: use READ first".to_string()
					} else {
						e
					}
				})?;
				(v, notes)
			}
		};
		self.globals.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
		self.globals.push((name.to_string(), v));
		self.store_global(name)?;
		for message in notes {
			self.say(format!("{name}: {message}\n"));
		}
		if self.is_permanent(name) {
			self.save_permanents()?;
		}
		Ok(())
	}

	fn is_permanent(&self, name: &str) -> bool {
		self.permanent.iter().any(|n| n.eq_ignore_ascii_case(name))
	}

	fn global_kind(&self, name: &str) -> Option<String> {
		self.global_kinds
			.iter()
			.find(|(n, _)| n.eq_ignore_ascii_case(name))
			.and_then(|(_, k)| k.clone())
	}

	/// Put a global's single value into the current data as a constant column.
	fn store_global(&mut self, name: &str) -> Result<(), String> {
		let v = self
			.globals
			.iter()
			.find(|(n, _)| n.eq_ignore_ascii_case(name))
			.map(|(_, v)| v.clone())
			.unwrap_or(Val::Missing);
		let kind = self
			.global_kind(name)
			.and_then(|k| kind_from_define(&k))
			.unwrap_or_else(|| val_kind(&v));
		let Some(d) = self.data.as_mut() else {
			return Ok(());
		};
		let n = d.rows();
		let data = build(kind, &vec![v; n]).map_err(|e| format!("\"{name}\": {e}"))?;
		d.set_column(Column::new(name, data));
		Ok(())
	}

	/// Write the PERMANENT variables to their file (atomically).
	fn save_permanents(&self) -> Result<(), String> {
		let map: std::collections::BTreeMap<String, (Option<String>, Val)> = self
			.permanent
			.iter()
			.filter_map(|p| {
				let value = self
					.globals
					.iter()
					.find(|(n, _)| n.eq_ignore_ascii_case(p))?
					.1
					.clone();
				let kind = self
					.global_kinds
					.iter()
					.find(|(n, _)| n.eq_ignore_ascii_case(p))
					.and_then(|(_, k)| k.clone());
				Some((p.clone(), (kind, value)))
			})
			.collect();
		save_permanent_file(&map)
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
		Stmt::Recode { .. } => "RECODE",
		Stmt::Freq { .. } => "FREQ",
		Stmt::Tables(TablesSpec { .. }) => "TABLES",
		Stmt::Means { .. } => "MEANS",
		Stmt::Describe { .. } => "DESCRIBE",
		Stmt::Table1 { .. } => "TABLE1",
		Stmt::TTest { .. } => "TTEST",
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
		Stmt::CleanNames => "CLEANNAMES",
		Stmt::CleanAge { .. } => "CLEANAGE",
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

/// EI7's TYPEOUT HTML: effects nest in the order written, then an optional
/// `<FONT SIZE COLOR>` wraps them (the text itself is escaped here).
fn typeout_html(text: &str, style: &TypeoutStyle) -> String {
	let esc = |t: &str| t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
	let mut inner = "{0}".to_string();
	for effect in &style.effects {
		let tag = match effect.as_str() {
			"BOLD" => "B",
			"ITALIC" => "I",
			"UNDERLINE" => "U",
			_ => continue,
		};
		inner = inner.replacen("{0}", &format!("<{tag}>{{0}}</{tag}>"), 1);
	}
	if style.size.is_some() || style.color.is_some() {
		let mut font = "<FONT".to_string();
		if let Some(size) = &style.size {
			if size.parse::<i64>().is_ok() {
				font.push_str(&format!(" SIZE=\"{size}\""));
			}
		}
		if let Some(color) = &style.color {
			font.push_str(&format!(" COLOR=\"{color}\""));
		}
		font.push_str(">{0}</FONT>");
		inner = font.replacen("{0}", &inner, 1);
	}
	format!("{}{}", inner.replacen("{0}", &esc(text), 1), "<BR/>")
}

fn table_row(cols: &[&Column], i: usize, order: epi_data::DateOrder) -> Vec<String> {
	cols.iter().map(|c| c.label_in(i, order).unwrap_or_else(|| "(.)".into())).collect()
}

/// Records as a text table (LIST, SUMMARIZE): labels, (.) for missing.
fn table_text(d: &Dataset, cols: &[&Column], order: epi_data::DateOrder) -> String {
	let text: Vec<Vec<String>> = (0..d.rows()).map(|i| table_row(cols, i, order)).collect();
	let w: Vec<usize> = cols
		.iter()
		.enumerate()
		.map(|(j, c)| {
			text.iter()
				.map(|r| r[j].chars().count())
				.max()
				.unwrap_or(0)
				.max(c.name.chars().count())
		})
		.collect();
	// one line at a time, trimmed on its own (trimming the whole text per
	// row made a long LIST take minutes)
	let line = |cells: &mut dyn Iterator<Item = (&str, usize)>| {
		let mut l = String::from("  ");
		for (v, w) in cells {
			l += &format!("{v:<w$}  ");
		}
		l.truncate(l.trim_end().len());
		l.push('\n');
		l
	};
	let mut out = String::from("\n");
	out += &line(&mut cols.iter().zip(&w).map(|(c, w)| (c.name.as_str(), *w)));
	for r in &text {
		out += &line(&mut r.iter().zip(&w).map(|(v, w)| (v.as_str(), *w)));
	}
	out
}

/// DELETE PERMANENT on a plain SQLite table: removes these rowids in one
/// transaction, 500 at a time.
fn delete_rowids(file: &std::path::Path, table: &str, rowids: &[i64]) -> Result<(), String> {
	let db = Db::sqlite(file).map_err(|e| e.to_string())?;
	let actual = db
		.table(table)
		.map_err(|e| e.to_string())?
		.ok_or_else(|| "Unknown table.".to_string())?;
	let tx = db.begin().map_err(|e| e.to_string())?;
	for chunk in rowids.chunks(500) {
		let marks: Vec<String> = (1..=chunk.len()).map(|k| format!("?{k}")).collect();
		let params: Vec<DbVal> = chunk.iter().map(|r| DbVal::Int(*r)).collect();
		db.exec(
			&format!(
				"DELETE FROM {} WHERE rowid IN ({})",
				super::delete::quote(&actual),
				marks.join(", ")
			),
			&params,
		)
		.map_err(|e| e.to_string())?;
	}
	tx.commit().map_err(|e| e.to_string())?;
	Ok(())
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

fn first_values(
	data: &ColumnData,
	rows: impl Iterator<Item = usize>,
	order: epi_data::DateOrder,
) -> String {
	let values = rows
		.take(5)
		.map(|row| match data {
			// four decimals at most, as the statistics show
			ColumnData::Number(v) => {
				v[row].map_or(".".into(), |x| ((x * 1e4).round() / 1e4).to_string())
			}
			_ => data.display_in(row, order).unwrap_or_else(|| ".".into()),
		})
		.collect::<Vec<_>>()
		.join(", ");
	if !matches!(data, ColumnData::Date(_) | ColumnData::DateTime(_))
		&& values.char_indices().nth(40).is_some()
	{
		values.chars().take(39).chain(['…']).collect()
	} else {
		values
	}
}

/// GRAPH STRATAVAR: one dataset per value of `sv`, named "SV = value".
fn graph_strata(line: usize, cur: &Dataset, sv: &str) -> Result<Vec<(String, Dataset)>, RunError> {
	let fail = |message: String| RunError { line, message };
	let c = cur
		.column(sv)
		.ok_or_else(|| fail(format!("there is no variable called \"{sv}\"")))?;
	let mut values: Vec<String> = (0..cur.rows()).filter_map(|i| c.label(i)).collect();
	values.sort();
	values.dedup();
	Ok(values
		.into_iter()
		.map(|v| {
			let rows: Vec<usize> = (0..cur.rows())
				.filter(|&i| c.label(i).as_deref() == Some(v.as_str()))
				.collect();
			(format!("{} = {v}", c.name), subset(cur, &rows))
		})
		.collect())
}

/// With WEIGHTVAR: each record repeated by its weight (frequency weights).
fn weighted(d: Dataset, weight: &Option<String>) -> Result<Dataset, String> {
	match weight {
		None => Ok(d),
		Some(w) => crate::weights::expand(&d, w).map_err(|e| e.to_string()),
	}
}

/// The note shown above weighted results.
fn weight_note(rows: usize, weight: &Option<String>, counted: usize) -> Option<String> {
	weight.as_ref()
		.map(|w| format!("\n  (WEIGHTVAR={w}: {rows} rows counted as {counted} records)\n"))
}

fn subset(d: &Dataset, rows: &[usize]) -> Dataset {
	d.take_rows(rows)
}

/// (stratum label, records) for FREQ ... STRATAVAR=.
fn strata_groups(
	d: Dataset,
	strata: Option<&str>,
) -> Result<Vec<(Option<String>, Dataset)>, String> {
	let Some(sv) = strata else { return Ok(vec![(None, d)]) };
	let col = d.column(sv).ok_or_else(|| format!("there is no variable called \"{sv}\""))?;
	let t = freq(&d, sv, &FreqOptions::default()).map_err(|e| e.to_string())?;
	Ok(t.rows
		.iter()
		.map(|r| {
			let rows: Vec<usize> = (0..d.rows())
				.filter(|&i| col.label(i).as_deref() == Some(r.label.as_str()))
				.collect();
			(Some(r.label.clone()), subset(&d, &rows))
		})
		.collect())
}

fn empty_column(kind: Option<&str>, n: usize) -> ColumnData {
	match kind.and_then(kind_from_define) {
		Some(epi_data::Kind::Number) => ColumnData::Number(vec![None; n]),
		Some(epi_data::Kind::YesNo) => ColumnData::YesNo(vec![None; n]),
		Some(epi_data::Kind::Date) => ColumnData::Date(vec![None; n]),
		Some(epi_data::Kind::DateTime) => ColumnData::DateTime(vec![None; n]),
		_ => ColumnData::Text(vec![None; n]),
	}
}

/// DEFINE types (Epi Info names).
fn kind_from_define(k: &str) -> Option<epi_data::Kind> {
	use epi_data::Kind;
	match k.to_ascii_uppercase().as_str() {
		"NUMERIC" | "NUMBER" => Some(Kind::Number),
		"TEXTINPUT" | "TEXT" | "STRING" => Some(Kind::Text),
		"YN" | "BOOLEAN" | "YESNO" => Some(Kind::YesNo),
		"DATEFORMAT" | "DATE" => Some(Kind::Date),
		"DATETIMEFORMAT" | "DATETIME" | "TIMEFORMAT" => Some(Kind::DateTime),
		_ => None,
	}
}

/// A data column's kind as DISPLAY DBVARIABLES prints it.
fn column_kind(data: &ColumnData) -> &'static str {
	match data {
		ColumnData::Number(_) => "Number",
		ColumnData::Text(_) => "Text",
		ColumnData::YesNo(_) => "Yes/No",
		ColumnData::Date(_) => "Date",
		ColumnData::DateTime(_) => "Date-time",
	}
}

/// A [`epi_data::Kind`] as DISPLAY DBVARIABLES prints it.
fn kind_label(kind: epi_data::Kind) -> &'static str {
	match kind {
		epi_data::Kind::Number => "Number",
		epi_data::Kind::Text => "Text",
		epi_data::Kind::YesNo => "Yes/No",
		epi_data::Kind::Date => "Date",
		epi_data::Kind::DateTime => "Date-time",
	}
}

/// CDC's GetTableTypeName: the first four characters decide the table's type.
fn table_type(name: &str) -> &'static str {
	match name.get(..4).map(|p| p.to_ascii_lowercase()).as_deref() {
		Some("view") => "View",
		Some("code") => "Code",
		Some("meta") => "Meta",
		_ => "Data",
	}
}

fn val_kind(v: &Val) -> epi_data::Kind {
	use epi_data::Kind;
	match v {
		Val::Num(_) => Kind::Number,
		Val::Bool(_) => Kind::YesNo,
		Val::Date(_) => Kind::Date,
		Val::DateTime(_) => Kind::DateTime,
		Val::Text(_) | Val::Missing => Kind::Text,
	}
}

fn build(kind: epi_data::Kind, vals: &[Val]) -> Result<ColumnData, String> {
	use epi_data::Kind;
	let bad = |v: &Val| format!("cannot store {} in a {kind:?} variable", show(v));
	Ok(match kind {
		Kind::Number => ColumnData::Number(
			vals.iter()
				.map(|v| match v {
					Val::Missing => Ok(None),
					Val::Num(x) => Ok(Some(*x)),
					Val::Bool(b) => Ok(Some(if *b { 1.0 } else { 0.0 })),
					other => Err(bad(other)),
				})
				.collect::<Result<_, _>>()?,
		),
		Kind::YesNo => ColumnData::YesNo(
			vals.iter()
				.map(|v| match v {
					Val::Missing => Ok(None),
					Val::Bool(b) => Ok(Some(*b)),
					Val::Num(x) => Ok(Some(*x != 0.0)),
					other => Err(bad(other)),
				})
				.collect::<Result<_, _>>()?,
		),
		Kind::Date => ColumnData::Date(
			vals.iter()
				.map(|v| match v {
					Val::Missing => Ok(None),
					Val::Date(d) => Ok(Some(*d)),
					Val::DateTime(t) => Ok(Some(t.date())),
					other => Err(bad(other)),
				})
				.collect::<Result<_, _>>()?,
		),
		Kind::DateTime => ColumnData::DateTime(
			vals.iter()
				.map(|v| match v {
					Val::Missing => Ok(None),
					Val::DateTime(t) => Ok(Some(*t)),
					Val::Date(d) => Ok(DateTime::new(*d, 0, 0, 0)),
					other => Err(bad(other)),
				})
				.collect::<Result<_, _>>()?,
		),
		Kind::Text => ColumnData::Text(
			vals.iter()
				.map(|v| match v {
					Val::Missing => None,
					other => Some(show(other)),
				})
				.collect(),
		),
	})
}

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

fn value_of(c: &ColumnData, i: usize) -> Val {
	match c {
		ColumnData::Number(v) => v[i].map_or(Val::Missing, Val::Num),
		ColumnData::Text(v) => v[i].clone().map_or(Val::Missing, Val::Text),
		ColumnData::YesNo(v) => v[i].map_or(Val::Missing, Val::Bool),
		ColumnData::Date(v) => v[i].map_or(Val::Missing, Val::Date),
		ColumnData::DateTime(v) => v[i].map_or(Val::Missing, Val::DateTime),
	}
}

fn order_key(c: &ColumnData, a: usize, b: usize) -> std::cmp::Ordering {
	use std::cmp::Ordering::*;
	match (value_of(c, a), value_of(c, b)) {
		(Val::Missing, Val::Missing) => Equal,
		(Val::Missing, _) => Less,
		(_, Val::Missing) => Greater,
		(x, y) => compare(&x, &y).unwrap_or(Equal),
	}
}

/// Whether a condition holds for record `i` (a missing result counts as no).
pub fn holds(e: &Expr, d: &Dataset, i: usize) -> Result<bool, String> {
	eval(e, d, i).map(|v| truthy(&v))
}

fn truthy(v: &Val) -> bool {
	match v {
		Val::Bool(b) => *b,
		Val::Num(x) => *x != 0.0,
		_ => false,
	}
}

fn num(v: &Val) -> Option<f64> {
	match v {
		Val::Num(x) => Some(*x),
		Val::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
		_ => None,
	}
}

fn as_datetime(v: &Val) -> Option<DateTime> {
	match v {
		Val::DateTime(t) => Some(*t),
		Val::Date(d) => DateTime::new(*d, 0, 0, 0),
		// Onset >= "05/02/2026": the way the person writes dates. Check code
		// in Enter runs no program, and its dates are CDC's month first.
		Val::Text(s) => match DATE_ORDER.with(std::cell::Cell::get) {
			Some(order) => order.parse_one_time(s),
			None => DateTime::parse(s),
		},
		_ => None,
	}
}

/// Order of two non-missing values (numbers, text ignoring case, dates).
fn compare(a: &Val, b: &Val) -> Option<std::cmp::Ordering> {
	match (a, b) {
		(Val::Text(x), Val::Text(y)) => Some(x.to_lowercase().cmp(&y.to_lowercase())),
		(Val::Date(_) | Val::DateTime(_), _) | (_, Val::Date(_) | Val::DateTime(_)) => {
			Some(as_datetime(a)?.cmp(&as_datetime(b)?))
		}
		_ => num(a)?.partial_cmp(&num(b)?),
	}
}

/// The variables of a condition, and whether it asks about missing values.
fn condition_parts<'a>(e: &'a Expr, vars: &mut Vec<&'a str>) -> bool {
	match e {
		Expr::Var(name) => {
			if !vars.iter().any(|v| v.eq_ignore_ascii_case(name)) {
				vars.push(name);
			}
			false
		}
		Expr::Neg(x) | Expr::Not(x) => condition_parts(x, vars),
		Expr::Bin(_, l, r) => condition_parts(l, vars) | condition_parts(r, vars),
		Expr::Call(_, args) => {
			args.iter().fold(false, |asks, a| condition_parts(a, vars) | asks)
		}
		Expr::Missing => true,
		Expr::Num(_) | Expr::Str(_) | Expr::Yes | Expr::No => false,
	}
}

/// As in Epi Info 7, a comparison with a missing value is not true, so the
/// record goes to ELSE. Say so unless the condition asks about (.) itself.
fn missing_note(cond: &Expr, d: &Dataset, to_else: &[bool]) -> Option<String> {
	let mut vars = Vec::new();
	if condition_parts(cond, &mut vars) {
		return None;
	}
	let columns: Vec<_> = vars.iter().filter_map(|v| d.column(v)).collect();
	let mut named = vec![false; columns.len()];
	let mut records = 0;
	for i in (0..d.rows()).filter(|&i| to_else[i]) {
		let mut any = false;
		for (column, named) in columns.iter().zip(&mut named) {
			if column.data.is_missing(i) {
				(any, *named) = (true, true);
			}
		}
		records += usize::from(any);
	}
	let names: Vec<_> = columns
		.iter()
		.zip(named)
		.filter(|(_, n)| *n)
		.map(|(c, _)| c.name.as_str())
		.collect();
	let first = names.first()?;
	Some(format!(
		"  IF: {records} record(s) with missing {} went to ELSE. To leave them out, start with IF {first} = (.) THEN ...\n",
		names.join(", ")
	))
}

/// Equality; `x = (.)` asks whether x is missing.
fn equal(a: &Val, b: &Val) -> Option<bool> {
	match (a, b) {
		(Val::Missing, Val::Missing) => Some(true),
		(Val::Missing, _) | (_, Val::Missing) => Some(false),
		(Val::Bool(x), Val::Bool(y)) => Some(x == y),
		_ => compare(a, b).map(|o| o.is_eq()),
	}
}

/// A value as text, for LIKE.
fn show_text(v: &Val) -> String {
	match v {
		Val::Text(t) => t.clone(),
		Val::Num(x) if x.fract() == 0.0 && x.abs() < 1e15 => format!("{}", *x as i64),
		Val::Num(x) => format!("{x}"),
		Val::Bool(b) => if *b { "Yes" } else { "No" }.into(),
		Val::Date(d) => d.to_string(),
		Val::DateTime(d) => d.to_string(),
		Val::Missing => String::new(),
	}
}

/// `*` any letters (none too), `?` exactly one.
pub(super) fn like(text: &str, pat: &str) -> bool {
	let (t, p): (Vec<char>, Vec<char>) = (text.chars().collect(), pat.chars().collect());
	// classic two-pointer match with backtracking on the last '*'
	let (mut i, mut j, mut star, mut mark) = (0, 0, None, 0);
	while i < t.len() {
		if j < p.len() && (p[j] == '?' || p[j] == t[i]) {
			i += 1;
			j += 1;
		} else if j < p.len() && p[j] == '*' {
			star = Some(j);
			mark = i;
			j += 1;
		} else if let Some(s) = star {
			j = s + 1;
			mark += 1;
			i = mark;
		} else {
			return false;
		}
	}
	while j < p.len() && p[j] == '*' {
		j += 1;
	}
	j == p.len()
}

/// Evaluate an expression for record `i`.
pub fn eval(e: &Expr, d: &Dataset, i: usize) -> Result<Val, String> {
	eval_with_notes(e, d, i, &mut |_| {})
}

/// The first of `tries` that exists, looked for from `proj`'s folder up to
/// the top.
fn find_upwards(proj: &Path, tries: &[&str]) -> Option<PathBuf> {
	let mut dir = proj.parent();
	while let Some(d) = dir {
		let found = tries.iter().map(|t| epi_data::resolve(d, t)).find(|c| c.exists());
		if found.is_some() {
			return found;
		}
		dir = d.parent();
	}
	None
}

/// Commands that can run record by record inside an IF on a data field.
fn per_record_command(st: &Located) -> Result<(), RunError> {
	if matches!(
		st.stmt,
		Stmt::Assign { .. } | Stmt::If { .. } | Stmt::Recode { .. } | Stmt::Define { .. }
	) {
		return Ok(());
	}
	Err(RunError { line: st.line, message: format!("{} cannot run inside IF when the condition uses a data field; to work on some records, use SELECT before it (e.g. SELECT AGE > 50)", command_name(&st.stmt)) })
}

/// `e` on each row where `rows` says true (None elsewhere), with the notes
/// the evaluation made (each once).
fn eval_rows(
	e: &Expr,
	d: &Dataset,
	rows: impl Iterator<Item = bool>,
) -> Result<(Vec<Option<Val>>, std::collections::BTreeSet<String>), String> {
	let mut notes = std::collections::BTreeSet::new();
	let mut vals: Vec<Option<Val>> = vec![None; d.rows()];
	for (i, _) in rows.enumerate().filter(|(_, on)| *on) {
		let v = eval_with_notes(e, d, i, &mut |s| {
			notes.insert(s.to_owned());
		})?;
		vals[i] = Some(v);
	}
	Ok((vals, notes))
}

/// Retain missing-value explanations when a caller can show them to the user.
pub fn eval_with_notes(
	e: &Expr,
	d: &Dataset,
	i: usize,
	note: &mut dyn FnMut(&str),
) -> Result<Val, String> {
	Ok(match e {
		Expr::Num(x) => Val::Num(*x),
		Expr::Str(s) => Val::Text(s.clone()),
		Expr::Missing => Val::Missing,
		Expr::Yes => Val::Bool(true),
		Expr::No => Val::Bool(false),
		Expr::Var(name) => match d.column(name) {
			Some(c) => value_of(&c.data, i),
			// Epi Info writes these without brackets
			None if name.eq_ignore_ascii_case("SYSTEMDATE") => {
				call("SYSTEMDATE", &[], note)?
			}
			None if name.eq_ignore_ascii_case("SYSTEMTIME") => {
				call("SYSTEMTIME", &[], note)?
			}
			// the number of records in the current data (CDC Rule_RecordCount)
			None if name.eq_ignore_ascii_case("RECORDCOUNT") => {
				Val::Num(d.rows() as f64)
			}
			None => return Err(format!("there is no variable called \"{name}\"")),
		},
		Expr::Neg(x) => match eval_with_notes(x, d, i, note)? {
			Val::Missing => Val::Missing,
			v => Val::Num(
				-num(&v).ok_or_else(|| format!("cannot negate {}", show(&v)))?,
			),
		},
		Expr::Not(x) => match eval_with_notes(x, d, i, note)? {
			Val::Missing => Val::Missing,
			v => Val::Bool(!truthy(&v)),
		},
		Expr::Bin(op, l, r) => {
			let (a, b) =
				(eval_with_notes(l, d, i, note)?, eval_with_notes(r, d, i, note)?);
			binary(*op, a, b)?
		}
		Expr::Call(f, args) if f.eq_ignore_ascii_case("IIF") => {
			let [condition, yes, no] = args.as_slice() else {
				return Err("IIF takes a condition and two values".into());
			};
			let branch = if truthy(&eval_with_notes(condition, d, i, note)?) {
				yes
			} else {
				no
			};
			eval_with_notes(branch, d, i, note)?
		}
		// outside ASSIGN (which works these out in one pass): the record before
		Expr::Call(f, args) if f.eq_ignore_ascii_case("LAGVALUE") && args.len() == 1 => {
			if i == 0 {
				Val::Missing
			} else {
				eval_with_notes(&args[0], d, i - 1, note)?
			}
		}
		Expr::Call(f, args)
			if f.eq_ignore_ascii_case("GROUPROWINDEX") && args.len() == 1 =>
		{
			let here = eval_with_notes(&args[0], d, i, note)?;
			let mut k = 1.0;
			let mut j = i;
			while j > 0
				&& equal(&eval_with_notes(&args[0], d, j - 1, note)?, &here)
					== Some(true)
			{
				k += 1.0;
				j -= 1;
			}
			Val::Num(k)
		}
		Expr::Call(f, args) => {
			let vals: Vec<Val> = args
				.iter()
				.map(|a| eval_with_notes(a, d, i, note))
				.collect::<Result<_, _>>()?;
			call(f, &vals, note)?
		}
	})
}

fn binary(op: BinOp, a: Val, b: Val) -> Result<Val, String> {
	use BinOp::*;
	Ok(match op {
		Eq => Val::Bool(equal(&a, &b).unwrap_or(false)),
		Ne => Val::Bool(!equal(&a, &b).unwrap_or(false)),
		Like => match (&a, &b) {
			(Val::Missing, _) | (_, Val::Missing) => Val::Bool(false),
			_ => Val::Bool(like(
				&show_text(&a).to_lowercase(),
				&show_text(&b).to_lowercase(),
			)),
		},
		Lt | Le | Gt | Ge => {
			if matches!(a, Val::Missing) || matches!(b, Val::Missing) {
				return Ok(Val::Bool(false));
			}
			let o = compare(&a, &b).ok_or_else(|| {
				format!("cannot compare {} with {}", show(&a), show(&b))
			})?;
			Val::Bool(match op {
				Lt => o.is_lt(),
				Le => o.is_le(),
				Gt => o.is_gt(),
				_ => o.is_ge(),
			})
		}
		And => Val::Bool(truthy(&a) && truthy(&b)),
		Or => Val::Bool(truthy(&a) || truthy(&b)),
		Xor => Val::Bool(truthy(&a) != truthy(&b)),
		Concat => {
			if matches!(a, Val::Missing) && matches!(b, Val::Missing) {
				Val::Missing
			} else {
				let s = |v: &Val| {
					if matches!(v, Val::Missing) {
						String::new()
					} else {
						show(v)
					}
				};
				Val::Text(s(&a) + &s(&b))
			}
		}
		_ if matches!(a, Val::Missing) || matches!(b, Val::Missing) => Val::Missing,
		// date arithmetic: date - date = days; date ± days
		Sub if matches!(
			(&a, &b),
			(Val::Date(_) | Val::DateTime(_), Val::Date(_) | Val::DateTime(_))
		) =>
		{
			let (x, y) = (as_datetime(&a).unwrap(), as_datetime(&b).unwrap());
			Val::Num((x.seconds - y.seconds) as f64 / 86_400.0)
		}
		Add | Sub if matches!(a, Val::Date(_) | Val::DateTime(_)) && num(&b).is_some() => {
			let n = num(&b).unwrap_or_default();
			shift_days(&a, if op == Add { n } else { -n })
		}
		_ => {
			let x = num(&a).ok_or_else(|| format!("{} is not a number", show(&a)))?;
			let y = num(&b).ok_or_else(|| format!("{} is not a number", show(&b)))?;
			let v = match op {
				Add => x + y,
				Sub => x - y,
				Mul => x * y,
				Div => x / y,
				Pow => x.powf(y),
				Mod => x % y,
				_ => unreachable!(),
			};
			if v.is_finite() {
				Val::Num(v)
			} else {
				Val::Missing
			}
		}
	})
}

/// A date (or date-time) `days` later. Missing outside the years 1 to 9999,
/// the dates Epi Info 7 can hold: a phone number added by mistake must not
/// become a date.
fn shift_days(from: &Val, days: f64) -> Val {
	let moved = match from {
		Val::Date(d) => Val::Date(Date { days: (f64::from(d.days) + days.round()) as i32 }),
		Val::DateTime(t) => Val::DateTime(DateTime {
			seconds: (t.seconds as f64 + (days * 86_400.0).round()) as i64,
		}),
		_ => return Val::Missing,
	};
	let year = as_datetime(&moved).map(|t| t.date().ymd().0);
	if year.is_some_and(|y| (1..=9999).contains(&y)) { moved } else { Val::Missing }
}

/// An Epi Info function call: its name and values, for checks and messages.
struct Call<'a> {
	f: &'a str,
	a: &'a [Val],
}

impl Call<'_> {
	/// The call must have exactly `n` values.
	fn argc(&self, n: usize) -> Result<(), String> {
		if self.a.len() == n {
			Ok(())
		} else {
			Err(format!(
				"{}() takes {n} value{}",
				self.f,
				if n == 1 { "" } else { "s" }
			))
		}
	}

	fn num(&self, v: &Val) -> Result<f64, String> {
		num(v).ok_or_else(|| format!("{}(): {} is not a number", self.f, show(v)))
	}

	fn date(&self, v: &Val) -> Result<DateTime, String> {
		as_datetime(v).ok_or_else(|| format!("{}(): {} is not a date", self.f, show(v)))
	}
}

/// Epi Info functions. Each group answers `None` for names it does not know.
fn call(f: &str, a: &[Val], note: &mut dyn FnMut(&str)) -> Result<Val, String> {
	if a.iter().any(|v| matches!(v, Val::Missing)) && f != "SYSTEMDATE" && f != "SYSTEMTIME" {
		return Ok(Val::Missing);
	}
	let c = Call { f, a };
	if let Some(v) = call_stats(&c, note)? {
		return Ok(v);
	}
	let groups: [CallGroup; 4] = [call_math, call_text, call_date, call_system];
	for group in groups {
		if let Some(v) = group(&c)? {
			if f == "TXTTODATE" && matches!(v, Val::Missing) {
				let written = show_text(&a[0]);
				if !written.trim().is_empty() {
					note(&format!("\"{written}\" is not a real date, so it is missing."));
				}
			}
			return Ok(v);
		}
	}
	Err(format!("{f}() is not a function this version knows"))
}

/// Statistics: z-scores, probabilities, random numbers.
fn call_stats(c: &Call, note: &mut dyn FnMut(&str)) -> Result<Option<Val>, String> {
	let (f, a) = (c.f, c.a);
	Ok(Some(match c.f {
		"ZSCORE" => {
			c.argc(5)?;
			use epi_stats::anthstat::{enter, Missing, Sex};
			let number = |v: &Val| match v {
				Val::Text(t) => t.trim().parse::<f64>().ok(),
				_ => num(v),
			};
			let (Some(x), Some(key)) = (number(&a[2]), number(&a[3])) else {
				note("ZSCORE needs numeric measurements.");
				return Ok(Some(Val::Missing));
			};
			let sex = match number(&a[4]) {
				Some(1.) => Sex::Boy,
				Some(2.) => Sex::Girl,
				_ => {
					note("ZSCORE needs sex code 1 or 2.");
					return Ok(Some(Val::Missing));
				}
			};
			let reference = show_text(&a[0]);
			let metric = show_text(&a[1]);
			match enter::score(&reference, &metric, x, key, sex)? {
				Some(z) => Val::Num(z),
				None => {
					if ["WHO 2007", "WHO GROWTH REFERENCE"]
						.iter()
						.any(|r| reference.trim().eq_ignore_ascii_case(r))
						&& (0.0..61.).contains(&key)
					{
						note(Missing::UseWho2006.message());
					} else {
						note(&format!("No applicable {reference} row for {metric}. Check the indicator, units and reference range."));
					}
					Val::Missing
				}
			}
		}
		"PFROMZ" => {
			c.argc(1)?;
			let z = match &a[0] {
				Val::Text(t) => t.trim().parse().ok(),
				v => num(v),
			};
			z.and_then(epi_stats::anthstat::enter::percentile)
				.map_or(Val::Missing, Val::Num)
		}
		"RND" => {
			// CDC Rule_Rnd: Random.Next(max) or Next(min, max) — a whole number, max excluded
			if !(1..=2).contains(&a.len()) {
				return Err(
					"RND takes a maximum, or a minimum and a maximum".into()
				);
			}
			let (lo, hi) = if a.len() == 2 {
				(c.num(&a[0])?.trunc(), c.num(&a[1])?.trunc())
			} else {
				(0.0, c.num(&a[0])?.trunc())
			};
			if hi <= lo {
				Val::Num(lo)
			} else {
				Val::Num(lo + (random_unit() * (hi - lo)).floor())
			}
		}
		"POISSONLCL" | "POISSONUCL" => {
			// CDC Rule_POISSON?CL_Func: exact limits from chi-square (CDC bisects its own approximation)
			c.argc(1)?;
			poisson_limit(c.num(&a[0])?, f == "POISSONUCL")
				.map_or(Val::Missing, Val::Num)
		}
		_ => return Ok(None),
	}))
}

/// Arithmetic and rounding.
fn call_math(c: &Call) -> Result<Option<Val>, String> {
	let (f, a) = (c.f, c.a);
	Ok(Some(match c.f {
		"COS" | "SIN" | "TAN" => {
			c.argc(1)?;
			let x = c.num(&a[0])?;
			Val::Num(match f {
				"COS" => x.cos(),
				"SIN" => x.sin(),
				_ => x.tan(),
			})
		}
		"STEP" => {
			// CDC Rule_Step: 0 if the first is below the second, else 1
			c.argc(2)?;
			Val::Num(if c.num(&a[0])? < c.num(&a[1])? { 0.0 } else { 1.0 })
		}
		"ROUND" => {
			// CDC Rule_Round: Math.Round(x, digits, MidpointRounding.AwayFromZero)
			if !(1..=2).contains(&a.len()) {
				return Err(
					"ROUND takes a number and an optional number of decimals"
						.into(),
				);
			}
			let x = c.num(&a[0])?;
			match a.get(1).map(|v| c.num(v)).transpose()? {
				Some(d) if d >= 1.0 => {
					// as .NET: scale by 10^digits, round half away from zero, scale back
					let p = 10f64.powi(d.min(15.0) as i32);
					Val::Num((x * p).round() / p)
				}
				_ => Val::Num(x.round()),
			}
		}
		"TRUNC" => {
			c.argc(1)?;
			Val::Num(c.num(&a[0])?.trunc())
		}
		"ABS" => {
			c.argc(1)?;
			Val::Num(c.num(&a[0])?.abs())
		}
		"EXP" => {
			c.argc(1)?;
			Val::Num(c.num(&a[0])?.exp())
		}
		"LN" | "LOG" | "SQRT" => {
			c.argc(1)?;
			let x = c.num(&a[0])?;
			let v = match f {
				"LN" => x.ln(),
				"LOG" => x.log10(),
				_ => x.sqrt(),
			};
			if v.is_finite() {
				Val::Num(v)
			} else {
				Val::Missing
			}
		}
		_ => return Ok(None),
	}))
}

/// Text functions.
fn call_text(c: &Call) -> Result<Option<Val>, String> {
	let a = c.a;
	Ok(Some(match c.f {
		"FORMAT" => {
			// CDC: Microsoft.VisualBasic.Strings.Format; one value = as text
			if !(1..=2).contains(&a.len()) {
				return Err("FORMAT takes a value and an optional format".into());
			}
			match a.get(1) {
				None => Val::Text(show(&a[0])),
				Some(spec) => Val::Text(
					vb_format(&a[0], &show_text(spec)).ok_or_else(|| {
						format!("FORMAT: \"{}\" is not a format this version knows", show_text(spec))
					})?,
				),
			}
		}
		"FINDTEXT" => {
			// CDC Rule_FindText: 1-based position of the first text in the second, ignoring case; 0 if absent
			c.argc(2)?;
			let (sought, text) =
				(show(&a[0]).to_lowercase(), show(&a[1]).to_lowercase());
			Val::Num(
				text.find(&sought)
					.map_or(0.0, |b| text[..b].chars().count() as f64 + 1.0),
			)
		}
		"STRLEN" => {
			c.argc(1)?;
			Val::Num(show(&a[0]).chars().count() as f64)
		}
		"LINEBREAK" => {
			c.argc(0)?;
			Val::Text("\n".into())
		}
		"UPPERCASE" => {
			c.argc(1)?;
			Val::Text(show(&a[0]).to_uppercase())
		}
		"LOWERCASE" => {
			c.argc(1)?;
			Val::Text(show(&a[0]).to_lowercase())
		}
		"SUBSTRING" => {
			c.argc(3)?;
			let s: Vec<char> = show(&a[0]).chars().collect();
			let start = (c.num(&a[1])? as usize).max(1) - 1;
			let len = c.num(&a[2])?.max(0.0) as usize;
			Val::Text(s.iter().skip(start).take(len).collect())
		}
		"TXTTONUM" => {
			c.argc(1)?;
			show(&a[0]).trim().parse::<f64>().map_or(Val::Missing, Val::Num)
		}
		_ => return Ok(None),
	}))
}

fn ordered_date(order: DateOrder, text: &str) -> Option<Date> {
	// The form reader also accepts a leading year in DMY and MDY mode.
	let first = text.trim().split(['/', '-', '.']).next()?;
	if (first.len() == 4) != (order == DateOrder::YearMonthDay) {
		return None;
	}
	order.read(text)
}

fn weekday_index(date: Date) -> i32 {
	// 1970-01-01 was a Thursday.
	(date.days.rem_euclid(7) + 4) % 7
}

fn quarter(month: u32) -> u32 {
	(month - 1) / 3 + 1
}

fn floor_date(date: Date, unit: &str, first: f64) -> Option<Date> {
	let (year, month, _) = date.ymd();
	match unit.to_ascii_lowercase().as_str() {
		"week" if (1.0..=7.0).contains(&first) && first.fract() == 0.0 => {
			let offset = (weekday_index(date) + 1 - first as i32).rem_euclid(7);
			Some(Date { days: date.days.checked_sub(offset)? })
		}
		"month" => Date::from_ymd(year, month, 1),
		"quarter" => Date::from_ymd(year, (quarter(month) - 1) * 3 + 1, 1),
		"year" => Date::from_ymd(year, 1, 1),
		_ => None,
	}
}

fn call_calendar(c: &Call) -> Result<Option<Val>, String> {
	let (f, a) = (c.f, c.a);
	if let Some(order) = DateOrder::from_name(&f.to_ascii_lowercase()) {
		c.argc(1)?;
		// a column READ already took as dates
		if let Val::Date(_) = a[0] {
			return Ok(Some(a[0].clone()));
		}
		if let Val::DateTime(t) = a[0] {
			return Ok(Some(Val::Date(t.date())));
		}
		return Ok(Some(
			ordered_date(order, &show_text(&a[0])).map_or(Val::Missing, Val::Date)
		));
	}
	match f {
		"FLOORDATE" if !(2..=3).contains(&a.len()) => {
			return Err("FLOORDATE takes a date, a unit and an optional first weekday (1–7).".into());
		}
		"FLOORDATE" => {}
		"ADDMONTHS" => c.argc(2)?,
		"WEEKDAY" | "QUARTER" => c.argc(1)?,
		_ => return Ok(None),
	}
	let Some(time) = as_datetime(&a[0]) else { return Ok(Some(Val::Missing)) };
	let date = time.date();
	Ok(Some(match f {
		"FLOORDATE" => {
			let first = a.get(2).map_or(Some(1.0), num);
			first.and_then(|first| floor_date(date, &show_text(&a[1]), first))
				.map_or(Val::Missing, Val::Date)
		}
		"ADDMONTHS" => num(&a[1])
			.filter(|n| {
				n.fract() == 0.0
					&& (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(n)
			})
			.and_then(|n| date.add_months(n as i32))
			.map_or(Val::Missing, Val::Date),
		"WEEKDAY" => Val::Num(f64::from(weekday_index(date) + 1)),
		_ => Val::Num(f64::from(quarter(date.ymd().1))),
	}))
}

fn excel_serial_date(serial: f64) -> Option<Date> {
	let day = serial.floor();
	// Excel assigns serial 60 to a day that never existed.
	if day == 60.0 {
		return None;
	}
	// The Unix epoch is serial 25,569 after Excel inserts the extra day.
	let epoch = if day < 61.0 { 25_568.0 } else { 25_569.0 };
	let days = day - epoch;
	(f64::from(i32::MIN)..=f64::from(i32::MAX))
		.contains(&days)
		.then_some(Date { days: days as i32 })
}

thread_local! {
	/// How the person writes dates (Display setting), for TXTTODATE's
	/// 1/12/2024: set when a program runs.
	static DATE_ORDER: std::cell::Cell<Option<epi_data::DateOrder>> =
		const { std::cell::Cell::new(None) };
}

/// Dates made from text or numbers: EXCELDATE, TXTTODATE, NUMTOTIME, NUMTODATE,
/// EPIWEEK and EPIYEARWEEK.
fn call_date_convert(c: &Call) -> Result<Option<Val>, String> {
	let (f, a) = (c.f, c.a);
	Ok(Some(match c.f {
		"EXCELDATE" => {
			c.argc(1)?;
			num(&a[0]).and_then(excel_serial_date).map_or(Val::Missing, Val::Date)
		}
		"TXTTODATE" => {
			// CDC Rule_TxtToDate: DateTime.TryParse, else the text unchanged
			c.argc(1)?;
			let t = show(&a[0]);
			// 1/12/2024 the way the person writes dates (.NET reads it by
			// the computer's culture); US order falls through to parse below
			let order = DATE_ORDER.with(std::cell::Cell::get).unwrap_or_default();
			let date_part = t.trim().split([' ', 'T']).next().unwrap_or_default();
			if date_part.contains('/') && order == epi_data::DateOrder::DayMonthYear {
				// 25/12/2024 or 1/12/2024 day first; 12/25/2024 (no 25th
				// month) still reads, the only way it can
				if let Some(d) = order.read(date_part) {
					return Ok(Some(Val::Date(d)));
				}
			}
			let ymd_slash = || {
				let mut it = t.trim().split('/');
				let (y, m, d) = (it.next()?, it.next()?, it.next()?);
				(y.len() == 4 && it.next().is_none()).then_some(())?;
				Date::from_ymd(y.parse().ok()?, m.parse().ok()?, d.parse().ok()?)
			};
			match (DateTime::parse(&t), ymd_slash()) {
				(Some(x), _) if x.time() == (0, 0, 0) => Val::Date(x.date()),
				(Some(x), _) => Val::DateTime(x),
				(None, Some(d)) => Val::Date(d),
				_ => Val::Missing,
			}
		}
		"NUMTOTIME" => {
			// CDC Rule_NumToTime: a time of day (here on the first day, shown as a time)
			c.argc(3)?;
			let (h, m, s) = (c.num(&a[0])?, c.num(&a[1])?, c.num(&a[2])?);
			if [h, m, s].iter().any(|x| x.fract() != 0.0 || *x < 0.0) {
				Val::Missing
			} else {
				DateTime::new(Date { days: 0 }, h as u32, m as u32, s as u32)
					.map_or(Val::Missing, |t| {
						Val::Text(format!(
							"{:02}:{:02}:{:02}",
							t.time().0,
							t.time().1,
							t.time().2
						))
					})
			}
		}
		"NUMTODATE" => {
			c.argc(3)?;
			Date::from_ymd(
				c.num(&a[0])? as i32,
				c.num(&a[1])? as u32,
				c.num(&a[2])? as u32,
			)
			.map_or(Val::Missing, Val::Date)
		}
		"EPIWEEK" | "EPIYEARWEEK" => {
			if !(1..=2).contains(&a.len()) {
				return Err(format!(
					"{f} takes a date and an optional first weekday (1–7)."
				));
			}
			let date = c.date(&a[0])?.date();
			let first = match a.get(1).map(|v| c.num(v)).transpose()? {
				Some(day) if (1.0..=7.).contains(&day) && day.fract() == 0. => day as i32 - 1,
				None => 0,
				_ => {
					return Err("The first weekday must be 1 (Sunday) through 7 (Saturday).".into())
				}
			};
			// The fourth day of a week determines its epidemiological year.
			let start = date.days - (weekday_index(date) - first).rem_euclid(7);
			let year = Date { days: start + 3 }.ymd().0;
			let jan4 = Date::from_ymd(year, 1, 4).unwrap().days;
			let week = 1 + (start - (jan4 - (jan4 + 4 - first).rem_euclid(7))) / 7;
			if f == "EPIWEEK" {
				Val::Num(week.into())
			} else {
				Val::Text(format!("{year}:{week:02}"))
			}
		}
		_ => return call_calendar(c),
	}))
}

/// Dates and times (made from text or numbers: [`call_date_convert`]).
fn call_date(c: &Call) -> Result<Option<Val>, String> {
	let (f, a) = (c.f, c.a);
	Ok(Some(match c.f {
		"HOUR" | "MINUTE" | "SECOND" => {
			c.argc(1)?;
			let (h, m, s) = c.date(&a[0])?.time();
			Val::Num(match f {
				"HOUR" => h,
				"MINUTE" => m,
				_ => s,
			} as f64)
		}
		"HOURS" | "MINUTES" | "SECONDS" | "DAYS" => {
			c.argc(2)?;
			let s = (c.date(&a[1])?.seconds - c.date(&a[0])?.seconds) as f64;
			Val::Num(match f {
				"HOURS" => s / 3600.0,
				"MINUTES" => s / 60.0,
				"SECONDS" => s,
				_ => (s / 86_400.0).floor(),
			})
		}
		"MONTHS" | "YEARS" => {
			c.argc(2)?;
			let (from, to) = (c.date(&a[0])?, c.date(&a[1])?);
			let ((y1, m1, d1), (y2, m2, d2)) = (from.date().ymd(), to.date().ymd());
			let mut months = (y2 - y1) * 12 + m2 as i32 - m1 as i32;
			if d2 < d1 {
				months -= 1; // completed months only
			}
			Val::Num(if f == "MONTHS" {
				months as f64
			} else {
				(months.div_euclid(12)) as f64
			})
		}
		"YEAR" | "MONTH" | "DAY" => {
			c.argc(1)?;
			let (y, m, d) = c.date(&a[0])?.date().ymd();
			Val::Num(match f {
				"YEAR" => y as f64,
				"MONTH" => m as f64,
				_ => d as f64,
			})
		}
		"SYSTEMDATE" => Val::Date(DateTime::local_now().date()),
		"SYSTEMTIME" => Val::DateTime(DateTime::local_now()),
		_ => return call_date_convert(c),
	}))
}

/// Files, the user and the computer.
fn call_system(c: &Call) -> Result<Option<Val>, String> {
	let a = c.a;
	Ok(Some(match c.f {
		"EXISTS" => {
			c.argc(1)?;
			Val::Bool(std::path::Path::new(&show(&a[0])).is_file())
		}
		"FILEDATE" => {
			c.argc(1)?;
			std::fs::metadata(show(&a[0]))
				.and_then(|m| m.modified())
				.map_or(Val::Missing, |t| Val::DateTime(DateTime::local(t)))
		}
		"CURRENTUSER" => {
			c.argc(0)?;
			Val::Text(
				std::env::var("USERNAME")
					.or_else(|_| std::env::var("USER"))
					.unwrap_or_default(),
			)
		}
		"ENVIRON" => {
			c.argc(1)?;
			std::env::var(show(&a[0])).map_or(Val::Missing, Val::Text)
		}
		"NEWGUID" => {
			c.argc(0)?;
			Val::Text(epi_data::project::new_guid())
		}
		_ => return Ok(None),
	}))
}

/// LAGVALUE(var) and GROUPROWINDEX(var) inside an ASSIGN: CDC evaluates them
/// against the previous record ASSIGN processed (PreceedingDataRow). Each call
/// with a variable argument becomes a column worked out in one pass over
/// `rows`; the expression is rewritten to read it. `None` when the expression
/// has neither function.
fn previous_row_columns(
	expr: &mut Expr,
	d: &Dataset,
	rows: &[usize],
) -> Result<Option<Dataset>, String> {
	fn walk(e: &mut Expr, found: &mut Vec<(String, String)>) {
		match e {
			Expr::Call(f, args)
				if (f.eq_ignore_ascii_case("LAGVALUE")
					|| f.eq_ignore_ascii_case("GROUPROWINDEX"))
					&& args.len() == 1 =>
			{
				if let Expr::Var(v) = &args[0] {
					let col = format!(
						"\u{1}{}\u{1}{}",
						f.to_ascii_uppercase(),
						v.to_ascii_uppercase()
					);
					found.push((f.to_ascii_uppercase(), v.clone()));
					*e = Expr::Var(col);
				}
			}
			Expr::Call(_, args) => args.iter_mut().for_each(|a| walk(a, found)),
			Expr::Neg(x) | Expr::Not(x) => walk(x, found),
			Expr::Bin(_, a, b) => {
				walk(a, found);
				walk(b, found);
			}
			_ => {}
		}
	}
	let mut found = Vec::new();
	walk(expr, &mut found);
	if found.is_empty() {
		return Ok(None);
	}
	let mut out = d.clone();
	for (f, v) in found {
		let col = d
			.column(&v)
			.ok_or_else(|| format!("there is no variable called \"{v}\""))?;
		let name = format!("\u{1}{f}\u{1}{}", v.to_ascii_uppercase());
		if out.column(&name).is_some() {
			continue;
		}
		let mut values: Vec<Option<Val>> = vec![None; d.rows()];
		let mut prev: Option<usize> = None;
		for &i in rows {
			let here = value_of(&col.data, i);
			values[i] = Some(match (f.as_str(), prev) {
				("LAGVALUE", Some(p)) => value_of(&col.data, p),
				("LAGVALUE", None) => Val::Missing,
				// same value as the previous record: one more in the run; else 1
				(_, Some(p))
					if equal(&value_of(&col.data, p), &here) == Some(true) =>
				{
					match &values[p] {
						Some(Val::Num(k)) => Val::Num(k + 1.0),
						_ => Val::Num(1.0),
					}
				}
				_ => Val::Num(1.0),
			});
			prev = Some(i);
		}
		let data = build(
			val_kind_of(&values),
			&values.into_iter().map(|v| v.unwrap_or(Val::Missing)).collect::<Vec<_>>(),
		)?;
		out.columns.push(Column::new(name, data));
	}
	Ok(Some(out))
}

/// The column kind for a set of computed values (the first non-missing one).
fn val_kind_of(values: &[Option<Val>]) -> epi_data::Kind {
	values.iter()
		.flatten()
		.find(|v| !matches!(v, Val::Missing))
		.map_or(epi_data::Kind::Number, val_kind)
}

/// Exact 95% Poisson limit for a count (POISSONLCL/POISSONUCL): the
/// chi-square quantile over 2, as R's poisson.test.
fn poisson_limit(x: f64, upper: bool) -> Option<f64> {
	if x < 0.0 || x.fract() != 0.0 {
		return None;
	}
	if !upper && x == 0.0 {
		return Some(0.0);
	}
	let (df, target) = if upper { (2.0 * (x + 1.0), 0.025) } else { (2.0 * x, 0.975) };
	// chi2_sf falls as the limit grows: bisect for sf(limit) = target
	let (mut lo, mut hi) = (0.0_f64, df.max(1.0) * 4.0 + 50.0);
	for _ in 0..200 {
		let mid = (lo + hi) / 2.0;
		if epi_stats::dist::chi2_sf(mid, df) > target {
			lo = mid
		} else {
			hi = mid
		}
	}
	Some((lo + hi) / 4.0)
}

/// A number in [0, 1) for RND (no seed to set; different on every call).
fn random_unit() -> f64 {
	use std::hash::{BuildHasher, Hasher};
	use std::sync::atomic::{AtomicU64, Ordering};
	static COUNTER: AtomicU64 = AtomicU64::new(0);
	let mut h = std::collections::hash_map::RandomState::new().build_hasher();
	h.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
	h.write_u128(
		std::time::SystemTime::now()
			.duration_since(std::time::UNIX_EPOCH)
			.map_or(0, |d| d.as_nanos()),
	);
	(h.finish() >> 11) as f64 / (1u64 << 53) as f64
}

/// `x` with `decimals` places, rounded half away from zero (as ROUND and
/// Visual Basic do, not the binary 3.5649...).
fn vb_fixed(x: f64, decimals: usize) -> String {
	let p = 10f64.powi(decimals as i32);
	format!("{:.*}", decimals, (x * p).round() / p)
}

/// `x` with thousands separators and `decimals` places.
fn vb_group(x: f64, decimals: usize) -> String {
	let s = vb_fixed(x.abs(), decimals);
	let (int, frac) = s.split_once('.').map_or((s.as_str(), ""), |(a, b)| (a, b));
	let mut out = String::new();
	for (k, ch) in int.chars().enumerate() {
		if k > 0 && (int.len() - k) % 3 == 0 {
			out.push(',');
		}
		out.push(ch);
	}
	let sign =
		if x < 0.0 && s.chars().any(|c| c.is_ascii_digit() && c != '0') { "-" } else { "" };
	if frac.is_empty() {
		format!("{sign}{out}")
	} else {
		format!("{sign}{out}.{frac}")
	}
}

/// A date-time pattern such as "dd/MM/yyyy HH:mm" applied to `dt`;
/// `None` for no date or a letter the pattern language lacks.
fn vb_date_pat(dt: Option<DateTime>, p: &str, named: bool) -> Option<String> {
	let t = dt?;
	let (y, mo, d) = t.date().ymd();
	let (h, mi, s) = t.time();
	const MONTHS: [&str; 12] = [
		"January",
		"February",
		"March",
		"April",
		"May",
		"June",
		"July",
		"August",
		"September",
		"October",
		"November",
		"December",
	];
	const WEEKDAYS: [&str; 7] =
		["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
	let weekday = WEEKDAYS[weekday_index(t.date()) as usize];
	let mut after_hour = false;
	let mut out = String::new();
	let chars: Vec<char> = p.chars().collect();
	let mut i = 0;
	while i < chars.len() {
		let c = chars[i];
		let run = chars[i..].iter().take_while(|x| **x == c).count();
		let piece = match (c, run) {
			('y', 4..) => format!("{y:04}"),
			('y', _) => format!("{:02}", y.rem_euclid(100)),
			('m' | 'M', 4..) => MONTHS[mo as usize - 1].to_string(),
			('m' | 'M', 3) => MONTHS[mo as usize - 1][..3].to_string(),
			('m', 2) if after_hour => format!("{mi:02}"),
			('m', 1) if after_hour => mi.to_string(),
			('m' | 'M', 2) => format!("{mo:02}"),
			('m' | 'M', _) => mo.to_string(),
			('d', 4) => weekday.to_string(),
			('d', 3) => weekday[..3].to_string(),
			('d', 2) => format!("{d:02}"),
			('d', 1) => d.to_string(),
			('H' | 'h', _) => {
				let hour = if named && c == 'h' { (h + 11) % 12 + 1 } else { h };
				if run == 2 {
					format!("{hour:02}")
				} else {
					hour.to_string()
				}
			}
			('n', 2) => format!("{mi:02}"),
			('n', _) => mi.to_string(),
			('s', 2) => format!("{s:02}"),
			('s', _) => s.to_string(),
			(other, r) if !other.is_ascii_alphabetic() => {
				std::iter::repeat_n(other, r).collect()
			}
			_ => return None,
		};
		if c.is_ascii_alphabetic() {
			// VB also reads m and mm after an hour as minutes.
			after_hour = matches!(c, 'h' | 'H');
		}
		out.push_str(&piece);
		i += run;
	}
	Some(out)
}

/// FORMAT as Visual Basic's Strings.Format (what CDC calls): the named
/// formats of the user guide, and simple patterns such as "0.00", "#,##0",
/// "0%", "yyyy-MM-dd" or "dd/MM/yyyy HH:mm". `None` for anything else.
fn vb_format(v: &Val, spec: &str) -> Option<String> {
	let num = num(v);
	let fixed = vb_fixed;
	let group = vb_group;
	let dt = as_datetime(v);
	let date_pat = |p: &str| vb_date_pat(dt, p, true);
	let s = spec.trim();
	Some(match s.to_ascii_lowercase().as_str() {
		"general number" => show(&Val::Num(num?)),
		"currency" => group(num?, 2),
		"fixed" => fixed(num?, 2),
		"standard" => group(num?, 2),
		"percent" => format!("{}%", fixed(num? * 100.0, 2)),
		"scientific" => {
			let x = num?;
			let e = if x == 0.0 { 0 } else { x.abs().log10().floor() as i32 };
			format!(
				"{:.2}E{}{:02}",
				x / 10f64.powi(e),
				if e < 0 { "-" } else { "+" },
				e.abs()
			)
		}
		"yes/no" => {
			if num? != 0.0 {
				"Yes".into()
			} else {
				"No".into()
			}
		}
		"true/false" => {
			if num? != 0.0 {
				"True".into()
			} else {
				"False".into()
			}
		}
		"on/off" => {
			if num? != 0.0 {
				"On".into()
			} else {
				"Off".into()
			}
		}
		"general date" => {
			let t = dt?;
			if t.time() == (0, 0, 0) {
				date_pat("M/d/yyyy")?
			} else {
				date_pat("M/d/yyyy h:mm:ss")?
					+ if t.time().0 < 12 { " AM" } else { " PM" }
			}
		}
		"long date" => date_pat("MMMM d, yyyy")?,
		"medium date" => date_pat("dd-MMM-yy")?,
		"short date" => date_pat("M/d/yyyy")?,
		"long time" | "medium time" => {
			let t = dt?;
			date_pat("h:mm:ss")? + if t.time().0 < 12 { " AM" } else { " PM" }
		}
		"short time" => date_pat("HH:mm")?,
		_ if s.chars().all(|c| "0#,.%".contains(c)) && s.contains(['0', '#']) => {
			let x = num? * if s.ends_with('%') { 100.0 } else { 1.0 };
			let body = s.trim_end_matches('%');
			let decimals = body.split_once('.').map_or(0, |(_, f)| {
				f.chars().filter(|c| *c == '0' || *c == '#').count()
			});
			let mut t = if body.contains(',') {
				group(x, decimals)
			} else {
				fixed(x, decimals)
			};
			if s.ends_with('%') {
				t.push('%');
			}
			t
		}
		_ if dt.is_some() && s.chars().any(|c| "yMdHhmns".contains(c)) => {
			vb_date_pat(dt, s, false)?
		}
		_ => return None,
	})
}

/// The text under an area map: areas with data, records left out, unmatched keys,
/// then one line per area with its value.
fn cluster_date(data: &ColumnData, row: usize) -> Option<Date> {
	match data {
		ColumnData::Date(values) => values[row],
		ColumnData::DateTime(values) => values[row].map(|value| value.date()),
		ColumnData::Text(values) => values[row].as_deref().and_then(Date::parse),
		_ => None,
	}
}

fn area_summary(title: &str, sum: &crate::map::MapSummary, key: &str) -> String {
	let mut t =
		format!("\n  {}\n  {} of {} areas have data", title, sum.values.len(), sum.areas);
	if sum.missing > 0 {
		t.push_str(&format!(
			"; {} records with a missing key or value left out",
			sum.missing
		));
	}
	t.push('\n');
	if let Some([matched, unmatched, ambiguous]) = sum.country_counts {
		t.push_str(&format!("  Country records: {matched} matched, {unmatched} unmatched, {ambiguous} ambiguous\n"));
	}
	if !sum.unmatched.is_empty() {
		let shown: Vec<&str> = sum.unmatched.iter().take(10).map(String::as_str).collect();
		t.push_str(&format!(
			"  {} {} match no area: {}{}\n",
			sum.unmatched.len(),
			key,
			shown.join(", "),
			if sum.unmatched.len() > 10 { ", …" } else { "" }
		));
	}
	let w = sum.values.iter().map(|v| v.0.chars().count()).max().unwrap_or(4).max(4);
	for (name, v) in &sum.values {
		t.push_str(&format!(
			"  {name:<w$}  {:>12}\n",
			report::num(*v).trim_end_matches('0').trim_end_matches('.')
		));
	}
	t
}

fn point_summary(chart: &epi_graph::Chart, missing: usize, cluster: bool) -> String {
	let (n, k) = match &chart.kind {
		epi_graph::Kind::Map(m) => {
			(m.points.iter().map(|q| q.count).sum::<usize>(), m.points.len())
		}
		_ => (0, 0),
	};
	let note = if missing > 0 {
		format!(" ({} without a location left out)", missing)
	} else {
		String::new()
	};
	let groups = if cluster { format!(", in {k} clusters") } else { String::new() };
	format!("\n  {}\n  {n} records mapped{groups}{note}\n", chart.title)
}

fn facility_buffer_table(km: f64, values: &[(String, f64)]) -> String {
	let width = values.iter().map(|(name, _)| name.chars().count()).max().unwrap_or(0).max(8);
	let mut text = format!("  {:<width$} | Records within {km} km\n", "Facility");
	for (name, count) in values {
		text.push_str(&format!("  {name:<width$} | {count:.0}\n"));
	}
	text.push_str("  A record within range of two facilities counts in both rows.\n");
	text
}

#[cfg(test)]
mod like_tests {
	use super::*;

	#[test]
	fn like_matches_as_epi_info() {
		assert!(like("hepatitis a", "hep*"));
		assert!(like("hep", "hep*"));
		assert!(!like("chep", "hep*"));
		assert!(like("chronic heart failure", "*heart*"));
		assert!(like("a1", "a?"));
		assert!(!like("a12", "a?"));
		assert!(like("abcbc", "*bc"));
		let d = Dataset {
			columns: vec![epi_data::Column::new(
				"Disease",
				epi_data::ColumnData::Text(vec![Some("Hepatitis B".to_string())]),
			)],
		};
		let e = crate::program::parse_expr("Disease LIKE \"HEP*\"").unwrap();
		assert_eq!(eval(&e, &d, 0), Ok(Val::Bool(true)));
		let e = crate::program::parse_expr("NOT Disease LIKE \"MEAS*\"").unwrap();
		assert_eq!(eval(&e, &d, 0), Ok(Val::Bool(true)));
	}
}
