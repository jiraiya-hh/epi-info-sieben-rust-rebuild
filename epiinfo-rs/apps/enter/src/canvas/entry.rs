//! The same page in Enter, for typing records.

use super::*;

/// Enter's group boxes, behind the fields: their stored colour, or the one
/// check code gave them; the name in a hover. Returns their lowest edge.
pub(super) fn entry_groups(
	ui: &mut Ui,
	form: &Form,
	placed: &[(usize, Placement)],
	buf: &[String],
	visible: &dyn Fn(usize) -> bool,
) -> (f32, Vec<(Rect, Color32)>) {
	let mut bottom = f32::MIN;
	let mut filled = Vec::new();
	for &(i, at) in placed {
		let f = &form.fields[i];
		if f.def.kind == FieldType::Group && visible(i) {
			let rect = Rect::from_min_size(at.control, at.size);
			// check code can colour a group: ASSIGN Group = "ff228b22"
			let fill = buf.get(i).and_then(|v| argb(v)).or(f.def.background);
			paint_group(ui, rect, &f.def, false, fill);
			if let Some(c) = fill {
				filled.push((rect, fill_of(c)));
			}
			ui.interact(
				group_handle(rect, &f.def),
				ui.scope_id().with(("group-name", i)),
				Sense::hover(),
			)
			.on_hover_text(&f.def.name);
			bottom = bottom.max(rect.bottom());
		}
	}
	(bottom, filled)
}

/// The part of a question's own label that is above or left of its box: the
/// space kept for a label can reach into the box.
pub(super) fn outside_box(mut label: Rect, control: Rect) -> Rect {
	if !label.intersects(control) {
		return label;
	}
	if label.top() < control.top() {
		label.max.y = control.top();
	} else {
		label.max.x = label.max.x.min(control.left());
	}
	label
}

/// Where a note of this size goes near `rect`: under it, beside it or above
/// it, or further along above or under it (after a short label): the first
/// that covers no other question, else the one covering least.
/// Also says how much it covers.
pub(super) fn note_place(page: Rect, rect: Rect, size: Vec2, others: &[Rect]) -> (f32, Pos2) {
	let middle = rect.center().y - size.y / 2.0;
	let mut best = (f32::INFINITY, rect.left_bottom() + vec2(0.0, 4.0));
	let (under, above) = (rect.bottom() + 4.0, rect.top() - size.y - 4.0);
	let along = (1..=(rect.width() / 4.0) as usize)
		.map(|k| rect.left() + k as f32 * 4.0)
		.flat_map(|x| [pos2(x, above), pos2(x, under)]);
	for at in [
		best.1,
		pos2(rect.right() + 8.0, middle),
		pos2(rect.left(), above),
		pos2(rect.left() - size.x - 8.0, middle),
	]
	.into_iter()
	.chain(along)
	{
		let note = Rect::from_min_size(at, size);
		if !page.contains_rect(note) {
			continue;
		}
		let covered = others
			.iter()
			.map(|o| o.intersect(note.expand2(vec2(2.0, 0.0))))
			.filter(|o| o.is_positive())
			.map(|o| o.area())
			.sum::<f32>();
		if covered < best.0 {
			best = (covered, at);
		}
	}
	best
}

/// A field with an error: a red frame round its box and the reason near it,
/// on top of the form, so it is seen without hovering.
pub(super) fn mark_error(ui: &Ui, rect: Rect, why: &str, others: &[Rect]) {
	let red = ui.visuals().error_fg_color;
	let p =
		ui.ctx().layer_painter(egui::LayerId::new(
			egui::Order::Foreground,
			egui::Id::unique("field-errors"),
		))
		.with_clip_rect(ui.clip_rect());
	p.rect_stroke(
		rect.expand(2.0),
		3.0,
		egui::Stroke::new(2.0, red),
		egui::StrokeKind::Outside,
	);
	// in full where there is room; else on narrow lines, or only its first
	// words ("Not a real date"): the rest is in the line beside Save
	let short = why.split(':').next().unwrap_or(why);
	let ways = [
		(why, 13.0, f32::INFINITY),
		(why, 13.0, 150.0),
		(short, 13.0, f32::INFINITY),
		(short, 11.0, f32::INFINITY),
	];
	let (_, at, galley) = ways
		.into_iter()
		.map(|(text, size, wrap)| {
			let font = egui::FontId::proportional(size);
			let galley = p.layout(text.to_owned(), font, red, wrap);
			let (covers, at) = note_place(ui.clip_rect(), rect, galley.size(), others);
			(covers, at, galley)
		})
		.min_by(|a, b| a.0.total_cmp(&b.0))
		.expect("four ways to write it");
	let back = Rect::from_min_size(at, galley.size()).expand(2.0);
	p.rect_filled(back, 2.0, ui.visuals().panel_fill);
	p.galley(at, galley, red);
}

/// Width that Yes and No need side by side, as toggles in `font`.
pub(super) fn yes_no_width(ui: &Ui, font: &egui::FontId) -> f32 {
	let pad = ui.spacing().button_padding.x * 2.0;
	let text = |t: &str| {
		ui.painter().layout_no_wrap(t.into(), font.clone(), Color32::PLACEHOLDER).size().x
	};
	text(tr("Yes")) + text(tr("No")) + 2.0 * pad + ui.spacing().item_spacing.x + 2.0
}

/// Text colour that reads on a group box's own fill: Epi Info 7 colours
/// stay as designed, so in the dark theme a light box keeps dark text.
pub(super) fn ink_on(fill: Color32) -> Color32 {
	let dark = Color32::from_gray(24);
	let light = Color32::from_gray(244);
	if epi_ui::fonts::contrast(fill, dark) >= epi_ui::fonts::contrast(fill, light) {
		dark
	} else {
		light
	}
}

/// The ink for a field at `at`: from the smallest filled group around it,
/// or None to keep the theme's text colour.
pub(super) fn ink_at(filled: &[(Rect, Color32)], at: Pos2) -> Option<Color32> {
	filled.iter()
		.filter(|(r, _)| r.contains(at))
		.min_by(|a, b| a.0.area().total_cmp(&b.0.area()))
		.map(|&(_, fill)| ink_on(fill))
}

/// Fit single-line text inside the imported box, allowing for the edit's
/// vertical padding. Checkbox labels and idle coordinates can also shrink
/// horizontally.
pub(super) fn input_font(
	ui: &Ui,
	mut font: egui::FontId,
	size: Vec2,
	text: &str,
	fit_width: bool,
) -> egui::FontId {
	let row = ui.fonts_mut(|fonts| fonts.row_height(&font))
		+ ui.spacing().extra_text_line_spacing;
	if row > size.y - 2.0 {
		font.size *= ((size.y - 2.0) / row).clamp(0.1, 1.0);
	}
	if fit_width {
		let width = ui
			.painter()
			.layout_no_wrap(text.to_owned(), font.clone(), Color32::PLACEHOLDER)
			.size()
			.x;
		if width > size.x - 3.0 {
			font.size = (font.size * (size.x - 3.0) / width).max(9.0).min(font.size);
		}
	}
	font
}

/// A one-line question beside its box stands on the box's middle line,
/// measured with the font Enter really draws it in.
pub(super) fn on_box_line(ui: &Ui, at: Placement, pos: Pos2, font: &egui::FontId) -> Pos2 {
	let line = ui.fonts_mut(|x| x.row_height(font));
	let beside = !at.single
		&& at.prompt.x + at.label.x <= at.control.x + 4.0
		&& (at.prompt.y - at.control.y).abs() < at.size.y
		&& line <= at.size.y + 4.0;
	let target = (at.control.y + (at.size.y - line) / 2.0).round();
	if beside && (pos.y - target).abs() <= 8.0 {
		pos2(pos.x, target)
	} else {
		pos
	}
}

pub(super) fn entry_error(
	ui: &Ui,
	key: (&str, usize),
	field: &StoredField,
	text: Option<&str>,
	extra: &Extra,
	(rect, others): (Rect, &[Rect]),
) {
	if let Some((_, why)) = extra.errors.iter().find(|(i, _)| *i == key.1) {
		mark_error(ui, rect, why, others);
	} else if matches!(field.def.kind, FieldType::Date | FieldType::DateTime) {
		// The control clips painting to its box. Draw the warning on the page.
		let order = epi_ui::fonts::date_order(ui.ctx());
		let id = super::super::field_widget_id(key);
		let Some(response) = ui.ctx().read_response(id) else { return };
		if let Some(why) = text.and_then(|text| {
			super::super::date_error(text, order, response.has_focus())
		}) {
			mark_error(ui, response.rect, why, others);
		}
	}
}

pub(super) fn entry_child(
	ui: &mut Ui,
	pos: Pos2,
	size: Vec2,
	font: egui::FontId,
	ink: Option<Color32>,
) -> Ui {
	let mut child = ui.new_child(
		UiBuilder::new()
			.max_rect(Rect::from_min_size(pos, size))
			.layout(egui::Layout::top_down(egui::Align::Min)),
	);
	child.style_mut().override_font_id = Some(font);
	child.spacing_mut().button_padding = vec2(6.0, 1.0);
	// Keep contrast on a group box with an explicit background color.
	if let Some(ink) = ink.filter(|&k| k != ui.visuals().text_color()) {
		child.style_mut().visuals =
			epi_ui::fonts::visuals_on(ink == Color32::from_gray(24));
	}
	child.spacing_mut().interact_size.y = child.spacing().interact_size.y.min(size.y.max(12.0));
	child
}

pub(super) fn entry_prompt(
	ui: &mut Ui,
	at: Placement,
	def: &FieldDef,
	extra: &Extra,
	i: usize,
	ink: Option<Color32>,
) -> f32 {
	if matches!(def.kind, FieldType::Related | FieldType::CommandButton)
		|| def.prompt.is_empty()
	{
		return at.control.y;
	}
	let checkbox = at.single && def.kind == FieldType::Checkbox;
	let (pos, size) = if checkbox {
		// Adjacent imported rows may be closer than two lines of text.
		(at.control + vec2(22.0, 0.0), vec2((at.size.x - 22.0).max(1.0), at.size.y))
	} else if at.single {
		(at.control, at.size.max(at.label) + vec2(40.0, 0.0))
	} else {
		(at.prompt, at.label.max(PROMPT * vec2(0.0, 1.0)) + vec2(40.0, 0.0))
	};
	let font = title_font(def);
	let font = if checkbox { input_font(ui, font, size, &def.prompt, true) } else { font };
	let pos = on_box_line(ui, at, pos, &font);
	let mut prompt = entry_child(ui, pos, size, font, ink);
	cell_prompt(&mut prompt, def, extra, i, checkbox);
	prompt.min_rect().bottom()
}

pub(super) fn control_font(
	ui: &Ui,
	def: &FieldDef,
	size: Vec2,
	text: &str,
	key: (&str, usize),
	gps: &[(usize, usize)],
) -> egui::FontId {
	let font = font_of(def.control_font.as_ref(), text);
	if matches!(
		def.kind,
		FieldType::Text | FieldType::Uppercase | FieldType::Number | FieldType::Phone
	) {
		let coordinate = gps.iter().any(|&(lat, lon)| lat == key.1 || lon == key.1)
			&& !ui.memory(|m| m.has_focus(super::super::field_widget_id(key)));
		input_font(ui, font, size, text, coordinate)
	} else {
		font
	}
}

/// The data-entry page laid out as designed: each question and box where
/// the Form Designer put it, in its stored font, with group boxes and the
/// page's background.
pub(crate) fn entry(
	ui: &mut Ui,
	id: &str,
	form: &Form,
	page_id: Option<i64>,
	buf: &mut [String],
	extra: &Extra,
	gps: &[(usize, usize)],
) -> Option<usize> {
	let start = ui.cursor().min;
	let page = Rect::from_min_size(start, (page_size(form) * zoom()).round());
	let mut bottom = start.y;
	let mut clicked = None;
	let page_id = page_id?;
	let background = form
		.pages
		.iter()
		.find(|p| p.page_id == page_id)
		.and_then(|p| p.background.as_ref());
	let window_style = ui.style().clone();
	if background.is_some() {
		paint_background(ui, page, background);
	}
	let custom = form.fields.iter().any(|f| f.page_id == page_id && f.layout_index.is_some());
	let placed = page_fields(form, page_id, page);
	let visible = |i: usize| {
		let f = &form.fields[i];
		(custom || f.def.prompt_position.is_some())
			&& extra.shown.get(i).copied().unwrap_or(true)
	};
	let (groups_bottom, filled) = entry_groups(ui, form, &placed, buf, &visible);
	bottom = bottom.max(groups_bottom);
	// where questions and boxes are, so an error's words cover none of them
	let taken: Vec<(usize, Rect)> = placed
		.iter()
		.filter(|(i, _)| visible(*i) && form.fields[*i].def.kind != FieldType::Group)
		.flat_map(|(i, at)| {
			let control = Rect::from_min_size(at.control, at.size);
			let prompt = Rect::from_min_size(at.prompt, at.label);
			[(*i, control), (*i, if at.single { control } else { prompt })]
		})
		.collect();
	for (i, at) in placed {
		let f = &form.fields[i];
		if !visible(i) || f.def.kind == FieldType::Group {
			continue;
		}
		let ink = ink_at(&filled, at.control);

		if f.def.prompt.is_empty()
			|| matches!(f.def.kind, FieldType::Label | FieldType::Group)
		{
			ui.interact(
				Rect::from_min_size(at.control, at.size),
				ui.scope_id().with(("field-name", i)),
				Sense::hover(),
			)
			.on_hover_text(&f.def.name);
		}
		bottom = bottom.max(entry_prompt(ui, at, &f.def, extra, i, ink));
		if f.def.kind != FieldType::Label {
			let font = control_font(
				ui,
				&f.def,
				at.size,
				buf.get(i).map_or("", String::as_str),
				(id, i),
				gps,
			);
			let size = if f.def.kind == FieldType::YesNo {
				// a small box must still show both Yes and No
				vec2(at.size.x.max(yes_no_width(ui, &font)), at.size.y)
			} else {
				at.size
			};
			let mut control = entry_child(ui, at.control, size, font, ink);
			let rect = Rect::from_min_size(at.control, size);
			control.set_clip_rect(control.clip_rect().intersect(rect));
			if cell_input(&mut control, (id, i), form, buf, extra, gps, true) {
				clicked = Some(i);
			}
			let text = buf.get(i).map(String::as_str);
			let others: Vec<Rect> = taken
				.iter()
				.map(|(k, r)| if *k == i { outside_box(*r, rect) } else { *r })
				.collect();
			entry_error(ui, (id, i), f, text, extra, (rect, &others));
			bottom = bottom.max(control.min_rect().bottom());
			ui.expand_to_include_rect(control.min_rect());
		}
	}
	let bottom = if background.is_some() { page.bottom() } else { bottom };
	ui.set_style(window_style);
	ui.advance_cursor_after_rect(Rect::from_min_max(start, pos2(page.right(), bottom)));
	clicked
}
