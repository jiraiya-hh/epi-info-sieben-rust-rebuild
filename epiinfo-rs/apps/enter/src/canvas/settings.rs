//! Page, grid and font settings, and their windows.

use super::*;

/// Format > Set Default Prompt Font / Set Default Input Font: the fonts new
/// fields get (saved for this computer, as Epi Info 7 does).
pub fn default_font(input: bool) -> Option<FontSpec> {
	if cfg!(test) {
		return None;
	}
	let name = if input { "designer-input-font" } else { "designer-prompt-font" };
	let text = std::fs::read_to_string(epi_ui::settings::dir()?.join(name)).ok()?;
	let mut parts = text.trim().split('|');
	let family = parts.next()?.to_string();
	let style = parts.next()?.to_string();
	let size = parts.next()?.parse().ok()?;
	Some(FontSpec { family, style, size })
}

pub(super) fn save_default_font(input: bool, font: &FontSpec) {
	let name = if input { "designer-input-font" } else { "designer-prompt-font" };
	if let Some(dir) = (!cfg!(test)).then(epi_ui::settings::dir).flatten() {
		let text = format!("{}|{}|{}", font.family, font.style, font.size);
		let kept = epi_data::files::write_file(&dir.join(name), text);
		epi_data::files::report("remember the font", kept);
	}
}

pub(super) fn page_menu(response: &egui::Response, e: &mut Entry, d: &mut Designer, page_id: i64) {
	let mut arranged = None;
	response.context_menu(|ui| {
		if ui.button(tr("New Field")).clicked() && crate::design::leave(e, d) {
			let pos = ui.data(|m| m.get_temp::<Vec2>(response.id.with("new-field")));
			d.open(crate::design::Draft::new_field());
			d.new_position = pos.map(|p| (page_id, (p / zoom()).to_pos2()));
			// a small card at the spot; More… opens the full Properties
			d.quick = pos.is_some();
			d.panel = pos.is_none();
			ui.close();
		}
		if ui.add_enabled(!d.clipboard.is_empty(), egui::Button::new(tr("Paste"))).clicked()
		{
			let offset = ui
				.data(|m| m.get_temp::<Vec2>(response.id.with("new-field")))
				.unwrap_or_default();
			if let Err(err) = paste(e, d, page_id, offset.to_pos2()) {
				d.message = err.to_string();
			}
			ui.close();
		}
		if !d.selected.is_empty() {
			ui.separator();
			arranged = arrange_menu(
				ui,
				d.selected.len() > 1,
				has_selected_group(&e.form, &d.selected),
			);
		}
		ui.separator();
		ui.menu_button(tr("Tabs"), |ui| d.tabs.menu(ui));
	});
	if let Some(how) = arranged {
		if let Err(err) = arrange(e, d, page_id, how) {
			d.message = err.to_string();
		}
	}
}

/// The paper by name and the way it is turned, such as "A4 · Portrait".
fn paper_name(form: &Form) -> String {
	let paper =
		PAPERS.iter().find(|(_, size)| *size == form.paper).map_or("Custom", |(n, _)| *n);
	let turn = if form.landscape { "Landscape" } else { "Portrait" };
	format!("{} · {}", tr(paper), tr(turn))
}

/// The Format menu: alignment, tab order, page setup, grid, background and
/// default fonts.
pub(super) fn format_menu(ui: &mut Ui, e: &mut Entry, d: &mut Designer, page_id: i64) {
	let mut align = None;
	let current =
		e.form.pages
			.iter()
			.find(|p| p.page_id == page_id)
			.and_then(|p| p.background.clone());
	let several = d.selected.len() > 1;
	let paper = paper_name(&e.form);
	ui.menu_button(tr("Format"), |ui| {
		ui.menu_button(tr("Alignment"), |ui| {
			for (label, how) in
				[("As Stack", Arrange::Stack), ("As Table", Arrange::Row)]
			{
				if ui.add_enabled(several, egui::Button::new(tr(label))).clicked() {
					align = Some(how);
					ui.close();
				}
			}
		});
		ui.menu_button(tr("Tabs"), |ui| d.tabs.menu(ui));
		let background = current
			.unwrap_or(Background { layout: "None".into(), ..Default::default() });
		let font = |input| Format::Font {
			input,
			font: default_font(input).unwrap_or_else(FontSpec::standard),
		};
		for (label, open) in [
			("Page Setup…", Format::PageSetup),
			("Grid Settings…", Format::Grid),
			("Background…", Format::Background { draft: background, all_pages: false }),
			("Set Default Prompt Font…", font(false)),
			("Set Default Input Font…", font(true)),
		] {
			let mut button = egui::Button::new(tr(label));
			if matches!(open, Format::PageSetup) {
				button = button.shortcut_text(&paper);
			}
			if ui.add(button).clicked() {
				d.format = Some(open);
				ui.close();
			}
		}
	});
	if let Some(how) = align {
		if let Err(err) = arrange(e, d, page_id, how) {
			d.message = err.to_string();
		}
	}
}

/// Choose a font: family, Bold / Italic, size in points. True when changed.
pub(crate) fn font_picker(ui: &mut Ui, id: &str, font: &mut FontSpec) -> bool {
	let mut changed = false;
	ui.horizontal(|ui| {
		egui::ComboBox::from_id_salt(("font-family", id))
			.selected_text(&font.family)
			.show_ui(ui, |ui| {
				let mut list: Vec<&str> = FAMILIES.to_vec();
				if !list.iter().any(|f| f.eq_ignore_ascii_case(&font.family)) {
					list.push(&font.family);
				}
				for f in list.into_iter().map(str::to_string).collect::<Vec<_>>() {
					changed |= ui
						.selectable_value(&mut font.family, f.clone(), f)
						.changed();
				}
			});
		let (mut bold, mut italic) = (font.bold(), font.italic());
		let b = ui
			.toggle_value(&mut bold, egui::RichText::new("B").strong())
			.on_hover_text(tr("Bold"))
			.changed();
		let i = ui
			.toggle_value(&mut italic, egui::RichText::new("I").italics())
			.on_hover_text(tr("Italic"))
			.changed();
		if b || i {
			font.style = match (bold, italic) {
				(true, true) => "Bold, Italic",
				(true, false) => "Bold",
				(false, true) => "Italic",
				_ => "Regular",
			}
			.into();
			changed = true;
		}
		changed |= size_spinner(ui, &mut font.size);
	});
	changed
}

/// A font size: type it, or step 1 pt with the small arrows. Dragging
/// does nothing, so a click cannot change the size by accident.
pub(super) fn size_spinner(ui: &mut Ui, size: &mut f64) -> bool {
	let before = *size;
	ui.add(egui::DragValue::new(size).range(6.0..=48.0).speed(0.0).suffix(" pt"))
		.on_hover_text(tr("Type a size, or use the arrows"));
	ui.vertical(|ui| {
		ui.spacing_mut().item_spacing.y = 0.0;
		ui.spacing_mut().button_padding = egui::vec2(3.0, 0.0);
		let arrow = |t| {
			egui::Button::new(egui::RichText::new(t).size(8.0))
				.min_size(egui::vec2(16.0, 9.0))
		};
		if ui.add(arrow("▲")).on_hover_text(tr("Bigger")).clicked() {
			*size = (size.round() + 1.0).min(48.0);
		}
		if ui.add(arrow("▼")).on_hover_text(tr("Smaller")).clicked() {
			*size = (size.round() - 1.0).max(6.0);
		}
	});
	*size != before
}

/// The open Format dialog (Page Setup, Grid Settings, Background, fonts).
pub(super) fn format_dialog(ui: &Ui, e: &mut Entry, d: &mut Designer, page_id: i64) {
	let Some(mut open) = d.format.take() else { return };
	let mut keep = true;
	let mut done = false;
	let title = match &open {
		Format::PageSetup => "Page Setup",
		Format::Grid => "Grid Settings",
		Format::Background { .. } => "Background",
		Format::Font { input: false, .. } => "Default Prompt Font",
		Format::Font { input: true, .. } => "Default Input Font",
	};
	egui::Window::new(tr(title)).collapsible(false).resizable(false).open(&mut keep).show(
		ui.ctx(),
		|ui| {
			done = match &mut open {
				Format::PageSetup => page_setup_ui(ui, e, d),
				Format::Grid => grid_ui(ui, d),
				Format::Background { draft, all_pages } => {
					background_ui(ui, e, d, page_id, draft, all_pages)
				}
				Format::Font { input, font } => default_font_ui(ui, *input, font),
			};
		},
	);
	if keep && !done {
		d.format = Some(open);
	}
}

/// Format > Page Setup: paper, orientation, default label alignment.
/// True when closed.
pub(super) fn page_setup_ui(ui: &mut Ui, e: &mut Entry, d: &mut Designer) -> bool {
	let mut paper = e.form.paper;
	let mut landscape = e.form.landscape;
	let mut beside = e.form.label_beside;
	egui::Grid::new("page-setup").num_columns(2).show(ui, |ui| {
		ui.label(tr("Size"));
		paper_combo(ui, &mut paper);
		ui.end_row();
		ui.label(tr("Orientation"));
		ui.horizontal(|ui| {
			ui.selectable_value(&mut landscape, false, tr("Portrait"));
			ui.selectable_value(&mut landscape, true, tr("Landscape"));
		});
		ui.end_row();
		ui.label(tr("Default label-field alignment"));
		ui.horizontal(|ui| {
			ui.selectable_value(&mut beside, false, tr("Vertical"))
				.on_hover_text(tr("The box below its question"));
			ui.selectable_value(&mut beside, true, tr("Horizontal"))
				.on_hover_text(tr("The box to the right of its question"));
		});
		ui.end_row();
	});
	if (paper, landscape) != (e.form.paper, e.form.landscape) {
		if let Err(err) = e.project.set_paper(&mut e.form, paper, landscape) {
			d.message = err.to_string();
		}
	}
	if beside != e.form.label_beside {
		if let Err(err) = e.project.set_label_align(&mut e.form, beside) {
			d.message = err.to_string();
		}
	}
	ui.button(tr("Close")).clicked()
}

pub(super) fn paper_combo(ui: &mut Ui, paper: &mut (i64, i64)) {
	let name = PAPERS.iter().find(|(_, s)| s == paper).map_or("Custom", |(name, _)| *name);
	egui::ComboBox::from_id_salt("paper").selected_text(tr(name)).show_ui(ui, |ui| {
		for &(label, dimensions) in PAPERS {
			ui.selectable_value(paper, dimensions, tr(label));
		}
	});
}

/// Format > Grid Settings (saved for this computer). True when closed.
pub(super) fn grid_ui(ui: &mut Ui, d: &mut Designer) -> bool {
	let before = (d.grid, d.snap);
	ui.checkbox(&mut d.snap, tr("Snap to grid"));
	ui.checkbox(&mut d.grid.show, tr("Show grid"));
	ui.horizontal(|ui| {
		ui.label(tr("Grid square size"));
		ui.add(egui::DragValue::new(&mut d.grid.size)
			.range(2.0..=64.0)
			.speed(1.0)
			.suffix(" px"));
	});
	ui.add_enabled(
		d.snap,
		egui::Checkbox::new(&mut d.grid.snap_prompt, tr("Snap prompt to grid")),
	);
	ui.add_enabled(
		d.snap,
		egui::Checkbox::new(&mut d.grid.snap_field, tr("Snap entry field to grid")),
	);
	if (d.grid, d.snap) != before {
		d.grid.save(d.snap);
	}
	ui.button(tr("Close")).clicked()
}

/// Format > Background: colour, picture and its layout. True when closed.
pub(super) fn background_ui(
	ui: &mut Ui,
	e: &mut Entry,
	d: &mut Designer,
	page_id: i64,
	draft: &mut Background,
	all_pages: &mut bool,
) -> bool {
	egui::Grid::new("background").num_columns(2).show(ui, |ui| {
		ui.label(tr("Colour"));
		ui.horizontal(|ui| colour_row(ui, draft));
		ui.end_row();
		ui.label(tr("Image"));
		ui.horizontal(|ui| {
			if ui.button(tr("Choose…")).clicked() {
				d.want_file = Some("background");
			}
			image_row(ui, draft);
		});
		ui.end_row();
		ui.label(tr("Image layout"));
		ui.horizontal(|ui| {
			for l in ["None", "Tile", "Stretch", "Center"] {
				if ui.selectable_label(draft.layout.eq_ignore_ascii_case(l), tr(l))
					.clicked()
				{
					draft.layout = l.into();
				}
			}
		});
		ui.end_row();
	});
	ui.checkbox(all_pages, tr("Use on every page of this form"));
	let (ok, cancel) = ui
		.horizontal(|ui| (ui.button(tr("OK")).clicked(), ui.button(tr("Cancel")).clicked()))
		.inner;
	if ok {
		let pages: Vec<i64> = if *all_pages {
			e.form.pages.iter().map(|p| p.page_id).collect()
		} else {
			vec![page_id]
		};
		let saved = pages
			.into_iter()
			.try_for_each(|p| e.project.set_background(p, Some(&*draft)));
		if let Err(err) = saved.and_then(|()| e.reload()) {
			d.message = err.to_string();
		}
	}
	ok || cancel
}

pub(super) fn colour_row(ui: &mut Ui, draft: &mut Background) {
	let [a, r, g, b] = draft.color.unwrap_or(0xFFFF_FFFF).to_be_bytes();
	let mut c = Color32::from_rgba_unmultiplied(r, g, b, a);
	if ui.color_edit_button_srgba(&mut c).changed() {
		draft.color = Some(u32::from_be_bytes([255, c.r(), c.g(), c.b()]));
	}
	if ui.add_enabled(draft.color.is_some(), egui::Button::new(tr("Clear Color"))).clicked() {
		draft.color = None;
	}
}

pub(super) fn image_row(ui: &mut Ui, draft: &mut Background) {
	if ui.add_enabled(draft.image.is_some(), egui::Button::new(tr("Clear Image"))).clicked() {
		draft.image = None;
	}
	let Some(bytes) = &draft.image else { return };
	match picture(ui.ctx(), bytes) {
		Ok(t) => {
			let s = t.size_vec2();
			ui.label(format!("{} × {} px", s.x, s.y));
		}
		Err(err) => {
			ui.colored_label(ui.visuals().error_fg_color, err);
		}
	}
}

/// Format > Set Default Prompt / Input Font. True when closed.
pub(super) fn default_font_ui(ui: &mut Ui, input: bool, font: &mut FontSpec) -> bool {
	font_picker(ui, "default", font);
	let _z = unzoomed();
	let sample = egui::RichText::new(tr("Sample: What is your age?"))
		.font(font_of(Some(font), "Sample"));
	ui.label(if font.italic() { sample.italics() } else { sample });
	ui.label(
		egui::RichText::new(tr(
			"New fields use this font. Every family is drawn with Noto Sans here; the name is kept for Epi Info 7.",
		))
		.small()
		.weak(),
	);
	let (ok, cancel) = ui
		.horizontal(|ui| (ui.button(tr("OK")).clicked(), ui.button(tr("Cancel")).clicked()))
		.inner;
	if ok {
		save_default_font(input, font);
	}
	ok || cancel
}
