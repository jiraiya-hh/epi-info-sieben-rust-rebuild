//! What is in memory: DIALOG, DISPLAY and lists of variables.

use super::*;

impl Session {
	/// DIALOG: ask (or show), and put the answer in the variable.
	pub(super) fn dialog(
		&mut self,
		prompt: &str,
		var: Option<&str>,
		kind: &super::super::parser::DialogKind,
		title: Option<&str>,
	) -> Result<(), String> {
		use super::super::parser::DialogKind as D;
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
					heading: None,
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
				AskKind::Date => Val::Date(
					self.display_date_order.parse_one(t).ok_or_else(|| {
						format!(
							"\"{t}\" is not a date ({})",
							self.display_date_order.label()
						)
					})?,
				),
				AskKind::DateTime => Val::DateTime(
					self.display_date_order.parse_one_time(t).ok_or_else(
						|| format!("\"{t}\" is not a date and time"),
					)?,
				),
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
	pub(super) fn variable_names(&self) -> Vec<String> {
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
	pub(super) fn display_listing(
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
	pub(super) fn variable_row(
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
	pub(super) fn display_variables(
		&self,
		filter: &DisplayFilter,
	) -> Result<(String, Dataset), String> {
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
	pub(super) fn display_tables(&self, file: Option<&str>) -> (String, Dataset) {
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

	pub(super) fn cmd_display(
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
}
