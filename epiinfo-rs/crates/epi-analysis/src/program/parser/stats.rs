//! FREQ, TABLES, MEANS, models and GRAPH.

use super::*;

impl Parser {
	fn model_option(&self, cmd: &str) -> Option<&'static str> {
		[
			"PVALUE",
			"PSUVAR",
			"CHECKS",
			"NOINTERCEPT",
			"MATCHVAR",
			"WEIGHTVAR",
			"TITLETEXT",
			"OUTTABLE",
		]
		.into_iter()
		.find(|o| {
			let assignment = matches!(
				self.toks.get(self.pos + 1),
				Some(Token { tok: Tok::Op("="), .. })
			);
			self.is_kw(o)
				&& (*o == "NOINTERCEPT" || assignment)
				&& (*o != "PSUVAR" || cmd == "LOGISTIC")
		})
	}

	/// LOGISTIC ILL = VANILLA (AGEGROUP) VANILLA*SEX PVALUE=95%, and
	/// REGRESS with the same terms and options
	pub(super) fn model(&mut self, line: usize, cmd: &str) -> Result<Stmt, ParseError> {
		let outcome = self.ident("the outcome variable")?;
		self.expect_op("=")?;
		let (mut terms, mut confidence, mut match_var, mut weight, mut intercept) =
			(Vec::new(), 0.95, None, None, true);
		let (mut residuals, mut checks) = (false, false);
		while !self.at_eol() {
			if self.is_kw("RESIDUALS") {
				if cmd != "REGRESS" {
					return Err(self.err("RESIDUALS requires REGRESS"));
				}
				self.pos += 1;
				residuals = true;
				continue;
			}
			let opt = self.model_option(cmd);
			match opt {
				Some("NOINTERCEPT") if matches!(cmd, "LOGISTIC" | "REGRESS") => {
					self.pos += 1;
					intercept = false;
				}
				Some("CHECKS") => checks = self.checks_option()?,
				Some("PSUVAR") => {
					return Err(self
						.err("LOGISTIC cannot fit complex samples. \
						Checks are for ordinary logistic regression only."));
				}
				Some("PVALUE") => {
					self.pos += 2;
					let Some(Tok::Num(v)) = self.next() else {
						return Err(self.err("PVALUE needs a confidence level, e.g. PVALUE=95%"));
					};
					let pct = self.is_op("%");
					if pct {
						self.pos += 1;
					}
					confidence = if pct || v > 1.0 { v / 100.0 } else { v };
					if !(confidence > 0.0 && confidence < 1.0) {
						return Err(self
							.err("PVALUE must be between 0 and 100%"));
					}
				}
				Some("MATCHVAR") if cmd == "LOGISTIC" => {
					self.pos += 2;
					match_var = Some(self
						.ident("the match variable, e.g. MATCHVAR=PAIR")?);
				}
				Some("WEIGHTVAR") => {
					self.pos += 2;
					weight = Some(self.ident(
						"the weight variable, e.g. WEIGHTVAR=COUNT",
					)?);
				}
				Some("TITLETEXT") => {
					self.pos += 2;
					self.next();
				}
				Some(o) => {
					// not run yet: skipped with a note, like other commands
					self.rest_of_line();
					return Ok(Stmt::Unsupported {
						command: format!("{cmd} with {o}"),
						line,
					});
				}
				None => {
					terms.push(self.model_term()?);
				}
			}
		}
		self.skip_newlines();
		if terms.is_empty() {
			return Err(self.err_at(
				line,
				format!("{cmd} needs terms after the =, e.g. {cmd} ILL = VANILLA AGE"),
			));
		}
		Ok(if cmd == "REGRESS" {
			Stmt::Regress {
				outcome,
				terms,
				confidence,
				weight,
				intercept,
				residuals,
				checks,
			}
		} else {
			Stmt::Logistic(LogisticSpec {
				checks,
				outcome,
				terms,
				confidence,
				match_var,
				weight,
				intercept,
			})
		})
	}

	pub(super) fn model_term(&mut self) -> Result<crate::TermSpec, ParseError> {
		let mut vars = vec![self.model_var()?];
		while self.is_op("*") {
			self.pos += 1;
			vars.push(self.model_var()?);
		}
		Ok(crate::TermSpec { vars })
	}

	fn model_var(&mut self) -> Result<crate::model::ModelVar, ParseError> {
		let discrete = self.is_op("(");
		self.pos += usize::from(discrete);
		let name = self.ident("a variable")?;
		let reference = if discrete && self.is_op(",") {
			self.pos += 1;
			if !self.is_kw("REF") {
				return Err(self.err("Use REF to choose the comparison group."));
			}
			self.pos += 1;
			self.expect_op("=")?;
			Some(self.reference_value()?)
		} else {
			None
		};
		if discrete {
			self.expect_op(")")?;
		}
		Ok(crate::model::ModelVar { name, discrete, reference })
	}

	fn reference_value(&mut self) -> Result<String, ParseError> {
		let error = "Give the comparison group, for example REF=2 or REF=\"Diploma\".";
		match self.next() {
			Some(Tok::Yes) => Ok("Yes".into()),
			Some(Tok::No) => Ok("No".into()),
			Some(Tok::Str(s) | Tok::Ident(s)) => Ok(s),
			Some(Tok::Num(n)) => Ok(epi_data::number_text(n)),
			Some(Tok::Op("-")) => match self.next() {
				Some(Tok::Num(n)) => Ok(epi_data::number_text(-n)),
				_ => Err(self.err(error)),
			},
			_ => Err(self.err(error)),
		}
	}

	/// The failure value after a status variable: (1), ("dead"), (+), (-)
	pub(super) fn failure_value(&mut self, cmd: &str) -> Result<String, ParseError> {
		Ok(match self.next() {
			Some(Tok::Yes) => "(+)".to_string(),
			Some(Tok::No) => "(-)".to_string(),
			Some(Tok::Op("(")) => {
				let v = match self.next() {
					Some(Tok::Num(n)) => n.to_string(),
					Some(Tok::Str(s)) | Some(Tok::Ident(s)) => s,
					Some(Tok::Op("-")) => match self.next() {
						Some(Tok::Num(n)) => (-n).to_string(),
						_ => return Err(self.err("expected the failure value, e.g. (1)")),
					},
					_ => return Err(self.err("expected the failure value, e.g. (1)")),
				};
				self.expect_op(")")?;
				v
			}
			_ => return Err(self.err(format!("{cmd} needs the failure value in brackets after the status variable, e.g. CENSORED (0)"))),
		})
	}

	/// GRAPH DATEONSET * ILL GRAPHTYPE="Epi Curve" INTERVAL="1 Hours" STRATAVAR=SEX TITLETEXT="..."
	pub(super) fn graph(&mut self, line: usize) -> Result<Stmt, ParseError> {
		let mut g = GraphSpec {
			var: self.ident("the variable to graph")?,
			..Default::default()
		};
		// further main variables (GRAPH AGE DOSE GRAPHTYPE="Scatter")
		while let Some(Token { tok: Tok::Ident(s), .. }) = self.peek() {
			if matches!(
				self.toks.get(self.pos + 1),
				Some(Token { tok: Tok::Op("="), .. })
			) {
				break;
			}
			g.more.push(s.clone());
			self.pos += 1;
		}
		if self.is_op("*") {
			self.pos += 1;
			g.by = Some(self.ident("the variable after '*'")?);
		}
		while !self.at_eol() {
			let name = match self.next() {
				Some(Tok::Ident(s)) => s.to_ascii_uppercase(),
				Some(t) => {
					return Err(self.err(format!(
						"unexpected {} in GRAPH",
						describe(&t)
					)))
				}
				None => break,
			};
			if !self.is_op("=") {
				continue; // flags such as THREED alone
			}
			self.pos += 1;
			let value = match self.next() {
				Some(Tok::Str(s)) | Some(Tok::Ident(s)) => s,
				Some(Tok::Num(n)) => n.to_string(),
				Some(Tok::Yes) => "(+)".into(),
				Some(Tok::No) => "(-)".into(),
				_ => return Err(self.err(format!("{name} needs a value"))),
			};
			match name.as_str() {
				"REFERENCE" => g.growth.reference = value,
				"INDICATOR" => g.growth.indicator = value,
				"SEX" => g.growth.sex = value,
				"CHILD" => g.growth.child = value,
				"CHILDNAME" => g.growth.name = value,
				"IDFIELD" => g.growth.id_field = value,
				"GRAPHTYPE" => g.kind = value,
				"STRATAVAR" => g.strata = Some(value),
				"TITLETEXT" => g.title = Some(value),
				"XTITLE" => g.x_title = Some(value),
				"YTITLE" => g.y_title = Some(value),
				"INTERVAL" => g.interval = Some(value),
				"STARTFROM" => g.start = Some(value),
				"WEIGHTVAR" => g.weight = Some(value),
				_ => {} // DATEFORMAT, THREED, TEMPLATE, ...: display only
			}
		}
		self.skip_newlines();
		if g.kind.is_empty() {
			return Err(self.err_at(
				line,
				"GRAPH needs GRAPHTYPE, e.g. GRAPHTYPE=\"Epi Curve\"".into(),
			));
		}
		Ok(Stmt::Graph(g))
	}

	/// SUMMARIZE N::COUNT(), MeanAge::AVG(AGE) TO ByVillage STRATAVAR=VILLAGE
	pub(super) fn summarize(&mut self, line: usize) -> Result<Stmt, ParseError> {
		let mut aggs = Vec::new();
		while !self.is_kw("TO") {
			if self.at_eol() {
				return Err(self.err_at(
					line,
					"SUMMARIZE needs TO and a table name, e.g. SUMMARIZE N::COUNT() TO Counts"
						.into(),
				));
			}
			if self.is_op(",") {
				self.pos += 1;
				continue;
			}
			let name = self.ident("a name for the result, e.g. N::COUNT()")?;
			self.double_colon()?;
			let func = self.ident(
				"a function: COUNT, SUM, AVG, MIN, MAX, FIRST, LAST, STDEV, VAR",
			)?;
			self.expect_op("(")?;
			let var = if self.is_op(")") {
				None
			} else {
				Some(self.ident("a variable")?)
			};
			self.expect_op(")")?;
			aggs.push(crate::combine::Aggregate { name, func, var });
		}
		self.pos += 1; // TO
		let to = self.ident("the table name after TO")?;
		let (mut strata, mut weight) = (Vec::new(), None);
		while !self.at_eol() {
			if self.is_kw("STRATAVAR") {
				self.pos += 1;
				self.expect_op("=")?;
				while matches!(self.peek(), Some(Token { tok: Tok::Ident(_), .. }))
					&& !self.is_kw("WEIGHTVAR")
				{
					strata.push(self.ident("a variable")?);
				}
			} else if self.is_kw("WEIGHTVAR") {
				self.pos += 1;
				self.expect_op("=")?;
				weight = Some(self.ident("the weight variable")?);
			} else {
				return Err(self.err(
					"expected STRATAVAR= or WEIGHTVAR= after the table name",
				));
			}
		}
		self.skip_newlines();
		if aggs.is_empty() {
			return Err(self.err_at(
				line,
				"SUMMARIZE needs at least one result, e.g. N::COUNT()".into(),
			));
		}
		Ok(Stmt::Summarize { aggs, to, strata, weight })
	}

	/// COXPH SURVIVAL_TIME = CLINIC (DOSE) PRISON * STATUS (1) [STRATAVAR=CLINIC] [PVALUE=95%]
	pub(super) fn coxph(&mut self, line: usize) -> Result<Stmt, ParseError> {
		let time = self.ident("the survival time variable")?;
		self.expect_op("=")?;
		let (mut terms, mut time_fns) = (Vec::new(), Vec::new());
		while !self.is_op("*") {
			if self.at_eol() {
				return Err(self.err("COXPH needs '*' and the status variable after the terms, e.g. COXPH TIME = AGE * DIED (1)"));
			}
			terms.push(crate::TermSpec { vars: vec![self.model_var()?] });
			// AGE :LN(STIME): — a time function (extended Cox model)
			time_fns.push(if self.is_op(":") {
				self.pos += 1;
				let start = self.pos;
				let expr = self.expr()?;
				let text = tokens_text(&self.toks[start..self.pos]);
				if !self.is_op(":") {
					return Err(
						self.err("a COXPH time function ends with ':', e.g. AGE :LN(STIME):")
					);
				}
				self.pos += 1;
				Some(crate::TimeFunction { expr, text })
			} else {
				None
			});
		}
		self.pos += 1; // '*'
		let status = self.ident("the status (censoring) variable")?;
		let failure = self.failure_value("COXPH")?;
		let (mut strata, mut confidence, mut weight) = (Vec::new(), 0.95, None);
		let mut checks = false;
		const OPTS: [&str; 10] = [
			"CHECKS",
			"STRATAVAR",
			"PVALUE",
			"WEIGHTVAR",
			"TIMEUNIT",
			"GRAPHTYPE",
			"OUTTABLE",
			"GRAPH",
			"DIALOG",
			"SHOWOBSERVED",
		];
		while !self.at_eol() {
			if self.is_kw("STRATAVAR") {
				self.pos += 1;
				self.expect_op("=")?;
				while !self.at_eol() && !OPTS.iter().any(|o| self.is_kw(o)) {
					strata.push(self.ident("a stratum variable")?);
				}
			} else if self.is_kw("CHECKS") {
				checks = self.checks_option()?;
			} else if self.is_kw("PVALUE") {
				self.pos += 2;
				let Some(Tok::Num(v)) = self.next() else {
					return Err(self.err(
						"PVALUE needs a confidence level, e.g. PVALUE=95%",
					));
				};
				let pct = self.is_op("%");
				if pct {
					self.pos += 1;
				}
				confidence = if pct || v > 1.0 { v / 100.0 } else { v };
			} else if self.is_kw("WEIGHTVAR") {
				self.pos += 1;
				self.expect_op("=")?;
				weight = Some(self.ident("the weight variable")?);
			} else {
				self.pos += 1; // display options
			}
		}
		self.skip_newlines();
		if terms.is_empty() {
			return Err(self.err_at(line, "COXPH needs at least one term".into()));
		}
		Ok(Stmt::CoxPh(CoxPhSpec {
			checks,
			time,
			terms,
			time_fns,
			status,
			failure,
			strata,
			confidence,
			weight,
		}))
	}

	/// KMSURVIVAL SURVTIME = TREATMENT * CENSORED (0) [TIMEUNIT="weeks"] ...
	pub(super) fn kmsurvival(&mut self, _line: usize) -> Result<Stmt, ParseError> {
		let time = self.ident("the survival time variable")?;
		self.expect_op("=")?;
		let group = self.ident("the group variable")?;
		self.expect_op("*")?;
		let status = self.ident("the status (censoring) variable")?;
		let failure = self.failure_value("KMSURVIVAL")?;
		// options: TIMEUNIT, GRAPHTYPE, TITLETEXT only change the display;
		let (mut weight, mut out) = (None, None);
		while !self.at_eol() {
			if self.is_kw("OUTTABLE")
				&& matches!(
					self.toks.get(self.pos + 1),
					Some(Token { tok: Tok::Op("="), .. })
				) {
				self.pos += 2;
				out = Some(self.ident("the output table name")?);
				continue;
			}
			if self.is_kw("WEIGHTVAR")
				&& matches!(
					self.toks.get(self.pos + 1),
					Some(Token { tok: Tok::Op("="), .. })
				) {
				self.pos += 2;
				weight = Some(self.ident("the weight variable")?);
				continue;
			}
			self.pos += 1;
		}
		self.skip_newlines();
		Ok(Stmt::KmSurvival(KmSurvivalSpec { time, group, status, failure, weight, out }))
	}

	/// TABLE1 variables [BY group] [STATISTIC=MEDIAN] [PVALUE].
	pub(super) fn parse_table1(&mut self) -> Result<Stmt, ParseError> {
		let line = self.line();
		let mut vars = Vec::new();
		while !self.at_eol()
			&& !self.is_kw("BY") && !self.is_kw("STATISTIC")
			&& !self.is_kw("PVALUE")
		{
			let grouped = self.is_op("(");
			if grouped
				&& matches!(
					self.toks.get(self.pos + 2).map(|t| &t.tok),
					Some(Tok::Op(","))
				) {
				return Err(
					self.err("TABLE1 counts groups. Use REF only in a model.")
				);
			}
			vars.push(self.base_term().map_err(|e| {
				if grouped {
					let message = "Put one name in each pair of brackets, as in (A) (B).";
					self.err_at(line, message.into())
				} else {
					e
				}
			})?);
		}
		if vars.is_empty() {
			return Err(self.err_at(line, "TABLE1 needs at least one variable".into()));
		}
		let by = if self.is_kw("BY") {
			self.pos += 1;
			Some(self.ident("a group variable")?)
		} else {
			None
		};
		let mut pvalue = self.is_kw("PVALUE");
		self.pos += usize::from(pvalue);
		let median = if self.is_kw("STATISTIC") {
			self.pos += 1;
			if !self.is_op("=") {
				return Err(self.err_at(line, "expected STATISTIC=MEDIAN".into()));
			}
			self.pos += 1;
			if !self.is_kw("MEDIAN") {
				return Err(self.err_at(line, "expected STATISTIC=MEDIAN".into()));
			}
			self.pos += 1;
			true
		} else {
			false
		};
		if !pvalue && self.is_kw("PVALUE") {
			self.pos += 1;
			pvalue = true;
		}
		self.end_line()?;
		Ok(Stmt::Table1 { vars, by, median, pvalue })
	}

	pub(super) fn parse_describe(&mut self) -> Result<Stmt, ParseError> {
		let mut vars = Vec::new();
		if self.is_op("*") {
			self.pos += 1;
			vars.push("*".into());
		} else {
			while !self.at_eol() && !self.is_kw("BY") {
				vars.push(self.ident("a variable name")?);
			}
		}
		let by = if self.is_kw("BY") {
			self.pos += 1;
			Some(self.ident("a group variable")?)
		} else {
			None
		};
		self.end_line()?;
		Ok(Stmt::Describe { vars, by })
	}

	/// MATCH (one arm of `statement`).
	pub(super) fn parse_match(&mut self, line: usize) -> Result<Stmt, ParseError> {
		let exposure =
			self.ident("an exposure, e.g. MATCH EXPOSED CASE MATCHVAR = SETID")?;
		let outcome = self.ident(
			"an outcome (cases = Yes), e.g. MATCH EXPOSED CASE MATCHVAR = SETID",
		)?;
		let mut match_vars = Vec::new();
		while !self.at_eol() {
			if self.is_kw("MATCHVAR") {
				self.pos += 1;
				if self.is_op("=") {
					self.pos += 1;
				}
				while !self.at_eol() && !self.is_kw("WEIGHTVAR") {
					match_vars.push(self.ident("a matching variable")?);
				}
			} else if self.is_kw("WEIGHTVAR") {
				return Err(self.err_at(
					line,
					"MATCH does not take WEIGHTVAR (each record is one person)"
						.into(),
				));
			} else {
				return Err(self.err_at(
					line,
					"MATCH: after the outcome comes MATCHVAR = the set variable".into(),
				));
			}
		}
		self.skip_newlines();
		if match_vars.is_empty() {
			return Err(self.err_at(
				line,
				"MATCH needs MATCHVAR = the variable naming each matched set"
					.into(),
			));
		}
		Ok(Stmt::Match { exposure, outcome, match_vars })
	}

	/// Variable names, with STRATAVAR=x (other NAME=value options ignored).
	/// Variables, then NAME=value options (names upper-cased).
	pub(super) fn vars_and_options(&mut self) -> Result<(Vec<String>, Options), ParseError> {
		let (mut vars, mut opts) = (Vec::new(), Vec::new());
		while !self.at_eol() {
			if self.is_op("*") {
				self.pos += 1;
				vars.push("*".into());
				continue;
			}
			let name = self.ident("a variable name")?;
			if self.is_op("=") {
				self.pos += 1;
				let value = match self.next() {
					Some(Tok::Ident(s)) | Some(Tok::Str(s))
					| Some(Tok::Brace(s)) => s,
					Some(Tok::Num(n)) => n.to_string(),
					_ => {
						return Err(self.err(format!(
							"expected a value after {name}="
						)))
					}
				};
				opts.push((name.to_ascii_uppercase(), value));
			} else {
				vars.push(name);
			}
		}
		self.skip_newlines();
		Ok((vars, opts))
	}

	/// CORRELATE: names only. A weight is refused, so that nobody believes it
	/// was used.
	pub(super) fn correlate(&mut self) -> Result<Stmt, ParseError> {
		let line = self.line();
		let (vars, opts) = self.vars_and_options()?;
		if !opts.is_empty() {
			return Err(self.err_at(
				line,
				"CORRELATE does not accept weights or other options.".into(),
			));
		}
		if vars.len() < 2 || vars.iter().any(|v| v == "*") {
			return Err(self.err_at(
				line,
				"CORRELATE needs at least two named variables.".into(),
			));
		}
		for (i, name) in vars.iter().enumerate() {
			if vars[..i].iter().any(|v| v.eq_ignore_ascii_case(name)) {
				return Err(
					self.err_at(line, format!("CORRELATE lists {name} twice."))
				);
			}
		}
		Ok(Stmt::Correlate(vars))
	}

	pub(super) fn ttest(&mut self) -> Result<Stmt, ParseError> {
		let first = self.ident("the first paired variable")?;
		let second = self.ident("the second paired variable")?;
		let checks = self.is_kw("CHECKS") && self.checks_option()?;
		self.end_line()?;
		Ok(Stmt::TTest { first, second, checks })
	}

	/// CHECKS=ON or CHECKS=OFF.
	fn checks_option(&mut self) -> Result<bool, ParseError> {
		self.pos += 1;
		self.expect_op("=")?;
		let value = self.ident("ON or OFF after CHECKS=")?;
		on_or_off(&value).ok_or_else(|| self.err("write CHECKS=ON or CHECKS=OFF"))
	}

	/// FREQ / TABLES / MEANS: the plain statement, its complex-sample form
	/// (PSUVAR=), or a note for weights alone (not run yet).
	pub(super) fn analysis(&mut self, line: usize, cmd: &str) -> Result<Stmt, ParseError> {
		let (vars, opts) = self.vars_and_options()?;
		let opt = |n: &str| opts.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone());
		let (strata, weight, psu) = (opt("STRATAVAR"), opt("WEIGHTVAR"), opt("PSUVAR"));
		let design = psu.map(|psu| crate::complex::SurveySpec {
			psu,
			strata: strata.clone(),
			weight: weight.clone(),
		});
		// without PSUVAR, WEIGHTVAR counts records (frequency weights)
		let fweight = if design.is_none() { weight.clone() } else { None };
		match cmd {
			"FREQ" => {
				let mut vars = vars;
				let mut except = Vec::new();
				if let Some(i) =
					vars.iter().position(|v| v.eq_ignore_ascii_case("EXCEPT"))
				{
					if i != 1 || vars[0] != "*" || vars.len() < 3 {
						return Err(self
							.err_at(line, "use FREQ * EXCEPT followed by variable names".into()));
					}
					except = vars.split_off(2);
					vars.pop();
				}
				Ok(match design {
					Some(d) => Stmt::CsFreq { vars, except, design: d },
					None => {
						Stmt::Freq { vars, except, strata, weight: fweight }
					}
				})
			}
			"TABLES" => match (&vars[..], design) {
				([e, o], Some(d)) => Ok(Stmt::CsTables {
					exposure: e.clone(),
					outcome: o.clone(),
					design: d,
				}),
				(_, Some(_)) => Err(self.err_at(
					line,
					"TABLES with PSUVAR takes one exposure and one outcome"
						.into(),
				)),
				// the last variable is the outcome; each one before it is an exposure
				([e, rest @ .., o], None) => Ok(Stmt::Tables(TablesSpec {
					force_exact: opt("EXACT")
						.is_some_and(|v| v.eq_ignore_ascii_case("ON")),
					exposure: e.clone(),
					outcome: o.clone(),
					strata,
					weight: fweight,
					more: rest.to_vec(),
				})),
				_ => Err(self.err_at(
					line,
					"TABLES needs an exposure and an outcome".into(),
				)),
			},
			_ => {
				let (var, by) = match &vars[..] {
					[v] => (v.clone(), None),
					[v, b] => (v.clone(), Some(b.clone())),
					_ => {
						return Err(self.err_at(
							line,
							"MEANS needs a variable and, optionally, a grouping variable".into(),
						))
					}
				};
				let checks = match opt("CHECKS") {
					Some(v) => on_or_off(&v).ok_or_else(|| {
						self.err_at(
							line,
							"write CHECKS=ON or CHECKS=OFF".into(),
						)
					})?,
					None => false,
				};
				if checks && (by.is_none() || design.is_some()) {
					return Err(self.err_at(
						line,
						"CHECKS=ON needs a grouping variable, and does not work with PSUVAR".into(),
					));
				}
				Ok(match design {
					Some(d) => Stmt::CsMeans { var, by, design: d },
					None => Stmt::Means {
						var,
						by,
						weight: fweight,
						strata,
						out: opt("OUTTABLE"),
						checks,
					},
				})
			}
		}
	}
}

fn on_or_off(value: &str) -> Option<bool> {
	match value.to_ascii_uppercase().as_str() {
		"ON" => Some(true),
		"OFF" => Some(false),
		_ => None,
	}
}
