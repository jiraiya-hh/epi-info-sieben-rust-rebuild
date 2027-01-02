//! A form's check code and rules while a record is typed.

use super::*;

impl Entry {
	/// The expression text of field `i`'s rule of `kind` (empty if none).
	pub(super) fn project_rule_text(&self, i: usize, kind: RuleKind) -> String {
		self.rule_texts
			.iter()
			.find(|(j, k, _)| *j == i && *k == kind)
			.map(|(_, _, t)| t.clone())
			.unwrap_or_default()
	}

	pub(super) fn load_rules(&mut self) -> Result<(), DataError> {
		let code = self.project.foreign_check_code(&self.form)?;
		let rules = self.project.rules(&self.form)?;
		self.use_rules(&code, rules);
		Ok(())
	}

	/// Make ready the form's own check code (made in Epi Info 7) and rules.
	pub(super) fn use_rules(&mut self, code: &str, rules: Vec<epi_data::project::Rule>) {
		self.cc = crate::checkcode::parse(code, &self.form.name);
		for d in &self.cc.defines {
			if !self.cc_vars.iter().any(|(n, _)| n.eq_ignore_ascii_case(&d.name)) {
				self.cc_vars.push((d.name.clone(), String::new()));
			}
		}
		self.load_permanent_values();
		self.cc_reset();
		self.rules.clear();
		self.rule_texts.clear();
		self.rule_problems.clear();
		for r in rules {
			let Some(i) = self
				.form
				.fields
				.iter()
				.position(|f| f.def.name.eq_ignore_ascii_case(&r.field))
			else {
				continue;
			};
			self.rule_texts.push((i, r.kind, r.expression.clone()));
			match parse_expr(&r.expression) {
				Ok(e) => self.rules.push((i, r.kind, e, r.message)),
				Err(err) => self.rule_problems.push((
					r.field,
					format!("{}: {}", r.expression, err.message),
				)),
			}
		}
	}

	/// PERMANENT variables shared with Analysis: reload their values from
	/// the shared file into this form's slots (a define in the form declares
	/// which ones this form uses).
	pub(crate) fn load_permanent_values(&mut self) {
		let map = epi_analysis::program::load_permanents();
		for (name, (_, value)) in map {
			if let Some(slot) =
				self.cc_vars.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(&name))
			{
				slot.1 = val_text(FieldType::Text, &value);
			}
		}
	}

	/// STANDARD defines belong to the record being entered: opening another
	/// record starts them empty again (GLOBAL and PERMANENT keep theirs).
	pub(super) fn reset_standard_defines(&mut self) {
		for d in self.cc.defines.iter().filter(|d| d.scope == DefineScope::Standard) {
			if let Some(slot) = self
				.cc_vars
				.iter_mut()
				.find(|(n, _)| n.eq_ignore_ascii_case(&d.name))
			{
				slot.1.clear();
			}
		}
	}

	/// This form's GLOBAL defines and their values, to carry into a related form.
	pub fn globals(&self) -> Vec<(String, String)> {
		self.cc_vars
			.iter()
			.filter(|(n, _)| {
				self.cc.defines.iter().any(|d| {
					d.name.eq_ignore_ascii_case(n)
						&& d.scope == DefineScope::Global
				})
			})
			.cloned()
			.collect()
	}

	/// Take GLOBAL values from the form that opened this related form.
	pub fn adopt_globals(&mut self, globals: &[(String, String)]) {
		for (name, value) in globals {
			if let Some(slot) =
				self.cc_vars.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(name))
			{
				slot.1 = value.clone();
			} else {
				self.cc_vars.push((name.clone(), value.clone()));
			}
		}
	}

	/// Which fields show now (the "show only if" rules on what is typed).
	/// Fields hidden by a rule are left empty when saved.
	pub fn shown(&self) -> Vec<bool> {
		shown_for(&self.form, &self.rules, &self.buf)
	}

	/// Which fields are drawn: the rules, and check code's HIDE (which,
	/// as in Epi Info, keeps the value).
	pub fn visible(&self) -> Vec<bool> {
		let mut v = self.shown();
		for (k, h) in self.cc_hidden.iter().enumerate() {
			if *h && k < v.len() {
				v[k] = false;
			}
		}
		v
	}

	/// The form with check code's SET-REQUIRED / SET-NOT-REQUIRED applied,
	/// for the checks a save makes.
	pub(super) fn form_as_run(&self) -> Form {
		let mut form = self.form.clone();
		for (f, required) in form.fields.iter_mut().zip(&self.cc_required) {
			f.def.required = *required;
		}
		form
	}

	/// Every field enabled, shown, not highlighted, with its original required flag.
	pub fn cc_reset(&mut self) {
		self.cc_disabled = vec![false; self.form.fields.len()];
		self.cc_hidden = vec![false; self.form.fields.len()];
		self.cc_high = vec![false; self.form.fields.len()];
		self.cc_required = self.form.fields.iter().map(|f| f.def.required).collect();
	}

	/// Run a block of the form's check code on the record shown.
	pub fn cc_run(&mut self, scope: &crate::checkcode::Scope, when: crate::checkcode::When) {
		if self.cc.blocks.is_empty() {
			return;
		}
		if self.cc_disabled.len() != self.form.fields.len() {
			self.cc_reset();
		}
		let fx = self.with_record(|cc, rec| crate::checkcode::run(cc, scope, when, rec));
		self.cc_apply(fx, scope);
	}

	/// The record as check code sees it (with ISUNIQUE's search), for `f`.
	pub(super) fn with_record<R>(
		&mut self,
		f: impl FnOnce(&crate::checkcode::Program, &mut crate::checkcode::Record) -> R,
	) -> R {
		let current = self.current_id();
		let (project, form, records) = (&self.project, &self.form, &self.records);
		// ISUNIQUE: no other saved (not deleted) record has the same values,
		// compared as AUTOSEARCH compares them
		let is_unique = |keys: &[(usize, String)]| -> Result<bool, String> {
			let all = project.load_all(form).map_err(|e| e.to_string())?;
			for r in records
				.iter()
				.filter(|r| !r.deleted && Some(&r.global_id) != current.as_ref())
			{
				let Some(values) = all.get(&r.global_id) else { continue };
				let same = keys.iter().all(|(k, v)| {
					let f = &form.fields[*k].def;
					values.iter()
						.find(|(n, _)| n == &f.name)
						.map(|(_, x)| to_text(f, x))
						.unwrap_or_default()
						.trim()
						.eq_ignore_ascii_case(v.trim())
				});
				if same {
					return Ok(false);
				}
			}
			Ok(true)
		};
		f(
			&self.cc,
			&mut crate::checkcode::Record {
				form: &self.form,
				buf: &mut self.buf,
				vars: &mut self.cc_vars,
				record_count: self.records.len(),
				is_unique: Some(&is_unique),
			},
		)
	}

	/// A DIALOG question was answered (None = Cancel): put the answer in and
	/// run the rest of the block.
	pub fn cc_answer(&mut self, answer: Option<String>) {
		let Some(pending) = self.cc_out.pending.take() else { return };
		let scope =
			self.cc_pending_scope.clone().unwrap_or(crate::checkcode::Scope::Record);
		let fx = self
			.with_record(|cc, rec| crate::checkcode::resume(cc, pending, answer, rec));
		self.cc_apply(fx, &scope);
	}

	/// Show what a block changed: enabled, hidden, highlighted fields and the
	/// things Enter does after it.
	pub(super) fn cc_apply(
		&mut self,
		fx: crate::checkcode::Effects,
		scope: &crate::checkcode::Scope,
	) {
		let pos = |n: &str| {
			self.form.fields.iter().position(|f| f.def.name.eq_ignore_ascii_case(n))
		};
		for (n, on) in &fx.enabled {
			if let Some(i) = pos(n) {
				self.cc_disabled[i] = !on;
			}
		}
		for (n, on) in &fx.hidden {
			if let Some(i) = pos(n) {
				self.cc_hidden[i] = *on;
			}
		}
		for (n, on) in &fx.highlighted {
			if let Some(i) = pos(n) {
				self.cc_high[i] = *on;
			}
		}
		for (n, on) in &fx.required {
			if let Some(i) =
				pos(n).filter(|&i| self.form.fields[i].def.kind != FieldType::Group)
			{
				self.cc_required[i] = *on;
			}
		}
		let out = &mut self.cc_out;
		out.dialogs.extend(fx.dialogs);
		out.problems.extend(fx.problems);
		out.notes.extend(fx.notes);
		if fx.goto.is_some() && !matches!(scope, crate::checkcode::Scope::Record) {
			out.goto = fx.goto;
		}
		out.launches.extend(fx.launches);
		out.beep |= fx.beep;
		if fx.auto_search.is_some() {
			out.auto_search = fx.auto_search;
		}
		out.new_record |= fx.new_record;
		out.save_record |= fx.save_record;
		if fx.goto_form.is_some() {
			out.goto_form = fx.goto_form;
		}
		if fx.pending.is_some() {
			out.pending = fx.pending;
			self.cc_pending_scope = Some(scope.clone());
		}
		out.quit |= fx.quit;
	}

	/// Work out calculated fields from what is typed; true if any changed.
	pub fn calculate(&mut self) -> bool {
		if self.codes_seen.len() != self.buf.len() {
			self.codes_seen = self.buf.clone();
		}
		let mut changed = fill_codes(&self.form, &mut self.buf, &self.codes_seen);
		self.codes_seen = self.buf.clone();
		for (i, k, e, _) in &self.rules {
			if *k != RuleKind::Calculate {
				continue;
			}
			let d = record_dataset(&self.form, &self.buf);
			let t = eval(e, &d, 0)
				.map(|v| val_text(self.form.fields[*i].def.kind, &v))
				.unwrap_or_default();
			if self.buf[*i] != t {
				self.buf[*i] = t;
				changed = true;
			}
		}
		changed
	}

	/// "Repeat last value": the last record's value (same village,
	/// interviewer…) for empty fields that ask for it.
	pub(super) fn repeat_last_values(&mut self) {
		if !self.form.fields.iter().any(|f| f.def.repeat_last) {
			return;
		}
		let Some(last) = self.records.iter().rev().find(|r| !r.deleted) else { return };
		let Ok(vals) = self.project.load(&self.form, &last.global_id) else { return };
		for (i, f) in self.form.fields.iter().enumerate() {
			if !f.def.repeat_last
				|| f.def.kind == FieldType::Image
				|| !self.buf[i].is_empty()
			{
				continue;
			}
			if let Some((_, v)) = vals.iter().find(|(n, _)| *n == f.def.name) {
				self.buf[i] = to_text(&f.def, v);
			}
		}
	}

	/// Fill a new record's defaults (they do not count as typing).
	pub(super) fn apply_defaults(&mut self) {
		self.repeat_last_values();
		// automatic IDs: made for each new record
		for (i, f) in self.form.fields.iter().enumerate() {
			if f.def.kind == FieldType::AutoId && self.buf[i].is_empty() {
				self.buf[i] = epi_data::project::new_guid();
			}
		}
		let d = record_dataset(&self.form, &self.buf);
		for (i, k, e, _) in &self.rules {
			if *k == RuleKind::Default && self.buf[*i].is_empty() {
				let def = &self.form.fields[*i].def;
				match eval(e, &d, 0) {
					Ok(v) => self.buf[*i] = val_text(def.kind, &v),
					Err(err) => self.problems.push(format!(
						"The default of {} failed: {err}",
						def.name
					)),
				}
			}
		}
		self.calculate();
		self.saved = self.buf.clone();
	}
}
