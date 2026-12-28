//! READ, WRITE, MERGE, DEFINE, IF, RECODE and other work on data.

use super::*;

impl Parser {
	/// `::` (two ':' tokens)
	pub(super) fn double_colon(&mut self) -> Result<(), ParseError> {
		self.expect_op(":")?;
		self.expect_op(":")
	}

	pub(super) fn parse_select_columns(&mut self, keep: bool) -> Result<Stmt, ParseError> {
		let mut patterns = Vec::new();
		while !self.at_eol() {
			let mut pattern = String::new();
			loop {
				if self.is_op("*") {
					pattern.push('*');
					self.pos += 1;
				} else {
					pattern.push_str(&self.ident("a variable or * pattern")?);
				}
				if !matches!(
					self.peek(),
					Some(Token { tok: Tok::Ident(_) | Tok::Op("*"), .. })
				) || !self.joins[self.pos]
				{
					break;
				}
			}
			patterns.push(pattern);
		}
		if patterns.is_empty() {
			return Err(self.err("expected at least one variable or * pattern"));
		}
		Ok(Stmt::SelectColumns { patterns, keep })
	}

	/// The commands that reshape, rename or clean variables.
	pub(super) fn columns(&mut self, command: &str) -> Result<Stmt, ParseError> {
		let command = command.to_ascii_uppercase();
		match command.as_str() {
			"RESHAPE" => self.parse_reshape(),
			"KEEP" | "DROP" => self.parse_select_columns(command == "KEEP"),
			"CLEANNAMES" => {
				let mut style = NameStyle::default();
				if self.is_kw("STYLE") {
					self.pos += 1;
					self.expect_op("=")?;
					let name = self.ident("PASCAL or SNAKE")?;
					style =
						match name.to_ascii_uppercase().as_str() {
							"PASCAL" => NameStyle::Pascal,
							"SNAKE" => NameStyle::Snake,
							_ => return Err(self.err(
								"STYLE needs PASCAL or SNAKE",
							)),
						};
				}
				self.end_line()?;
				Ok(Stmt::CleanNames(style))
			}
			"REMOVE" => {
				if !self.is_kw("EMPTY") {
					return Err(self.err("use REMOVE EMPTY"));
				}
				self.pos += 1;
				self.end_line()?;
				Ok(Stmt::RemoveEmpty)
			}
			"DUPLICATES" => {
				let (vars, options) = self.vars_and_options()?;
				if !options.is_empty()
					|| vars.is_empty() || (vars.len() > 1
					&& vars.iter().any(|v| v == "*"))
				{
					return Err(self.err(
						"use DUPLICATES followed by variable names or *",
					));
				}
				Ok(Stmt::Duplicates(vars))
			}
			"RENAME" => self.parse_rename_column(),
			"CLEANAGE" => {
				let from = self.ident("the age variable")?;
				if !self.is_kw("TO") {
					return Err(self
						.err("CLEANAGE needs TO and a new variable name"));
				}
				self.pos += 1;
				let to = self.ident("a new variable name")?;
				let months = self.is_kw("MONTHS");
				if months {
					self.pos += 1;
				}
				self.end_line()?;
				Ok(Stmt::CleanAge { from, to, months })
			}
			"CLEANDATE" => self.parse_clean_date(),
			"CLEANTEXT" => self.parse_clean_text(),
			_ => unreachable!("expected a column command"),
		}
	}

	/// `source TO target` of CLEANDATE and CLEANTEXT.
	fn source_and_target(&mut self, command: &str) -> Result<(String, String), ParseError> {
		let from = self.ident("the variable to clean")?;
		if !self.is_kw("TO") {
			return Err(self.err(format!("{command} needs TO and a new variable name")));
		}
		self.pos += 1;
		Ok((from, self.ident("a new variable name")?))
	}

	/// CLEANDATE source TO new [FIRSTYEAR=y] [BEFORE=later [DAYS=n] [SWAP]].
	fn parse_clean_date(&mut self) -> Result<Stmt, ParseError> {
		let (from, to) = self.source_and_target("CLEANDATE")?;
		let (mut before, mut days, mut swap) = (None, None, false);
		let mut first_year = None;
		while !self.at_eol() {
			if self.is_kw("SWAP") {
				self.pos += 1;
				swap = true;
			} else if self.is_kw("BEFORE") {
				self.pos += 1;
				self.expect_op("=")?;
				before = Some(self.ident("the date that comes later")?);
			} else if self.is_kw("FIRSTYEAR") {
				self.pos += 1;
				self.expect_op("=")?;
				first_year = match self.next() {
					Some(Tok::Num(n))
						if (1800.0..=2100.0).contains(&n) && n.fract() == 0.0 =>
					{
						Some(n as i32)
					}
					_ => return Err(self
						.err("FIRSTYEAR needs a year, such as 1927: then 93 is 1993 and 26 is 2026")),
				};
			} else if self.is_kw("DAYS") {
				self.pos += 1;
				self.expect_op("=")?;
				days = match self.next() {
					Some(Tok::Num(n)) if n >= 0.0 && n.fract() == 0.0 => {
						Some(n as u32)
					}
					_ => return Err(self.err("DAYS needs a whole number")),
				};
			} else {
				return Err(self.err("use CLEANDATE Onset TO OnsetDate FIRSTYEAR=1927 BEFORE=Visit DAYS=14 SWAP"));
			}
		}
		if before.is_none() && (swap || days.is_some()) {
			return Err(self
				.err("DAYS and SWAP need BEFORE= and the date that comes later"));
		}
		self.end_line()?;
		let limit = before.map(|before| DateLimit { before, days, swap });
		Ok(Stmt::CleanDate { from, to, first_year, limit })
	}

	/// The corrections are lines of `"old" = "new"` with END; without any,
	/// the command is one line.
	fn parse_clean_text(&mut self) -> Result<Stmt, ParseError> {
		let (from, to) = self.source_and_target("CLEANTEXT")?;
		self.end_line()?;
		let mut fixes = Vec::new();
		while let Some(Token { tok: Tok::Str(old), .. }) = self.peek() {
			let old = old.clone();
			self.pos += 1;
			self.expect_op("=")?;
			fixes.push((
				old,
				match self.expr()? {
					Expr::Str(new) => Some(new),
					Expr::Missing => None,
					_ => return Err(self.err(
						"write the new text in quotes, or (.) for missing",
					)),
				},
			));
			self.end_line()?;
		}
		if !fixes.is_empty() {
			if !self.is_kw("END") {
				return Err(self
					.err("the corrections of CLEANTEXT need END after them"));
			}
			self.pos += 1;
			self.end_line()?;
		}
		Ok(Stmt::CleanText { from, to, fixes })
	}

	pub(super) fn parse_rename_column(&mut self) -> Result<Stmt, ParseError> {
		let from = self.ident("the current variable name")?;
		if !self.is_kw("TO") {
			return Err(self.err("RENAME needs TO and a new variable name"));
		}
		self.pos += 1;
		let to = self.ident("a new variable name")?;
		self.end_line()?;
		Ok(Stmt::RenameColumn { from, to })
	}

	pub(super) fn parse_reshape(&mut self) -> Result<Stmt, ParseError> {
		if self.is_kw("LONG") {
			self.pos += 1;
			let mut vars = Vec::new();
			while !self.is_kw("TO") && !self.at_eol() {
				vars.push(self.ident("a variable to reshape")?);
			}
			if vars.is_empty() || !self.is_kw("TO") {
				return Err(self.err("RESHAPE LONG needs variables followed by TO"));
			}
			self.pos += 1;
			let names = self.ident("a source name variable")?;
			let values = self.ident("a value variable")?;
			let id = self.reshape_id()?;
			Ok(Stmt::ReshapeLong { vars, names, values, id })
		} else if self.is_kw("WIDE") {
			self.pos += 1;
			let value = self.ident("a value variable")?;
			if !self.is_kw("BY") {
				return Err(self.err("RESHAPE WIDE needs BY and a variable"));
			}
			self.pos += 1;
			let by = self.ident("a BY variable")?;
			let id = self.reshape_id()?;
			Ok(Stmt::ReshapeWide { value, by, id })
		} else {
			Err(self.err("expected RESHAPE LONG or RESHAPE WIDE"))
		}
	}

	pub(super) fn reshape_id(&mut self) -> Result<String, ParseError> {
		if !self.is_kw("ID") {
			return Err(self.err("RESHAPE needs ID=<variable>"));
		}
		self.pos += 1;
		self.expect_op("=")?;
		let id = self.ident("an ID variable")?;
		self.end_line()?;
		Ok(id)
	}

	/// One option of RELATE after its keys; false when it is a key.
	fn relate_option(
		&mut self,
		how: &mut crate::combine::RelateHow,
	) -> Result<bool, ParseError> {
		use crate::combine::Repeats;
		let next = |s: &Self, op: &str| matches!(s.toks.get(s.pos + 1), Some(Token { tok: Tok::Op(o), .. }) if *o == op);
		if next(self, ":") {
			return Ok(false); // a key called All, Once or Found
		}
		if self.is_kw("UNIQUE") {
			how.repeats = Repeats::Stop;
		} else if self.is_kw("ONCE") {
			how.repeats = Repeats::Once;
		} else if self.is_kw("ALL") || self.is_kw("MATCHING") {
			how.matching = self.is_kw("MATCHING");
		} else if self.is_kw("FOUND") && next(self, "=") {
			self.pos += 2;
			how.found = Some(self.ident("a name for the new Yes/No variable")?);
			return Ok(true);
		} else {
			return Ok(false);
		}
		self.pos += 1;
		Ok(true)
	}

	/// MERGE {file}[:table] [HEADER=n] ID::ID [AND K::K] [APPEND|UPDATE];
	/// RELATE {file}[:table] [HEADER=n] ID::CASEID [ALL|MATCHING] [UNIQUE|ONCE] [FOUND=x]
	pub(super) fn merge_relate(
		&mut self,
		line: usize,
		merge: bool,
	) -> Result<Stmt, ParseError> {
		let cmd = if merge { "MERGE" } else { "RELATE" };
		let mut source = match self.next() {
			Some(Tok::Brace(p)) | Some(Tok::Str(p)) => {
				let what = if self.is_op(":")
					&& !matches!(
						self.toks.get(self.pos + 1),
						Some(Token { tok: Tok::Op(":"), .. })
					) {
					self.pos += 1;
					Some(self.ident("a form or table name after ':'")?)
				} else {
					None
				};
				Source { path: p, what, heading: None, file: true }
			}
			Some(Tok::Ident(t)) => {
				Source { path: t, what: None, heading: None, file: false }
			}
			_ => {
				return Err(self.err_at(
					line,
					format!(
						"{cmd} needs a file, e.g. {cmd} {{lab.csv}} ID::ID"
					),
				))
			}
		};
		let mut keys = Vec::new();
		let mut mode = crate::combine::MergeMode::Both;
		let mut how = crate::combine::RelateHow::default();
		while !self.at_eol() {
			if self.is_kw("AND") {
				self.pos += 1;
				continue;
			}
			// a key called Header is followed by ::
			if self.is_kw("HEADER")
				&& matches!(
					self.toks.get(self.pos + 1),
					Some(Token { tok: Tok::Op("="), .. })
				) {
				if !source.file {
					return Err(self.err(
						"HEADER= is for a file in braces, e.g. {lab.csv}",
					));
				}
				source.heading = Some(self.heading_row()?);
				continue;
			}
			if merge && (self.is_kw("APPEND") || self.is_kw("UPDATE")) {
				mode = if self.is_kw("APPEND") {
					crate::combine::MergeMode::Append
				} else {
					crate::combine::MergeMode::Update
				};
				self.pos += 1;
				continue;
			}
			if !merge && self.relate_option(&mut how)? {
				continue;
			}
			let a = self.ident("a key: CURRENTFIELD::OTHERFIELD")?;
			self.double_colon()?;
			let b = self.ident("the other file's key field after ::")?;
			keys.push((a, b));
		}
		self.skip_newlines();
		// RELATE Members: a related form of the project read (Epi Info 7),
		// linked by the parent's GlobalRecordId and the child's FKEY
		if keys.is_empty() && !merge && !source.file {
			keys.push(("GlobalRecordId".to_string(), "FKEY".to_string()));
		}
		if keys.is_empty() {
			return Err(self.err_at(
				line,
				format!("{cmd} needs the key that links the records, e.g. ID::ID"),
			));
		}
		Ok(if merge {
			Stmt::Merge { source, keys, mode }
		} else {
			Stmt::Relate { source, keys, how }
		})
	}

	/// WRITE REPLACE "Text" {out.csv} *
	/// WRITE APPEND "Epi7" {project.db}:Cases AGE SEX ILL
	/// WRITE "Text" {out.csv} * EXCEPT NAME
	pub(super) fn write(&mut self, line: usize) -> Result<Stmt, ParseError> {
		let mode = if self.is_kw("REPLACE") || self.is_kw("APPEND") {
			match self.next() {
				Some(Tok::Ident(m)) => Some(m.to_ascii_uppercase()),
				_ => None,
			}
		} else {
			None
		};
		let format = match self.next() {
			Some(Tok::Str(f)) => f,
			_ => {
				return Err(self.err_at(
					line,
					"WRITE needs the format in quotes, e.g. WRITE REPLACE \"Text\" {out.csv} *"
						.into(),
				))
			}
		};
		let path = match self.next() {
			Some(Tok::Brace(p)) | Some(Tok::Str(p)) => p,
			_ => {
				return Err(self.err_at(
					line,
					"WRITE needs the file in braces, e.g. {out.csv}".into(),
				))
			}
		};
		let table = if self.is_op(":") {
			self.pos += 1;
			Some(self.ident("the table name after ':'")?)
		} else {
			None
		};
		let (mut vars, mut except) = (Vec::new(), Vec::new());
		let mut in_except = false;
		while !self.at_eol() {
			if self.is_op("*") {
				self.pos += 1;
				vars.push("*".to_string());
			} else if self.is_kw("EXCEPT") {
				self.pos += 1;
				in_except = true;
			} else {
				let v = self.ident("a variable to write")?;
				if in_except {
					except.push(v)
				} else {
					vars.push(v)
				}
			}
		}
		self.skip_newlines();
		if vars.is_empty() {
			return Err(
				self.err_at(line, "WRITE needs the variables, or * for all".into())
			);
		}
		Ok(Stmt::Write(WriteSpec { mode, format, path, table, vars, except }))
	}

	/// VAR, or (VAR) to treat a number as categorical
	pub(super) fn base_term(&mut self) -> Result<(String, bool), ParseError> {
		if self.is_op("(") {
			self.pos += 1;
			let v = self.ident("a variable")?;
			self.expect_op(")")?;
			Ok((v, true))
		} else {
			Ok((self.ident("a term (variable)")?, false))
		}
	}

	/// UNDEFINE (one arm of `statement`).
	pub(super) fn parse_undefine(&mut self) -> Result<Stmt, ParseError> {
		let names = if self.is_op("*") {
			self.pos += 1;
			vec!["*".to_string()]
		} else {
			vec![self.ident("a variable to undefine")?]
		};
		self.rest_of_line();
		Ok(Stmt::Undefine(names))
	}

	/// SORT (one arm of `statement`).
	pub(super) fn parse_sort(&mut self) -> Result<Stmt, ParseError> {
		let mut keys = Vec::new();
		while !self.at_eol() {
			let name = self.ident("a variable to sort by")?;
			let desc = self.is_kw("DESCENDING") || self.is_kw("DESC");
			if desc || self.is_kw("ASCENDING") || self.is_kw("ASC") {
				self.pos += 1;
			}
			keys.push((name, desc));
		}
		self.skip_newlines();
		Ok(Stmt::Sort { keys })
	}

	/// DELETE "file" or DELETE FILE x: a file, not records or a table.
	pub(super) fn at_delete_file(&self) -> bool {
		matches!(self.peek().map(|t| &t.tok), Some(Tok::Str(_) | Tok::Brace(_)))
			|| (self.is_kw("FILE")
				&& matches!(
					self.toks.get(self.pos + 1).map(|t| &t.tok),
					Some(Tok::Brace(_) | Tok::Str(_) | Tok::Ident(_))
				)) || (matches!(self.peek().map(|t| &t.tok), Some(Tok::Ident(name)) if name.contains('.'))
			&& matches!(
				self.toks.get(self.pos + 1).map(|t| &t.tok),
				None | Some(Tok::Newline) | Some(Tok::Ident(_))
			))
	}

	/// DELETE of a file (one arm of `statement`).
	pub(super) fn parse_delete_file(&mut self) -> Result<Stmt, ParseError> {
		if self.is_kw("FILE") {
			self.pos += 1;
		}
		let Some(Tok::Str(file) | Tok::Brace(file) | Tok::Ident(file)) = self.next() else {
			return Err(self.err("Quote the file name or pattern"));
		};
		let silent = self.is_kw("RUNSILENT");
		if silent {
			self.pos += 1;
		}
		self.end_line()?;
		Ok(Stmt::DeleteFile(file, silent))
	}

	/// EXECUTE (one arm of `statement`).
	pub(super) fn parse_execute(&mut self) -> Result<Stmt, ParseError> {
		let wait = self.is_kw("WAITFOREXIT");
		if wait || self.is_kw("NOWAITFOREXIT") {
			self.pos += 1;
		}
		let mut targets = Vec::new();
		let mut args = Vec::new();
		while !self.at_eol() {
			match self.next() {
				Some(Tok::Str(v) | Tok::Brace(v) | Tok::Ident(v) | Tok::Url(v)) => {
					args.push(v)
				}
				Some(Tok::Num(v)) => args.push(v.to_string()),
				Some(Tok::Op(";")) if !args.is_empty() => {
					targets.push(std::mem::take(&mut args))
				}
				_ => return Err(self.err("Quote each path or program argument")),
			}
		}
		if args.is_empty() {
			return Err(self.err("EXECUTE needs a file or program"));
		}
		targets.push(args);
		self.skip_newlines();
		Ok(Stmt::Execute(crate::desktop::Launch { targets, wait }))
	}

	/// DELETE TABLES (one arm of `statement`).
	pub(super) fn parse_delete_tables(&mut self) -> Result<Stmt, ParseError> {
		self.pos += 1;
		let file_or_table = |p: &mut Self| match p.next() {
			Some(Tok::Ident(v) | Tok::Str(v) | Tok::Brace(v)) => Ok(v),
			_ => Err(p.err("Expected a file or table name")),
		};
		let first = file_or_table(self)?;
		let (path, name) = if self.is_op(":") {
			self.pos += 1;
			(Some(first), file_or_table(self)?)
		} else {
			(None, first)
		};
		let silent = self.is_kw("RUNSILENT");
		let keep = self.is_kw("SAVEDATA");
		if silent || keep {
			self.pos += 1;
		}
		self.end_line()?;
		Ok(Stmt::DeleteTable { path, name, silent, keep })
	}

	/// DELETE / UNDELETE (one arm of `statement`).
	pub(super) fn parse_delete(&mut self, cmd: &str) -> Result<Stmt, ParseError> {
		let del = cmd.eq_ignore_ascii_case("DELETE");
		let cond = if self.is_op("*") {
			self.pos += 1;
			None
		} else {
			Some(self.expr()?)
		};
		let (mut permanent, mut silent, mut savedata) = (false, false, false);
		while !self.at_eol() {
			if self.is_kw("PERMANENT") {
				permanent = true;
			} else if self.is_kw("RUNSILENT") {
				silent = true;
			} else if self.is_kw("SAVEDATA") {
				savedata = true;
			}
			self.pos += 1;
		}
		self.skip_newlines();
		Ok(if del {
			Stmt::Delete { cond, permanent, silent, savedata }
		} else {
			Stmt::Undelete(cond)
		})
	}

	/// READ (one arm of `statement`).
	pub(super) fn parse_read(&mut self, line: usize) -> Result<Stmt, ParseError> {
		if matches!(self.peek(), Some(Token { tok: Tok::Ident(_), .. })) {
			let name = self.ident("a table name")?;
			self.rest_of_line();
			return Ok(Stmt::ReadTable(name));
		}
		let (path, what) = self.read_file(line)?;
		let pattern = !epi_data::db::is_url(&path)
			&& path.rsplit(['/', '\\'])
				.next()
				.is_some_and(|file| file.contains(['*', '?']));
		let is_stack =
			pattern || matches!(
				self.peek(),
				Some(Token { tok: Tok::Brace(_) | Tok::Str(_), .. })
			) || ["SOURCE", "FILL", "PROBLEMS"].iter().any(|option| self.is_kw(option));
		if !is_stack {
			let heading =
				self.is_kw("HEADER").then(|| self.heading_row()).transpose()?;
			match heading {
				Some(_) => self.end_line()?,
				None => self.rest_of_line(), // legacy file options
			}
			return Ok(Stmt::Read { path, what, heading, line });
		}
		let mut spec =
			crate::stack::StackSpec { files: vec![(path, what)], ..Default::default() };
		while matches!(self.peek(), Some(Token { tok: Tok::Brace(_) | Tok::Str(_), .. })) {
			spec.files.push(self.read_file(line)?);
		}
		while !self.at_eol() {
			if self.is_kw("FILL") {
				self.pos += 1;
				spec.fill = true;
			} else if self.is_kw("SOURCE") {
				self.pos += 1;
				self.expect_op("=")?;
				spec.source = Some(self.ident("a column name for SOURCE")?);
			} else if self.is_kw("PROBLEMS") {
				self.pos += 1;
				self.expect_op("=")?;
				let value = self.ident("OUT, IN or STOP")?;
				use crate::stack::Problems;
				spec.problems = match value.to_ascii_uppercase().as_str() {
					"OUT" => Problems::Out,
					"IN" => Problems::In,
					"STOP" => Problems::Stop,
					_ => {
						return Err(self.err_at(
							line,
							"PROBLEMS needs OUT, IN or STOP".into(),
						))
					}
				};
			} else if self.is_kw("HEADER") {
				return Err(self.err("HEADER= is for one file; with several, READ finds the headings of each"));
			} else {
				return Err(self.err("Expected SOURCE=, FILL or PROBLEMS="));
			}
		}
		self.skip_newlines();
		Ok(Stmt::ReadStack(spec))
	}

	/// `HEADER=13`: the row that holds the headings.
	fn heading_row(&mut self) -> Result<usize, ParseError> {
		self.pos += 1;
		self.expect_op("=")?;
		match self.next() {
			Some(Tok::Num(n)) if n >= 1.0 && n.fract() == 0.0 && n < 1e7 => {
				Ok(n as usize)
			}
			_ => Err(self.err("HEADER needs a row number, e.g. HEADER=5")),
		}
	}

	pub(super) fn read_file(
		&mut self,
		line: usize,
	) -> Result<(String, Option<String>), ParseError> {
		let path = match self.next() {
			Some(Tok::Brace(s)) | Some(Tok::Str(s)) => s,
			_ => {
				return Err(self.err_at(
					line,
					"READ needs a file, e.g. READ {Sample.mdb}:Oswego".into(),
				))
			}
		};
		let what = if self.is_op(":") {
			self.pos += 1;
			// a name with spaces: [Pct Uninsured] or "Pct Uninsured"
			if let Some(Token { tok: Tok::Str(s), .. }) = self.peek() {
				let s = s.clone();
				self.pos += 1;
				Some(s)
			} else {
				Some(self.ident("a form or table name after ':'")?)
			}
		} else {
			None
		};
		Ok((path, what))
	}

	/// DEFINE (one arm of `statement`).
	pub(super) fn parse_define(&mut self) -> Result<Stmt, ParseError> {
		let name = self.ident("a variable name")?;
		if self.is_kw("GROUPVAR") {
			self.pos += 1;
			let mut fields = vec![self.ident("a group member")?];
			while !self.at_eol() {
				fields.push(self.ident("a group member")?);
			}
			self.skip_newlines();
			return Ok(Stmt::DefineGroup { name, fields });
		}
		if self.is_kw("DLLOBJECT") {
			self.pos += 1;
			let Some(Tok::Str(class)) = self.next() else {
				return Err(self.err("Expected a quoted object name"));
			};
			self.end_line()?;
			return Ok(Stmt::DefineObject { name, class });
		}
		// optional scope, then type; then either an optional prompt
		// ("text" or (text)) or an expression after '='.
		let scope = if self.is_kw("STANDARD") {
			self.pos += 1;
			DefineScope::Standard
		} else if self.is_kw("GLOBAL") {
			self.pos += 1;
			DefineScope::Global
		} else if self.is_kw("PERMANENT") {
			self.pos += 1;
			DefineScope::Permanent
		} else {
			DefineScope::Standard
		};
		let kind = match self.peek() {
			Some(Token { tok: Tok::Ident(s), .. }) => Some(s.to_ascii_uppercase()),
			_ => None,
		};
		if kind.is_some() {
			self.pos += 1;
		}
		// optional prompt after the type
		if matches!(self.peek(), Some(Token { tok: Tok::Str(_), .. })) {
			self.pos += 1;
		} else if self.is_op("(") {
			while !self.at_eol() {
				if matches!(self.next(), Some(Tok::Op(")"))) {
					break;
				}
			}
		}
		if self.is_op("=") {
			self.pos += 1;
			let expr = self.expr()?;
			self.end_line()?;
			Ok(Stmt::Define { name, kind, scope, expr: Some(expr) })
		} else {
			self.rest_of_line();
			Ok(Stmt::Define { name, kind, scope, expr: None })
		}
	}

	/// IF (one arm of `statement`).
	pub(super) fn parse_if(&mut self, line: usize) -> Result<Stmt, ParseError> {
		let cond = self.expr()?;
		if !self.is_kw("THEN") {
			return Err(self.err("expected THEN"));
		}
		self.pos += 1;
		let then = self.statements(&["ELSE", "END"])?;
		let otherwise = if self.is_kw("ELSE") {
			self.pos += 1;
			self.statements(&["END"])?
		} else {
			Vec::new()
		};
		if !self.is_kw("END") {
			return Err(self.err_at(line, "IF ... THEN has no END".into()));
		}
		self.pos += 1;
		if self.is_kw("IF") {
			self.pos += 1; // tolerate "END IF"
		}
		self.end_line()?;
		Ok(Stmt::If { cond, then, otherwise })
	}

	/// RECODE (one arm of `statement`).
	pub(super) fn parse_recode(&mut self, line: usize) -> Result<Stmt, ParseError> {
		let from = self.ident("the variable to recode")?;
		if !self.is_kw("TO") {
			return Err(self.err("expected TO"));
		}
		self.pos += 1;
		let to = self.ident("the new variable")?;
		let ordered = self.recode_order()?;
		self.skip_newlines();
		let mut rules = Vec::new();
		while !self.is_kw("END") {
			if self.peek().is_none() {
				return Err(self.err_at(line, "RECODE has no END".into()));
			}
			let lhs = self.recode_from()?;
			self.expect_op("=")?;
			rules.push((lhs, self.expr()?));
			// rules on one line work too, as in Epi Info 7:
			// RECODE X TO Y LOVALUE - 2 = "a" 2 - 5 = "b" END
			if self.at_eol() {
				self.end_line()?;
			}
		}
		self.pos += 1; // END
		self.end_line()?;
		Ok(Stmt::Recode { from, to, rules, ordered })
	}

	// Inline rules may start immediately after the target name.
	fn recode_order(&mut self) -> Result<bool, ParseError> {
		let mut ordered = false;
		if self.is_kw("ORDER") {
			self.pos += 1;
			if !self.is_op("=") {
				return Err(self.err("Use ORDER=ON or ORDER=OFF."));
			}
			self.pos += 1;
			ordered = self.is_kw("ON");
			if !ordered && !self.is_kw("OFF") {
				return Err(self.err("Use ORDER=ON or ORDER=OFF."));
			}
			self.pos += 1;
		}
		let option = matches!(self.peek().map(|t| &t.tok), Some(Tok::Ident(_)))
			&& matches!(
				self.toks.get(self.pos + 1).map(|t| &t.tok),
				Some(Tok::Op("="))
			);
		if option && !self.is_kw("ELSE") {
			return Err(self.err("Use only ORDER=ON or ORDER=OFF after the new name."));
		}
		Ok(ordered)
	}

	/// LIST (one arm of `statement`).
	pub(super) fn parse_list(&mut self, line: usize) -> Result<Stmt, ParseError> {
		let (mut vars, _opts) = self.vars_and_options()?;
		vars.retain(|v| !v.eq_ignore_ascii_case("GRIDTABLE"));
		let mut except = Vec::new();
		if let Some(i) = vars.iter().position(|v| v.eq_ignore_ascii_case("EXCEPT")) {
			if i != 1 || vars[0] != "*" || vars.len() < 3 {
				return Err(self.err_at(
					line,
					"use LIST * EXCEPT followed by variable names".into(),
				));
			}
			except = vars.split_off(2);
			vars.pop();
		}
		Ok(Stmt::List { vars, except })
	}

	/// A RECODE rule's left side: ELSE, a value, or a range `lo - hi`.
	pub(super) fn recode_from(&mut self) -> Result<RecodeFrom, ParseError> {
		if self.is_kw("ELSE") {
			self.pos += 1;
			return Ok(RecodeFrom::Else);
		}
		let lo = self.recode_bound("LOVALUE")?;
		if !self.is_op("-") {
			let lo = lo.ok_or_else(|| {
				self.err("LOVALUE needs a range, e.g. LOVALUE - 10")
			})?;
			return Ok(RecodeFrom::Value(lo));
		}
		self.pos += 1;
		let hi = self.recode_bound("HIVALUE")?;
		Ok(RecodeFrom::Range(lo, hi))
	}

	pub(super) fn recode_bound(&mut self, open_kw: &str) -> Result<Option<Expr>, ParseError> {
		if self.is_kw(open_kw) {
			self.pos += 1;
			return Ok(None);
		}
		Ok(Some(self.unary()?))
	}
}
