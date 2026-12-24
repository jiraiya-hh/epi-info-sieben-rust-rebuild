//! What a program writes: text, files, headings and settings.

use super::*;

impl Session {
	/// Keep a chart and note it in the output.
	pub(super) fn add_graph(&mut self, chart: epi_graph::Chart) {
		self.graphs.push(chart);
		let n = self.graphs.len();
		self.say(format!("  [graph {n}: {}]\n", self.graphs[n - 1].title));
	}

	pub(super) fn say(&mut self, text: impl AsRef<str>) {
		self.say_with_html(text.as_ref(), None);
	}

	/// Add to the output, and to the ROUTEOUT file when there is one; an HTML file
	/// gets `html_fragment` if given. When the file cannot be written, the program
	/// goes on without it and the error is kept to be shown.
	pub(super) fn say_with_html(&mut self, text: &str, html_fragment: Option<&str>) {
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

	pub(super) fn print_frequency(&mut self, mut t: crate::FreqTable) {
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

	pub(super) fn cmd_beep(&mut self) {
		if let Err(err) = crate::desktop::beep() {
			self.say(format!("BEEP: {err}\n"));
		}
	}

	pub(super) fn cmd_close_out(&mut self) {
		if let Some(p) = self.route.take() {
			self.say(format!("\n  CLOSEOUT: {} closed\n", p.display()));
		}
	}

	pub(super) fn cmd_quit(&mut self) {
		self.quit = true;
		self.say("\n  QUIT: the rest of the program is not run\n");
	}

	pub(super) fn unsupported(&mut self, command: &str) {
		self.say(format!("\n  ({command} is not supported yet; skipped)\n"));
	}

	pub(super) fn cmd_typeout(&mut self, text: &str, style: &TypeoutStyle) {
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

	pub(super) fn cmd_header(&mut self, level: u32, text: &str) {
		let rule = if level <= 1 { '=' } else { '-' };
		self.say(format!(
			"\n  {text}\n  {}\n",
			rule.to_string().repeat(text.chars().count())
		));
	}

	pub(super) fn cmd_print(
		&mut self,
		line: usize,
		path: Option<&str>,
	) -> Result<(), RunError> {
		let file = path.map(|p| epi_data::resolve(&self.base_dir, p));
		crate::desktop::print_report(file.as_deref(), &self.output)
			.map_err(|err| RunError { line, message: format!("PRINTOUT: {err}") })?;
		self.say("Opened in your browser - use Print (Ctrl+P) there.\n");
		Ok(())
	}

	pub(super) fn cmd_list(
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

	pub(super) fn cmd_route_out(
		&mut self,
		line: usize,
		path: &str,
		append: bool,
	) -> Result<(), RunError> {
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

	/// TypeoutFile command (one arm of `exec`).
	pub(super) fn cmd_typeout_file(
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
	pub(super) fn cmd_run_pgm(&mut self, line: usize, which: &RunPgm) -> Result<(), RunError> {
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

	pub(super) fn check_record_output(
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

	pub(super) fn set_record_output(&mut self, name: &str, values: ColumnData, kind: &str) {
		self.defined.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
		self.defined.push((name.to_string(), Some(kind.to_string())));
		self.data.as_mut().expect("checked").set_column(Column::new(name, values));
	}

	/// Set command (one arm of `exec`).
	pub(super) fn cmd_set(
		&mut self,
		line: usize,
		opts: &[(String, Vec<String>)],
	) -> Result<(), RunError> {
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
			if let Some((path, what, heading)) = self.last_read.clone() {
				let p = self.read_path(&path);
				let d = self
					.open_read(&p, what.as_deref(), heading)
					.map_err(fail)?;
				self.data_name = Some(what.map_or_else(
					|| path.clone(),
					|part| format!("{path} › {part}"),
				));
				self.say(format!("  READ again: {} records\n", d.rows()));
				self.say_read_notes(&d);
				self.new_data(d);
				self.defined.clear();
			}
		}
		Ok(())
	}
}

/// EI7's TYPEOUT HTML: effects nest in the order written, then an optional
/// `<FONT SIZE COLOR>` wraps them (the text itself is escaped here).
pub(super) fn typeout_html(text: &str, style: &TypeoutStyle) -> String {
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

pub(super) fn table_row(cols: &[&Column], i: usize, order: epi_data::DateOrder) -> Vec<String> {
	cols.iter().map(|c| c.label_in(i, order).unwrap_or_else(|| "(.)".into())).collect()
}

/// Records as a text table (LIST, SUMMARIZE): labels, (.) for missing.
pub(super) fn table_text(d: &Dataset, cols: &[&Column], order: epi_data::DateOrder) -> String {
	let names: Vec<&str> = cols.iter().map(|c| c.name.as_str()).collect();
	let text: Vec<_> = (0..d.rows()).map(|i| table_row(cols, i, order)).collect();
	lined_up(&names, &text)
}

/// SUMMARIZE's table: a long average is shown with 4 decimals. The data keep
/// the full value. `groups` is how many columns come before the summaries.
pub(super) fn summary_text(d: &Dataset, groups: usize, order: epi_data::DateOrder) -> String {
	let names: Vec<&str> = d.columns.iter().map(|c| c.name.as_str()).collect();
	let all: Vec<&Column> = d.columns.iter().collect();
	let mut text: Vec<_> = (0..d.rows()).map(|i| table_row(&all, i, order)).collect();
	for (j, column) in d.columns.iter().enumerate().skip(groups) {
		let epi_data::ColumnData::Number(values) = &column.data else {
			continue;
		};
		let long = |v: &f64| (v * 1e4).fract() != 0.0;
		// a value that 4 decimals would turn into 0 keeps its own digits
		let tiny = |v: &f64| *v != 0.0 && v.abs() < 0.001;
		if values.iter().flatten().any(tiny) || !values.iter().flatten().any(long) {
			continue;
		}
		for (row, value) in text.iter_mut().zip(values) {
			if let Some(v) = value {
				row[j] = format!("{v:.4}");
			}
		}
	}
	lined_up(&names, &text)
}

/// Names and rows of cells as columns of text.
fn lined_up(names: &[&str], text: &[Vec<String>]) -> String {
	let w: Vec<usize> = names
		.iter()
		.enumerate()
		.map(|(j, name)| {
			text.iter()
				.map(|r| r[j].chars().count())
				.max()
				.unwrap_or(0)
				.max(name.chars().count())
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
	out += &line(&mut names.iter().zip(&w).map(|(name, w)| (*name, *w)));
	for r in text {
		out += &line(&mut r.iter().zip(&w).map(|(v, w)| (v.as_str(), *w)));
	}
	out
}
