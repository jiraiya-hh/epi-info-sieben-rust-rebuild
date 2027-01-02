//! Where a field's question and box go on the page.

use super::*;

pub(super) fn control_size(page: Rect, def: &FieldDef) -> Vec2 {
	let dimension = |fraction: f64, length: f32, fallback: f32| {
		if fraction.is_finite() && fraction > 0.0 {
			(fraction as f32 * length).clamp(1.0, length)
		} else {
			fallback.min(length)
		}
	};
	let z = zoom();
	vec2(
		dimension(def.width, page.width(), 240.0 * z),
		dimension(def.height, page.height(), 28.0 * z),
	)
	.round()
}

/// A one-line question beside its box (to its left, overlapping it in
/// height) stands on the box's middle line, so question and box read as one
/// row; Designer and Enter both lay fields out through here.
pub(super) fn centred(prompt: Pos2, label: Vec2, control: Pos2, size: Vec2) -> Pos2 {
	let beside = prompt.x + label.x <= control.x + 4.0
		&& prompt.y < control.y + size.y
		&& prompt.y + label.y > control.y;
	// a soft snap: only a question already near the line is put on it, so
	// one moved higher or lower on purpose stays where it was put
	let line = (control.y + (size.y - label.y) / 2.0).round();
	if beside && label.y <= size.y + 4.0 && (prompt.y - line).abs() <= 6.0 {
		pos2(prompt.x, line)
	} else {
		prompt
	}
}

/// How far a set of fields moves when dragged by `delta`: snapped by the
/// field held (its question, or its box), and kept on the page as a whole.
pub(super) fn snapped(
	page: Rect,
	set: &[Placement],
	held: Placement,
	delta: Vec2,
	snap: Snap,
) -> Vec2 {
	let mut by = delta;
	if snap.on && (snap.prompt || snap.field) {
		let anchor = if snap.prompt && !held.single { held.prompt } else { held.control };
		by = snap.point(page, anchor + delta) - anchor;
	}
	let Some(bounds) = set.iter().map(Placement::rect).reduce(|a, b| a.union(b)) else {
		return by;
	};
	let min = page.min - bounds.min;
	let max = page.max - bounds.max;
	vec2(by.x.clamp(min.x, max.x.max(min.x)), by.y.clamp(min.y, max.y.max(min.y)))
}

pub(super) fn single(kind: FieldType) -> bool {
	matches!(
		kind,
		FieldType::Label | FieldType::Group | FieldType::Related | FieldType::CommandButton
	)
}

/// The font a field's text is drawn in on the page, from the stored font.
pub(crate) fn font_of(spec: Option<&FontSpec>, text: &str) -> egui::FontId {
	let points = spec
		.map(|f| f.size)
		.filter(|s| s.is_finite() && *s > 0.0)
		.unwrap_or(DEFAULT_POINTS);
	let myanmar = text
		.chars()
		.any(|c| matches!(c as u32, 0x1000..=0x109f | 0xa9e0..=0xa9ff | 0xaa60..=0xaa7f));
	// the form's own font (this computer's, or Selawik for Segoe UI) at its
	// true size; otherwise Noto Sans, drawn as wide as that font
	let own = spec
		.filter(|_| !myanmar)
		.and_then(|f| epi_ui::form_fonts::family(&f.family, f.bold()));
	let width = if own.is_some() { 1.0 } else { spec.map_or(1.0, |f| family_width(&f.family)) };
	let px = (points * 96.0 / 72.0).clamp(6.0, 96.0) as f32 * zoom() * width;
	let family = if let Some(own) = own {
		own
	} else if spec.is_some_and(FontSpec::bold) {
		egui::FontFamily::Name(epi_ui::fonts::BOLD.into())
	} else if myanmar {
		egui::FontFamily::Name("Myanmar".into())
	} else {
		egui::FontFamily::Proportional
	};
	egui::FontId::new(px, family)
}

/// Sieben draws every family with Noto Sans, whose letters run wider than
/// the Windows fonts Epi Info 7 forms were laid out in. Drawing a little
/// smaller keeps each line as long as its designer made it, so text fits
/// its box as it did in Epi Info 7.
pub(super) fn family_width(family: &str) -> f32 {
	let f = family.to_ascii_lowercase();
	if f.starts_with("noto") || f.is_empty() || f.contains("courier") || f.contains("verdana") {
		1.0
	} else if f.contains("narrow") || f.contains("condensed") {
		0.8
	} else if f.contains("times") || f.contains("calibri") || f.contains("cambria") {
		0.86
	} else if f.contains("antiqua") || f.contains("georgia") || f.contains("garamond") {
		0.9
	} else if f.contains("segoe") {
		0.91
	} else if f.contains("arial") || f.contains("helvetica") {
		0.94
	} else {
		// Microsoft Sans Serif, Tahoma and the like
		0.92
	}
}

/// A label's text and a group's title use the control font in Epi Info 7;
/// a question uses the prompt font.
pub(super) fn title_spec(def: &FieldDef) -> Option<&FontSpec> {
	if single(def.kind) {
		def.control_font.as_ref()
	} else {
		def.prompt_font.as_ref()
	}
}

pub(super) fn title_font(def: &FieldDef) -> egui::FontId {
	font_of(title_spec(def), &def.prompt)
}

/// About the size the question's text takes on the page (no Ui needed, so
/// placing a new field can use it too).
pub(super) fn prompt_size(def: &FieldDef) -> Vec2 {
	if def.prompt.is_empty() {
		return Vec2::ZERO;
	}
	let px = title_font(def).size;
	let chars = def.prompt.chars().count() as f32;
	vec2((4.0 + 0.56 * px * chars).clamp(16.0, 420.0), (px * 1.4).ceil() + 2.0)
}

/// Where a new field goes when its question is put at the page's corner:
/// the box below the question (Vertical, Epi Info 7's default) or to its
/// right (Horizontal), as Page Setup says.
pub(super) fn initial(page: Rect, def: &FieldDef, beside: bool) -> Placement {
	let label = prompt_size(def);
	let offset = if single(def.kind) {
		Vec2::ZERO
	} else if beside {
		vec2(label.x + LABEL_GAP, 0.0)
	} else {
		vec2(0.0, label.y + LABEL_GAP / 4.0)
	};
	Placement {
		prompt: page.min,
		control: page.min + offset,
		size: control_size(page, def),
		label,
		single: single(def.kind),
	}
}

// Pick the closest legal position on one of the four sides of the input.
pub(super) fn keep_near(page: Rect, target: Pos2, size: Vec2, box_rect: Rect) -> Pos2 {
	const NEAR: f32 = 48.0;
	const PAD: f32 = 4.0;
	let bounds = Rect::from_min_max(page.min, page.max - size);
	let left = box_rect.left() - size.x;
	let above = box_rect.top() - size.y;
	let right = box_rect.right();
	let below = box_rect.bottom();
	let regions = [
		Rect::from_min_max(pos2(left - NEAR, above), pos2(left - PAD, below)),
		Rect::from_min_max(pos2(right + PAD, above), pos2(right + NEAR, below)),
		Rect::from_min_max(pos2(left, above - NEAR), pos2(right, above - PAD)),
		Rect::from_min_max(pos2(left, below + PAD), pos2(right, below + NEAR)),
	];
	regions.into_iter()
		.map(|r| r.intersect(bounds))
		.filter(|r| !r.is_negative())
		.map(|r| r.clamp(target))
		.min_by(|a, b| a.distance_sq(target).total_cmp(&b.distance_sq(target)))
		.unwrap_or(target)
}

pub(crate) fn page_size(form: &Form) -> Vec2 {
	let (w, h) = form.paper;
	if form.landscape {
		vec2(h as f32, w as f32)
	} else {
		vec2(w as f32, h as f32)
	}
}

/// Where the next question goes after `def` was put on the page: below it, or
/// at the top of a new column when the page has no more room.
pub(crate) fn next_spot(form: &Form, page_id: i64, def: &FieldDef, step: f32) -> Option<Pos2> {
	/// Room between one question and the next.
	const NEXT: f32 = 12.0;
	let _z = unzoomed();
	let page = Rect::from_min_size(Pos2::ZERO, page_size(form));
	let prompt = point(page, def.prompt_position?);
	let control = point(page, (def.left, def.top));
	let size = control_size(page, def);
	let own = Rect::from_min_size(prompt, prompt_size(def))
		.union(Rect::from_min_size(control, size));
	// on the grid, and never rounded up into the box above
	let down = |y: f32| ((y + NEXT) / step).ceil() * step;
	let below = pos2(prompt.x, down(own.bottom()));
	if below.y + own.height() <= page.bottom() {
		return Some(below);
	}
	let others = page_fields(form, page_id, page);
	let all = others.iter().map(|(_, at)| at.rect()).fold(own, |a, b| a.union(b));
	let right = pos2(down(all.right()), all.top());
	Some(if right.x + own.width() <= page.right() { right } else { below })
}

pub(crate) fn place_new(form: &Form, def: &mut FieldDef, pos: Pos2, snap: Snap) {
	let _z = unzoomed();
	let page = Rect::from_min_size(Pos2::ZERO, page_size(form));
	let start = initial(page, def, form.label_beside);
	let at = start.shift(page, pos - start.prompt, snap);
	def.prompt_position = Some(fraction(page, at.prompt));
	(def.left, def.top) = fraction(page, at.control);
}

// The canvas keeps legacy rows below positioned fields. Remember their original
// order so assigning tab numbers cannot move a question on screen.
pub(super) fn page_fields(form: &Form, page_id: i64, page: Rect) -> Vec<(usize, Placement)> {
	let mut fields: Vec<_> =
		form.fields.iter().enumerate().filter(|(_, f)| f.page_id == page_id).collect();
	fields.sort_by_key(|(_, f)| (f.layout_index.unwrap_or(f.tab_index), f.field_id));
	let mut row = fields
		.iter()
		.filter_map(|(_, f)| Placement::read(page, f))
		.map(|p| p.rect().bottom())
		.fold(page.top(), f32::max)
		+ 12.0;
	let mut placed: Vec<_> = fields
		.into_iter()
		.map(|(i, f)| {
			let at = Placement::read(page, f).unwrap_or_else(|| {
				let mut at = initial(page, &f.def, true);
				at = at.moved(vec2(12.0, row - page.top()));
				row += at.size.y.max(at.label.y) + 6.0;
				at
			});
			(i, at)
		})
		.collect();
	placed.sort_by_key(|(i, _)| *i); // register input widgets in saved tab order
	placed
}

pub(crate) fn page_layout(form: &Form, page_id: i64) -> (Vec2, Vec<Laid>) {
	let _z = unzoomed();
	let size = page_size(form);
	let page = Rect::from_min_size(Pos2::ZERO, size);
	let laid = page_fields(form, page_id, page)
		.into_iter()
		.map(|(index, at)| Laid {
			index,
			prompt: Rect::from_min_size(at.prompt, at.label),
			control: Rect::from_min_size(at.control, at.size),
			single: at.single,
		})
		.collect();
	(size, laid)
}
