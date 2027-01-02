//! The copy of what is being typed, and bringing it back.

use super::*;

impl App {
	/// Keep (or drop) the recovery copy of what is being typed. Called at
	/// the end of each frame, so it holds this frame's keystrokes.
	pub(super) fn track_recovery(&mut self) {
		// while last time's record is being offered, leave its copy alone
		if !self.recover_on || self.offer.is_some() || self.form_leave.is_some() {
			return;
		}
		let typing =
			self.entry.as_ref().filter(|e| self.mode == Mode::Enter && e.changed());
		match typing {
			Some(e) => {
				if self.kept.as_ref() != Some(&e.buf) {
					let kept = recovery::keep(&recovery::Pending {
						project: self.open_path.clone(),
						form: e.form.name.clone(),
						record: match e.at {
							Position::Record(i) => e
								.records
								.get(i)
								.map(|r| r.global_id.clone()),
							Position::New => None,
						},
						values: e
							.form
							.fields
							.iter()
							.zip(&e.buf)
							.map(|(f, v)| {
								(f.def.name.clone(), v.clone())
							})
							.collect(),
					});
					if let Err(err) = kept {
						self.status = format!("What you type is not protected if the computer stops ({err}). Save this record soon.");
					}
					self.kept = Some(e.buf.clone());
				}
			}
			None => {
				if self.kept.take().is_some() {
					self.clear_recovery();
				}
			}
		}
	}

	/// The recovery copy is not needed any more. One that stays would be
	/// offered again next time, so say it.
	pub(super) fn clear_recovery(&mut self) {
		if let Err(err) = recovery::clear() {
			self.add_status(&format!("The recovery copy could not be removed: {err}"));
		}
	}

	/// Put last time's unsaved record back on the screen, not saved yet.
	pub(super) fn restore(&mut self) {
		if !self.leave_design() || !self.save_current() {
			return;
		}
		let Some(p) = self.offer.take() else { return };
		self.mode = Mode::Enter;
		self.path = p.project.clone();
		self.open_project(Some(&p.form));
		self.after_project_open(move |app| app.restore_record(p));
	}

	/// Put the typing kept from last time back on the form, once it is open.
	/// If its project did not open, keep the copy and offer it again.
	fn restore_record(&mut self, p: recovery::Pending) {
		let Some(e) = self.entry.as_mut().filter(|_| self.open_path == p.project) else {
			self.status = format!("Could not open {} to restore the record. It is kept; try again after opening the project.", p.project);
			self.offer = Some(p);
			return;
		};
		if !e.form.name.eq_ignore_ascii_case(&p.form) {
			self.status = format!(
				"The form {} is not in this project any more; the record could not be restored.",
				p.form
			);
			self.clear_recovery();
			return;
		}
		// the record itself; if it was removed meanwhile, as a new one
		let there =
			p.record.as_ref()
				.and_then(|g| e.records.iter().position(|r| &r.global_id == g));
		let note = match (there, &p.record) {
			(Some(i), _) => e.go(Position::Record(i)).map(|_| ""),
			(None, Some(_)) => e
				.go(Position::New)
				.map(|_| " (its record was removed, so it is a new record now)"),
			(None, None) => e.go(Position::New).map(|_| ""),
		};
		match note {
			Ok(note) => {
				for (name, v) in &p.values {
					if let Some(i) =
						e.form.fields
							.iter()
							.position(|f| &f.def.name == name)
					{
						e.buf[i] = v.clone();
					}
				}
				self.kept = None;
				self.status =
					format!("Restored what you were typing{note}. Check it, then press Save.");
			}
			Err(err) => self.status = format!("Could not restore: {err}"),
		}
	}

	/// The offer, above everything else until answered.
	pub(super) fn offer_bar(&mut self, ui: &mut egui::Ui) {
		let Some(p) = &self.offer else { return };
		let file = std::path::Path::new(&p.project)
			.file_name()
			.map(|n| n.to_string_lossy().to_string())
			.unwrap_or_else(|| p.project.clone());
		let what = if p.record.is_some() { "changes to a record" } else { "a new record" };
		let (mut restore, mut discard) = (false, false);
		egui::Frame::group(ui.style()).fill(ui.visuals().faint_bg_color).show(ui, |ui| {
			ui.horizontal_wrapped(|ui| {
				ui.label(egui::RichText::new(format!(
					"Enter closed before {what} in {} ({file}) was saved.",
					p.form
				))
				.strong());
				restore = ui.button(tr("Restore it")).clicked();
				discard = ui.button(tr("Discard")).clicked();
			});
		});
		if restore {
			self.restore();
		} else if discard {
			self.offer = None;
			self.clear_recovery();
			self.status = "Discarded the unsaved record from last time.".into();
		}
	}
}
