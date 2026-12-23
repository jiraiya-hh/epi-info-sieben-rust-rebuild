//! DISPLAY, TYPEOUT, DIALOG, SET and other commands for the output.

use super::*;

impl Parser {
	/// Skip the rest of the line (for unsupported commands and options).
	pub(super) fn rest_of_line(&mut self) {
		while !self.at_eol() {
			self.pos += 1;
		}
		self.skip_newlines();
	}

	/// TYPEOUT's `(BOLD, ITALIC, UNDERLINE)` after the "(", up to ")".
	pub(super) fn typeout_effects(&mut self, style: &mut TypeoutStyle) {
		while !self.at_eol() {
			if self.is_op(",") {
				self.pos += 1;
				continue;
			}
			if self.is_op(")") {
				self.pos += 1;
				break;
			}
			let note = match self.next() {
				Some(Tok::Ident(word)) => {
					let upper = word.to_ascii_uppercase();
					if matches!(upper.as_str(), "BOLD" | "ITALIC" | "UNDERLINE")
					{
						style.effects.push(upper);
						continue;
					}
					word
				}
				Some(t) => describe(&t),
				None => break,
			};
			style.notes.push(format!("{note} is not a TYPEOUT effect; ignored"));
		}
	}

	/// TEXTFONT's colour and size, after the word TEXTFONT.
	pub(super) fn typeout_textfont(&mut self, style: &mut TypeoutStyle) {
		let mut got = false;
		if let Some(Token { tok: Tok::Ident(s) | Tok::Hex(s), .. }) = self.peek() {
			style.color = Some(s.clone());
			self.pos += 1;
			got = true;
		}
		if let Some(size) = self.typeout_size() {
			style.size = Some(size);
			got = true;
		}
		if !got {
			style.notes.push("TEXTFONT needs a colour or a size".into());
		}
	}

	/// TYPEOUT's optional `(BOLD, ITALIC, UNDERLINE)` effects and
	/// `TEXTFONT colour size`. Anything else is kept as a note.
	pub(super) fn typeout_style(&mut self) -> TypeoutStyle {
		let mut style = TypeoutStyle::default();
		while !self.at_eol() {
			if self.is_op("(") {
				self.pos += 1;
				self.typeout_effects(&mut style);
			} else if self.is_kw("TEXTFONT") {
				self.pos += 1;
				self.typeout_textfont(&mut style);
			} else {
				if let Some(t) = self.next() {
					style.notes.push(format!(
						"{} is not a TYPEOUT option; ignored",
						describe(&t)
					));
				}
			}
		}
		style
	}

	/// A whole-number font size, as written: 12, +2, -2.
	pub(super) fn typeout_size(&mut self) -> Option<String> {
		let sign = match self.peek().map(|t| &t.tok) {
			Some(Tok::Op("+")) => {
				self.pos += 1;
				"+"
			}
			Some(Tok::Op("-")) => {
				self.pos += 1;
				"-"
			}
			_ => "",
		};
		match self.peek().map(|t| t.tok.clone()) {
			Some(Tok::Num(n)) if n.fract() == 0.0 => {
				self.pos += 1;
				Some(format!("{sign}{}", n as i64))
			}
			_ => {
				if !sign.is_empty() {
					self.pos -= 1;
				}
				None
			}
		}
	}

	/// PRINTOUT (one arm of `statement`).
	pub(super) fn parse_printout(&mut self) -> Result<Stmt, ParseError> {
		let path = if self.at_eol() {
			None
		} else {
			match self.next() {
				Some(Tok::Str(path) | Tok::Brace(path) | Tok::Ident(path)) => {
					Some(path)
				}
				_ => return Err(self.err("Expected a report file name")),
			}
		};
		self.end_line()?;
		Ok(Stmt::PrintOut(path))
	}

	/// At `OUTTABLE =` (DISPLAY's output table option).
	pub(super) fn is_outtable(&self) -> bool {
		self.is_kw("OUTTABLE")
			&& matches!(self.toks.get(self.pos + 1).map(|t| &t.tok), Some(Tok::Op("=")))
	}

	/// DISPLAY DBVARIABLES' variable names, up to OUTTABLE or the line's end.
	/// `place` finishes the error for anything else ("after LIST").
	pub(super) fn display_vars(
		&mut self,
		line: usize,
		place: &str,
	) -> Result<Vec<String>, ParseError> {
		let mut vars = Vec::new();
		while !self.at_eol() && !self.is_outtable() {
			match self.next() {
				Some(Tok::Ident(v)) => vars.push(v),
				Some(t) => {
					return Err(self.err_at(
						line,
						format!("unexpected {} {place}", describe(&t)),
					))
				}
				None => break,
			}
		}
		Ok(vars)
	}

	/// DISPLAY (one arm of `statement`).
	pub(super) fn parse_display(&mut self, line: usize) -> Result<Stmt, ParseError> {
		let what = self.ident("DBVARIABLES, TABLES or DBVIEWS")?.to_ascii_uppercase();
		if !matches!(what.as_str(), "DBVARIABLES" | "TABLES" | "DBVIEWS") {
			return Err(self.err_at(
				line,
				"DISPLAY needs DBVARIABLES, TABLES or DBVIEWS".into(),
			));
		}
		let mut filter = DisplayFilter::All;
		let mut file = None;
		if what == "DBVARIABLES" {
			if self.is_kw("DEFINE") {
				self.pos += 1;
				filter = DisplayFilter::Define;
			} else if self.is_kw("FIELDVAR") {
				self.pos += 1;
				filter = DisplayFilter::FieldVar;
			} else if self.is_kw("LIST") {
				self.pos += 1;
				filter =
					DisplayFilter::List(self.display_vars(line, "after LIST")?);
			} else {
				let vars = self.display_vars(line, "in DISPLAY DBVARIABLES")?;
				if !vars.is_empty() {
					filter = DisplayFilter::List(vars);
				}
			}
		} else if !self.at_eol() && !self.is_outtable() {
			match self.next() {
				Some(Tok::Brace(p)) | Some(Tok::Str(p)) | Some(Tok::Ident(p)) => {
					file = Some(p)
				}
				Some(t) => {
					return Err(self.err_at(
						line,
						format!(
							"unexpected {} in DISPLAY {what}",
							describe(&t)
						),
					))
				}
				None => {}
			}
		}
		let mut out_table = None;
		if self.is_outtable() {
			self.pos += 2;
			out_table = Some(self.ident("the output table name")?);
		}
		self.end_line()?;
		Ok(Stmt::Display { what, filter, file, out_table })
	}

	/// HIDE / UNHIDE (one arm of `statement`).
	pub(super) fn parse_hide(&mut self, cmd: &str) -> Result<Stmt, ParseError> {
		let hide = cmd.eq_ignore_ascii_case("HIDE");
		let mut except = false;
		if self.is_op("*") {
			self.pos += 1;
			if self.is_kw("EXCEPT") {
				self.pos += 1;
				except = true;
			} else {
				except = true; // * alone: all (except nothing)
			}
		}
		let mut vars = Vec::new();
		while !self.at_eol() {
			vars.push(self.ident("a variable")?);
		}
		self.skip_newlines();
		Ok(Stmt::Hide { vars, except, hide })
	}

	/// The DIALOG kind named by `word` (NUMERIC, YN, DBVALUES ...).
	pub(super) fn dialog_kind(
		&mut self,
		line: usize,
		word: &str,
	) -> Result<DialogKind, ParseError> {
		Ok(match word {
			"NUMERIC" => DialogKind::Number,
			"TEXTINPUT" => DialogKind::Text,
			"YN" => DialogKind::YesNo,
			"DATEFORMAT" => DialogKind::Date,
			"DATETIMEFORMAT" => DialogKind::DateTime,
			"TIMEFORMAT" => DialogKind::Time,
			"DBVARIABLES" => DialogKind::Variables,
			"DBVIEWS" => DialogKind::Forms,
			"DATABASES" | "READ" => DialogKind::File { write: false, extensions: Vec::new() },
			"WRITE" => DialogKind::File { write: true, extensions: Vec::new() },
			"DBVALUES" => {
				// DBVALUES table variable: the variable's values
				let a = self.ident("a table and a variable after DBVALUES")?;
				let b = match self.peek() {
					Some(Token { tok: Tok::Ident(b), .. }) if !b.eq_ignore_ascii_case("TITLETEXT") => {
						let b = b.clone();
						self.pos += 1;
						b
					}
					_ => a.clone(),
				};
				DialogKind::Values { table: a, variable: b }
			}
			_ => return Err(self.err_at(line, format!("DIALOG: unknown kind {word} (NUMERIC, TEXTINPUT, YN, DATEFORMAT, DBVALUES, DBVARIABLES, READ, WRITE or a list of \"choices\")"))),
		})
	}

	/// What a DIALOG with a variable asks for: a kind word (with its mask or
	/// file filter), a list of "choices", or a number when nothing follows.
	pub(super) fn dialog_var_kind(&mut self, line: usize) -> Result<DialogKind, ParseError> {
		let word = match self.peek() {
			Some(Token { tok: Tok::Ident(w), .. })
				if !w.eq_ignore_ascii_case("TITLETEXT") =>
			{
				Some(w.to_ascii_uppercase())
			}
			_ => None,
		};
		if let Some(w) = word {
			self.pos += 1;
			let word = w.to_ascii_uppercase();
			let kind = self.dialog_kind(line, &word)?;
			// a mask or file filter in quotes
			let filter = match self.peek() {
				Some(Token { tok: Tok::Str(f), .. }) => {
					let f = f.clone();
					self.pos += 1;
					f
				}
				_ => String::new(),
			};
			let DialogKind::File { write, .. } = kind else { return Ok(kind) };
			let extensions = if word == "DATABASES" {
				["db", "sqlite", "mdb", "accdb", "prj"]
					.into_iter()
					.map(str::to_string)
					.collect()
			} else {
				file_extensions(&filter)
			};
			return Ok(DialogKind::File { write, extensions });
		}
		if !matches!(self.peek(), Some(Token { tok: Tok::Str(_), .. })) {
			return Ok(DialogKind::Number); // a variable alone: a number, as in Epi Info
		}
		let mut choices = Vec::new();
		while let Some(Token { tok: Tok::Str(c), .. }) = self.peek() {
			choices.push(c.clone());
			self.pos += 1;
			if self.is_op(",") {
				self.pos += 1;
			}
		}
		Ok(DialogKind::Choice(choices))
	}

	/// DIALOG (one arm of `statement`).
	pub(super) fn parse_dialog(&mut self, line: usize) -> Result<Stmt, ParseError> {
		let prompt = match self.next() {
			Some(Tok::Str(t)) => t,
			_ => {
				return Err(self.err_at(
					line,
					"DIALOG needs a message in quotes, e.g. DIALOG \"Year?\" YEAR NUMERIC".into(),
				))
			}
		};
		let mut title = None;
		let mut var = None;
		let mut kind = DialogKind::Message;
		if let Some(Token { tok: Tok::Ident(v), .. }) = self.peek() {
			if !v.eq_ignore_ascii_case("TITLETEXT") {
				var = Some(v.clone());
				self.pos += 1;
				kind = self.dialog_var_kind(line)?;
			}
		}
		if self.is_kw("TITLETEXT") {
			self.pos += 1;
			if self.is_op("=") {
				self.pos += 1;
			}
			match self.next() {
				Some(Tok::Str(t)) => title = Some(t),
				_ => {
					return Err(self.err_at(
						line,
						"TITLETEXT needs a title in quotes".into(),
					))
				}
			}
		}
		self.skip_newlines();
		Ok(Stmt::Dialog { prompt, var, kind, title })
	}

	/// SET (one arm of `statement`).
	pub(super) fn parse_set(&mut self, line: usize) -> Result<Stmt, ParseError> {
		let mut opts = Vec::new();
		while !self.at_eol() {
			let key =
				match self.next() {
					Some(Tok::Ident(k)) => k.to_ascii_uppercase(),
					Some(Tok::Yes) => "(+)".into(),
					Some(Tok::No) => "(-)".into(),
					Some(Tok::Missing) => "(.)".into(),
					_ => return Err(self.err_at(
						line,
						"SET needs option = value, e.g. SET MISSING = ON"
							.into(),
					)),
				};
			if !self.is_op("=") {
				return Err(self
					.err_at(line, format!("SET {key} needs = and a value, e.g. SET {key} = ON")));
			}
			self.pos += 1;
			let mut vals = Vec::new();
			loop {
				match self.next() {
					Some(Tok::Ident(v)) | Some(Tok::Str(v)) => vals.push(v),
					Some(Tok::Num(n)) => vals.push(n.to_string()),
					_ => {
						return Err(self.err_at(
							line,
							format!("SET {key} = needs a value"),
						))
					}
				}
				if self.is_op(",") {
					self.pos += 1;
				} else {
					break;
				}
			}
			if key == "TIMING"
				&& !matches!(&vals[..], [value] if value.eq_ignore_ascii_case("ON") || value.eq_ignore_ascii_case("OFF"))
			{
				return Err(self.err_at(line, "SET TIMING is ON or OFF".into()));
			}
			opts.push((key, vals));
		}
		self.skip_newlines();
		Ok(Stmt::Set(opts))
	}

	/// ROUTEOUT (one arm of `statement`).
	pub(super) fn parse_routeout(&mut self, line: usize) -> Result<Stmt, ParseError> {
		let path =
			match self.next() {
				Some(Tok::Brace(p)) | Some(Tok::Str(p)) => p,
				_ => return Err(self.err_at(
					line,
					"ROUTEOUT needs a file, e.g. ROUTEOUT {results.html}"
						.into(),
				)),
			};
		let append = self.is_kw("APPEND");
		self.rest_of_line();
		Ok(Stmt::RouteOut { path, append })
	}

	/// HEADER (one arm of `statement`).
	pub(super) fn parse_header(&mut self, line: usize) -> Result<Stmt, ParseError> {
		let level = match self.next() {
			Some(Tok::Num(n)) => n as u32,
			_ => return Err(self.err_at(
				line,
				"HEADER needs a level and text, e.g. HEADER 1 \"Outbreak report\""
					.into(),
			)),
		};
		let text = match self.next() {
			Some(Tok::Str(t)) => t,
			_ => return Err(self.err_at(line, "HEADER needs \"text\"".into())),
		};
		self.rest_of_line();
		Ok(Stmt::Header { level, text })
	}

	/// RUNPGM / RUN (one arm of `statement`).
	pub(super) fn parse_runpgm(&mut self, line: usize) -> Result<Stmt, ParseError> {
		let first = match self.next() {
			Some(Tok::Brace(p)) | Some(Tok::Str(p)) => p,
			_ => return Err(self.err_at(
				line,
				"RUNPGM needs a program file or name, e.g. RUNPGM {clean.pgm} or RUNPGM \"Clean\""
					.into(),
			)),
		};
		// RUNPGM {project}:name runs a program saved in a project
		let which = if self.is_op(":") {
			self.pos += 1;
			let name = match self.next() {
				Some(Tok::Str(n)) | Some(Tok::Ident(n)) | Some(Tok::Brace(n)) => n,
				_ => return Err(self.err("expected the program name after ':'")),
			};
			RunPgm::Project { project: first, name }
		} else {
			RunPgm::File(first)
		};
		self.rest_of_line();
		Ok(Stmt::RunPgm(which))
	}

	/// TYPEOUT (one arm of `statement`).
	pub(super) fn parse_typeout(&mut self, line: usize) -> Result<Stmt, ParseError> {
		let stmt = match self.next() {
			Some(Tok::Brace(p)) => {
				let style = self.typeout_style();
				Stmt::TypeoutFile { path: p, style }
			}
			Some(Tok::Str(text)) => {
				let style = self.typeout_style();
				Stmt::Typeout { text, style }
			}
			_ => {
				return Err(self
					.err_at(line, "TYPEOUT needs \"text\" or {file}".into()))
			}
		};
		self.skip_newlines();
		Ok(stmt)
	}
}
