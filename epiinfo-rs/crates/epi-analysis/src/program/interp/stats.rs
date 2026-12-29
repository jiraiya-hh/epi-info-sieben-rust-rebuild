//! Frequencies, tables, means and models.

use super::*;

impl Session {
	pub(super) fn cmd_cs_freq(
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

	pub(super) fn cmd_cs_means(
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

	pub(super) fn cmd_cs_tables(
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

	pub(super) fn cmd_match(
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

	/// Freq command (one arm of `exec`).
	pub(super) fn cmd_freq(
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
	pub(super) fn cmd_tables(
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
						end_line: line,
						dates: Vec::new(),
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
							end_line: line,
							dates: Vec::new(),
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
	pub(super) fn attack_rate_table(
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

	/// Summarize command (one arm of `exec`).
	pub(super) fn cmd_summarize(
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
			summary_text(&t, strata.len(), epi_data::DateOrder::YearMonthDay)
		));
		self.tables.retain(|(n, _)| !n.eq_ignore_ascii_case(to));
		self.tables.push((to.to_string(), t));
		Ok(())
	}

	pub(super) fn cmd_table1(
		&mut self,
		line: usize,
		vars: &[(String, bool)],
		by: Option<&str>,
		median: bool,
		pvalue: bool,
	) -> Result<(), RunError> {
		let names: Vec<_> =
			vars.iter().map(|(v, _)| Some(v.as_str())).chain([by]).collect();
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
		if let Some(note) =
			crate::codes::note(&data, vars.iter().map(|(v, g)| (v, *g)), true)
		{
			self.say(note);
		}
		Ok(())
	}

	pub(super) fn cmd_describe(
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
	pub(super) fn cmd_means(
		&mut self,
		line: usize,
		var: &str,
		by: &Option<String>,
		(weight, strata): (&Option<String>, &Option<String>),
		out: &Option<String>,
		checks: bool,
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
				if let (true, Some(by)) = (checks, &m.by) {
					self.group_checks(&part, field, by).map_err(&fail)?;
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

	/// CHECKS=ON of MEANS: the numbers, then the pictures.
	fn group_checks(&mut self, data: &Dataset, field: &str, by: &str) -> Result<(), String> {
		let c = crate::checks::group_checks(data, field, by).map_err(|e| e.to_string())?;
		self.say(report::group_checks(&c));
		for chart in c.plots {
			self.add_graph(chart);
		}
		Ok(())
	}

	/// CORRELATE: the table, and for one pair its scatter plot.
	pub(super) fn cmd_correlate(
		&mut self,
		line: usize,
		vars: &[String],
	) -> Result<(), RunError> {
		let fail = |message| RunError { line, message };
		let names: Vec<_> = vars.iter().map(|v| Some(v.as_str())).collect();
		let cur = self.current_of(line, &names)?;
		let columns = vars
			.iter()
			.map(|name| crate::correlate::numbers(&cur, name))
			.collect::<Result<Vec<_>, _>>()
			.map_err(fail)?;
		let mut rows = Vec::new();
		for (i, a) in columns.iter().enumerate() {
			for b in &columns[i + 1..] {
				RunError::check_stop()?;
				rows.push(crate::correlate::row(a, b));
			}
		}
		self.say(report::correlate::correlate(&rows, cur.rows()));
		if vars.len() == 2 && rows[0].pair.n > 0 {
			let (chart, _) = crate::graph::scatter(&cur, &vars[0], &vars[1])
				.map_err(|e| fail(e.to_string()))?;
			self.add_graph(chart);
		}
		Ok(())
	}

	pub(super) fn cmd_ttest(
		&mut self,
		line: usize,
		first: &str,
		second: &str,
		checks: bool,
	) -> Result<(), RunError> {
		let cur = self.current_of(line, &[Some(first), Some(second)])?;
		let result = paired_means(&cur, first, second)
			.map_err(|e| RunError { line, message: e.to_string() })?;
		self.say(report::paired_ttest(&result));
		if checks {
			let c = crate::checks::pair_checks(&result);
			self.say(report::pair_checks(&c));
			self.add_graph(c.plot);
		}
		Ok(())
	}

	/// Logistic command (one arm of `exec`).
	pub(super) fn cmd_logistic(
		&mut self,
		line: usize,
		spec: &LogisticSpec,
	) -> Result<(), RunError> {
		let LogisticSpec {
			outcome,
			terms,
			confidence,
			match_var,
			weight,
			intercept,
			checks,
		} = spec;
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
		self.model_codes(&cur, terms);
		if *checks {
			self.logistic_checks(&cur, spec)?;
		}
		Ok(())
	}

	fn logistic_checks(&mut self, data: &Dataset, spec: &LogisticSpec) -> Result<(), RunError> {
		if spec.match_var.is_some() || spec.weight.is_some() {
			self.say("\n  Checks are for ordinary logistic regression \
				without MATCHVAR or WEIGHTVAR.\n");
			return Ok(());
		}
		let result = crate::logistic_checks::calculate(data, spec);
		RunError::check_stop()?;
		let c = match result {
			Ok(c) => c,
			Err(e) => {
				self.say(format!(
					"\n  Logistic regression checks unavailable. {e}\n"
				));
				return Ok(());
			}
		};
		self.say(report::logistic_checks(&c));
		for chart in c.plots {
			self.add_graph(chart);
		}
		Ok(())
	}

	/// KmSurvival command (one arm of `exec`).
	pub(super) fn cmd_km_survival(
		&mut self,
		line: usize,
		spec: &KmSurvivalSpec,
	) -> Result<(), RunError> {
		let KmSurvivalSpec { time, group, status, failure, weight, out } = spec;
		let fail = |message: String| RunError { line, message };
		let vars = [Some(time.as_str()), Some(group), Some(status), weight.as_deref()];
		let cur = self.current_of(line, &vars)?;
		let before = cur.rows();
		let cur = weighted(cur, weight).map_err(&fail)?;
		if let Some(n) = weight_note(before, weight, cur.rows()) {
			self.say(n);
		}
		if let Some(note) = report::event_weight_note(status, weight.as_deref(), false) {
			self.say(note);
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

	/// CoxPh command (one arm of `exec`).
	pub(super) fn cmd_cox_ph(&mut self, line: usize, spec: &CoxPhSpec) -> Result<(), RunError> {
		let CoxPhSpec {
			checks,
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
		let (r, diagnostics) = crate::coxph::fit(
			&cur,
			time,
			(terms, time_fns),
			(status, failure),
			crate::CoxOptions {
				strata,
				weight: weight.as_deref(),
				confidence: *confidence,
			},
			*checks,
			|note| self.say(note),
		)
		.map_err(|e| fail(e.to_string()))?;
		if time_fns.iter().any(Option::is_some) {
			self.say("\n  (Extended Cox model: a term with a time function is multiplied by it at each failure time.)");
		}
		if let Some(w) = weight {
			self.say(format!("\n  (WEIGHTVAR={w}: frequency weights)"));
		}
		self.say(report::coxph(&r, *confidence));
		self.model_codes(&cur, terms);
		if let Some(output) = diagnostics {
			RunError::check_stop()?;
			self.say(output.text);
			for chart in output.plots {
				self.add_graph(chart);
			}
		}
		Ok(())
	}

	pub(super) fn cmd_regress_statement(&mut self, s: &Located) -> Result<(), RunError> {
		let Stmt::Regress {
			outcome,
			terms,
			confidence,
			weight,
			intercept,
			residuals,
			checks,
		} = &s.stmt
		else {
			unreachable!("REGRESS dispatch")
		};
		self.cmd_regress(
			s.line,
			outcome,
			terms,
			confidence,
			weight,
			(*intercept, *residuals, *checks),
		)
	}

	/// Regress command (one arm of `exec`).
	pub(super) fn cmd_regress(
		&mut self,
		line: usize,
		outcome: &str,
		terms: &[crate::TermSpec],
		confidence: &f64,
		weight: &Option<String>,
		flags: (bool, bool, bool),
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let (intercept, residuals, checks) = flags;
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
		self.model_codes(&cur, terms);
		let plain = weight.is_none() && intercept;
		if checks && !plain {
			self.say("  CHECKS=ON does not work with WEIGHTVAR or NOINTERCEPT.\n");
		}
		if checks && plain {
			let c = crate::checks::regress_checks(
				&cur,
				outcome,
				terms,
				&r,
				*confidence,
			)
			.map_err(|e| fail(e.to_string()))?;
			self.say(report::regress_checks(&c, *confidence));
			for chart in c.plots {
				self.add_graph(chart);
			}
		} else if residuals {
			self.draw_residuals(&r, weight.is_some());
		}
		Ok(())
	}

	/// Below a model: ask about plain terms that look like codes.
	fn model_codes(&mut self, data: &Dataset, terms: &[crate::TermSpec]) {
		let plain = terms
			.iter()
			.filter(|t| t.vars.len() == 1)
			.flat_map(|t| &t.vars)
			.map(|v| (&v.name, v.grouped(terms)));
		if let Some(note) = crate::codes::note(data, plain, false) {
			self.say(note);
		}
	}

	pub(super) fn draw_residuals(&mut self, result: &crate::RegressResult, weighted: bool) {
		if weighted {
			self.say("Residual plots are not drawn with WEIGHTVAR.\n");
			return;
		}
		for chart in result.residual_plots() {
			self.add_graph(chart);
		}
	}
}

/// With WEIGHTVAR: each record repeated by its weight (frequency weights).
pub(super) fn weighted(d: Dataset, weight: &Option<String>) -> Result<Dataset, String> {
	match weight {
		None => Ok(d),
		Some(w) => crate::weights::expand(&d, w).map_err(|e| e.to_string()),
	}
}

/// The note shown above weighted results.
pub(super) fn weight_note(rows: usize, weight: &Option<String>, counted: usize) -> Option<String> {
	weight.as_ref()
		.map(|w| format!("\n  (WEIGHTVAR={w}: {rows} rows counted as {counted} records)\n"))
}

pub(super) fn subset(d: &Dataset, rows: &[usize]) -> Dataset {
	d.take_rows(rows)
}

/// (stratum label, records) for FREQ ... STRATAVAR=.
pub(super) fn strata_groups(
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
