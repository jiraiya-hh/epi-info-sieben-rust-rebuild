//! The bars above and below the form.

use super::*;

impl App {
	/// The bar at the top: open a project by window or by path, and go between
	/// entering records and designing the form.
	pub(super) fn top_bar(&mut self, ui: &mut egui::Ui) {
		epi_ui::app_bar(ui, "Enter", |ui| {
			if ui.button(tr("Open…"))
				.on_hover_text(tr("Open a project (.db)"))
				.clicked()
			{
				self.files.show(
					ui.ctx(),
					"open",
					"Open a project",
					epi_ui::files::start_dir(&self.path),
					epi_ui::files::PROJECT,
					None,
				);
			}
			// the path gives way, so "Design form" is never under the menus
			let rest_id = ui.scope_id().with("after-path");
			let rest = ui.data(|m| m.get_temp::<f32>(rest_id)).unwrap_or(0.0);
			let width = epi_ui::app_bar_box(ui, 260.0, rest);
			let r = epi_ui::files::project_path(ui, &mut self.path, width);
			let (path_right, path_top) = (r.rect.right(), r.rect.top());
			if r.changed() {
				self.secret = None;
			}
			if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
				self.open_project(None);
			}
			// for the first look; with a project open it is only in the way
			if self.entry.is_none()
				&& ui.button(tr("Demo project"))
					.on_hover_text(format!(
					"Make (or open) {DEMO}: a small outbreak form to try"
				))
					.clicked()
			{
				self.open_demo();
			}
			if self.forms.len() > 1 {
				let current = self
					.entry
					.as_ref()
					.map(|e| e.form.name.clone())
					.unwrap_or_default();
				let mut pick = current.clone();
				egui::ComboBox::from_id_salt("form")
					.selected_text(&pick)
					.show_ui(ui, |ui| choose_text(ui, &mut pick, &self.forms));
				if pick != current {
					self.open_project(Some(&pick)); // also leaves any related-form trail
				}
			}
			if self.entry.is_some() || self.mode == Mode::Design {
				ui.separator();
				self.mode_switch(ui);
			}
			let mut now = ui.cursor().left() - path_right + ui.spacing().item_spacing.x;
			if ui.cursor().top() > path_top + ui.spacing().interact_size.y / 2.0 {
				now = f32::INFINITY; // the rest went on in a second row
			}
			if (now - rest).abs() > 0.5 {
				ui.data_mut(|m| m.insert_temp(rest_id, now));
				ui.ctx().request_repaint();
			}
		});
		if epi_data::db::is_url(&self.path) {
			epi_ui::postgres::edit(ui, &mut self.path);
		}
	}

	/// "Enter data" | "Design form".
	pub(super) fn mode_switch(&mut self, ui: &mut egui::Ui) {
		let before = self.mode;
		let mut to = self.mode;
		epi_ui::segmented(
			ui,
			&mut to,
			&[(Mode::Enter, tr("Enter data")), (Mode::Design, tr("Design form"))],
		);
		// design → entry: the field being edited is saved first;
		// entry → design with unsaved typing: ask, never refuse silently
		if to == Mode::Design && before == Mode::Enter {
			self.edit_form();
		} else if to != before && self.leave_design() && self.save_current() {
			self.mode = to;
		}
		if self.mode == before {
			return;
		}
		// entering → design: keep what was typed; design → entry: pick up changes
		self.reload_entry();
	}

	/// Read the open form again. If that fails, the old one stays and the
	/// status line says so, after what it already says.
	pub(super) fn reload_entry(&mut self) {
		if let Some(Err(err)) = self.entry.as_mut().map(Entry::reload) {
			self.add_status(&format!(
				"The form could not be read again, so what is shown may be old: {err}"
			));
		}
	}

	pub(super) fn add_status(&mut self, more: &str) {
		if !self.status.is_empty() {
			self.status.push_str(". ");
		}
		self.status.push_str(more);
	}

	/// "Back to" the record that opened this child form, if any. True
	/// when the user went back.
	pub(super) fn back_bar(&mut self, ui: &mut egui::Ui, name: &str) -> bool {
		let Some(b) = self.trail.last() else { return false };
		let mut back = false;
		ui.horizontal(|ui| {
			back = ui
				.button(format!("◀ Back to {}", b.form))
				.on_hover_text(
					"Save and return to the record that opened this form",
				)
				.clicked();
			ui.label(egui::RichText::new(format!("{name} of {}", b.title)).weak());
		});
		if back {
			self.go_back();
			return true;
		}
		false
	}

	/// As Epi Info 7's Enter toolbar: this form in the other tools, then the
	/// rest under More (Epi Info 7's Edit Form is the Design form switch).
	pub(super) fn tool_buttons(&mut self, ui: &mut egui::Ui) {
		let local = !epi_data::db::is_url(&self.path);
		let why = if local {
			""
		} else {
			" (for a project file; on a server, open it from the Dashboard)"
		};
		for (label, extra, hover) in [
			(
				"Line Listing",
				&["--list"][..],
				"All records in a table, in the Dashboard",
			),
			("Dashboard", &[][..], "Open this form in the Dashboard"),
			("Map", &["--map"][..], "Map this form's records"),
		] {
			if label == "Map" && !self.has_places() {
				continue;
			}
			if ui.add_enabled(local, egui::Button::new(tr(label)))
				.on_hover_text(format!("{}{why}", tr(hover)))
				.clicked()
			{
				self.open_in(label, extra);
			}
		}
		ui.menu_button(tr("Share"), |ui| self.share_menu(ui, local));
		ui.menu_button(tr("More"), |ui| self.more_menu(ui));
	}

	/// Whether the form asks for a latitude and a longitude. Other maps, such
	/// as cases by district, start from Create Maps.
	pub(super) fn has_places(&self) -> bool {
		self.entry.as_ref().is_some_and(|e| !crate::model::gps_pairs(&e.form).is_empty())
	}

	/// The Share menu: collecting with phones and with other computers, and
	/// data packages.
	fn share_menu(&mut self, ui: &mut egui::Ui, local: bool) {
		self.phone_item(ui);
		let copy = self.offline.source.is_some();
		if !local {
			self.clinic_file_item(ui);
		} else if !copy {
			self.computers_item(ui);
		}
		self.received_item(ui);
		self.join_item(ui);
		if local && copy {
			self.lost_base_items(ui);
		}
		ui.separator();
		self.package_items(ui, local);
	}

	/// The More menu: growth chart, backup, bringing records in and out, and
	/// printing.
	pub(super) fn more_menu(&mut self, ui: &mut egui::Ui) {
		let local = !epi_data::db::is_url(&self.path);
		if ui.button(tr("Growth chart for this child"))
			.on_hover_text(
				"This child's visits on a WHO growth chart, in the Dashboard",
			)
			.clicked()
		{
			self.growth_chart();
			ui.close();
		}
		if ui.add_enabled(local, egui::Button::new(tr("Back up project…")))
			.on_hover_text(tr("A dated copy of the whole project, e.g. on a USB stick"))
			.clicked()
		{
			self.ask_backup(ui.ctx());
			ui.close();
		}
		if ui.add_enabled(local, egui::Button::new(tr("Bring in records…")))
			.on_hover_text(tr("Add the records from a copy of this project used on another laptop"))
			.clicked()
		{
			let start = epi_ui::files::start_dir(&self.path);
			self.files.show(ui.ctx(), "merge", "Bring in records from another copy", start, epi_ui::files::PROJECT, None);
			ui.close();
		}
		if ui.add_enabled(local, egui::Button::new(tr("Import records from Epi Info 7…")))
			.clicked()
		{
			self.files.show(
				ui.ctx(),
				"record-import",
				"Choose an Epi Info 7 project",
				epi_ui::files::start_dir(&self.path),
				epi_ui::files::MDB,
				None,
			);
			ui.close();
		}
		if ui.add_enabled(self.entry.is_some(), egui::Button::new(tr("Export to Excel…")))
			.on_hover_text(
				"This form's records as an Excel file, with Yes/No and list labels",
			)
			.clicked()
		{
			let name = self
				.entry
				.as_ref()
				.map(|e| epi_ui::files::dated(&e.form.name, "xlsx"))
				.unwrap_or_default();
			let start = epi_ui::files::start_dir(&self.path);
			self.files.show(
				ui.ctx(),
				"excel",
				"Export to Excel",
				start,
				("Excel workbook (.xlsx)", &["xlsx"]),
				Some(&name),
			);
			ui.close();
		}
		ui.menu_button(tr("Print"), |ui| {
			if ui
				.button(tr("Blank form (for field collection)"))
				.on_hover_text(tr("Answer lines and ☐ boxes to fill in by hand; type them in here later"))
				.clicked()
			{
				if let Some(e) = &self.entry {
					self.status = design::print_blank(e, &e.form);
				}
				ui.close();
			}
			if ui.button(tr("This record")).clicked() {
				self.print(false);
				ui.close();
			}
			if ui.button(tr("All records")).clicked() {
				self.print(true);
				ui.close();
			}
		});
	}

	/// After an import: where the copy is, and that the original is unchanged.
	pub(super) fn imported_note(&mut self, ui: &mut egui::Ui) {
		let Some((from, dest)) = &self.imported else { return };
		let mut close = false;
		ui.horizontal_wrapped(|ui| {
			ui.label(format!(
				"Imported a copy into {}. The original {} was not changed.",
				dest.display(),
				from.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()
			));
			if ui.button(tr("Show folder")).clicked() {
				let dir = dest.parent().unwrap_or(dest);
				self.status = epi_ui::files::open_with_desktop(dir);
			}
			close = ui
				.add(icons::icon_button(ui, Icon::X))
				.on_hover_text(tr("Hide this note"))
				.clicked();
		});
		if close {
			self.imported = None;
		}
	}

	/// The first, previous, next and last buttons round the record's position
	/// `pos`; `n` is the number of records.
	pub(super) fn record_navigation(&mut self, ui: &mut egui::Ui, pos: &str, n: usize) {
		if ui.add(egui::Button::new(icons::image(
			ui,
			Icon::ChevronsLeft,
			icons::Size::Small,
		)))
		.on_hover_text(tr("First record"))
		.clicked() && n > 0
		{
			self.act("First record", |e| e.go(Position::Record(0)));
		}
		if ui.add(egui::Button::new(icons::image(
			ui,
			Icon::ChevronLeft,
			icons::Size::Small,
		)))
		.on_hover_text(tr("Previous record (Page Up)"))
		.clicked()
		{
			self.act("Previous record", Entry::previous);
		}
		ui.label(pos);
		if ui.add(egui::Button::new(icons::image(
			ui,
			Icon::ChevronRight,
			icons::Size::Small,
		)))
		.on_hover_text(tr("Next record (Page Down)"))
		.clicked()
		{
			self.act("Next record", Entry::next);
		}
		if ui.add(egui::Button::new(icons::image(
			ui,
			Icon::ChevronsRight,
			icons::Size::Small,
		)))
		.on_hover_text(tr("Last record"))
		.clicked() && n > 0
		{
			self.act("Last record", |e| e.go(Position::Record(e.records.len() - 1)));
		}
	}

	/// The bar above the form: which record is shown, whether it is deleted, and
	/// what can be done with it.
	pub(super) fn record_bar(&mut self, ui: &mut egui::Ui) {
		let Some(e) = &self.entry else { return };
		let (pos, deleted, changed, n, name) = (
			e.position_text(),
			e.current_deleted(),
			e.changed(),
			e.records.len(),
			e.form.name.clone(),
		);
		if self.back_bar(ui, &name) {
			return;
		}
		let one_form = self.forms.len() <= 1;
		ui.horizontal_wrapped(|ui| {
			// with several forms the picker above already names this one
			if one_form {
				ui.label(egui::RichText::new(&name).strong());
				ui.separator();
			}
			let find =
				(icons::image(ui, Icon::Search, icons::Size::Small), tr("Find…"));
			if ui.add(egui::Button::new(find).selected(self.find.is_some()))
				.on_hover_text(tr("Find records (Ctrl+F)"))
				.clicked()
			{
				self.toggle_find();
			}
			if ui.add(icons::button(ui, Icon::Plus, tr("New Record")))
				.on_hover_text(tr("New record (Ctrl+N)"))
				.clicked()
			{
				self.new_record();
			}
			ui.separator();
			self.record_navigation(ui, &pos, n);
			ui.separator();
			if ui.add_enabled(changed, save_button(ui, changed))
				.on_hover_text(tr(
					"Save (Ctrl+S); moving to another record saves too",
				))
				.clicked()
			{
				self.act("Saved", Entry::save);
			}
			let in_record = matches!(
				self.entry.as_ref().map(|e| e.at),
				Some(Position::Record(_))
			);
			let del_label = if deleted { tr("Undelete") } else { tr("Delete") };
			let delete_button = if deleted {
				egui::Button::new(del_label)
			} else {
				icons::button(ui, Icon::Trash, del_label)
			};
			if ui.add_enabled(in_record && self.offline.source.is_none(), delete_button)
				.on_hover_text(tr(
					"Deleted records stay in the file and can be restored",
				))
				.clicked()
			{
				self.act(
					if deleted { "Restored" } else { "Marked deleted" },
					|e| e.toggle_deleted().map(|_| true),
				);
			}
			if self.offline.source.is_none()
				&& deleted && ui
				.button(egui::RichText::new("Delete for good…")
					.color(ui.visuals().error_fg_color))
				.clicked()
			{
				self.confirm = Some(Confirm::Record);
			}
			let marked = self
				.entry
				.as_ref()
				.map_or(0, |e| e.records.iter().filter(|r| r.deleted).count());
			if self.offline.source.is_none()
				&& marked > 0 && ui
				.small_button(format!("Remove all deleted ({marked})…"))
				.clicked()
			{
				self.confirm = Some(Confirm::AllDeleted(marked));
			}
			ui.separator();
			self.tool_buttons(ui);
			// last, so that typing does not move the buttons
			self.save_state(ui, changed);
			self.sender(ui);
			if deleted {
				ui.label(egui::RichText::new("DELETED")
					.strong()
					.color(ui.visuals().error_fg_color));
			}
		});
	}

	/// Where a record came from, when a phone or a clinic sent it.
	fn sender(&mut self, ui: &mut egui::Ui) {
		let Some(e) = &self.entry else { return };
		let Some(id) = e.current_id() else { return };
		if self.sender.as_ref().is_none_or(|(of, _)| *of != id) {
			// asked once for each record, not on every frame
			let who = match e.project.first_saved_by(&e.form, &id) {
				Ok(who) => who.unwrap_or_default(),
				Err(err) => {
					self.status = err.to_string();
					String::new()
				}
			};
			self.sender = Some((id, who));
		}
		let Some((_, who)) = &self.sender else { return };
		if let Some(who) = place_of(who) {
			let text = tr("From {who}").replace("{who}", who);
			ui.label(egui::RichText::new(text).weak());
		}
	}

	/// Open this form in the Dashboard (with `extra`: --map, --list). A
	/// record with unsaved changes is not saved silently: the person is
	/// asked first (Save / Don't save / Cancel).
	pub(super) fn open_in(&mut self, what: &str, extra: &[&str]) {
		let extra: Vec<String> = extra.iter().map(|a| a.to_string()).collect();
		if !self.cc_flush() {
			return;
		}
		if self.entry.as_ref().is_some_and(Entry::changed) {
			self.leaving = Some(Leave::Open(what.to_string(), extra));
			return;
		}
		self.launch_in(what, &extra);
	}

	/// More: receive and make Epi Info 7 data packages.
	pub(super) fn package_items(&mut self, ui: &mut egui::Ui, local: bool) {
		if ui.add_enabled(local, egui::Button::new(tr("Receive a data package (.edp7)…")))
			.on_hover_text(tr("Records an Epi Info 7 office packaged for transport"))
			.clicked()
		{
			self.files.show(
				ui.ctx(),
				"package-receive",
				"Choose a data package",
				epi_ui::files::start_dir(&self.path),
				epi_ui::files::PACKAGE,
				None,
			);
			ui.close();
		}
		if ui.add_enabled(local, egui::Button::new(tr("Package for transport (.edp7)…")))
			.on_hover_text(
				"Records for another Epi Info office, encrypted with a password",
			)
			.clicked()
		{
			if self.save_current() {
				let current = self.entry.as_ref().and_then(|e| e.current_id());
				self.package_export =
					Some(package_export::PackageExport::new(current));
			}
			ui.close();
		}
	}
}

/// Where a record came from, when it came from others: "phone 5ae8", or a
/// place. Older records have the name of an account after the place.
fn place_of(who: &str) -> Option<&str> {
	if who.starts_with("phone ") {
		return Some(who);
	}
	who.strip_prefix("from ").or_else(|| who.split_once(": ").map(|(place, _)| place))
}

#[test]
fn only_the_place_is_shown() {
	assert_eq!(place_of("from North"), Some("North"));
	assert_eq!(place_of("North: someone"), Some("North"));
	assert_eq!(place_of("phone 5ae8"), Some("phone 5ae8"));
	assert_eq!(place_of("someone"), None);
}
