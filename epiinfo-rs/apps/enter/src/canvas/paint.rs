//! Drawing the page and its fields in the designer.

use super::*;

pub(super) fn grid_dots(ui: &Ui, page: Rect, step: f32) {
	// faint continuous lines, as draw.io: every 4th a little stronger
	let step = step.max(2.0);
	let visible = page.intersect(ui.clip_rect());
	let weak = ui.visuals().weak_text_color();
	let (minor, major) = (weak.gamma_multiply(0.12), weak.gamma_multiply(0.25));
	let mut mesh = egui::Mesh::default();
	let line = |mesh: &mut egui::Mesh, n: i32, r: Rect| {
		mesh.add_colored_rect(r, if n % 4 == 0 { major } else { minor });
	};
	let mut n = ((visible.left() - page.left()) / step).ceil() as i32;
	loop {
		let x = page.left() + n as f32 * step;
		if x > visible.right() {
			break;
		}
		line(&mut mesh, n, Rect::from_x_y_ranges(x..=x + 1.0, visible.y_range()));
		n += 1;
	}
	let mut n = ((visible.top() - page.top()) / step).ceil() as i32;
	loop {
		let y = page.top() + n as f32 * step;
		if y > visible.bottom() {
			break;
		}
		line(&mut mesh, n, Rect::from_x_y_ranges(visible.x_range(), y..=y + 1.0));
		n += 1;
	}
	ui.painter().add(mesh);
}

/// The page's background colour and picture, as Epi Info 7 paints them.
pub(super) fn paint_background(ui: &mut Ui, page: Rect, background: Option<&Background>) {
	// EI7 pictures are laid out on a light sheet unless the author sets a
	// paper colour. Keep the form legible even when the application is dark.
	if let Some(bg) = background {
		let theme =
			bg.color.map(|argb| {
				let [_, r, g, b] = argb.to_be_bytes();
				let rgb = egui::Rgba::from(Color32::from_rgb(r, g, b));
				if rgb.intensity() < 0.18 {
					egui::Theme::Dark
				} else {
					egui::Theme::Light
				}
			})
			.or_else(|| bg.image.as_ref().map(|_| egui::Theme::Light));
		if let Some(theme) = theme {
			*ui.visuals_mut() = ui.ctx().style_of(theme).visuals.clone();
		}
	}
	let fill = background
		.and_then(|b| b.color)
		.map(|c| {
			let [a, r, g, b] = c.to_be_bytes();
			Color32::from_rgba_unmultiplied(r, g, b, a.max(1))
		})
		.unwrap_or(ui.visuals().extreme_bg_color);
	ui.painter().rect_filled(page, 0.0, fill);
	let Some(bytes) = background.and_then(|b| b.image.as_deref()) else { return };
	let Ok(texture) = picture(ui.ctx(), bytes) else { return };
	let size = texture.size_vec2() * zoom();
	let painter = ui.painter().with_clip_rect(page.intersect(ui.clip_rect()));
	let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
	let draw = |r: Rect| {
		painter.image(texture.id(), r, uv, Color32::WHITE);
	};
	let layout = background.map(|b| b.layout.to_ascii_lowercase()).unwrap_or_default();
	match layout.as_str() {
		"stretch" => draw(page),
		"center" => draw(Rect::from_center_size(page.center(), size)),
		"tile" if size.x >= 4.0 && size.y >= 4.0 => {
			let visible = page.intersect(ui.clip_rect());
			let mut y = page.top()
				+ ((visible.top() - page.top()) / size.y).floor() * size.y;
			while y < visible.bottom() {
				let mut x = page.left();
				while x < visible.right() {
					draw(Rect::from_min_size(pos2(x, y), size));
					x += size.x;
				}
				y += size.y;
			}
		}
		_ => draw(Rect::from_min_size(page.min, size)),
	}
}

/// A background picture as a texture (kept while the bytes are the same).
pub(super) fn picture(ctx: &egui::Context, bytes: &[u8]) -> Result<egui::TextureHandle, String> {
	use std::hash::{Hash, Hasher};
	let mut h = std::collections::hash_map::DefaultHasher::new();
	bytes.hash(&mut h);
	let id = egui::Id::unique(("page-background", h.finish()));
	if let Some(r) = ctx.data(|d| d.get_temp::<Result<egui::TextureHandle, String>>(id)) {
		return r;
	}
	let r = decoded(bytes).map(|rgba| {
		ctx.load_texture(
			format!("background{}", h.finish()),
			egui::ColorImage::from_rgba_unmultiplied(
				[rgba.width() as usize, rgba.height() as usize],
				rgba.as_raw(),
			),
			Default::default(),
		)
	});
	ctx.data_mut(|d| d.insert_temp(id, r.clone()));
	r
}

pub(super) fn decoded(bytes: &[u8]) -> Result<image::RgbaImage, String> {
	let img = image::load_from_memory(bytes)
		.map_err(|_| tr("This picture could not be read (PNG or JPEG).").to_string())?;
	let large = img.width() > 2400 || img.height() > 2400;
	Ok(if large { img.thumbnail(2400, 2400) } else { img }.to_rgba8())
}

#[cfg(test)]
pub(crate) fn covers_picture(form: &Form, page_id: i64, field_id: i64) -> bool {
	let _z = unzoomed();
	let page = Rect::from_min_size(Pos2::ZERO, page_size(form));
	let background = form.pages.iter().find(|p| p.page_id == page_id);
	let ink = picture_ink(page, background.and_then(|p| p.background.as_ref()));
	assert!(!ink.is_empty(), "this page has a picture");
	let placed = page_fields(form, page_id, page);
	let (_, at) = placed.iter().find(|(i, _)| form.fields[*i].field_id == field_id).unwrap();
	ink.iter().any(|r| r.shrink(1.0).intersects(at.rect()))
}

/// Where the page's picture shows something (a logo, a printed line), in page
/// pixels at 100%: what differs from the paper, the colour of its last corner.
pub(super) fn picture_ink(page: Rect, background: Option<&Background>) -> Vec<Rect> {
	const CELL: u32 = 8;
	let Some(bg) = background else { return Vec::new() };
	let Some(img) = bg.image.as_deref().and_then(|b| decoded(b).ok()) else {
		return Vec::new();
	};
	let (w, h) = img.dimensions();
	let size = vec2(w as f32, h as f32);
	let at = match bg.layout.to_ascii_lowercase().as_str() {
		"tile" => return Vec::new(), // a pattern, not something to keep clear
		"stretch" => page,
		"center" => Rect::from_center_size(page.center(), size),
		_ => Rect::from_min_size(page.min, size),
	};
	let paper = *img.get_pixel(w - 1, h - 1);
	let inked = |x: u32, y: u32| {
		let p = img.get_pixel(x, y);
		p[3] > 24 && (paper[3] <= 24 || (0..3).any(|c| p[c].abs_diff(paper[c]) > 24))
	};
	let full = |x: u32, y: u32| {
		(y..(y + CELL).min(h)).any(|y| (x..(x + CELL).min(w)).any(|x| inked(x, y)))
	};
	let scale = at.size() / size;
	let mut ink: Vec<Rect> = Vec::new();
	for y in (0..h).step_by(CELL as usize) {
		for x in (0..w).step_by(CELL as usize).filter(|x| full(*x, y)) {
			let cell = Rect::from_min_size(
				at.min + vec2(x as f32, y as f32) * scale,
				Vec2::splat(CELL as f32) * scale,
			);
			match ink.last_mut() {
				Some(run)
					if run.top() == cell.top()
						&& run.right() + 0.5 >= cell.left() =>
				{
					run.max.x = cell.right();
				}
				_ => ink.push(cell),
			}
		}
	}
	ink
}

/// An ARGB colour as Epi Info 7 writes it for a group ("ff228b22", as its
/// check code assigns, or a .NET ARGB number).
pub(crate) fn argb(text: &str) -> Option<u32> {
	let t = text.trim().trim_start_matches('#');
	(t.len() == 8).then(|| u32::from_str_radix(t, 16).ok()).flatten().filter(|c| c >> 24 != 0)
}

pub(super) fn fill_of(c: u32) -> Color32 {
	let [a, r, g, b] = c.to_be_bytes();
	Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// A group box: a frame with its title on the top edge, as Windows draws
/// Epi Info 7's GroupBox.
pub(super) fn paint_group(ui: &Ui, rect: Rect, def: &FieldDef, selected: bool, fill: Option<u32>) {
	let font = title_font(def);
	let title = &def.prompt;
	let painter = ui.painter().with_clip_rect(rect.expand(2.0).intersect(ui.clip_rect()));
	let galley = painter.layout_no_wrap(title.to_string(), font, Color32::PLACEHOLDER);
	let line_y = rect.top() + if title.is_empty() { 0.0 } else { galley.size().y / 2.0 };
	// the title sits on the box's fill only when it does not straddle the line
	let ink = fill
		.filter(|_| line_y <= rect.top())
		.map_or(ui.visuals().text_color(), |c| ink_on(fill_of(c)));
	let frame = Rect::from_min_max(pos2(rect.left(), line_y), rect.max);
	if let Some(c) = fill {
		painter.rect_filled(frame.shrink(1.0), 2.0, fill_of(c));
	}
	let stroke = if selected {
		egui::Stroke::new(2.0, ui.visuals().selection.stroke.color)
	} else {
		egui::Stroke::new(1.0, ui.visuals().weak_text_color())
	};
	painter.rect_stroke(frame, 2.0, stroke, egui::StrokeKind::Inside);
	if title.is_empty() {
		return;
	}
	let at = pos2(rect.left() + 8.0, rect.top());
	let behind = Rect::from_min_size(at - vec2(2.0, 0.0), galley.size() + vec2(4.0, 0.0));
	let paper = ui.visuals().extreme_bg_color;
	painter.rect_filled(behind, 0.0, paper);
	if let Some(c) = fill.filter(|_| line_y <= rect.top()) {
		painter.rect_filled(behind, 0.0, fill_of(c));
	}
	painter.galley(at, galley, ink);
}

/// The strip of a group box that moves it (its title), as in Epi Info 7.
pub(super) fn group_handle(rect: Rect, def: &FieldDef) -> Rect {
	let h = prompt_size(def).y.max(14.0);
	let w = prompt_size(def).x.max(40.0).min(rect.width());
	Rect::from_min_size(rect.min, vec2(w + 16.0, h))
}

pub(super) fn tab_marker(
	ui: &mut Ui,
	field: &StoredField,
	place: Placement,
	editing: bool,
) -> bool {
	let label = field.tab_index.to_string();
	let rect = Rect::from_min_size(
		place.control - vec2(4.0, 4.0),
		vec2(10.0 + 8.0 * label.len() as f32, 19.0),
	);
	let color = if field.def.read_only
		|| matches!(
			field.def.kind,
			FieldType::Label | FieldType::AutoId | FieldType::Mirror
		) {
		Color32::from_rgb(178, 34, 34)
	} else {
		Color32::BLACK
	};
	ui.painter().rect_filled(rect, 0.0, color);
	ui.painter().text(
		rect.center(),
		egui::Align2::CENTER_CENTER,
		label,
		egui::FontId::proportional(14.0),
		Color32::WHITE,
	);
	if !editing {
		return false;
	}
	let control = Rect::from_min_size(place.control, place.size).union(rect);
	let prompt = Rect::from_min_size(place.prompt, place.label);
	let id = egui::Id::unique(("designer-tab-order", field.page_id, field.field_id));
	ui.interact(control, id, Sense::click()).clicked()
		|| ui.interact(prompt, id.with("prompt"), Sense::click()).clicked()
}

pub(super) fn paint_group_move(
	ui: &Ui,
	form: &Form,
	d: &Designer,
	placed: &[(usize, Placement)],
	id: i64,
) {
	let ids = if d.selected.contains(&id) { &d.selected } else { std::slice::from_ref(&id) };
	let moving = with_members(form, ids);
	for (i, at) in placed {
		if moving.contains(&form.fields[*i].field_id) {
			ui.painter().rect_stroke(
				at.rect().expand(3.0),
				2.0,
				egui::Stroke::new(1.5, ACTIVE),
				egui::StrokeKind::Outside,
			);
		}
	}
}

/// Draw the page's fields (where a drag would put them); the field whose
/// tab number was clicked, when setting the tab order.
pub(super) fn paint_page(
	ui: &mut Ui,
	e: &Entry,
	d: &Designer,
	page: Rect,
	placed: &[(usize, Placement)],
	drag: Option<Drag>,
) -> Option<usize> {
	let preview = drag.map(|drag| dragged_places(e, d, page, placed, drag)).unwrap_or_default();
	let copies = drag.is_some_and(|drag| drag.copy);
	let shown = |i: usize, at: Placement| {
		if copies {
			return at;
		}
		preview.iter().find(|(k, _)| *k == i).map_or(at, |(_, p)| *p)
	};
	for &(i, at) in placed {
		let f = &e.form.fields[i];
		if f.def.kind == FieldType::Group {
			let at = shown(i, at);
			paint_group(
				ui,
				Rect::from_min_size(at.control, at.size),
				&f.def,
				d.selected.contains(&f.field_id),
				f.def.background,
			);
		}
	}
	// dark words on a light box in the dark theme, as in Enter
	let filled: Vec<(Rect, Color32)> = placed
		.iter()
		.filter_map(|&(i, at)| {
			let (def, at) = (&e.form.fields[i].def, shown(i, at));
			let fill = def.background.filter(|_| def.kind == FieldType::Group)?;
			Some((Rect::from_min_size(at.control, at.size), fill_of(fill)))
		})
		.collect();
	let mut tab = None;
	let selection = egui::Stroke::new(1.5, ACTIVE);
	for &(i, at) in placed {
		let f = &e.form.fields[i];
		let at = shown(i, at);
		ui.expand_to_include_rect(at.rect());
		if f.def.kind == FieldType::Group {
			continue;
		}
		paint_field(ui, f, at, ink_at(&filled, at.control));
		if d.selected.contains(&f.field_id) {
			ui.painter().rect_stroke(
				at.rect().expand(2.0),
				2.0,
				selection,
				egui::StrokeKind::Outside,
			);
		}
		if d.tabs.show && tab_marker(ui, f, at, d.tabs.next.is_some()) {
			tab = Some(i);
		}
	}
	if copies {
		for &(i, at) in &preview {
			let f = &e.form.fields[i];
			if f.def.kind == FieldType::Group {
				let rect = Rect::from_min_size(at.control, at.size);
				paint_group(ui, rect, &f.def, true, f.def.background);
			} else {
				paint_field(ui, f, at, ink_at(&filled, at.control));
			}
		}
	}
	tab
}

/// A question's text, a label, or a related-form button, and its box. `ink` is
/// the words' colour on a box with a colour of its own.
fn paint_field(ui: &Ui, field: &StoredField, at: Placement, ink: Option<Color32>) {
	let def = &field.def;
	let ink = ink.unwrap_or(ui.visuals().text_color());
	let text = def.prompt.as_str();
	match def.kind {
		FieldType::Related | FieldType::CommandButton => {
			let rect = Rect::from_min_size(at.control, at.size);
			let button = &ui.visuals().widgets.inactive;
			ui.painter().rect(
				rect,
				2.0,
				button.bg_fill,
				button.bg_stroke,
				egui::StrokeKind::Inside,
			);
			let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
			painter.text(
				rect.center(),
				egui::Align2::CENTER_CENTER,
				text,
				title_font(def),
				ui.visuals().text_color(),
			);
		}
		FieldType::Label => paint_text(
			ui,
			Rect::from_min_size(at.control, at.size),
			def,
			(text, ink),
			None,
		),
		FieldType::Checkbox if at.single => {
			draw_control(ui, at.control, at.size, def);
			let side = (at.size.y - 4.0).clamp(8.0, 18.0);
			let y = at.control.y + (at.size.y - at.label.y) / 2.0;
			let rect = Rect::from_min_size(
				pos2(at.control.x + side + 8.0, y),
				vec2(at.size.x - side - 8.0, at.label.y),
			);
			paint_text(ui, rect, def, (text, ink), None);
		}
		_ => {
			let control = Rect::from_min_size(at.control, at.size);
			paint_text(
				ui,
				Rect::from_min_size(at.prompt, at.label),
				def,
				(text, ink),
				Some(control),
			);
			draw_control(ui, at.control, at.size, def);
		}
	}
}

/// How wide a label's text may run: a line that nearly fits its box (a
/// title) stays whole; longer text wraps at the box's own width, so it never
/// crosses the box or a group's frame.
pub(crate) fn label_wrap(stored: f32, natural: f32) -> f32 {
	if natural <= stored * 1.08 {
		f32::INFINITY
	} else {
		stored.max(40.0)
	}
}

/// Text at the top left of its place, in the field's font (Bold, Italic).
fn paint_text(
	ui: &Ui,
	rect: Rect,
	def: &FieldDef,
	(text, ink): (&str, Color32),
	control: Option<Rect>,
) {
	if text.is_empty() {
		return;
	}
	// not cut to the estimated width: Windows labels grow to fit
	let painter = ui.painter().clone();
	let mut job = egui::text::LayoutJob::default();
	let format = egui::TextFormat {
		font_id: title_font(def),
		color: ink,
		italics: title_spec(def).is_some_and(FontSpec::italic),
		..Default::default()
	};
	job.append(text, 0.0, format);
	// a question stays on one line, unless its answer box beside it is in the
	// way; a label wraps inside its box
	let mut galley = painter.layout_job(job.clone());
	let beside = control
		.filter(|c| rect.top() < c.bottom() && rect.top() + galley.size().y > c.top())
		.map(|c| c.left() - rect.left() - 4.0)
		.filter(|room| *room >= 60.0 && *room < galley.size().x);
	if let Some(room) = beside {
		job.wrap.max_width = room;
		galley = painter.layout_job(job.clone());
	}
	if def.kind == FieldType::Label {
		job.wrap.max_width = label_wrap(rect.width(), galley.size().x);
		galley = painter.layout_job(job);
	}
	let visible = Rect::from_min_size(rect.min, galley.size());
	let mut pos = rect.min;
	if let Some(control) = control.filter(|control| visible.intersects(*control)) {
		pos.y = control.top() - visible.height() - 2.0;
	}
	painter.galley(pos, galley, ink);
}

/// Draw the control face without giving a design click to a data-entry widget.
pub(super) fn draw_control(ui: &Ui, pos: Pos2, size: Vec2, def: &FieldDef) {
	let rect = Rect::from_min_size(pos, size);
	let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
	let stroke = egui::Stroke::new(1.0, ui.visuals().weak_text_color());
	let ink = ui.visuals().text_color();
	let font = font_of(def.control_font.as_ref(), "");
	let outline = |r| {
		painter.rect(r, 2.0, ui.visuals().panel_fill, stroke, egui::StrokeKind::Inside);
	};
	let text = |offset, value: &str| {
		painter.text(
			pos + vec2(offset, size.y / 2.0),
			egui::Align2::LEFT_CENTER,
			value,
			font.clone(),
			ink,
		);
	};
	let mid = size.y.min(28.0) / 2.0;
	match def.kind {
		FieldType::Checkbox => {
			let side = (size.y - 4.0).clamp(8.0, 18.0);
			outline(Rect::from_min_size(
				pos + vec2(2.0, (size.y - side) / 2.0),
				Vec2::splat(side),
			))
		}
		FieldType::Option => {
			let mut x = 4.0;
			for label in &def.choices {
				painter.circle_stroke(pos + vec2(x + 6.0, mid), 6.0, stroke);
				let r = painter.text(
					pos + vec2(x + 16.0, mid),
					egui::Align2::LEFT_CENTER,
					label,
					font.clone(),
					ink,
				);
				x = r.right() - pos.x + 12.0;
				if x >= size.x {
					break;
				}
			}
		}
		FieldType::YesNo
		| FieldType::Codes
		| FieldType::LegalValues
		| FieldType::CommentLegal => {
			outline(rect);
			let m = rect.right_center() - vec2(10.0, 0.0);
			painter.add(egui::Shape::convex_polygon(
				vec![m + vec2(-4.0, -2.0), m + vec2(4.0, -2.0), m + vec2(0.0, 3.0)],
				ink,
				egui::Stroke::NONE,
			));
		}
		FieldType::Grid => {
			outline(rect);
			painter.hline(
				rect.x_range(),
				rect.top() + mid.min(rect.height() / 2.0),
				stroke,
			);
			for part in 1..3 {
				painter.vline(
					pos.x + size.x * part as f32 / 3.0,
					rect.y_range(),
					stroke,
				);
			}
		}
		FieldType::Image => {
			outline(rect);
			let corner = pos + vec2(5.0, 4.0);
			painter.circle_filled(corner + vec2(5.0, 4.0), 2.0, ink);
			painter.add(egui::Shape::line(
				vec![
					corner + vec2(0.0, 17.0),
					corner + vec2(8.0, 9.0),
					corner + vec2(12.0, 13.0),
					corner + vec2(18.0, 6.0),
				],
				stroke,
			));
		}
		FieldType::Date | FieldType::DateTime | FieldType::Time => {
			outline(rect);
			let date = epi_ui::fonts::date_order(ui.ctx()).label();
			let hint = match def.kind {
				FieldType::Time => "HH:MM".into(),
				FieldType::DateTime => format!("{date} HH:MM"),
				_ => date.to_owned(),
			};
			text(6.0, &hint);
		}
		_ => outline(rect),
	}
}
