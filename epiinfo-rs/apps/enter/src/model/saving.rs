//! Checking, saving and moving between records.

use super::*;

impl Entry {
	/// The record's values with every rule applied: hidden fields empty,
	/// calculated fields worked out, and the cross-field checks.
	pub fn checked_values(&mut self) -> Result<Vec<(String, FieldValue)>, FieldErrors> {
		self.calculate();
		let shown = self.shown();
		// grids: every cell of the right kind
		let grid_errs: Vec<(usize, String)> = self
			.form
			.fields
			.iter()
			.enumerate()
			.filter(|(i, f)| {
				f.def.kind == FieldType::Grid
					&& shown.get(*i).copied().unwrap_or(true)
			})
			.filter_map(|(i, f)| grid_problem(&f.def, &self.buf[i]).map(|m| (i, m)))
			.collect();
		let vals = match values_shown(&self.form_as_run(), &self.buf, &shown) {
			Ok(v) if grid_errs.is_empty() => v,
			Ok(_) => return Err(grid_errs),
			Err(mut e) => {
				e.extend(grid_errs);
				return Err(e);
			}
		};
		let mut cleared = self.buf.clone();
		for (i, s) in shown.iter().enumerate() {
			if !s {
				cleared[i].clear();
			}
		}
		let d = record_dataset(&self.form, &cleared);
		// a check waits until every field it mentions has a value
		let complete = |i: usize| {
			let r = self.project_rule_text(i, RuleKind::Check);
			self.form.fields.iter().enumerate().all(|(j, f)| {
				!epi_data::project::mentions(&r, &f.def.name)
					|| !cleared[j].trim().is_empty()
			})
		};
		let errs: Vec<(usize, String)> = self
			.rules
			.iter()
			.filter(|(i, k, _, _)| *k == RuleKind::Check && shown[*i] && complete(*i))
			.filter_map(|(i, _, e, m)| match eval(e, &d, 0) {
				// not yet decidable (a field is empty): no complaint
				Ok(Val::Missing) | Err(_) => None,
				Ok(Val::Bool(true)) => None,
				Ok(Val::Num(x)) if x != 0.0 => None,
				_ => Some((
					*i,
					if m.is_empty() {
						"this does not pass its check".to_string()
					} else {
						m.clone()
					},
				)),
			})
			.collect();
		if errs.is_empty() {
			Ok(vals)
		} else {
			Err(errs)
		}
	}

	/// Re-read the form after its design changed; stays on the same record.
	/// Everything is read before anything is replaced: if a read fails (a
	/// server that went away), the old form, records and values still match.
	pub fn reload(&mut self) -> Result<(), DataError> {
		let form = self.project.form(&self.form.name)?;
		let code = self.project.foreign_check_code(&form)?;
		let rules = self.project.rules(&form)?;
		let records = fetch(&self.project, &form, self.parent.as_deref())?;
		let at = match self.at {
			Position::Record(i) if i < records.len() => Position::Record(i),
			Position::Record(_) if !records.is_empty() => {
				Position::Record(records.len() - 1)
			}
			_ => Position::New,
		};
		let buf = match at {
			Position::Record(i) => load(&self.project, &form, &records[i].global_id)?,
			Position::New => blank(&form),
		};
		self.form = form;
		self.use_rules(&code, rules);
		self.records = records;
		self.errors.clear();
		self.page = self.page.min(self.form.pages.len().saturating_sub(1));
		self.at = at;
		self.saved = if at == Position::New { blank(&self.form) } else { buf.clone() };
		self.buf = buf;
		self.stored = self.current_id().map(|id| (id, self.buf.clone()));
		self.count_children();
		Ok(())
	}

	/// Take in records others added; the one on screen and what is typed in
	/// it stay.
	pub fn refresh_records(&mut self) -> Result<(), DataError> {
		let shown = self.current_id();
		let records = fetch(&self.project, &self.form, self.parent.as_deref())?;
		self.at = match shown.and_then(|id| records.iter().position(|r| r.global_id == id))
		{
			Some(i) => Position::Record(i),
			None if self.at == Position::New => Position::New,
			// removed by someone else: what is typed here must not be lost
			None => return Ok(()),
		};
		self.records = records;
		// what clashes with something typed is said when it is saved
		self.take_changes()?;
		Ok(())
	}

	/// Remember the record on screen as it is in the file now.
	pub(super) fn note_stored(&mut self) -> Result<(), DataError> {
		self.stored = match self.current_id() {
			Some(id) => {
				let now = load(&self.project, &self.form, &id)?;
				Some((id, now))
			}
			None => None,
		};
		Ok(())
	}

	/// Take in what others changed in the record on screen, in the fields
	/// where nothing was typed. Returns the fields that were changed here
	/// and there, with the value of the others.
	fn take_changes(&mut self) -> Result<Vec<(usize, String)>, DataError> {
		let shown = self.current_id();
		let Some((id, stored)) = &mut self.stored else { return Ok(Vec::new()) };
		if shown.as_ref() != Some(id) {
			return Ok(Vec::new());
		}
		let now = load(&self.project, &self.form, id)?;
		// a record that was removed reads as empty; its values stay here
		if now == *stored || !self.project.has_record(&self.form, id)? {
			return Ok(Vec::new());
		}
		let mut clashes = Vec::new();
		for (i, value) in now.into_iter().enumerate() {
			if value == stored[i] {
				continue;
			}
			if self.buf[i] != self.saved[i] && self.buf[i] != value {
				clashes.push((i, value));
				continue;
			}
			stored[i].clone_from(&value);
			self.saved[i].clone_from(&value);
			self.codes_seen[i].clone_from(&value);
			self.buf[i] = value;
		}
		if !self.changed() {
			// also the pictures
			self.count_children();
		}
		Ok(clashes)
	}

	/// Others changed the same fields: say so once, at each field. Saving
	/// again keeps what was typed here.
	fn clashes_shown(&mut self) -> Result<bool, DataError> {
		let clashes = self.take_changes()?;
		let Some((_, stored)) = self.stored.as_mut().filter(|_| !clashes.is_empty()) else {
			return Ok(false);
		};
		self.errors.clear();
		for (i, theirs) in clashes {
			let grid = self.form.fields[i].def.kind == FieldType::Grid;
			let text = if grid {
				epi_ui::lang::tr("Someone else changed these rows meanwhile. Save again to keep yours").to_string()
			} else {
				epi_ui::lang::tr("Someone else changed this to “{value}” meanwhile. Save again to keep yours").replace("{value}", &theirs)
			};
			self.errors.push((i, text));
			self.saved[i].clone_from(&theirs);
			stored[i] = theirs;
		}
		self.errors_at = self.buf.clone();
		Ok(true)
	}

	pub fn changed(&self) -> bool {
		self.buf != self.saved
	}

	/// Drop the message of a field once it has been changed (its value is
	/// checked again on the next save), so no old red message stays.
	pub fn drop_fixed_errors(&mut self) {
		let (buf, at) = (&self.buf, &self.errors_at);
		self.errors.retain(|(i, _)| buf.get(*i) == at.get(*i));
	}

	/// Save the record being edited (if it changed). On a problem, the
	/// field errors are kept and `false` returned.
	pub fn save(&mut self) -> Result<bool, DataError> {
		if !self.changed() {
			self.errors.clear();
			return Ok(true);
		}
		if self.clashes_shown()? {
			return Ok(false);
		}
		// Epi Info's Record After, before the record is saved. Its changes
		// stand only if the save does: a failed save (fields in red, or a
		// write error) puts the values back, so a retry runs it once again,
		// not twice over (a counter goes up by one)
		let before = (
			self.buf.clone(),
			self.cc_vars.clone(),
			self.cc_disabled.clone(),
			self.cc_hidden.clone(),
			self.cc_high.clone(),
			self.cc_required.clone(),
			self.cc_out.clone(),
			self.codes_seen.clone(),
		);
		self.cc_run(&crate::checkcode::Scope::Record, crate::checkcode::When::After);
		let vals = match self.checked_values() {
			Ok(v) => v,
			Err(errs) => {
				self.errors = errs;
				self.errors_at = self.buf.clone();
				(
					self.buf,
					self.cc_vars,
					self.cc_disabled,
					self.cc_hidden,
					self.cc_high,
					self.cc_required,
					self.cc_out,
					self.codes_seen,
				) = before;
				return Ok(false);
			}
		};
		let gid = match self.at {
			Position::Record(i) => Some(self.records[i].global_id.clone()),
			Position::New => None,
		};
		let grids = self.grid_values();
		let (gid, records) = match self.project.save_with_details(
			&self.form_as_run(),
			gid.as_deref(),
			&vals,
			&grids,
			self.parent.as_deref(),
		) {
			Ok(r) => r,
			Err(err) => {
				(
					self.buf,
					self.cc_vars,
					self.cc_disabled,
					self.cc_hidden,
					self.cc_high,
					self.cc_required,
					self.cc_out,
					self.codes_seen,
				) = before;
				return Err(err);
			}
		};
		self.records = records;
		self.at = Position::Record(
			self.records
				.iter()
				.position(|r| r.global_id == gid)
				.expect("record returned by save"),
		);
		if vals.iter().any(|(_, v)| matches!(v, FieldValue::Image(_)))
			|| self.form.fields.iter().enumerate().any(|(i, f)| {
				f.def.kind == FieldType::Image
					&& self.buf[i].is_empty() && self.photos.contains_key(&i)
			}) {
			// pictures just attached or removed: show them as stored
			self.buf = load(&self.project, &self.form, &gid)?;
			self.count_children();
		} else {
			self.refresh_grids(&gid)?;
		}
		self.saved = self.buf.clone();
		self.note_stored()?;
		self.errors.clear();
		Ok(true)
	}

	/// Move to another record (or a new one), saving this one first. Stays
	/// put (with errors shown) if it cannot be saved.
	pub fn go(&mut self, to: Position) -> Result<bool, DataError> {
		if !self.save()? {
			return Ok(false);
		}
		self.show_record(to)
	}

	/// Switch after the user has chosen to leave a duplicate draft.
	pub fn show_record(&mut self, to: Position) -> Result<bool, DataError> {
		self.buf = match to {
			Position::Record(i) => {
				load(&self.project, &self.form, &self.records[i].global_id)?
			}
			Position::New => blank(&self.form),
		};
		self.at = to;
		self.errors.clear();
		self.saved = if to == Position::New { blank(&self.form) } else { self.buf.clone() };
		// a record just shown: its Codes values are as stored, not choices
		self.codes_seen = self.buf.clone();
		// from the same reading as what is shown
		self.stored = self.current_id().map(|id| (id, self.buf.clone()));
		self.page = 0;
		self.reset_standard_defines();
		if to == Position::New {
			self.apply_defaults();
		}
		self.count_children();
		self.shown = next_shown();
		Ok(true)
	}

	pub fn next(&mut self) -> Result<bool, DataError> {
		match self.at {
			Position::Record(i) if i + 1 < self.records.len() => {
				self.go(Position::Record(i + 1))
			}
			Position::Record(_) => self.go(Position::New),
			// a filled-in new record: save it and start the next one
			Position::New if self.changed() => self.go(Position::New),
			Position::New => Ok(true),
		}
	}

	pub fn previous(&mut self) -> Result<bool, DataError> {
		match self.at {
			Position::Record(i) if i > 0 => self.go(Position::Record(i - 1)),
			Position::New if !self.records.is_empty() => {
				self.go(Position::Record(self.records.len() - 1))
			}
			_ => Ok(true),
		}
	}

	/// Mark the current record deleted, or restore it.
	pub fn toggle_deleted(&mut self) -> Result<(), DataError> {
		if let Position::Record(i) = self.at {
			let r = self.records[i].clone();
			self.project.set_deleted(&self.form, &r.global_id, !r.deleted)?;
			self.records = fetch(&self.project, &self.form, self.parent.as_deref())?;
		}
		Ok(())
	}

	/// "Record 3 of 12", "New record".
	pub fn position_text(&self) -> String {
		match self.at {
			Position::Record(i) => epi_ui::lang::tr("Record {n} of {total}")
				.replace("{n}", &(i + 1).to_string())
				.replace("{total}", &self.records.len().to_string()),
			Position::New => epi_ui::lang::tr("New record ({total} saved)")
				.replace("{total}", &self.records.len().to_string()),
		}
	}

	pub fn current_deleted(&self) -> bool {
		matches!(self.at, Position::Record(i) if self.records[i].deleted)
	}
}
