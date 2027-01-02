//! READ, WRITE, MERGE, RELATE and other work on whole tables.

use super::*;

/// What to say when a row further down looks more like the headings. Only a
/// suggestion: `command` never leaves rows out unless HEADER= says so.
fn other_heading(command: &str, p: &Path, what: Option<&str>) -> Option<String> {
	let top = epi_data::heading::top(p, what).ok()??;
	if top.likely == top.first {
		return None;
	}
	let names = top.names(top.likely);
	let more = if names.len() > 5 { ", …" } else { "" };
	Some(format!(
		"Row {0} looks like the headings ({1}{more}). To start there, add HEADER={0} to the {command} line.",
		top.likely,
		names[..names.len().min(5)].join(", "),
	))
}

/// Which records are marked; `None` when none are.
type Mask = Option<Vec<bool>>;

/// `, where Village = "Total"`, when the record can be told apart like that.
fn total_condition(data: &Dataset, suspect: &epi_data::summary_rows::Suspect) -> String {
	let Some(column) = suspect.column.map(|c| &data.columns[c]) else {
		return String::new();
	};
	match column.data.display(suspect.row).filter(|word| !word.contains('"')) {
		Some(word) => {
			format!(", where {} = \"{word}\"", super::tidy::shown_name(&column.name))
		}
		None => String::new(),
	}
}

/// Totals that a plain READ took as records, for the person to decide on.
fn total_warnings(data: &Dataset) -> Vec<String> {
	const SHOWN: usize = 3;
	let found = epi_data::summary_rows::totals_in(data);
	let mut lines: Vec<_> = found
		.iter()
		.take(SHOWN)
		.map(|suspect| {
			let cells = data.columns.iter().filter_map(|c| c.data.display(suspect.row));
			format!(
				"Record {} looks like a total ({}). It is counted as a record.\n  To leave it out: Data > Delete Records{}.",
				suspect.row + 1,
				cells.collect::<Vec<_>>().join(" | "),
				total_condition(data, suspect)
			)
		})
		.collect();
	if found.len() > SHOWN {
		lines.push(format!("{} more records look like totals.", found.len() - SHOWN));
	}
	lines
}

impl Session {
	/// The file the data were last READ from, if any.
	pub fn source_file(&self) -> Option<&Path> {
		self.source_file.as_deref()
	}

	/// The records of a MERGE / RELATE source.
	pub(super) fn source(&self, src: &super::super::parser::Source) -> Result<Dataset, String> {
		if src.file {
			let p = epi_data::resolve(&self.base_dir, &src.path);
			match src.heading {
				Some(row) => {
					epi_data::heading::open_from(&p, src.what.as_deref(), row)
				}
				None => epi_data::open(&p, src.what.as_deref()),
			}
			.map_err(|e| e.to_string())
		} else if let Some((_, d)) =
			self.tables.iter().find(|(n, _)| n.eq_ignore_ascii_case(&src.path))
		{
			Ok(d.clone())
		} else {
			// another form of the project read
			let form = self
				.source_file
				.as_ref()
				.map(|f| epi_data::open(f, Some(&src.path)));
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

	/// `message`, and which row of the other file looks like the headings
	/// when that is not the one MERGE or RELATE used.
	fn with_heading_hint(&self, command: &str, src: &Source, message: String) -> String {
		if !src.file || src.heading.is_some() {
			return message;
		}
		let p = epi_data::resolve(&self.base_dir, &src.path);
		match other_heading(command, &p, src.what.as_deref()) {
			Some(hint) => format!("{message}. {hint}"),
			None => message,
		}
	}

	/// Open one file for READ. An error says so when another row looks like
	/// the headings.
	pub(super) fn open_read(
		&self,
		p: &Path,
		what: Option<&str>,
		heading: Option<usize>,
	) -> Result<Dataset, String> {
		match heading {
			Some(row) => epi_data::heading::open_from(p, what, row)
				.map_err(|e| e.to_string()),
			None => {
				epi_data::open_scoped(p, what, self.settings.process).map_err(|e| {
					let hint = other_heading("READ", p, what);
					format!(
						"{e}{}",
						hint.map_or_else(String::new, |h| format!(". {h}"))
					)
				})
			}
		}
	}

	/// Repeated headings, and how dates written 05/02/2026 were read, under
	/// the READ line.
	pub(super) fn say_read_notes(&mut self, d: &Dataset) {
		for note in d.read_notes() {
			self.say(format!("  {note}\n"));
		}
	}

	/// The row HEADER= asked for.
	fn say_heading_row(&mut self, heading: Option<usize>) {
		if let Some(row) = heading {
			self.say(format!(
				"  Headings from row {row}; the rows above it are left out.\n"
			));
		}
	}

	/// Read command (one arm of `exec`).
	pub(super) fn cmd_read(
		&mut self,
		line: usize,
		path: &str,
		what: &Option<String>,
		heading: Option<usize>,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let p = self.read_path(path);
		let preview = self.read_preview.take().filter(|r| {
			self.settings.process == epi_data::sqlite::Scope::Undeleted
				&& r.matches(&p, what, heading, self.display_date_order)
		});
		let d = match preview {
			Some(r) => r.data,
			None => self.open_read(&p, what.as_deref(), heading).map_err(fail)?,
		};
		let shown = epi_data::postgres_security::saved_address(path);
		self.say(format!(
			"\n  READ {shown}{}: {} records, {} variables\n",
			what.as_ref().map(|w| format!(":{w}")).unwrap_or_default(),
			d.rows(),
			d.columns.len()
		));
		self.say_heading_row(heading);
		// a column without a heading: the table may start lower down
		let unnamed = d.columns.iter().filter(|c| c.name.starts_with("Column")).count();
		if heading.is_none() && unnamed > 0 {
			if let Some(hint) = other_heading("READ", &p, what.as_deref()) {
				self.say(format!("  {hint}\n"));
			}
		}
		self.say_read_notes(&d);
		if epi_data::heading::has_rows(&p) {
			for warning in total_warnings(&d) {
				self.say(format!("  {warning}\n"));
			}
		}
		self.last_read = Some((path.to_string(), what.clone(), heading));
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

	/// READ of several files as one table. A result this program wrote earlier is
	/// never read as one more input, and a file it will write later into the same
	/// folder stops it: those records would be counted twice.
	pub(super) fn cmd_read_stack(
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
	pub(super) fn cmd_execute(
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

	/// ReadTable command (one arm of `exec`).
	pub(super) fn cmd_read_table(&mut self, line: usize, name: &str) -> Result<(), RunError> {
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

	pub(super) fn use_reshape(&mut self, direction: &str, data: Dataset) {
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

	/// Merge command (one arm of `exec`).
	pub(super) fn cmd_merge(
		&mut self,
		line: usize,
		source: &Source,
		keys: &[(String, String)],
		mode: &crate::combine::MergeMode,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let hinted = |message| fail(self.with_heading_hint("MERGE", source, message));
		let other = self.source(source).map_err(hinted)?;
		let cur = self.data(line)?.clone();
		let (d, r) = crate::combine::merge(&cur, &other, keys, *mode).map_err(hinted)?;
		let (selected, deleted) = self.masks_after_merge(line, &d)?;
		let in_use = (0..d.rows()).filter(|&i| {
			selected.as_ref().is_none_or(|rows| rows[i])
				&& deleted.as_ref().is_none_or(|rows| !rows[i])
		});
		let mut note = format!(
			"\n  MERGE: {} record(s) updated, {} added; now {} records, {} variables\n  The file itself is not changed; use WRITE to keep the result.\n",
			r.updated,
			r.appended,
			in_use.count(),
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
		self.say_heading_row(source.heading);
		let keep = self.read_names.clone();
		let conditions = std::mem::take(&mut self.conditions);
		self.new_data(d);
		self.read_names.extend(keep);
		(self.selected, self.deleted) = (selected, deleted);
		self.conditions = conditions;
		Ok(())
	}

	/// SELECT and DELETE stay in force after MERGE: an added record is in use
	/// when it meets the conditions of SELECT.
	fn masks_after_merge(
		&self,
		line: usize,
		merged: &Dataset,
	) -> Result<(Mask, Mask), RunError> {
		let added = self.rows()..merged.rows();
		let mut selected = self.selected.clone();
		for i in added.clone().filter(|_| self.selected.is_some()) {
			let mut meets = true;
			for condition in &self.conditions {
				let value = eval(condition, merged, i)
					.map_err(|message| RunError { line, message })?;
				meets &= truthy(&value);
			}
			selected.as_mut().unwrap().push(meets);
		}
		let mut deleted = self.deleted.clone();
		if let Some(rows) = &mut deleted {
			rows.extend(added.map(|_| false));
		}
		Ok((selected, deleted))
	}

	/// Relate command (one arm of `exec`).
	pub(super) fn cmd_relate(
		&mut self,
		line: usize,
		source: &Source,
		keys: &[(String, String)],
		how: &crate::combine::RelateHow,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let hinted = |message| fail(self.with_heading_hint("RELATE", source, message));
		let other = self.source(source).map_err(hinted)?;
		let prefix = std::path::Path::new(&source.path)
			.file_stem()
			.map(|s| s.to_string_lossy().to_string())
			.unwrap_or_else(|| "related".into());
		let prefix = source.what.clone().unwrap_or(prefix);
		let cur = self.data(line)?.clone();
		let now = self.selection();
		let (d, r) = crate::combine::relate_checked(&cur, &other, keys, &prefix, how, &now)
			.map_err(|message| hinted(format!("{}: {message}", source.path)))?;
		self.say(format!(
			"\n  RELATE: {} record(s) matched, {} without a match{}; now {} records, {} variables\n",
			r.matched,
			r.unmatched,
			if !how.matching { " (kept)" } else { " (left out: MATCHING)" },
			r.rows,
			d.columns.len()
		));
		let fields =
			keys.iter().map(|(_, name)| name.as_str()).collect::<Vec<_>>().join(" / ");
		let file = Path::new(&source.path)
			.file_name()
			.unwrap_or(source.path.as_ref())
			.to_string_lossy();
		self.say_heading_row(source.heading);
		self.relate_keys_to_check(&r, &file);
		let without_repeats = r.matched + if how.matching { 0 } else { r.unmatched };
		let once = how.repeats == crate::combine::Repeats::Once;
		if once {
			self.related_once(&r, &file);
		}
		for duplicate in r.duplicates.iter().filter(|_| !once) {
			let frequency = if duplicate.occurrences == 2 {
				"twice".into()
			} else {
				format!("{} times", duplicate.occurrences)
			};
			self.say(format!("  {fields} {} appears {} times in {file}; {} record(s) now appear {frequency} ({} -> {} records).\n",
				duplicate.value, duplicate.occurrences, duplicate.matched_records, without_repeats, r.rows));
		}
		let keep = self.read_names.clone();
		// SELECT, DELETE and SORT stay in force, as in Epi Info 7
		let follow = |mask: Vec<bool>| r.from.iter().map(|&i| mask[i]).collect();
		let selected: Mask = self.selected.take().map(follow);
		let deleted: Mask = self.deleted.take().map(follow);
		let conditions = std::mem::take(&mut self.conditions);
		let order = self.order.take().map(|order| {
			let mut place = vec![0; order.len()];
			for (at, &i) in order.iter().enumerate() {
				place[i] = at;
			}
			let mut rows: Vec<usize> = (0..r.from.len()).collect();
			rows.sort_by_key(|&row| place[r.from[row]]);
			rows
		});
		self.new_data(d);
		self.read_names.extend(keep);
		(self.selected, self.deleted, self.order) = (selected, deleted, order);
		self.conditions = conditions;
		Ok(())
	}

	/// What ONCE did with a key that is in several rows.
	fn related_once(&mut self, r: &crate::combine::RelateReport, file: &str) {
		if r.duplicates.is_empty() {
			return;
		}
		self.say(format!(
			"  {} key(s) are in several rows of {file}; each record was linked once.\n",
			r.duplicates.len()
		));
		if !r.left_out.is_empty() {
			self.say(format!(
				"  Left out, because they differ between those rows: {}\n",
				r.left_out.join(", ")
			));
		}
	}

	/// The names to check after RELATE: a spelling that differs between the
	/// two tables shows up in both lists.
	fn relate_keys_to_check(&mut self, r: &crate::combine::RelateReport, file: &str) {
		const SHOWN: usize = 10;
		if r.unmatched > 0 {
			let shown: Vec<String> =
				r.unmatched_keys
					.iter()
					.take(SHOWN)
					.map(|(key, n)| {
						if *n == 1 {
							key.clone()
						} else {
							format!("{key} ({n})")
						}
					})
					.collect();
			self.say(format!(
				"  {} without a match, {} different: {}\n",
				r.unmatched,
				r.unmatched_keys.len(),
				listed_keys(&shown, r.unmatched_keys.len())
			));
		}
		if !r.unused_keys.is_empty() {
			let shown = &r.unused_keys[..r.unused_keys.len().min(SHOWN)];
			self.say(format!(
				"  {} in {file} with no record here: {}\n",
				r.unused_keys.len(),
				listed_keys(shown, r.unused_keys.len())
			));
		}
	}

	/// Write command (one arm of `exec`).
	pub(super) fn cmd_write(&mut self, line: usize, spec: &WriteSpec) -> Result<(), RunError> {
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

	/// KEEP and DROP: `patterns` are names or wildcards (`Symptom*`). Groups lose
	/// the members that are gone.
	pub(super) fn cmd_select_columns(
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

	pub(super) fn cmd_duplicates(
		&mut self,
		line: usize,
		vars: &[String],
	) -> Result<(), RunError> {
		let data = self.data(line)?;
		let result = super::super::clean::duplicates(data, vars, self.current_rows())
			.map_err(|message| RunError { line, message })?;
		let columns = result.columns.iter().collect::<Vec<_>>();
		self.say(format!("\n  DUPLICATES: {} repeated record(s).\n", result.rows()));
		self.say(table_text(&result, &columns, self.display_date_order));
		Ok(())
	}

	pub(super) fn cmd_remove_empty(&mut self, line: usize) -> Result<(), RunError> {
		let data = self.data(line)?;
		let (kept, rows, removed_vars) = super::super::clean::remove_empty(data);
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
	pub(super) fn cmd_clean_age(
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
		// the new column covers every record; the report counts the ones in use
		let now = self.selection();
		let mut counts = std::collections::BTreeMap::new();
		let mut unread: Vec<(String, usize)> = Vec::new();
		let values: Vec<Option<f64>> = (0..data.rows())
			.map(|i| {
				let text = source.data.display(i)?;
				match super::super::age::years(&text) {
					Some((y, form)) => {
						if now[i] {
							*counts.entry(form).or_insert(0usize) += 1;
						}
						Some(if months { y * 12.0 } else { y })
					}
					None if !now[i] => None,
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

	/// CLEANNAMES: rename every variable in one style, also in the groups
	/// and the hidden list, and show the old and new names.
	pub(super) fn cmd_clean_names(
		&mut self,
		line: usize,
		style: NameStyle,
	) -> Result<(), RunError> {
		let data = self.data(line)?;
		let reserved = self
			.globals
			.iter()
			.map(|(name, _)| name.as_str())
			.chain(self.global_kinds.iter().map(|(name, _)| name.as_str()))
			.chain(self.groups.keys().map(String::as_str));
		let names = super::super::clean::names(data, reserved, style);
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

	pub(super) fn cmd_rename_column(
		&mut self,
		line: usize,
		from: &str,
		to: &str,
	) -> Result<(), RunError> {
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
}
