//! Opening, making and importing projects, and moving between their forms.

use super::*;

/// From this width on, the start page has two columns.
const WIDE_START: f32 = 1000.0;
const SHARED_WIDTH: f32 = 520.0;
const SHARED_MARGIN: egui::Margin = egui::Margin { left: 32, right: 32, top: 30, bottom: 24 };
const SHARED_TITLE: &str = "Open a shared project on a server (PostgreSQL)";

/// One column of the start page; it scrolls when the window is low.
fn scroll(ui: &mut egui::Ui, id: &str, draw: impl FnOnce(&mut egui::Ui)) {
	egui::ScrollArea::vertical().id_salt(id).auto_shrink(false).show(ui, draw);
}

/// Can Enter open this recent file: a project on a server, or a project file?
fn is_project(path: &Path) -> bool {
	epi_data::db::is_url(&path.to_string_lossy())
		|| path.extension().is_some_and(|e| {
			epi_ui::files::PROJECT.1.iter().any(|known| e.eq_ignore_ascii_case(known))
		})
}

/// A form ready to show, or a project waiting for its first form.
pub(super) enum ProjectForm {
	Entry(Box<Entry>),
	Empty(Box<Project>),
}

/// A project ready to install once the old form has closed.
pub(super) struct OpenProject {
	forms: Vec<String>,
	form: ProjectForm,
}

impl App {
	/// Open the project in the path box at the given form, or its first. An Epi
	/// Info 7 project is imported and the copy opened. The record being typed is
	/// saved first; when it cannot be, the open project stays.
	pub(super) fn open_project(&mut self, form: Option<&str>) {
		// an Epi Info 7 project: import a copy, then open that
		let ext = Path::new(self.path.trim()).extension().and_then(|e| e.to_str());
		if !epi_data::db::is_url(&self.path)
			&& ext.is_some_and(|e| {
				["mdb", "accdb", "prj"].contains(&e.to_ascii_lowercase().as_str())
			}) {
			self.import_from = self.path.trim().to_string();
			self.path.clone_from(&self.open_path);
			self.import_project();
			if let Some(e) = self.import_error.take() {
				self.status = e;
			}
			return;
		}
		// another project: check its last backup again
		self.backup_age = None;
		if !self.leave_design() {
			self.status = "Finish or discard the field being edited first.".into();
			return;
		}
		if !self.save_current() {
			self.path.clone_from(&self.open_path);
			return;
		}
		let finish_old = self.needs_form_after(true);
		let secret = self.secret.clone();
		let opened = self.prepare_project(form);
		match opened {
			Ok(opened) if finish_old => {
				self.start_form_leave(form_after::Destination::Project(Box::new(
					opened,
				)));
			}
			Ok(opened) => self.install_project(opened),
			Err(err) => {
				self.status = err;
				if finish_old {
					// the old form stays open, with its path and password
					self.path.clone_from(&self.open_path);
					self.secret = secret;
				} else {
					self.find = None;
					self.trail.clear();
					self.pending = None;
					self.offline = offline::Offline::default();
					if form.is_none() {
						self.entry = None;
					}
				}
			}
		}
	}

	/// Read the new project first so a failed open can leave the old form in place.
	fn prepare_project(&mut self, form: Option<&str>) -> Result<OpenProject, String> {
		if epi_data::db::is_url(&self.path) {
			if let Some(password) =
				epi_data::postgres_security::uri_password(&self.path)
			{
				self.secret = Some(password);
			}
			self.path = epi_data::postgres_security::stored_address(&self.path);
		} else {
			self.secret = None;
		}
		let p = Project::open(&self.resolved()).map_err(|err| err.to_string())?;
		let forms = p
			.form_names()
			.map_err(|err| format!("The project's forms could not be listed: {err}"))?;
		let form = match form.or_else(|| forms.first().map(String::as_str)) {
			Some(name) => ProjectForm::Entry(Box::new(
				Entry::open(p, name).map_err(|err| err.to_string())?,
			)),
			None => ProjectForm::Empty(Box::new(p)),
		};
		Ok(OpenProject { forms, form })
	}

	/// Replace the open project and clear state that belongs to it.
	pub(super) fn install_project(&mut self, opened: OpenProject) {
		self.find = None;
		self.trail.clear();
		self.pending = None;
		self.offline = offline::Offline::default();
		// tests leave the real recent list alone
		if !cfg!(test) {
			if epi_data::db::is_url(&self.path) {
				epi_ui::recent::add(Path::new(&self.path));
			} else {
				epi_ui::recent::add(&self.resolved());
			}
		}
		self.forms = opened.forms;
		match opened.form {
			ProjectForm::Entry(e) => self.install_entry(*e),
			ProjectForm::Empty(p) => {
				self.entry = None;
				self.pending = Some(*p);
				self.status =
					"This project has no forms yet: make one below.".into();
			}
		}
	}

	/// Open a form of a project already in hand.
	fn open_form_in(&mut self, p: Project, form: &str) {
		match Entry::open(p, form) {
			Ok(e) => self.install_entry(e),
			Err(e) => self.status = e.to_string(),
		}
	}

	/// Show the new entry and set up its designer and sharing controls.
	fn install_entry(&mut self, e: Entry) {
		if self.open_path != self.path
			|| self.entry.as_ref().is_none_or(|old| old.form.name != e.form.name)
		{
			self.designer = Designer {
				snap: self.designer.snap,
				grid: self.designer.grid,
				zoom: self.designer.zoom,
				new_project: self.designer.new_project.clone(),
				..Designer::default()
			};
		}
		self.open_path.clone_from(&self.path);
		self.status = format!("{}: {} records", e.form.name, e.records.len());
		self.entry = Some(e);
		self.offline = offline::Offline::default();
		self.sender = None;
		self.refresh_offline();
		self.ask_clinic_name();
	}

	/// A related-form button: save this record, open the linked records.
	pub(super) fn open_related(&mut self, field: usize) {
		if !self.cc_flush() {
			return;
		}
		let Some(e) = &mut self.entry else { return };
		let Some(f) = e.form.fields.get(field) else { return };
		let (target, title) = (
			f.def.related.clone().unwrap_or_default(),
			if f.def.prompt.is_empty() {
				f.def.name.clone()
			} else {
				f.def.prompt.clone()
			},
		);
		let gid = match e.save_for_link() {
			Ok(Some(g)) => g,
			Ok(None) => {
				self.status =
					"Not saved: fix the fields marked in red first.".into();
				return;
			}
			Err(err) => {
				self.status = format!("Could not save: {err}");
				return;
			}
		};
		let back = Back {
			has_after: form_after::has_after(e),
			globals: e.globals(),
			form: e.form.name.clone(),
			parent: e.parent.clone(),
			record: gid.clone(),
			title: format!("{} {}", e.form.name, e.position_text().to_lowercase()),
		};
		let e = self.entry.take().unwrap();
		let globals = e.globals();
		let parent_values = e.parent_values();
		let project = e.project;
		match Entry::open_with(project, &target, Some(gid)) {
			Ok(mut child) => {
				child.inherit_parent(parent_values);
				child.adopt_globals(&globals);
				self.status = format!(
					"{title}: {} record(s) for this {}",
					child.records.len(),
					back.form
				);
				self.trail.push(back);
				self.entry = Some(child);
			}
			Err(err) => {
				self.status = format!("Could not open {target}: {err}");
				self.trail.clear();
				// reopen the parent so nothing is lost
				match Project::open(&self.resolved()) {
					Ok(p) => {
						self.open_form_in(p, &back.form);
						if let Some(pe) = &mut self.entry {
							pe.adopt_globals(&globals);
						}
					}
					Err(err) => self.status.push_str(&format!(
						". {} could not be opened again: {err}",
						back.form
					)),
				}
			}
		}
	}

	/// Back from a related form to the record that opened it.
	pub(super) fn go_back(&mut self) {
		if self.trail.is_empty()
			|| !self.save_current()
			|| self.start_form_leave(form_after::Destination::Back)
		{
			return;
		}
		self.return_to_parent(&[]);
	}

	/// Reopen the parent record and carry back globals from its related forms.
	pub(super) fn return_to_parent(&mut self, closing_globals: &[(String, String)]) {
		let (Some(b), Some(e)) = (self.trail.pop(), self.entry.take()) else { return };
		let globals = e.globals();
		match Entry::open_with(e.project, &b.form, b.parent) {
			Ok(mut p) => {
				let moved = p.go_to_id(&b.record);
				p.adopt_globals(&b.globals);
				p.adopt_globals(&globals);
				p.adopt_globals(closing_globals);
				self.status = match moved {
					Ok(_) => format!(
						"Back to {}. {}",
						p.form.name,
						p.position_text()
					),
					Err(err) => format!(
						"Back to {}, but not to the record you left: {err}",
						p.form.name
					),
				};
				self.entry = Some(p);
			}
			Err(err) => self.status = format!("Could not go back: {err}"),
		}
	}

	/// Make the demo project if needed, then open it.
	pub(super) fn open_demo(&mut self) {
		self.path = DEMO.into();
		let p = self.resolved();
		if !p.exists() {
			if let Err(e) = model::create_demo(&p) {
				self.status = format!("Could not make the demo: {e}");
				return;
			}
		}
		self.open_project(None);
	}

	/// Data entry → the Form Designer (Epi Info 7's Edit Form): unsaved
	/// typing is asked about first, never dropped.
	pub(super) fn edit_form(&mut self) {
		if !self.cc_flush() {
			// a check-code message is waiting; it says what to do
		} else if self.entry.as_ref().is_some_and(Entry::changed) {
			self.leaving = Some(Leave::Design);
		} else if !self.start_form_leave(form_after::Destination::Design) {
			self.mode = Mode::Design;
		}
	}

	/// Start the Dashboard for this form (the record is saved or left as it was).
	pub(super) fn launch_in(&mut self, what: &str, extra: &[String]) {
		let Some(e) = &self.entry else { return };
		let mut args: Vec<String> = extra.to_vec();
		args.extend(["--form".to_string(), e.form.name.clone()]);
		if extra.iter().any(|a| a == "--map") {
			if let Some(&(la, lo)) = model::gps_pairs(&e.form).first() {
				args.extend([
					"--points".to_string(),
					format!(
						"{},{}",
						e.form.fields[la].def.name,
						e.form.fields[lo].def.name
					),
				]);
			}
		}
		args.push(epi_data::postgres_security::stored_address(
			&self.resolved().to_string_lossy(),
		));
		self.status = match epi_ui::launch::launch_postgres(
			"epi-dashboard",
			&args,
			self.secret.as_deref(),
		) {
			Ok(()) => format!(
				"Opening {} in the {}…",
				e.form.name,
				if what == "Dashboard" {
					"Dashboard".to_string()
				} else {
					format!("Dashboard ({})", what.to_lowercase())
				}
			),
			Err(err) => err,
		};
	}

	/// Nothing open in Enter: the projects on this computer on the left, the
	/// base's shared project on the right, or below it in a narrow window.
	pub(super) fn welcome(&mut self, ui: &mut egui::Ui) {
		let wide = ui.available_width() >= WIDE_START;
		if wide {
			egui::Panel::right("shared-project")
				.resizable(false)
				.exact_size(SHARED_WIDTH)
				.show(ui, |ui| {
					scroll(ui, "shared-scroll", |ui| self.shared_column(ui));
				});
		}
		egui::CentralPanel::default().show(ui, |ui| {
			scroll(ui, "local-scroll", |ui| {
				self.local_projects(ui);
				if !wide {
					ui.add_space(18.0);
					self.base_ui(ui);
				}
			});
		});
	}

	fn shared_column(&mut self, ui: &mut egui::Ui) {
		egui::Frame::new().inner_margin(SHARED_MARGIN).show(ui, |ui| {
			self.base_ui(ui);
		});
	}

	/// The ways to a project on another computer: with a key, or on a server.
	fn base_ui(&mut self, ui: &mut egui::Ui) {
		epi_ui::section(ui, tr("Send records to a base"));
		ui.add_space(8.0);
		ui.label(tr("On the same Wi-Fi: the base gives you a key. Get its form, enter records anywhere, and send them when you are back."));
		ui.add_space(8.0);
		self.join_item(ui);
		ui.add_space(8.0);
		ui.label(tr("Far away: the base sends you a form file. Open it here, enter records, and send them back in a file."));
		ui.add_space(8.0);
		self.received_item(ui);
		ui.add_space(24.0);
		egui::CollapsingHeader::new(tr(SHARED_TITLE))
			.default_open(false)
			.show(ui, |ui| self.server_panel(ui));
	}

	/// Open or import a project that is a file on this computer.
	fn local_projects(&mut self, ui: &mut egui::Ui) {
		ui.add_space(30.0);
		ui.label(egui::RichText::new("No form open").heading());
		ui.label(tr("Open a .db project above, import an Epi Info 7 project, or try Demo project."));
		ui.add_space(18.0);
		epi_ui::section(ui, "Import an Epi Info 7 project");
		ui.label(egui::RichText::new("Access project (.mdb, .accdb, .prj): its forms, fields and records, ready to enter into").small().weak());
		ui.horizontal_wrapped(|ui| {
			if ui
				.button(tr("Choose and import…"))
				.on_hover_text(
					"Pick the .mdb, .accdb or .prj; a copy is made in ~/Documents/EpiInfo",
				)
				.clicked()
			{
				self.files.show(
					ui.ctx(),
					"import",
					"Import an Epi Info 7 project",
					epi_ui::files::start_dir(&self.import_from),
					epi_ui::files::MDB,
					None,
				);
			}
			ui.add(egui::TextEdit::singleline(&mut self.import_from)
				.hint_text("or type ~/Documents/old/Sample.mdb")
				.desired_width(260.0));
			if ui.button(tr("Import")).clicked() {
				self.import_project();
			}
		});
		if let Some(e) = &self.import_error {
			ui.label(egui::RichText::new(e).color(ui.visuals().error_fg_color));
		}
		ui.add_space(18.0);
		self.recent_projects(ui);
	}

	pub(super) fn recent_projects(&mut self, ui: &mut egui::Ui) {
		epi_ui::section(ui, "Recent projects");
		// the list is shared with Analysis, which also opens .csv and Excel files
		let projects: Vec<_> = self.recent.iter().filter(|p| is_project(p)).collect();
		if projects.is_empty() {
			ui.label(egui::RichText::new("None yet.").weak());
			return;
		}
		let mut open = None;
		for p in projects {
			let name = p.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
			ui.horizontal(|ui| {
				if ui.button(name).on_hover_text(p.display().to_string()).clicked()
				{
					open = Some(p.clone());
				}
				if let Some(folder) = p.parent() {
					let folder =
						egui::RichText::new(folder.display().to_string());
					ui.add(egui::Label::new(folder.small().weak()).truncate());
				}
			});
		}
		if let Some(p) = open {
			self.secret = None;
			self.path = p.display().to_string();
			self.open_project(None);
		}
	}

	/// Create Forms starts here. Sharing with clinics comes later, in Enter.
	pub(super) fn design_start(&mut self, ui: &mut egui::Ui) {
		ui.add_space(30.0);
		ui.label(egui::RichText::new("Create Forms").heading());
		self.first_form_box(ui);
		ui.label(tr("Make a project, then design its first form."));
		ui.add_space(18.0);
		let action = design::new_project_panel(ui, &mut self.designer);
		self.project_action(ui, action);
	}

	/// Import the .mdb/.accdb/.prj named in the box into ~/Documents/EpiInfo/<name>.db
	/// (a free name) and open it.
	pub(super) fn import_project(&mut self) {
		self.import_error = None;
		let here = std::env::current_dir().unwrap_or_default();
		let from = epi_data::resolve(&here, &self.import_from);
		let stem = from
			.file_stem()
			.map(|s| s.to_string_lossy().to_string())
			.unwrap_or_else(|| "imported".into());
		let dest = (1..1000)
			.map(|n| {
				if n == 1 {
					format!("~/Documents/EpiInfo/{stem}.db")
				} else {
					format!("~/Documents/EpiInfo/{stem}{n}.db")
				}
			})
			.map(|p| epi_data::resolve(&here, &p))
			.find(|p| !p.exists())
			.unwrap_or_else(|| {
				epi_data::resolve(&here, "~/Documents/EpiInfo/imported.db")
			});
		match Project::import_mdb(&from, &dest) {
			Ok(_) => {
				self.path = dest.display().to_string();
				self.open_project(None);
				self.status = format!(
					"Imported {} into {}",
					from.display(),
					dest.display()
				);
				self.imported = Some((from, dest));
			}
			Err(e) => self.import_error = Some(format!("Could not import: {e}")),
		}
	}

	/// Make a new project with one empty form, or with the clinic register, and
	/// open it in the designer.
	pub(super) fn create_project(&mut self, path: &str, form: &str) {
		let url = epi_data::db::is_url(path);
		let mut p = epi_data::resolve(&std::env::current_dir().unwrap_or_default(), path);
		if p.extension().is_none() && !url {
			p.set_extension("db");
		}
		// what is shown: never the password
		let shown = if url {
			epi_data::postgres_security::stored_address(path)
		} else {
			p.display().to_string()
		};
		let form = if self.designer.clinic { "Patients" } else { form.trim() };
		self.designer.create_error = None;
		self.designer.existing = None;
		// check everything first, so a failed Create leaves no half-made file
		if let Err(e) = epi_data::project::check_name(form) {
			self.designer.create_error = Some(format!("Form name: {e}"));
			return;
		}
		if !url && p.exists() {
			self.designer.create_error =
				Some(format!("{} already exists.", p.display()));
			self.designer.existing = Some(p.display().to_string());
			return;
		}
		let name = if url {
			path.split('?')
				.next()
				.and_then(|base| base.rsplit('/').next())
				.filter(|d| !d.is_empty())
				.unwrap_or("Project")
				.to_string()
		} else {
			p.file_stem()
				.map(|s| s.to_string_lossy().to_string())
				.unwrap_or_else(|| "Project".into())
		};
		let made = Project::create_with(&p, &name, |pr| {
			if self.designer.clinic {
				clinic::install(pr)?;
			} else {
				pr.add_form(form)?;
			}
			Ok(())
		});
		match made {
			Ok(_) => {
				self.path =
					if url { shown.clone() } else { p.display().to_string() };
				self.open_project(Some(form));
				self.mode = Mode::Design;
				self.designer = Designer {
					new_project: self.designer.new_project.clone(),
					message: format!(
						"Project made: {shown}. Add fields to {form}.",
					),
					..Designer::default()
				};
			}
			Err(e) => {
				self.designer.create_error =
					Some(format!("Could not make the project: {e}"));
			}
		}
	}

	/// The file dialog the designer asked for: choices, a template or a sheet.
	pub(super) fn design_file_dialog(&mut self, ui: &mut egui::Ui, w: &str) {
		let ctx = ui.ctx().clone();
		match w {
			"choices" => self.files.show(
				&ctx,
				"choices",
				"Load choices from a file",
				epi_ui::files::start_dir(""),
				("Choice lists", &["csv", "xlsx", "ods"]),
				None,
			),
			"background" => self.files.show(
				&ctx,
				"background",
				"Choose a background picture",
				epi_ui::files::start_dir(""),
				("Picture (PNG, JPEG)", &["png", "jpg", "jpeg", "webp"]),
				None,
			),
			"template" => self.files.show(
				&ctx,
				"template",
				"Add a template",
				templates::folder(),
				("Template (Sieben .json, Epi Info 7 .xml)", &["json", "xml"]),
				None,
			),
			_ => self.files.show(
				&ctx,
				"sheet",
				"Make a form from a spreadsheet",
				epi_ui::files::start_dir(""),
				(
					"Spreadsheet (Excel, CSV)",
					&["xlsx", "xls", "xlsm", "ods", "csv"],
				),
				None,
			),
		}
	}

	/// A file was chosen in the file window; `tag` says what for.
	/// A spreadsheet chosen for a new form: the plan to check before making it.
	pub(super) fn sheet_chosen(&mut self, p: &Path) {
		let name = p
			.file_stem()
			.map(|s| s.to_string_lossy().to_string())
			.unwrap_or_else(|| "Form".into());
		let mut taken = self.forms.clone();
		// the name typed beside the button, else one from the file
		let typed = self.designer.new_form.trim().to_string();
		let form_name = if typed.is_empty() {
			design::name_from_question(&name, &taken)
		} else {
			typed
		};
		let empty_form = self
			.entry
			.as_ref()
			.filter(|e| e.form.fields.is_empty() && e.records.is_empty())
			.map(|e| e.form.name.clone());
		let mut plan = design::SheetPlan {
			file: p.to_path_buf(),
			replace_empty: empty_form.is_some(),
			empty_form,
			..Default::default()
		};
		let ext = p.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
		let names = match ext.as_str() {
			"xlsx" | "xls" | "xlsb" | "xlsm" | "ods" => epi_data::excel::sheet_names(p),
			_ => Ok(Vec::new()),
		};
		let setup = match names {
			Ok(names) if names.len() > 1 => plan.read_workbook(names, &mut taken),
			Ok(_) => epi_data::open(p, None)
				.map_err(|error| error.to_string())
				.and_then(|data| design::SheetForm::new(form_name, data))
				.map(|form| plan.forms.push(form)),
			Err(error) => Err(error.to_string()),
		};
		self.designer.message = match setup {
			Ok(()) => {
				self.designer.arrange = false;
				self.designer.show_preview = false;
				let workbook = plan.sheet_count > 1;
				self.designer.sheet = Some(plan);
				if workbook {
					String::new()
				} else {
					"Check the new form below, then press Make the form".into()
				}
			}
			Err(error) => format!("Could not read {}: {error}", p.display()),
		};
	}

	pub(super) fn files_chosen(&mut self, tag: String, paths: Vec<PathBuf>) {
		if tag == "received" {
			self.open_received_files(&paths);
		} else if let Some(path) = paths.into_iter().next() {
			self.file_chosen(tag, path);
		}
	}

	/// Use the file chosen in the file window. The tag says what it was for.
	pub(super) fn file_chosen(&mut self, tag: String, p: PathBuf) {
		let path = p.display().to_string();
		match tag.as_str() {
			"open" => {
				self.path = path;
				self.open_project(None);
			}
			"import" => {
				self.import_from = path;
				self.import_project();
			}
			"backup" => self.backup_to(&p),
			crate::phone_window::CODE => self.save_phone_code(&p),
			crate::phone_window::FORM => self.save_phone_form(&p),
			"merge" => self.merge_from(&p),
			"record-import" => self.open_record_import(&p, false),
			"offline-copy" => self.save_local_copy(&p),
			"clinic-file" => self.save_clinic_file(&p),
			"new-base" => self.make_new_base(&p),
			"form-file" => self.save_form_file(&p),
			"records-file" => self.make_records_file(&p),
			"receipts" => self.save_receipts(&p),
			"receipt" => self.save_receipt(&p),
			"package-receive" => self.open_package(&p),
			"package-save" => self.save_package(&p),
			"excel" => self.export_excel(&p),
			"new" => {
				self.designer.new_project = p;
				self.designer.existing = None;
				self.designer.create_error = None;
			}
			"template" => {
				if let Some(e) = &mut self.entry {
					let page_id =
						e.form.pages
							.get(self.designer.page)
							.map(|p| p.page_id);
					self.designer.message = match (read_template(&p), page_id) {
						(Ok(t), Some(pg)) => {
							let form = e.form.name.clone();
							let mut m = design::add_template(
								e,
								&form,
								pg,
								&t.template,
							);
							m.push_str(&keep_ei7_code(e, &t));
							m
						}
						(Err(err), _) => err,
						(_, None) => "Add a page first".into(),
					};
				}
			}
			"choices" => {
				if self.designer.import_draft.take().as_ref()
					== Some(&self.designer.draft)
				{
					match list_import::Import::open(&p, &self.designer.draft) {
						Ok(import) => {
							self.designer.list_import = Some(import)
						}
						Err(err) => self.designer.message = err,
					}
				} else {
					self.designer.message =
						"The field changed. Choose the file again.".into();
				}
			}
			"sheet" => self.sheet_chosen(&p),
			"background" => match std::fs::read(&p) {
				Ok(bytes) => {
					if let Some(canvas::Format::Background { draft, .. }) =
						&mut self.designer.format
					{
						draft.image = Some(bytes);
					}
				}
				Err(err) => {
					self.designer.message = format!("{}: {err}", p.display())
				}
			},
			_ => {}
		}
	}

	/// A picture dropped on the window goes into this page's image field.
	pub(super) fn dropped_picture(&mut self, ctx: &egui::Context, message_open: bool) {
		let dropped: Vec<PathBuf> = ctx.input(|i| {
			i.raw.dropped_files
				.iter()
				.map(|f| f.path().to_path_buf())
				.filter(|p| !p.as_os_str().is_empty())
				.collect()
		});
		if let (false, Some(path), Mode::Enter, Some(e)) =
			(message_open, dropped.first(), self.mode, &mut self.entry)
		{
			let page_id = e.form.pages.get(e.page).map(|p| p.page_id);
			let shown = e.shown();
			let slots: Vec<usize> = (0..e.form.fields.len())
				.filter(|&i| {
					e.form.fields[i].def.kind == FieldType::Image
						&& Some(e.form.fields[i].page_id) == page_id
						&& shown.get(i).copied().unwrap_or(true) && !e.form.fields
						[i]
						.def
						.read_only
				})
				.collect();
			match slots.iter().find(|&&i| e.buf[i].is_empty()).or(slots.first()) {
				Some(&i) => {
					e.buf[i] = path.display().to_string();
					self.status = format!(
						"Picture put in {} (saved with the record)",
						e.form.fields[i].def.name
					);
				}
				None => self.status =
					"This page has no photo field to put the picture in."
						.into(),
			}
		}
	}
}

pub(super) fn start_page(
	app: &mut App,
	page: usize,
	design: bool,
	tab_order: bool,
	field_picker: bool,
) {
	if let Some(e) = &mut app.entry {
		e.page = page.saturating_sub(1).min(e.form.pages.len().saturating_sub(1));
	}
	if design || tab_order || field_picker {
		app.mode = Mode::Design;
	}
	if let Some(e) = app.entry.as_ref().filter(|_| design || tab_order || field_picker) {
		app.designer.page = e.page;
		app.designer.quick = field_picker;
		if field_picker {
			// as after a right-click → New Field on an empty spot
			app.designer.new_position =
				e.form.pages
					.get(e.page)
					.map(|p| (p.page_id, egui::pos2(300.0, 330.0)));
		}
		if let Some(page) = e.form.pages.get(e.page).filter(|_| tab_order) {
			app.designer.tabs.show_on(page.page_id);
		}
	}
}
