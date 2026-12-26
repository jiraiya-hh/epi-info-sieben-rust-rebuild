//! One page of the form, as rows of questions.

use super::*;

impl App {
	/// Open or close Find. Opening saves the record being typed first.
	pub(super) fn toggle_find(&mut self) {
		if self.find.take().is_none() && self.entry.is_some() && self.save_current() {
			self.find = Some(find::FindView { focus: true, ..Default::default() });
		}
	}

	pub(super) fn find_page(&mut self, ui: &mut egui::Ui) {
		let (Some(e), Some(f)) = (&self.entry, &mut self.find) else { return };
		match find::ui(ui, e, f) {
			find::Action::None => {}
			find::Action::Close => self.find = None,
			find::Action::Open(gid) => {
				self.find = None;
				self.act("Found", |e| e.go_to_id(&gid));
			}
		}
	}

	/// The form's pages on the left, as Epi Info 7's Enter shows them; a
	/// click goes to that page (its check code runs first).
	pub(super) fn page_panel(&mut self, ui: &mut egui::Ui) {
		let Some(e) = &self.entry else { return };
		ui.add_space(6.0);
		ui.label(egui::RichText::new(tr("Pages")).strong());
		let mut page = e.page;
		for (i, p) in e.form.pages.iter().enumerate() {
			let width = (ui.available_width() - 2.0 * ui.spacing().button_padding.x)
				.max(1.0);
			let text = egui::WidgetText::from(format!("{}. {}", i + 1, p.name));
			let label = text.into_galley_impl(
				ui.ctx(),
				ui.style(),
				egui::text::TextWrapping {
					max_width: width,
					max_rows: 2,
					..Default::default()
				},
				egui::TextStyle::Button.into(),
				egui::Align::Center,
			);
			if ui.add(egui::Button::selectable(page == i, label))
				.on_hover_text(&p.name)
				.clicked()
			{
				page = i;
			}
		}
		if page != e.page && self.cc_flush() {
			if let Some(e) = &mut self.entry {
				e.page = page;
			}
		}
	}

	/// The page of the form being filled in, at the chosen zoom.
	pub(super) fn form_page(&mut self, ui: &mut egui::Ui) {
		if self.entry.is_none() {
			ui.add_space(40.0);
			ui.vertical_centered(|ui| {
				ui.label(egui::RichText::new("No form open.").heading());
				ui.label(tr("Type a project file above and press Open, or press Demo project."));
			});
			return;
		}
		let e = self.entry.as_mut().expect("form is open");
		let page_id = e.form.pages.get(e.page).map(|p| p.page_id);
		for pair @ (lat, lon) in model::gps_pairs(&e.form) {
			if Some(e.form.fields[lat].page_id) != page_id || !e.can_place_pin(pair) {
				continue;
			}
			if ui.button(format!(
				"Place pin for {} / {}",
				e.form.fields[lat].def.name, e.form.fields[lon].def.name
			))
			.clicked()
			{
				let current = e.buf[lat].parse().ok().zip(e.buf[lon].parse().ok());
				match pin::Picker::open(
					std::path::Path::new(epi_map::COUNTRIES),
					pair,
					current,
				) {
					Ok(picker) => self.pin = Some(picker),
					Err(error) => self.status = error,
				}
			}
		}
		let mut fields = e.form.fields.iter().filter(|f| Some(f.page_id) == page_id);
		let placed = |f: &epi_data::project::StoredField| {
			f.layout_index.is_some() || f.def.prompt_position.is_some()
		};
		let page_width = if fields.any(placed) {
			canvas::page_size(&e.form).x
		} else {
			ENTRY_GRID_WIDTH
		};
		let (fixed, scale) = entry_zoom(ui, self.entry_zoom, page_width);
		if fixed != self.entry_zoom {
			self.entry_zoom = fixed;
			let mut defaults = epi_ui::settings::Defaults::load();
			defaults.enter_zoom = fixed;
			if let Err(error) = defaults.save() {
				self.status = error.to_string();
			}
		}
		let _zoom = canvas::set_zoom(scale);
		// sideways too: a wide form never hides a field
		let clicked = egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
			ui.set_max_width(page_width.max(ENTRY_GRID_WIDTH) * scale);
			let style = ui.style_mut();
			for font in style.text_styles.values_mut() {
				font.size *= scale;
			}
			style.spacing.interact_size *= scale;
			style.spacing.item_spacing *= scale;
			style.spacing.button_padding *= scale;
			e.split_locations();
			e.calculate();
			let shown = e.visible();
			let calc = calculated(&e.form, &e.rules);
			fields_grid(
				ui,
				"fields",
				&e.form,
				page_id,
				&mut e.buf,
				&Extra {
					errors: &e.errors,
					shown: &shown,
					calc: &calc,
					counts: &e.child_counts,
					photos: Some(&e.photos),
					disabled: &e.cc_disabled,
					high: &e.cc_high,
					required: &e.cc_required,
				},
			)
		});
		e.drop_fixed_errors();
		if let Some(i) = clicked.inner {
			if e.form.fields[i].def.kind == FieldType::Related {
				self.open_related(i);
			} else {
				self.cc_choice = Some(i);
			}
		}
	}

	/// An open project without forms: make the first one on the designer's start page.
	pub(super) fn first_form_box(&mut self, ui: &mut egui::Ui) {
		if !self.forms.is_empty() {
			return;
		}
		let Some(mut pr) = self.pending.take() else { return };
		ui.label(format!("{} has no forms. Make one:", self.path.trim()));
		ui.horizontal(|ui| {
			ui.add(egui::TextEdit::singleline(&mut self.first_form)
				.desired_width(160.0));
			if ui.button(tr("New form")).clicked() {
				self.make_first_form(&mut pr);
			}
		});
		ui.add_space(16.0);
		if self.pending.is_none() && self.entry.is_none() && self.forms.is_empty() {
			self.pending = Some(pr);
		}
	}

	/// Add the form named in the box and open it in Design.
	pub(super) fn make_first_form(&mut self, pr: &mut Project) {
		match pr.add_form(self.first_form.trim()) {
			Ok(f) => {
				let name = f.name.clone();
				self.open_project(Some(&name));
				self.mode = Mode::Design;
			}
			Err(e) => self.status = e.to_string(),
		}
	}
}

/// Which fields are worked out by a rule (not typed).
pub(super) fn calculated(
	form: &epi_data::project::Form,
	rules: &[(usize, epi_data::project::RuleKind, epi_analysis::program::Expr, String)],
) -> Vec<bool> {
	let mut c = vec![false; form.fields.len()];
	for (i, k, _, _) in rules {
		if *k == epi_data::project::RuleKind::Calculate {
			c[*i] = true;
		}
	}
	// filled by a Codes field: not typed either
	for (j, by) in model::filled_by(form).into_iter().enumerate() {
		if by.is_some() {
			c[j] = true;
		}
	}
	c
}

pub(super) const ENTRY_GRID_WIDTH: f32 = 760.0;

pub(super) const ENTRY_ZOOM_STEPS: [f32; 5] = [0.75, 1.0, 1.25, 1.5, 1.75];

/// The form's zoom: the size it was designed at (100%) unless the user
/// chose another with Ctrl +/−; Ctrl 0 goes back to 100%.
pub(super) fn entry_zoom(
	ui: &egui::Ui,
	fixed: Option<f32>,
	_page_width: f32,
) -> (Option<f32>, f32) {
	let fit = 1.0;
	let current = fixed.unwrap_or(fit).clamp(0.75, 1.75);
	let next = ui.input_mut(|i| {
		let cmd = egui::Modifiers::COMMAND;
		if i.consume_key(cmd, egui::Key::Num0) {
			None
		} else if i.consume_key(cmd, egui::Key::Plus)
			|| i.consume_key(cmd, egui::Key::Equals)
		{
			ENTRY_ZOOM_STEPS.into_iter().find(|&scale| scale > current + 0.01).or(fixed)
		} else if i.consume_key(cmd, egui::Key::Minus) {
			ENTRY_ZOOM_STEPS
				.into_iter()
				.rev()
				.find(|&scale| scale < current - 0.01)
				.or(fixed)
		} else {
			fixed
		}
	});
	(next, next.unwrap_or(fit).clamp(0.75, 1.75))
}

/// The fields of one page as Enter shows them: prompt, input, error.
/// Fields hidden by a rule are left out; calculated ones cannot be typed in.
pub(super) fn fields_grid(
	ui: &mut egui::Ui,
	id: &str,
	form: &epi_data::project::Form,
	page_id: Option<i64>,
	buf: &mut [String],
	extra: &Extra,
) -> Option<usize> {
	let mut clicked = None;
	let gps = model::gps_pairs(form);
	let custom =
		form.fields.iter().any(|f| Some(f.page_id) == page_id && f.layout_index.is_some());
	if custom
		|| form.fields
			.iter()
			.any(|f| Some(f.page_id) == page_id && f.def.prompt_position.is_some())
	{
		clicked = canvas::entry(ui, id, form, page_id, buf, extra, &gps);
		if custom {
			return clicked;
		}
	}
	let blocks = model::page_blocks(form, page_id, |i| {
		form.fields[i].def.prompt_position.is_none()
			&& extra.shown.get(i).copied().unwrap_or(true)
	});
	// one grid per block of rows (a group box's rows make one block)
	let grid = |ui: &mut egui::Ui,
	            buf: &mut [String],
	            clicked: &mut Option<usize>,
	            k: usize,
	            rows: &[Vec<usize>]| {
		// rows of headings only sit outside the grid, so a long heading
		// does not widen every field column (imported Epi Info 7 forms ran
		// off the right edge); the field rows between them share a grid
		let heading = |row: &Vec<usize>| {
			row.iter().all(|&i| form.fields[i].def.kind == FieldType::Label)
		};
		for (part, rows) in rows.chunk_by(|a, b| heading(a) == heading(b)).enumerate() {
			if heading(&rows[0]) {
				headings(ui, form, rows);
				continue;
			}
			let cols = rows.iter().map(Vec::len).max().unwrap_or(1) * 2;
			egui::Grid::new((id, k, part))
				.num_columns(cols)
				.spacing(egui::vec2(16.0, 8.0) * canvas::zoom())
				.min_col_width(
					if cols > 2 { 110.0 } else { 150.0 } * canvas::zoom(),
				)
				.show(ui, |ui| {
					let hit = grid_rows(ui, id, form, rows, buf, extra, &gps);
					*clicked = hit.or(*clicked);
				});
		}
	};
	for (k, (g, rows)) in blocks.iter().enumerate() {
		match g {
			Some(g) => {
				ui.add_space(4.0);
				egui::Frame::group(ui.style())
					.corner_radius(6.0)
					.inner_margin(8.0)
					.show(ui, |ui| {
						let t = &form.fields[*g].def;
						ui.label(egui::RichText::new(
							if t.prompt.is_empty() {
								&t.name
							} else {
								&t.prompt
							},
						)
						.strong());
						ui.add_space(4.0);
						grid(ui, buf, &mut clicked, k, rows);
					});
				ui.add_space(4.0);
			}
			None => grid(ui, buf, &mut clicked, k, rows),
		}
	}
	clicked
}

/// The rows of one grid; the field whose button or choice was pressed
/// (the last one, if several).
pub(super) fn grid_rows(
	ui: &mut egui::Ui,
	id: &str,
	form: &epi_data::project::Form,
	rows: &[Vec<usize>],
	buf: &mut [String],
	extra: &Extra,
	gps: &[(usize, usize)],
) -> Option<usize> {
	let mut clicked = None;
	for row in rows {
		let multi = row.len() > 1;
		for &i in row {
			if cell(ui, (id, i), form, buf, extra, gps, multi) {
				clicked = Some(i);
			}
		}
		ui.end_row();
	}
	clicked
}

/// Rows of headings only, each heading on its own line.
pub(super) fn headings(ui: &mut egui::Ui, form: &epi_data::project::Form, rows: &[Vec<usize>]) {
	for &i in rows.iter().flatten() {
		ui.label(egui::RichText::new(&form.fields[i].def.prompt).heading());
	}
}

/// What is wrong with a typed DIALOG answer, if anything (empty is fine).
pub(super) fn answer_problem(kind: &checkcode::AskKind, text: &str) -> Option<&'static str> {
	use checkcode::AskKind;
	if text.is_empty() {
		return None;
	}
	match kind {
		AskKind::Number if epi_data::project::finite_number(text).is_none() => {
			Some("Type a number.")
		}
		AskKind::Date if epi_data::DateTime::parse(text).is_none() => {
			Some("Type a date, e.g. 2024-03-01 or as set in Display.")
		}
		_ => None,
	}
}

/// The possible duplicates; returns the position of the one to open.
pub(super) fn duplicate_rows(ui: &mut egui::Ui, hits: &[find::Hit]) -> Option<usize> {
	let mut selected = None;
	for hit in hits {
		if duplicate_row(ui, hit) {
			selected = Some(hit.number - 1);
		}
	}
	selected
}

pub(super) fn save_state_text(e: &Entry, changed: bool) -> SaveState {
	if let Some(&(i, _)) = e.errors.first() {
		let what = e.form.fields.get(i).map_or(String::new(), |f| {
			let prompt = f.def.prompt.trim().trim_end_matches(['?', ':', '*']).trim();
			if prompt.is_empty() {
				f.def.name.clone()
			} else {
				prompt.to_string()
			}
		});
		return SaveState::Fix(i, tr("Not saved: fix {field}").replace("{field}", &what));
	}
	if changed {
		SaveState::Plain(tr("Not saved yet").into())
	} else if matches!(e.at, Position::Record(_)) {
		SaveState::Plain(tr("Saved").into())
	} else {
		SaveState::None
	}
}

pub(super) fn save_button(ui: &egui::Ui, changed: bool) -> egui::Button<'static> {
	if !changed {
		return icons::button(ui, Icon::Save, tr("Save"));
	}
	let p = epi_ui::fonts::palette(ui.visuals());
	let icon = icons::tinted(ui, Icon::Save, icons::Size::Small, p.primary_text);
	egui::Button::new((icon, egui::RichText::new(tr("Save")).color(p.primary_text)))
		.fill(p.primary)
		.corner_radius(epi_ui::fonts::RADIUS)
}

/// One possible duplicate: Open record N, then its values. True when
/// Open is clicked.
pub(super) fn duplicate_row(ui: &mut egui::Ui, hit: &find::Hit) -> bool {
	ui.horizontal(|ui| {
		let open = ui.button(format!("Open record {}", hit.number)).clicked();
		for cell in &hit.cells {
			ui.label(cell);
		}
		open
	})
	.inner
}

/// A mirror field: another field's answer, shown again.
pub(super) fn mirror_cell(
	ui: &mut egui::Ui,
	form: &epi_data::project::Form,
	buf: &[String],
	d: &epi_data::project::FieldDef,
) {
	// another field's answer, shown again (not typed, not stored)
	let src = d
		.mirror_of
		.as_deref()
		.and_then(|n| form.fields.iter().position(|f| f.def.name.eq_ignore_ascii_case(n)));
	let v = src.and_then(|k| buf.get(k)).cloned().unwrap_or_default();
	ui.label(egui::RichText::new(if v.is_empty() { "—".into() } else { v }).strong());
}

/// A related-form button with its record count; true when pressed.
pub(super) fn related_button(
	ui: &mut egui::Ui,
	d: &epi_data::project::FieldDef,
	extra: &Extra,
	i: usize,
) -> bool {
	let title = &d.prompt;
	let n = extra.counts.get(i).copied().unwrap_or(0);
	let target = d.related.clone().unwrap_or_default();
	ui.button(egui::RichText::new(format!("{title} ({n}) →")).strong())
		.on_hover_text(format!("Open the {target} records of this record (saves it first)"))
		.clicked()
}

/// One field in the grid: its prompt and its input (two cells). True if
/// a related-form button or a choice was pressed.
pub(super) fn cell(
	ui: &mut egui::Ui,
	key: (&str, usize),
	form: &epi_data::project::Form,
	buf: &mut [String],
	extra: &Extra,
	gps: &[(usize, usize)],
	narrow: bool,
) -> bool {
	let (_, i) = key;
	let d = &form.fields[i].def;
	cell_prompt(ui, d, extra, i, false);
	cell_input(ui, key, form, buf, extra, gps, narrow)
}

pub(super) fn cell_prompt(
	ui: &mut egui::Ui,
	d: &epi_data::project::FieldDef,
	extra: &Extra,
	i: usize,
	single_line: bool,
) {
	if matches!(d.kind, FieldType::Label | FieldType::Group) {
		ui.heading(&d.prompt);
		return;
	}
	if d.kind == FieldType::Related {
		ui.label("");
		return;
	}
	if d.prompt.is_empty() {
		return;
	}
	let prompt = d.prompt.clone();
	let required = extra.required.get(i).copied().unwrap_or(d.required);
	let prompt = if required { format!("{prompt} *") } else { prompt };
	let font = epi_ui::fonts::entry_font(ui, &prompt);
	let text_p = if extra.high.get(i).copied().unwrap_or(false) {
		egui::RichText::new(prompt)
			.strong()
			.background_color(ui.visuals().selection.bg_fill)
	} else {
		egui::RichText::new(prompt)
	};
	let label = if single_line {
		let font = ui.style().override_font_id.clone().unwrap_or(font);
		egui::Label::new(text_p.font(font)).truncate()
	} else {
		egui::Label::new(text_p.family(font.family))
	};
	ui.add(label).on_hover_text(format!("{} ({})", d.name, d.kind.label()));
}

/// A Command Button: its click runs its Click check code (via the choice).
pub(super) fn command_button(ui: &mut egui::Ui, d: &epi_data::project::FieldDef) -> bool {
	let size = ui.available_size().max(egui::vec2(16.0, 16.0));
	ui.add_sized(size, egui::Button::new(d.prompt.as_str())).clicked()
}

/// The box, list or button for one field, with its notes and error. Returns
/// true when a choice was made or a button pressed.
pub(super) fn cell_input(
	ui: &mut egui::Ui,
	key: (&str, usize),
	form: &epi_data::project::Form,
	buf: &mut [String],
	extra: &Extra,
	gps: &[(usize, usize)],
	narrow: bool,
) -> bool {
	let (id, i) = key;
	let d = &form.fields[i].def;
	match d.kind {
		FieldType::Label | FieldType::Group => {
			ui.label("");
			return false;
		}
		FieldType::Mirror => {
			mirror_cell(ui, form, buf, d);
			return false;
		}
		FieldType::Related => return related_button(ui, d, extra, i),
		FieldType::CommandButton => return command_button(ui, d),
		_ => {}
	}
	let off = extra.disabled.get(i).copied().unwrap_or(false);
	let error = extra.errors.iter().find(|(k, _)| *k == i).map(|(_, m)| m.clone());
	// a longitude: its latitude, for the map link
	let lat_text = gps.iter().find(|(_, l)| *l == i).and_then(|(la, _)| buf.get(*la).cloned());
	// a list narrowed by another field's choice (a state's counties)
	let only = if d.kind == FieldType::Codes { model::narrowed(form, buf, i) } else { None };
	// a field added this very frame has no value slot yet: it shows next frame
	let Some(text) = buf.get_mut(i) else {
		ui.label("");
		return false;
	};
	let is_calc = extra.calc.get(i).copied().unwrap_or(false);
	let mut choice = false;
	let box_response = ui
		.vertical(|ui| {
			if d.kind == FieldType::Image {
				ui.add_enabled_ui(!d.read_only && !off, |ui| {
					photo_widget(
						ui,
						(id, i),
						text,
						extra.photos.and_then(|p| p.get(&i)),
					)
				});
			} else {
				choice = ui
					.add_enabled_ui(!d.read_only && !is_calc && !off, |ui| {
						field_widget(
							ui,
							(id, i),
							d,
							text,
							narrow,
							only.as_deref(),
						)
					})
					.inner;
			}
		})
		.response;
	let extras = |ui: &mut egui::Ui| {
		if is_calc {
			let by = model::filled_by(form)[i];
			let note = match by {
				Some(k) => format!(
					"from {}",
					if form.fields[k].def.prompt.is_empty() {
						&form.fields[k].def.name
					} else {
						&form.fields[k].def.prompt
					}
				),
				None => "calculated".into(),
			};
			ui.label(egui::RichText::new(note).small().weak());
		}
		if gps.iter().any(|(lat, _)| *lat == i) && text.trim().is_empty() {
			ui.label(
				egui::RichText::new(
					"or paste a whole location (16.6741, 97.2096 or a map link) to fill both",
				)
				.small()
				.weak(),
			);
		}
		if let Some(lat) = &lat_text {
			let (a, b) = (lat.trim().parse::<f64>(), text.trim().parse::<f64>());
			if let (Ok(a), Ok(b)) = (a, b) {
				if (-90.0..=90.0).contains(&a) && (-180.0..=180.0).contains(&b) {
					ui.hyperlink_to(
						egui::RichText::new("Show on map").small(),
						format!("https://www.openstreetmap.org/?mlat={a}&mlon={b}#map=16/{a}/{b}"),
					);
				}
			}
		}
		if let Some(m) = error {
			ui.label(egui::RichText::new(m).small().color(ui.visuals().error_fg_color));
		}
	};
	if d.prompt_position.is_some() {
		box_response.on_hover_ui(extras);
	} else {
		extras(ui);
	}
	choice
}

/// The id of field `i`'s box on the form, to see or move the cursor.
pub(super) fn field_id(i: usize) -> egui::Id {
	field_widget_id(("fields", i))
}

pub(super) fn field_widget_id((id, i): (&str, usize)) -> egui::Id {
	egui::Id::unique(("field", id, i))
}
