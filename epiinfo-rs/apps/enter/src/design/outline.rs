//! The list of pages and fields, and templates.

use super::*;

/// One field in the outline: select it to edit, or move it up or down.
pub(super) fn field_row(
	ui: &mut egui::Ui,
	e: &mut Entry,
	d: &mut Designer,
	(form, fields): (&Form, &[StoredField]),
	k: usize,
	f: &StoredField,
) {
	let selected = d.draft.field_id == Some(f.field_id);
	let show_moves = selected || ui.rect_contains_pointer(ui.max_rect());
	for (up, icon, tooltip) in [
		(false, Icon::ArrowDown, "Move field down"),
		(true, Icon::ArrowUp, "Move field up"),
	] {
		let can = if up { k > 0 } else { k + 1 < fields.len() };
		let button = icons::icon_button(ui, icon);
		let response = if show_moves {
			ui.add_enabled(can, button)
				.on_disabled_hover_text(tooltip)
				.on_hover_text(tooltip)
		} else {
			ui.add_visible(false, button)
		};
		if response.clicked() {
			if let Err(err) = e.project.move_field(form, f.field_id, up) {
				d.message = err.to_string();
			}
			reload(e, d);
		}
	}
	let kind = tr(short(f.def.kind));
	let r = ui
		.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
			// name, then its type in small grey; both left, long names wrap
			let body = egui::TextStyle::Body.resolve(ui.style());
			let small = egui::TextStyle::Small.resolve(ui.style());
			let mut job = egui::text::LayoutJob::default();
			job.append(
				&f.def.name,
				0.0,
				egui::TextFormat::simple(body, ui.visuals().text_color()),
			);
			job.append(
				&format!("\n{kind}"),
				0.0,
				egui::TextFormat::simple(small, ui.visuals().weak_text_color()),
			);
			job.wrap.max_width =
				ui.available_width() - 2.0 * ui.spacing().button_padding.x;
			job.wrap.break_anywhere = true;
			ui.add(egui::Button::selectable(selected, job))
				.on_hover_text(format!("{}\n{kind}", f.def.name))
		})
		.inner;
	if r.clicked() {
		if !selected {
			if !leave(e, d) {
				return;
			}
			// Read again: leaving may just have saved a change.
			let Some(idx) = e.form.fields.iter().position(|x| x.field_id == f.field_id)
			else {
				return;
			};
			match stored_draft(e, idx) {
				Ok(draft) => d.open(draft),
				Err(why) => {
					d.message = why;
					return;
				}
			}
		}
		d.selected = vec![f.field_id];
		d.reveal_field = Some(f.field_id);
	}
}

pub(super) fn field_list(ui: &mut egui::Ui, e: &mut Entry, d: &mut Designer, form: &Form) {
	ui.add_space(10.0);
	ui.label(egui::RichText::new(tr("Fields on this page")).strong());
	let page_id = form.pages.get(d.page).map(|p| p.page_id);
	let fields: Vec<_> =
		form.fields.iter().filter(|f| Some(f.page_id) == page_id).cloned().collect();
	if fields.is_empty() {
		ui.label(egui::RichText::new(tr("none yet")).weak());
	}
	for (k, f) in fields.iter().enumerate() {
		let size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
		ui.allocate_ui_with_layout(
			size,
			egui::Layout::right_to_left(egui::Align::Center),
			|ui| {
				field_row(ui, e, d, (form, &fields), k, f);
			},
		);
	}
}

/// The left column: pages and their fields.
pub fn outline(ui: &mut egui::Ui, e: &mut Entry, d: &mut Designer) {
	let form = e.form.clone();
	ui.label(egui::RichText::new(tr("Pages")).strong());
	for (i, p) in form.pages.iter().enumerate() {
		if ui.selectable_label(d.page == i, format!("{}. {}", i + 1, p.name)).clicked()
			&& d.page != i && leave(e, d)
		{
			d.page = i;
			d.page_name = p.name.clone();
			d.open(Draft::new_field());
		}
	}
	ui.collapsing(tr("Page options"), |ui| {
		ui.horizontal(|ui| {
			if ui.small_button(tr("+ Page")).clicked() {
				let n = form.pages.len() + 1;
				match e.project.add_page(&form.name, &format!("Page {n}")) {
					Ok(_) => {
						d.page = form.pages.len();
						d.message = format!("Page {n} added");
					}
					Err(err) => d.message = err.to_string(),
				}
				reload(e, d);
			}
			if let Some(p) = form
				.pages
				.get(d.page)
				.filter(|_| ui.small_button(tr("Delete page")).clicked())
			{
				d.message = match e.project.delete_page(&form, p.page_id) {
					Ok(()) => {
						d.page = d.page.saturating_sub(1);
						"Page deleted".into()
					}
					Err(err) => err.to_string(),
				};
				reload(e, d);
			}
		});
		if let Some(p) = form.pages.get(d.page) {
			ui.horizontal(|ui| {
				if d.page_name.is_empty() {
					d.page_name = p.name.clone();
				}
				ui.add(egui::TextEdit::singleline(&mut d.page_name)
					.desired_width(140.0));
				if ui.small_button(tr("Rename")).clicked() {
					d.message = match e
						.project
						.rename_page(p.page_id, &d.page_name)
					{
						Ok(()) => "Page renamed".into(),
						Err(err) => err.to_string(),
					};
					reload(e, d);
				}
			});
		}
	});
	field_list(ui, e, d, &form);
	ui.add_space(6.0);
	ui.horizontal_wrapped(|ui| {
		if ui.button(tr("+ Add field")).clicked() && leave(e, d) {
			d.open(Draft::new_field());
			d.arrange = true;
			d.panel = true;
			d.show_preview = false;
			d.message = "New field: fill it in, then press Add to page".into();
		}
		ui.menu_button(tr("More fields"), |ui| {
		if ui.button(tr("+ GPS location")).on_hover_text(tr("Two number fields, Latitude (−90 to 90) and Longitude (−180 to 180); in Enter a pasted location or map link fills both")).clicked() && leave(e, d) {
			d.message = match form.pages.get(d.page) {
				Some(p) => add_gps(e, &form, p.page_id).unwrap_or_else(|err| err.to_string()),
				None => "Add a page first".into(),
			};
			reload(e, d);
		}
		if ui.button(tr("+ Case classification")).on_hover_text(tr("A list field CaseClass: Confirmed, Probable, Suspected, Not a case")).clicked() && leave(e, d) {
			d.message = match form.pages.get(d.page) {
				Some(p) => add_case_class(e, &form, p.page_id).unwrap_or_else(|err| err.to_string()),
				None => "Add a page first".into(),
			};
			reload(e, d);
		}
		});
	});
	ui.add_space(6.0);
	let head = if d.templates_open { "▾ Templates" } else { "▸ Templates" };
	if ui.selectable_label(d.templates_open, head)
		.on_hover_text(tr("Blocks of questions saved once and added to any form"))
		.clicked()
	{
		d.templates_open = !d.templates_open;
	}
	if d.templates_open {
		templates_ui(ui, e, d, &form);
	}
}

/// Add a template to this page; save this page or the form as one.
pub(super) fn templates_ui(ui: &mut egui::Ui, e: &mut Entry, d: &mut Designer, form: &Form) {
	let Some(page_id) = form.pages.get(d.page).map(|p| p.page_id) else { return };
	ui.label(egui::RichText::new(tr("Add to this page")).small().weak());
	let mut chosen: Option<crate::templates::Template> = None;
	ui.horizontal_wrapped(|ui| {
		for t in crate::templates::builtin() {
			let fields: Vec<String> =
				t.pages.iter()
					.flat_map(|(_, f)| f.iter().map(|d| d.prompt.clone()))
					.collect();
			if ui.small_button(&t.name).on_hover_text(fields.join(", ")).clicked() {
				chosen = Some(t);
			}
		}
		for (name, file) in crate::templates::saved() {
			if ui.small_button(format!("{name} ★"))
				.on_hover_text(tr("your template"))
				.clicked()
			{
				match std::fs::read_to_string(&file)
					.map_err(|x| x.to_string())
					.and_then(|t| crate::templates::Template::from_json(&t))
				{
					Ok(t) => chosen = Some(t),
					Err(err) => d.message = err,
				}
			}
		}
		if ui.small_button(tr("Choose a file…")).clicked() {
			d.want_file = Some("template");
		}
	});
	if let Some(t) = chosen {
		d.message = add_template(e, &form.name, page_id, &t);
	}
	ui.label(egui::RichText::new(tr("Save as a template")).small().weak());
	ui.horizontal(|ui| {
		ui.add(egui::TextEdit::singleline(&mut d.template_name)
			.hint_text("name, e.g. Household")
			.desired_width(120.0));
		let name = d.template_name.trim().to_string();
		let ok = !name.is_empty() && !name.contains(['/', '\\']);
		for (label, page) in [("this page", Some(page_id)), ("whole form", None)] {
			if ui.add_enabled(ok, egui::Button::new(label).small()).clicked() {
				d.message =
					save_template(e, form, page, &name).unwrap_or_else(|err| {
						format!("Could not save the template: {err}")
					});
			}
		}
	});
}

/// Keep a page (or the whole form) as the user's own template.
pub(super) fn save_template(
	e: &Entry,
	form: &Form,
	page: Option<i64>,
	name: &str,
) -> Result<String, epi_data::DataError> {
	let t = crate::templates::Template {
		name: name.to_string(),
		..crate::templates::Template::of_form(&e.project, form, page)?
	};
	let file = crate::templates::folder().join(format!("{name}.json"));
	epi_data::files::write_file(&file, t.to_json())?;
	Ok(format!("Template {name} saved ({}); it is listed with ★", file.display()))
}

/// Add a template's questions to a page; reports what happened.
pub fn add_template(
	e: &mut Entry,
	form: &str,
	page_id: i64,
	t: &crate::templates::Template,
) -> String {
	let r = crate::templates::apply(&mut e.project, form, page_id, t);
	let said = match r {
		Ok(n) => format!("{} added: {n} question(s)", t.name),
		Err(err) => format!("Could not add {}: {err}", t.name),
	};
	match e.reload() {
		Ok(()) => said,
		Err(err) => format!("{said}. {}", not_reloaded(&err)),
	}
}

/// Add a Latitude/Longitude pair (Latitude2/Longitude2… if taken).
pub(super) fn add_gps(
	e: &mut Entry,
	form: &Form,
	page_id: i64,
) -> Result<String, epi_data::DataError> {
	let taken = |n: &str| form.fields.iter().any(|f| f.def.name.eq_ignore_ascii_case(n));
	let k = (1..).find(|k| {
		let s = if *k == 1 { String::new() } else { k.to_string() };
		!taken(&format!("Latitude{s}")) && !taken(&format!("Longitude{s}"))
	});
	let s = match k {
		Some(1) | None => String::new(),
		Some(k) => k.to_string(),
	};
	for (name, prompt, lo, hi) in [
		("Latitude", "Latitude (−90 to 90)", "-90", "90"),
		("Longitude", "Longitude (−180 to 180)", "-180", "180"),
	] {
		let mut d = epi_data::project::FieldDef::new(
			&format!("{name}{s}"),
			prompt,
			FieldType::Number,
		);
		(d.lower, d.upper) = (Some(lo.into()), Some(hi.into()));
		e.project.add_field(&form.name, page_id, &d)?;
	}
	Ok(format!("Latitude{s} and Longitude{s} added"))
}

pub(super) fn add_case_class(
	e: &mut Entry,
	form: &Form,
	page_id: i64,
) -> Result<String, epi_data::DataError> {
	if form.field("CaseClass").is_some() {
		return Ok("CaseClass is already on this form".into());
	}
	let mut d = epi_data::project::FieldDef::new(
		"CaseClass",
		"Case classification",
		FieldType::LegalValues,
	);
	d.choices = CASE_CLASSES.iter().map(|c| c.to_string()).collect();
	e.project.add_field(&form.name, page_id, &d)?;
	Ok("CaseClass added: Confirmed, Probable, Suspected, Not a case. In Analysis: FREQ CaseClass, or SELECT CaseClass = \"Confirmed\"".into())
}

/// Where a field goes on its page: beside the question before it (same
/// height, further right, as Epi Info lays out) or on a line of its own.
pub fn place(
	form: &Form,
	page_id: i64,
	field_id: Option<i64>,
	beside: bool,
	def: &mut epi_data::project::FieldDef,
) {
	let on_page: Vec<&epi_data::project::StoredField> =
		form.fields.iter().filter(|f| f.page_id == page_id).collect();
	let prev = match field_id {
		Some(id) => on_page.iter().take_while(|f| f.field_id != id).last().copied(),
		None => on_page.last().copied(),
	};
	match prev {
		Some(p) if beside => {
			def.top = p.def.top;
			def.left = (p.def.left + 0.45).min(0.9);
		}
		Some(p) if def.left > 0.15 || field_id.is_none() => {
			// back on its own line (a new field goes below the rest)
			def.left = 0.0;
			def.top = if field_id.is_none() { 0.0 } else { p.def.top + 0.025 };
		}
		_ => {}
	}
}

/// A related-form field naming a form that does not exist yet: make it.
pub(super) fn make_target(
	e: &mut Entry,
	def: &epi_data::project::FieldDef,
) -> Result<(), epi_data::DataError> {
	if let (FieldType::Related, Some(t)) = (def.kind, &def.related) {
		if !t.eq_ignore_ascii_case(&e.form.name)
			&& !e.project.form_names()?.iter().any(|f| f.eq_ignore_ascii_case(t))
		{
			e.project.add_form(t)?;
		}
	}
	Ok(())
}
