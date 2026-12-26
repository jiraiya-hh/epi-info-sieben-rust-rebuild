//! Backups, and records coming in and going out.

use super::*;

/// One choice's effect in a line: totals, and the forms that change.
pub(super) fn merge_counts(r: &epi_data::project::MergeReport) -> String {
	let sum = |f: fn(&epi_data::project::FormMerge) -> usize| {
		r.forms.iter().map(f).sum::<usize>()
	};
	let (added, updated, kept) = (sum(|f| f.added), sum(|f| f.updated), sum(|f| f.kept));
	let clashes = sum(|f| f.clashes.len());
	if added + updated + clashes == 0 {
		return format!("Nothing new: all {kept} records are already here.");
	}
	let forms: Vec<&str> =
		r.forms.iter()
			.filter(|f| f.added + f.updated > 0)
			.map(|f| f.form.as_str())
			.collect();
	let mut s = format!("{added} added, {updated} updated, {kept} left as they are");
	if !forms.is_empty() {
		s += &format!(" (in {})", forms.join(", "));
	}
	if clashes > 0 {
		s += &format!("; {clashes} not brought in, their ID is already used here");
	}
	s + "."
}

/// A template file: ours (.json) or Epi Info 7's (.xml, with its check
/// code and notes on what could not come over).
pub(super) fn read_template(p: &Path) -> Result<ei7_template::Ei7Template, String> {
	let text = std::fs::read_to_string(p).map_err(|x| x.to_string())?;
	if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("xml")) {
		let stem =
			p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
		return ei7_template::read(&text, &stem);
	}
	Ok(ei7_template::Ei7Template {
		template: templates::Template::from_json(&text)?,
		..Default::default()
	})
}

impl App {
	/// The folder backups go to by default (made if needed).
	pub(super) fn backup_dir(&self) -> PathBuf {
		let here = std::env::current_dir().unwrap_or_default();
		let dir = if cfg!(test) {
			// tests stay out of the user's own folder
			std::env::temp_dir().join("epi-enter-test-backups")
		} else {
			epi_data::resolve(&here, "~/Documents/EpiInfo/Backups")
		};
		// the backup itself then fails, too, and says so in the window
		epi_data::files::report("make the Backups folder", std::fs::create_dir_all(&dir));
		dir
	}

	/// The project's name with today's date and time, for a backup file.
	pub(super) fn dated_name(&self, what: &str) -> String {
		let stem = Path::new(&self.path)
			.file_stem()
			.map(|s| s.to_string_lossy().to_string())
			.unwrap_or_else(|| "project".into());
		let now = epi_data::DateTime::local_now().to_string();
		let stamp: String = now
			.chars()
			.take(16)
			.map(|c| if c == ' ' || c == ':' { '-' } else { c })
			.collect();
		format!("{stem}-{what}-{stamp}.db")
	}

	/// Ask where the backup goes (Backups folder, or a USB stick).
	pub(super) fn ask_backup(&mut self, ctx: &egui::Context) {
		let name = self.dated_name("backup");
		let dir = self.backup_dir();
		self.files.show(
			ctx,
			"backup",
			"Back up project",
			dir,
			epi_ui::files::PROJECT,
			Some(&name),
		);
	}

	pub(super) fn backup_to(&mut self, to: &Path) {
		let Some(e) = &self.entry else { return };
		self.notice = Some(match e.project.backup_to(to) {
			Ok(()) => {
				self.backup_age = Some(Some(0));
				format!("Backed up to {}. Keep a copy off this laptop too (a USB stick).", to.display())
			}
			Err(err) => format!("Not backed up: {err}"),
		});
	}

	/// Bring in records from another copy: first show what would happen.
	pub(super) fn merge_from(&mut self, from: &Path) {
		if !self.save_current() {
			return;
		}
		let Some(e) = &self.entry else { return };
		let previews = epi_data::project::Project::open(from).and_then(|other| {
			Ok((
				e.project.preview_merge(&other, true)?,
				e.project.preview_merge(&other, false)?,
			))
		});
		match previews {
			Ok((both, new_only)) => {
				self.merge_ask = Some(MergeAsk {
					path: from.to_path_buf(),
					both,
					new_only,
					update: true,
				});
			}
			Err(err) => self.notice = Some(format!("Nothing brought in: {err}")),
		}
	}

	/// The Bring in records window: the two choices with their counts.
	pub(super) fn merge_window(&mut self, ctx: &egui::Context) {
		let Some(ask) = &mut self.merge_ask else { return };
		let (mut apply, mut cancel) = (false, false);
		let name =
			ask.path.file_name()
				.map(|n| n.to_string_lossy().to_string())
				.unwrap_or_default();
		egui::Window::new("Bring in records")
			.collapsible(false)
			.resizable(false)
			.anchor(egui::Align2::CENTER_CENTER, [0.0, -40.0])
			.show(ctx, |ui| {
				ui.set_max_width(520.0);
				ui.label(format!("From {name}. Nothing has changed yet."));
				ui.add_space(6.0);
				ui.radio_value(&mut ask.update, true, "Add new records and update changed ones (the copy saved last wins)");
				ui.label(egui::RichText::new(merge_counts(&ask.both)).small().weak());
				ui.add_space(4.0);
				ui.radio_value(&mut ask.update, false, "Add new records only (leave the ones here as they are)");
				ui.label(egui::RichText::new(merge_counts(&ask.new_only)).small().weak());
				ui.add_space(8.0);
				ui.horizontal(|ui| {
					apply = ui.button(tr("Bring in")).clicked();
					cancel = ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
				});
			});
		if cancel {
			self.merge_ask = None;
		}
		if apply {
			self.apply_merge();
		}
	}

	pub(super) fn apply_merge(&mut self) {
		let Some(ask) = self.merge_ask.take() else { return };
		let backup = self.backup_dir().join(self.dated_name("before-merge"));
		let Some(e) = &mut self.entry else { return };
		let result = epi_data::project::Project::open(&ask.path).and_then(|other| {
			e.project.backup_to(&backup)?;
			e.project.merge_with(&other, ask.update)
		});
		self.notice = Some(match result {
			Ok(r) => format!(
				"{}.\n\nA copy from before was kept: {}",
				r.summary(),
				backup.display()
			),
			Err(err) => format!("Nothing brought in: {err}"),
		});
		self.reload_entry();
		self.refresh_offline();
	}

	pub(super) fn open_record_import(&mut self, path: &Path, preview: bool) {
		if !self.save_current() {
			return;
		}
		let Some(entry) = &self.entry else { return };
		if entry.project.is_shared() {
			return;
		}
		match record_import::RecordImport::open(path, &entry.form.name) {
			Ok(mut import) => {
				if preview {
					import.preview(&entry.project);
				}
				self.record_import = Some(import);
			}
			Err(err) => {
				self.notice =
					Some(format!("Could not open the source project: {err}"))
			}
		}
	}

	/// The Package for transport window; Save asks where, then writes.
	pub(super) fn package_export_window(&mut self, ctx: &egui::Context) {
		if self.files.is_open() {
			return;
		}
		let (Some(export), Some(entry)) = (self.package_export.as_mut(), &self.entry)
		else {
			return;
		};
		match export.ui(ctx, &entry.form) {
			package_export::Action::KeepOpen => {}
			package_export::Action::Cancel => self.package_export = None,
			package_export::Action::Save => {
				let name = epi_ui::files::dated(&entry.form.name, "edp7");
				let start = epi_ui::files::start_dir(&self.path);
				let title = "Save the data package";
				self.files.show(
					ctx,
					"package-save",
					title,
					start,
					epi_ui::files::PACKAGE,
					Some(&name),
				);
			}
		}
	}

	pub(super) fn save_package(&mut self, to: &Path) {
		let (Some(mut export), Some(e)) = (self.package_export.take(), &self.entry) else {
			return;
		};
		self.notice = Some(match export.write(&e.project, &e.form, to) {
			Ok(n) => format!(
				"{n} record(s) of {} packaged to {}.\n\nSend the password to the receiver another way.",
				e.form.name,
				to.display()
			),
			Err(err) => format!("No package made: {err}"),
		});
	}

	/// A data package: the import window, asking for its password first.
	pub(super) fn open_package(&mut self, path: &Path) {
		if !self.save_current() {
			return;
		}
		let Some(entry) = self.entry.as_ref().filter(|e| !e.project.is_shared()) else {
			return;
		};
		self.record_import =
			Some(record_import::RecordImport::package(path, &entry.form.name));
	}

	/// The window to import records from a file. The project is backed up before
	/// anything is written, and the notice tells where.
	pub(super) fn record_import_window(&mut self, ctx: &egui::Context) {
		let Some(mut import) = self.record_import.take() else { return };
		let Some(entry) = &self.entry else { return };
		match import.ui(ctx, &entry.project) {
			record_import::Action::Cancel => {}
			record_import::Action::KeepOpen => self.record_import = Some(import),
			record_import::Action::Apply => {
				let backup = record_import::backup_path(
					&self.backup_dir(),
					&self.dated_name("before-import"),
				);
				let Some(entry) = &mut self.entry else { return };
				self.notice = Some(match import.apply(&entry.project, &backup) {
					Ok(report) => {
						self.backup_age = Some(Some(0));
						let refresh = entry.reload().err().map_or_else(
							String::new,
							|err| {
								format!("
Could not reload the record: {err}")
							},
						);
						format!(
							"Added {}, updated {}, skipped {}.

Backup: {}{refresh}",
							report.added,
							report.updated,
							report.skipped(),
							backup.display(),
						)
					}
					Err(err) => {
						let copy = if backup.is_file() {
							format!(
								"

Backup file: {}",
								backup.display()
							)
						} else {
							String::new()
						};
						format!("No records imported: {err}{copy}")
					}
				});
				self.refresh_offline();
			}
		}
	}

	pub(super) fn export_excel(&mut self, to: &Path) {
		let Some(e) = &self.entry else { return };
		let written = e.project.readable_dataset(&e.form).and_then(|d| {
			epi_data::write::write_xlsx(
				to,
				Some(&e.form.name),
				&d,
				epi_data::write::WriteMode::Replace,
			)
		});
		self.notice = Some(match written {
			Ok(n) => format!(
				"{n} record(s) of {} written to {}, with Yes/No and list labels.",
				e.form.name,
				to.display()
			),
			Err(err) => format!("Not exported: {err}"),
		});
	}

	/// A result to read: shown until OK.
	pub(super) fn notice_window(&mut self, ctx: &egui::Context) {
		let Some(text) = self.notice.clone() else { return };
		let mut ok = false;
		egui::Window::new("Done")
			.collapsible(false)
			.resizable(false)
			.anchor(egui::Align2::CENTER_CENTER, [0.0, -40.0])
			.show(ctx, |ui| {
				ui.set_max_width(480.0);
				ui.label(text);
				ui.add_space(8.0);
				ok = ui.button(tr("OK")).clicked()
					|| ui.input(|i| i.key_pressed(egui::Key::Escape));
			});
		if ok {
			self.notice = None;
		}
	}

	/// "Last backup: 9 days ago" (or never) once a project has records and
	/// a week has passed; Back up now.
	pub(super) fn backup_reminder(&mut self, ui: &mut egui::Ui) {
		let Some(e) = &self.entry else { return };
		if epi_data::db::is_url(&self.path) || e.records.is_empty() {
			return;
		}
		let mut problem = None;
		let age = *self.backup_age.get_or_insert_with(|| {
			let now = std::time::SystemTime::now()
				.duration_since(std::time::UNIX_EPOCH)
				.map_or(0, |d| d.as_secs() as i64);
			let last = e.project.last_backup().unwrap_or_else(|err| {
				problem = Some(format!(
					"The last backup's date could not be read: {err}"
				));
				None
			});
			last.map(|t| (now - t.seconds) / 86_400)
		});
		if let Some(problem) = problem {
			self.status = problem;
		}
		let text = match age {
			Some(d) if d < 7 => return,
			Some(d) => tr("Last backup: {d} days ago.").replace("{d}", &d.to_string()),
			None => tr("This project has never been backed up.").to_string(),
		};
		ui.horizontal(|ui| {
			ui.label(egui::RichText::new(text).color(ui.visuals().warn_fg_color));
			if ui.small_button(tr("Back up now")).clicked() {
				self.ask_backup(ui.ctx());
			}
		});
	}
}
