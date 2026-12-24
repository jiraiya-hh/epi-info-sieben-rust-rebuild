//! Undo and redo.

use super::*;

impl History {
	pub(super) fn record(&mut self, before: StoredField, after: &StoredField) {
		self.record_all(vec![(before, after.clone())]);
	}

	pub(super) fn record_all(&mut self, pairs: Vec<(StoredField, StoredField)>) {
		let pairs: Vec<_> = pairs.into_iter().filter(|(a, b)| a != b).collect();
		if !pairs.is_empty() {
			self.push(Step::Layout(pairs));
		}
	}

	pub(super) fn record_nudge(&mut self, pairs: Vec<(StoredField, StoredField)>) {
		if let (true, Some(Step::Layout(previous))) = (self.nudging, self.undo.last_mut()) {
			for (before, after) in pairs {
				if let Some(pair) = previous
					.iter_mut()
					.find(|(f, _)| f.field_id == before.field_id)
				{
					pair.1 = after;
				} else if before != after {
					previous.push((before, after));
				}
			}
			return;
		}
		let count = self.undo.len();
		self.record_all(pairs);
		self.nudging = self.undo.len() > count;
	}

	pub(crate) fn added_question(&mut self, field: &StoredField) {
		self.push(Step::Question(Box::new(field.clone())));
	}

	pub(super) fn push(&mut self, step: Step) {
		self.nudging = false;
		self.undo.push(step);
		self.redo.clear();
	}

	/// Undo the last step, or redo it. Refused when the fields have been changed
	/// since by other means.
	pub(super) fn step(
		&mut self,
		e: &mut Entry,
		redo: bool,
	) -> Result<(), epi_data::DataError> {
		self.nudging = false;
		let (from, to) = if redo {
			(&mut self.redo, &mut self.undo)
		} else {
			(&mut self.undo, &mut self.redo)
		};
		let Some(step) = from.last().cloned() else { return Ok(()) };
		let fresh = e.project.form(&e.form.name)?;
		match &step {
			Step::Layout(pairs) => {
				let expected = |(before, after): &(StoredField, StoredField)| {
					if redo {
						before.clone()
					} else {
						after.clone()
					}
				};
				if pairs.iter()
					.map(expected)
					.any(|x| fresh.field(&x.def.name) != Some(&x))
				{
					return Err(changed());
				}
				for (before, after) in pairs {
					restore(e, if redo { after } else { before })?;
				}
			}
			Step::Question(field) => {
				let fields = std::slice::from_ref(field.as_ref());
				if redo {
					add_again(e, &fresh, fields)?;
				} else {
					guard_question_undo(e, &fresh, field)?;
					remove_again(e, &fresh, fields)?;
				}
			}
			Step::Added(fields) | Step::Removed(fields) => {
				let remove = matches!(step, Step::Added(_)) != redo;
				if remove {
					remove_again(e, &fresh, fields)?;
				} else {
					add_again(e, &fresh, fields)?;
				}
			}
		}
		to.push(from.pop().expect("a step"));
		e.reload()
	}

	pub(super) fn toolbar(
		&mut self,
		ui: &mut Ui,
		e: &mut Entry,
	) -> Result<bool, epi_data::DataError> {
		for (label, key, redo, available) in [
			("Undo", egui::Key::Z, false, !self.undo.is_empty()),
			("Redo", egui::Key::Y, true, !self.redo.is_empty()),
		] {
			let clicked = ui
				.add_enabled(available, egui::Button::new(tr(label)))
				.on_hover_text(if redo { "Ctrl+Y" } else { "Ctrl+Z" })
				.clicked();
			if available
				&& (clicked
					|| ui.input_mut(|i| {
						i.consume_key(egui::Modifiers::COMMAND, key)
					})) {
				return self.step(e, redo).map(|()| true);
			}
		}
		Ok(false)
	}
}
