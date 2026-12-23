//! The Form Designer's page, as Epi Info 7's MakeView canvas: positions are
//! fractions of the page size, fonts are points at 96 dpi, and a group is a
//! titled box whose List names the fields inside it.
use super::{cell_input, cell_prompt, Designer, Entry, Extra};
use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, Sense, Ui, UiBuilder, Vec2};
use epi_data::project::{Background, FieldDef, FieldType, FontSpec, Form, StoredField};
use epi_ui::lang::tr;

#[cfg(test)]
const PAGE: Vec2 = vec2(780.0, 1016.0);
const PROMPT: Vec2 = vec2(180.0, 28.0);
#[cfg(test)]
const INPUT: Vec2 = vec2(240.0, 28.0);
/// Space between a question and its box, and between stacked fields.
const GAP: f32 = 4.0;
/// Room between a question and its box: two steps of the 8-point grid
/// beside it, half a step above it.
const LABEL_GAP: f32 = 16.0;
/// draw.io's guide, active-outline, handle and page-guide colours.
const GUIDE: Color32 = Color32::from_rgb(0x00, 0x88, 0xCF);
const ACTIVE: Color32 = Color32::from_rgb(0x00, 0xA8, 0xFF);
const GRIP_FILL: Color32 = Color32::from_rgb(0xCE, 0xE7, 0xFF);
const PAGE_GUIDE: Color32 = Color32::from_rgb(0xFF, 0xA5, 0x00);

thread_local! {
	/// How large Enter draws the form (1 = Epi Info 7's pixels).
	static ZOOM: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}

pub(super) fn zoom() -> f32 {
	ZOOM.with(std::cell::Cell::get)
}

/// Draw at `z` until the guard is dropped (then as before).
pub(super) struct ZoomGuard(f32);

pub(super) fn set_zoom(z: f32) -> ZoomGuard {
	ZoomGuard(ZOOM.with(|c| c.replace(z)))
}

impl Drop for ZoomGuard {
	fn drop(&mut self) {
		ZOOM.with(|c| c.set(self.0));
	}
}

/// Work in page pixels (placing, pasting, aligning), whatever the zoom.
fn unzoomed() -> ZoomGuard {
	set_zoom(1.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Zoom {
	FitWidth,
	FitPage,
	Fixed(f32),
}

impl Zoom {
	fn scale(self, paper: Vec2, available: Vec2) -> f32 {
		let room = (available - Vec2::splat(24.0)).max(Vec2::splat(1.0));
		let width = room.x / paper.x;
		match self {
			Self::FitWidth => width.clamp(0.5, 3.0),
			Self::FitPage => width.min(room.y / paper.y).min(3.0),
			Self::Fixed(scale) => scale,
		}
	}
}

const ZOOMS: &[(&str, Zoom)] = &[
	("Fit width", Zoom::FitWidth),
	("Fit page", Zoom::FitPage),
	("50%", Zoom::Fixed(0.5)),
	("75%", Zoom::Fixed(0.75)),
	("100%", Zoom::Fixed(1.0)),
	("125%", Zoom::Fixed(1.25)),
	("150%", Zoom::Fixed(1.5)),
	("200%", Zoom::Fixed(2.0)),
];

/// A stored place on the page, on whole pixels (as Windows draws them).
fn point(page: Rect, (x, y): (f64, f64)) -> Pos2 {
	page.min + vec2(x as f32 * page.width(), y as f32 * page.height()).round()
}

fn fraction(page: Rect, p: Pos2) -> (f64, f64) {
	(((p.x - page.left()) / page.width()) as f64, ((p.y - page.top()) / page.height()) as f64)
}

/// Format > Grid Settings, as Epi Info 7 keeps them: for this computer, not
/// in the project.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridSettings {
	pub show: bool,
	pub size: f32,
	pub snap_prompt: bool,
	pub snap_field: bool,
}

impl Default for GridSettings {
	fn default() -> Self {
		GridSettings { show: true, size: 8.0, snap_prompt: true, snap_field: true }
	}
}

impl GridSettings {
	fn file() -> Option<std::path::PathBuf> {
		(!cfg!(test)).then(epi_ui::settings::dir).flatten().map(|d| d.join("designer-grid"))
	}

	/// The saved settings (and whether snapping is on), or the defaults.
	pub fn load() -> (GridSettings, bool) {
		let mut g = GridSettings::default();
		let mut snap = true;
		let text = Self::file()
			.and_then(|f| std::fs::read_to_string(f).ok())
			.unwrap_or_default();
		for line in text.lines() {
			let Some((k, v)) = line.split_once('=') else { continue };
			let on = v.trim() == "1";
			match k.trim() {
				"show" => g.show = on,
				"snap" => snap = on,
				"prompt" => g.snap_prompt = on,
				"field" => g.snap_field = on,
				"size" => {
					if let Ok(n) = v.trim().parse::<f32>() {
						g.size = n.clamp(2.0, 64.0);
					}
				}
				_ => {}
			}
		}
		(g, snap)
	}

	fn save(&self, snap: bool) {
		let Some(file) = Self::file() else { return };
		let b = |x: bool| if x { 1 } else { 0 };
		let text = format!(
			"show={}\nsnap={}\nsize={}\nprompt={}\nfield={}\n",
			b(self.show),
			b(snap),
			self.size,
			b(self.snap_prompt),
			b(self.snap_field)
		);
		let kept = epi_data::files::write_file(&file, text);
		epi_data::files::report("remember the grid", kept);
	}
}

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

fn save_default_font(input: bool, font: &FontSpec) {
	let name = if input { "designer-input-font" } else { "designer-prompt-font" };
	if let Some(dir) = (!cfg!(test)).then(epi_ui::settings::dir).flatten() {
		let text = format!("{}|{}|{}", font.family, font.style, font.size);
		let kept = epi_data::files::write_file(&dir.join(name), text);
		epi_data::files::report("remember the font", kept);
	}
}

/// How a move snaps to the grid.
#[derive(Clone, Copy)]
pub(super) struct Snap {
	step: f32,
	on: bool,
	prompt: bool,
	field: bool,
}

impl Snap {
	pub(super) fn of(d: &Designer) -> Snap {
		Snap {
			step: d.grid.size.max(2.0) * zoom(),
			on: d.snap,
			prompt: d.grid.snap_prompt,
			field: d.grid.snap_field,
		}
	}

	fn point(self, page: Rect, p: Pos2) -> Pos2 {
		let q = p - page.min;
		page.min + vec2((q.x / self.step).round(), (q.y / self.step).round()) * self.step
	}
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Placement {
	prompt: Pos2,
	control: Pos2,
	size: Vec2,
	/// The question's text box.
	label: Vec2,
	/// A label, group or related-form button: one box, no separate question.
	single: bool,
}

fn control_size(page: Rect, def: &FieldDef) -> Vec2 {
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
fn centred(prompt: Pos2, label: Vec2, control: Pos2, size: Vec2) -> Pos2 {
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

impl Placement {
	fn read(page: Rect, field: &StoredField) -> Option<Self> {
		let control = point(page, (field.def.left, field.def.top));
		let prompt = field.def.prompt_position.map(|p| point(page, p));
		// a check box whose text stands with its box (Epi Info 7's own)
		let inline = field.def.kind == FieldType::Checkbox && prompt == Some(control);
		let single = single(field.def.kind) || inline;
		let size = control_size(page, &field.def);
		let label = prompt_size(&field.def);
		let prompt = if single { control } else { centred(prompt?, label, control, size) };
		Some(Self { prompt, control, size, label, single })
	}

	/// Question and box together (a label or group: its box).
	fn rect(&self) -> Rect {
		let control = Rect::from_min_size(self.control, self.size);
		if self.single || self.label == Vec2::ZERO {
			control
		} else {
			control.union(Rect::from_min_size(self.prompt, self.label))
		}
	}

	fn moved(self, by: Vec2) -> Self {
		Self { prompt: self.prompt + by, control: self.control + by, ..self }
	}

	/// The field moved by `delta`, snapped to the grid and kept on the page.
	fn shift(self, page: Rect, delta: Vec2, snap: Snap) -> Self {
		let by = snapped(page, &[self], self, delta, snap);
		self.moved(by)
	}
}

/// How far a set of fields moves when dragged by `delta`: snapped by the
/// field held (its question, or its box), and kept on the page as a whole.
fn snapped(page: Rect, set: &[Placement], held: Placement, delta: Vec2, snap: Snap) -> Vec2 {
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

fn single(kind: FieldType) -> bool {
	matches!(
		kind,
		FieldType::Label | FieldType::Group | FieldType::Related | FieldType::CommandButton
	)
}

/// Epi Info 7 keeps font sizes in points; its canvas is drawn at 96 dpi.
const DEFAULT_POINTS: f64 = 10.0;

/// The font a field's text is drawn in on the page, from the stored font.
pub(super) fn font_of(spec: Option<&FontSpec>, text: &str) -> egui::FontId {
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
fn family_width(family: &str) -> f32 {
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
fn title_spec(def: &FieldDef) -> Option<&FontSpec> {
	if single(def.kind) {
		def.control_font.as_ref()
	} else {
		def.prompt_font.as_ref()
	}
}

fn title_font(def: &FieldDef) -> egui::FontId {
	font_of(title_spec(def), &def.prompt)
}

/// About the size the question's text takes on the page (no Ui needed, so
/// placing a new field can use it too).
fn prompt_size(def: &FieldDef) -> Vec2 {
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
fn initial(page: Rect, def: &FieldDef, beside: bool) -> Placement {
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
fn keep_near(page: Rect, target: Pos2, size: Vec2, box_rect: Rect) -> Pos2 {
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

// Canvas dimensions used by Epi Info 7's PageSetupDialog.
const PAPERS: &[(&str, (i64, i64))] = &[
	("Letter", (780, 1016)),
	("Legal", (780, 1300)),
	("Executive", (661, 969)),
	("A0", (3129, 4425)),
	("A1", (2210, 3129)),
	("A2", (1562, 2210)),
	("A3", (1104, 1562)),
	("A4", (780, 1104)),
	("A5", (549, 780)),
	("A6", (389, 549)),
];

pub(super) fn page_size(form: &Form) -> Vec2 {
	let (w, h) = form.paper;
	if form.landscape {
		vec2(h as f32, w as f32)
	} else {
		vec2(w as f32, h as f32)
	}
}

pub(super) fn place_new(form: &Form, def: &mut FieldDef, pos: Pos2, snap: Snap) {
	let _z = unzoomed();
	let page = Rect::from_min_size(Pos2::ZERO, page_size(form));
	let start = initial(page, def, form.label_beside);
	let at = start.shift(page, pos - start.prompt, snap);
	def.prompt_position = Some(fraction(page, at.prompt));
	(def.left, def.top) = fraction(page, at.control);
}

fn grid_dots(ui: &Ui, page: Rect, step: f32) {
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
fn paint_background(ui: &mut Ui, page: Rect, background: Option<&Background>) {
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
fn picture(ctx: &egui::Context, bytes: &[u8]) -> Result<egui::TextureHandle, String> {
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

fn decoded(bytes: &[u8]) -> Result<image::RgbaImage, String> {
	let img = image::load_from_memory(bytes)
		.map_err(|_| tr("This picture could not be read (PNG or JPEG).").to_string())?;
	let large = img.width() > 2400 || img.height() > 2400;
	Ok(if large { img.thumbnail(2400, 2400) } else { img }.to_rgba8())
}

#[cfg(test)]
pub(super) fn covers_picture(form: &Form, page_id: i64, field_id: i64) -> bool {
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
fn picture_ink(page: Rect, background: Option<&Background>) -> Vec<Rect> {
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
				Some(run) if run.top() == cell.top() && run.right() + 0.5 >= cell.left() => {
					run.max.x = cell.right();
				}
				_ => ink.push(cell),
			}
		}
	}
	ink
}

/// A group box: a frame with its title on the top edge, as Windows draws
/// Epi Info 7's GroupBox.
/// An ARGB colour as Epi Info 7 writes it for a group ("ff228b22", as its
/// check code assigns, or a .NET ARGB number).
pub(super) fn argb(text: &str) -> Option<u32> {
	let t = text.trim().trim_start_matches('#');
	(t.len() == 8).then(|| u32::from_str_radix(t, 16).ok()).flatten().filter(|c| c >> 24 != 0)
}

fn fill_of(c: u32) -> Color32 {
	let [a, r, g, b] = c.to_be_bytes();
	Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn paint_group(ui: &Ui, rect: Rect, def: &FieldDef, selected: bool, fill: Option<u32>) {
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
fn group_handle(rect: Rect, def: &FieldDef) -> Rect {
	let h = prompt_size(def).y.max(14.0);
	let w = prompt_size(def).x.max(40.0).min(rect.width());
	Rect::from_min_size(rect.min, vec2(w + 16.0, h))
}

#[derive(Default)]
pub struct Tabs {
	page: Option<i64>,
	show: bool,
	next: Option<usize>,
	anchor: bool,
}

impl Tabs {
	pub(super) fn show_on(&mut self, page: i64) {
		*self = Self { page: Some(page), show: true, ..Self::default() };
	}

	fn menu(&mut self, ui: &mut Ui) {
		if ui.checkbox(&mut self.show, tr("Show Tab Order")).changed() {
			self.next = None;
			self.anchor = false;
			ui.close();
		}
		for (label, anchor) in
			[("Start New Tab Order", false), ("Continue Tab Order", true)]
		{
			if ui.button(tr(label)).clicked() {
				self.show = true;
				self.anchor = anchor;
				self.next = Some(0);
				ui.close();
			}
		}
	}

	fn select(&mut self, e: &mut Entry, index: usize) -> Result<(), epi_data::DataError> {
		let field = &e.form.fields[index];
		let page = field.page_id;
		let fields = e.form.fields.iter().filter(|f| f.page_id == page);
		let count = fields.clone().count();
		let Some(mut position) = self.next else { return Ok(()) };
		if self.anchor {
			position = fields.take_while(|f| f.field_id != field.field_id).count();
			self.anchor = false;
		} else {
			e.project.set_tab_position(&e.form, field, position)?;
			e.reload()?;
		}
		self.next = (position + 1 < count).then_some(position + 1);
		Ok(())
	}
}

// The canvas keeps legacy rows below positioned fields. Remember their original
// order so assigning tab numbers cannot move a question on screen.
fn page_fields(form: &Form, page_id: i64, page: Rect) -> Vec<(usize, Placement)> {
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

/// A page as the Designer lays it out, in Epi Info 7's pixels: for each
/// field its question's box, its own box, and whether it is one box only
/// (a label, group, related-form button or Epi Info 7 check box).
pub(super) struct Laid {
	pub index: usize,
	pub prompt: Rect,
	pub control: Rect,
	pub single: bool,
}

pub(super) fn page_layout(form: &Form, page_id: i64) -> (Vec2, Vec<Laid>) {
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

fn tab_marker(ui: &mut Ui, field: &StoredField, place: Placement, editing: bool) -> bool {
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

/// One step of Undo / Redo: what the canvas changed.
#[derive(Clone, Debug)]
enum Step {
	/// Fields moved, resized, aligned or regrouped: (before, after).
	Layout(Vec<(StoredField, StoredField)>),
	/// Fields pasted or made (as they were made).
	Added(Vec<StoredField>),
	/// A question added from the quick card or Properties.
	Question(Box<StoredField>),
	/// Empty fields cut or deleted (as they were).
	Removed(Vec<StoredField>),
}

#[derive(Default)]
pub struct History {
	undo: Vec<Step>,
	redo: Vec<Step>,
	nudging: bool,
}

impl History {
	fn record(&mut self, before: StoredField, after: &StoredField) {
		self.record_all(vec![(before, after.clone())]);
	}

	fn record_all(&mut self, pairs: Vec<(StoredField, StoredField)>) {
		let pairs: Vec<_> = pairs.into_iter().filter(|(a, b)| a != b).collect();
		if !pairs.is_empty() {
			self.push(Step::Layout(pairs));
		}
	}

	fn record_nudge(&mut self, pairs: Vec<(StoredField, StoredField)>) {
		if let (true, Some(Step::Layout(previous))) = (self.nudging, self.undo.last_mut()) {
			for (before, after) in pairs {
				if let Some(pair) = previous
					.iter_mut()
					.find(|(f, _)| f.field_id == before.field_id)
				{
					pair.1 = after;
				} else if before != after {
					previous.push((before, after));
				}
			}
			return;
		}
		let count = self.undo.len();
		self.record_all(pairs);
		self.nudging = self.undo.len() > count;
	}

	pub(super) fn added_question(&mut self, field: &StoredField) {
		self.push(Step::Question(Box::new(field.clone())));
	}

	fn push(&mut self, step: Step) {
		self.nudging = false;
		self.undo.push(step);
		self.redo.clear();
	}

	fn step(&mut self, e: &mut Entry, redo: bool) -> Result<(), epi_data::DataError> {
		self.nudging = false;
		let (from, to) = if redo {
			(&mut self.redo, &mut self.undo)
		} else {
			(&mut self.undo, &mut self.redo)
		};
		let Some(step) = from.last().cloned() else { return Ok(()) };
		let fresh = e.project.form(&e.form.name)?;
		match &step {
			Step::Layout(pairs) => {
				let expected = |(before, after): &(StoredField, StoredField)| {
					if redo {
						before.clone()
					} else {
						after.clone()
					}
				};
				if pairs.iter()
					.map(expected)
					.any(|x| fresh.field(&x.def.name) != Some(&x))
				{
					return Err(changed());
				}
				for (before, after) in pairs {
					restore(e, if redo { after } else { before })?;
				}
			}
			Step::Question(field) => {
				let fields = std::slice::from_ref(field.as_ref());
				if redo {
					add_again(e, &fresh, fields)?;
				} else {
					guard_question_undo(e, &fresh, field)?;
					remove_again(e, &fresh, fields)?;
				}
			}
			Step::Added(fields) | Step::Removed(fields) => {
				let remove = matches!(step, Step::Added(_)) != redo;
				if remove {
					remove_again(e, &fresh, fields)?;
				} else {
					add_again(e, &fresh, fields)?;
				}
			}
		}
		to.push(from.pop().expect("a step"));
		e.reload()
	}

	fn toolbar(&mut self, ui: &mut Ui, e: &mut Entry) -> Result<bool, epi_data::DataError> {
		for (label, key, redo, available) in [
			("Undo", egui::Key::Z, false, !self.undo.is_empty()),
			("Redo", egui::Key::Y, true, !self.redo.is_empty()),
		] {
			let clicked = ui
				.add_enabled(available, egui::Button::new(tr(label)))
				.on_hover_text(if redo { "Ctrl+Y" } else { "Ctrl+Z" })
				.clicked();
			if available
				&& (clicked
					|| ui.input_mut(|i| {
						i.consume_key(egui::Modifiers::COMMAND, key)
					})) {
				return self.step(e, redo).map(|()| true);
			}
		}
		Ok(false)
	}
}

fn changed() -> epi_data::DataError {
	epi_data::DataError::Format(tr("The form has changed since this action.").into())
}

fn guard_question_undo(
	e: &Entry,
	form: &Form,
	original: &StoredField,
) -> Result<(), epi_data::DataError> {
	use epi_data::project::mentions;

	let name = &original.def.name;
	let rules = e.project.rules(form)?;
	if rules.iter().any(|r| r.field.eq_ignore_ascii_case(name) || mentions(&r.expression, name))
		|| e.project.foreign_check_code(form)?.lines().any(|line| mentions(line, name))
	{
		return Err(epi_data::DataError::Format(
			tr("{name} has rules now; it is kept.").replace("{name}", name),
		));
	}
	if form.field(name) != Some(original) {
		return Err(changed());
	}
	Ok(())
}

/// Undo a paste (or redo a cut): take the fields out again, if still empty.
fn remove_again(
	e: &mut Entry,
	fresh: &Form,
	fields: &[StoredField],
) -> Result<(), epi_data::DataError> {
	for f in fields {
		let now = fresh
			.field(&f.def.name)
			.filter(|now| now.field_id == f.field_id)
			.ok_or_else(changed)?;
		if e.project.values_in(fresh, now.field_id)? > 0 {
			return Err(epi_data::DataError::Format(
				tr("{name} has data now; it is kept.")
					.replace("{name}", &f.def.name),
			));
		}
	}
	for f in fields {
		let form = e.project.form(&e.form.name)?;
		if let Some(now) = form.field(&f.def.name) {
			e.project.delete_field(&form, now.field_id)?;
		}
	}
	Ok(())
}

/// Undo a cut (or redo a paste): put the fields back as they were.
fn add_again(
	e: &mut Entry,
	fresh: &Form,
	fields: &[StoredField],
) -> Result<(), epi_data::DataError> {
	if fields.iter().any(|f| fresh.field(&f.def.name).is_some()) {
		return Err(changed());
	}
	e.project.restore_fields(&e.form.name, fields)
}

/// Put back a field's place, size and (for a group) the fields inside it.
fn restore(e: &mut Entry, target: &StoredField) -> Result<(), epi_data::DataError> {
	e.project.restore_layout(target)?;
	if target.def.kind == FieldType::Group {
		let mut now = target.clone();
		e.project.set_group_members(&mut now, &target.def.choices)?;
	}
	Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum FieldAction {
	Properties,
	CheckCode,
	Delete,
	Copy,
	Cut,
	Align,
}

/// What can be done with several selected fields (Epi Info 7's canvas menu).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Arrange {
	/// Align Selection in Column(s) / Format > Alignment > As Stack.
	Stack,
	/// Align Selection on Row / Format > Alignment > As Table.
	Row,
	LineUp(bool),
	SpaceEvenly(bool),
	MatchWidth,
	MatchHeight,
	Width(bool),
	Height(bool),
	Size(bool),
	Copy,
	Cut,
	Delete,
	Group,
	Ungroup,
}

const ARRANGE_MENU: &[(&str, Arrange)] = &[
	("Align Selection in Column", Arrange::Stack),
	("Align Selection on Row", Arrange::Row),
	("Make Same Width (Use Maximum)", Arrange::Width(true)),
	("Make Same Width (Use Minimum)", Arrange::Width(false)),
	("Make Same Height (Use Maximum)", Arrange::Height(true)),
	("Make Same Height (Use Minimum)", Arrange::Height(false)),
	("Make Same Size (Use Maximum)", Arrange::Size(true)),
	("Make Same Size (Use Minimum)", Arrange::Size(false)),
];

fn arrange_menu(ui: &mut Ui, several: bool, has_group: bool) -> Option<Arrange> {
	let mut chosen = None;
	for &(label, a) in ARRANGE_MENU {
		if ui.add_enabled(several, egui::Button::new(tr(label))).clicked() {
			chosen = Some(a);
			ui.close();
		}
	}
	ui.separator();
	for (label, a) in [
		("Copy", Arrange::Copy),
		("Cut", Arrange::Cut),
		("Delete", Arrange::Delete),
		("Group…", Arrange::Group),
	] {
		if ui.button(tr(label)).clicked() {
			chosen = Some(a);
			ui.close();
		}
	}
	if ungroup_button(ui, has_group) {
		chosen = Some(Arrange::Ungroup);
	}
	chosen
}

fn ungroup_button(ui: &mut Ui, has_group: bool) -> bool {
	if has_group && ui.button(tr("Ungroup")).clicked() {
		ui.close();
		return true;
	}
	false
}

fn has_selected_group(form: &Form, ids: &[i64]) -> bool {
	form.fields.iter().any(|f| f.def.kind == FieldType::Group && ids.contains(&f.field_id))
}

/// Right-click on a field: its own menu, or the selection's when it is
/// one of several selected.
fn field_menu(
	r: &egui::Response,
	several: bool,
	has_group: bool,
) -> (Option<FieldAction>, Option<Arrange>) {
	let mut action = None;
	let mut arrange = None;
	r.context_menu(|ui| {
		if several {
			arrange = arrange_menu(ui, true, has_group);
			return;
		}
		for (label, value) in [
			("Properties", FieldAction::Properties),
			("Check Code…", FieldAction::CheckCode),
			("Delete", FieldAction::Delete),
			("Copy", FieldAction::Copy),
			("Cut", FieldAction::Cut),
			("Default Prompt Align", FieldAction::Align),
		] {
			if ui.button(tr(label)).clicked() {
				action = Some(value);
				ui.close();
			}
		}
		if ungroup_button(ui, has_group) {
			arrange = Some(Arrange::Ungroup);
		}
	});
	(action, arrange)
}

/// The question's place for the page's default alignment: above the box
/// (Vertical) or to its left (Horizontal).
fn default_prompt(place: Placement, beside: bool, page: Rect) -> Pos2 {
	let p = if beside {
		place.control - vec2(place.label.x + LABEL_GAP, 0.0)
	} else {
		place.control - vec2(0.0, place.label.y + LABEL_GAP / 4.0)
	};
	p.max(page.min)
}

fn apply_field_action(
	e: &mut Entry,
	d: &mut Designer,
	i: usize,
	action: FieldAction,
	at: Placement,
	page: Rect,
) -> Result<(), epi_data::DataError> {
	use crate::design::{Ask, Draft};
	let f = &e.form.fields[i];
	match action {
		FieldAction::Properties => {
			let mut draft = Draft::of(f.field_id, &f.def)
				.with_rules(&e.project.rules(&e.form)?);
			draft.beside = epi_data::project::beside_previous(&e.form, i);
			d.open(draft);
			d.panel = true;
		}
		FieldAction::CheckCode => {
			let name = f.def.name.clone();
			if crate::design::leave(e, d) {
				let code = e.project.foreign_check_code(&e.form)?;
				d.check_code = Some(crate::checkcode_edit::Editor::new(
					e.form.view_id,
					code,
					crate::checkcode::Scope::Field(name),
					crate::checkcode::When::After,
				));
			}
		}
		FieldAction::Copy => d.clipboard = vec![f.def.clone()],
		FieldAction::Cut | FieldAction::Delete => {
			let used = e.project.values_in(&e.form, f.field_id)?;
			let cut = matches!(action, FieldAction::Cut);
			if used > 0 {
				if cut {
					d.message = tr("This field contains data. Use Copy to keep its records.").into();
				} else {
					d.ask = Some(Ask::DeleteFieldData(
						f.field_id,
						f.def.name.clone(),
						used,
					));
				}
				return Ok(());
			}
			let gone = f.clone();
			e.project.delete_field(&e.form, f.field_id)?;
			if cut {
				d.clipboard = vec![gone.def.clone()];
			}
			d.selected.retain(|id| *id != gone.field_id);
			d.history.push(Step::Removed(vec![gone]));
			d.open(Draft::new_field());
			e.reload()?;
		}
		FieldAction::Align => {
			let before = f.clone();
			let prompt = default_prompt(at, e.form.label_beside, page);
			e.project.position_field(
				&mut e.form.fields[i],
				fraction(page, prompt),
				fraction(page, at.control),
			)?;
			d.history.record(before, &e.form.fields[i]);
		}
	}
	Ok(())
}

/// A free name for a pasted field: Age → Age1, Age2…
fn free_name(form: &Form, taken: &[String], original: &str) -> String {
	let stem = original.trim_end_matches(|c: char| c.is_ascii_digit());
	let stem = if stem.is_empty() { original } else { stem };
	(1..).map(|n| format!("{stem}{n}"))
		.find(|n| {
			form.field(n).is_none() && !taken.iter().any(|t| t.eq_ignore_ascii_case(n))
		})
		.expect("a free name")
}

/// Paste the copied fields with their top-left corner at `pos` (page
/// coordinates), keeping how they stood to each other. Copies get new names
/// (Age → Age1) and a pasted group lists the pasted copies.
fn paste(
	e: &mut Entry,
	d: &mut Designer,
	page_id: i64,
	pos: Pos2,
) -> Result<(), epi_data::DataError> {
	paste_fields(e, d, page_id, Some(pos), None)
}

const COPY_STATUS: &str = "Records and check code references are not copied.";

fn paste_fields(
	e: &mut Entry,
	d: &mut Designer,
	page_id: i64,
	pos: Option<Pos2>,
	defs: Option<&[FieldDef]>,
) -> Result<(), epi_data::DataError> {
	let pos = pos.map(|p| (p.to_vec2() / zoom()).to_pos2());
	let _z = unzoomed();
	let beside = defs.is_some();
	let defs = defs.unwrap_or(&d.clipboard);
	if defs.is_empty() {
		return Ok(());
	}
	let page = Rect::from_min_size(Pos2::ZERO, page_size(&e.form));
	let placed: Vec<Placement> = defs
		.iter()
		.map(|def| {
			let f = StoredField {
				field_id: 0,
				page_id,
				tab_index: 0,
				layout_index: None,
				def: def.clone(),
			};
			Placement::read(page, &f)
				.unwrap_or_else(|| initial(page, def, e.form.label_beside))
		})
		.collect();
	let bounds = placed
		.iter()
		.map(Placement::rect)
		.reduce(|a, b| a.union(b))
		.expect("at least one field");
	let mut snap = Snap::of(d);
	let delta = pos.map_or_else(
		|| {
			snap.on = false;
			let (groups, others): (Vec<_>, Vec<_>) =
				page_fields(&e.form, page_id, page)
					.iter()
					.map(|(i, at)| {
						let kind = e.form.fields[*i].def.kind;
						(kind == FieldType::Group, at.rect())
					})
					.partition(|(group, _)| *group);
			let rects = |all: Vec<(bool, Rect)>| -> Vec<Rect> {
				all.into_iter().map(|(_, rect)| rect).collect()
			};
			let (groups, others) = (rects(groups), rects(others));
			let step = d.grid.size.max(2.0);
			let background = e
				.form
				.pages
				.iter()
				.find(|p| p.page_id == page_id)
				.and_then(|p| p.background.as_ref());
			let free = || {
				// clear of the page's picture too, unless it fills the page
				let ink = picture_ink(page, background);
				let all = [others.as_slice(), ink.as_slice()].concat();
				free_offset(page, bounds, step, &all, &groups)
					.or_else(|| free_offset(page, bounds, step, &others, &groups))
			};
			beside.then(free)
				.flatten()
				.unwrap_or_else(|| copy_offset(page, bounds, step, beside))
		},
		|p| p - bounds.min,
	);
	let by = snapped(page, &placed, placed[0], delta, snap);
	let mut names: Vec<(String, String)> = Vec::new();
	for def in defs {
		let taken: Vec<String> = names.iter().map(|(_, n)| n.clone()).collect();
		names.push((def.name.clone(), free_name(&e.form, &taken, &def.name)));
	}
	let rename = |n: &str| {
		names.iter()
			.find(|(old, _)| old.eq_ignore_ascii_case(n))
			.map(|(_, new)| new.clone())
	};
	let mut copies = Vec::new();
	for (def, at) in defs.iter().zip(&placed) {
		let mut def = def.clone();
		def.name = rename(&def.name).unwrap_or(def.name);
		if def.kind == FieldType::Group {
			def.choices = def.choices.iter().filter_map(|m| rename(m)).collect();
		}
		let at = at.moved(by);
		def.prompt_position =
			Some(fraction(page, if at.single { at.control } else { at.prompt }));
		(def.left, def.top) = fraction(page, at.control);
		copies.push(def);
	}
	let made = e.project.add_fields(&e.form.name, copies.iter().map(|def| (page_id, def)))?;
	d.selected = made.iter().map(|f| f.field_id).collect();
	d.history.push(Step::Added(made));
	e.reload()?;
	d.message = tr(COPY_STATUS).into();
	Ok(())
}

/// The nearest room for a copy that covers no other question: beside it,
/// then below, then above, then the nearest free place on the page. It never
/// lies across the edge of a group box.
fn free_offset(
	page: Rect,
	bounds: Rect,
	step: f32,
	others: &[Rect],
	groups: &[Rect],
) -> Option<Vec2> {
	let across = bounds.width() + step;
	let down = bounds.height() + step;
	let rows = (page.height() / down).ceil() as usize;
	let beside = [vec2(across, 0.0), vec2(-across, 0.0)];
	let below = (1..=rows).map(|k| vec2(0.0, down * k as f32));
	let above = (1..=rows).map(|k| vec2(0.0, -down * k as f32));
	let across_edge = |copy: Rect| {
		groups.iter().any(|g| {
			g.intersects(copy) && !g.contains_rect(copy) && !copy.contains_rect(*g)
		})
	};
	let free = |by: &Vec2| {
		let copy = bounds.translate(*by);
		page.contains_rect(copy)
			&& !others.iter().any(|o| o.shrink(1.0).intersects(copy))
			&& !across_edge(copy)
	};
	beside.into_iter().chain(below).chain(above).find(free).or_else(|| {
		let step = step.max(8.0);
		let (left, top) = (bounds.left() - page.left(), bounds.top() - page.top());
		let places = |size: f32| (0..=(size / step) as usize).map(move |k| k as f32 * step);
		places(page.height())
			.flat_map(|y| places(page.width()).map(move |x| vec2(x - left, y - top)))
			.filter(free)
			.min_by(|a, b| a.length_sq().total_cmp(&b.length_sq()))
	})
}

fn copy_offset(page: Rect, bounds: Rect, step: f32, beside: bool) -> Vec2 {
	let left = bounds.left() - page.left();
	let right = page.right() - bounds.right();
	let top = bounds.top() - page.top();
	let bottom = page.bottom() - bounds.bottom();
	if beside {
		let across = bounds.width() + step;
		let down = bounds.height() + step;
		for (room, needed, delta) in [
			(right, across, vec2(across, 0.0)),
			(bottom, down, vec2(0.0, down)),
			(left, across, vec2(-across, 0.0)),
			(top, down, vec2(0.0, -down)),
		] {
			if room >= needed {
				return delta;
			}
		}
	}
	let step_toward_room = |before, after| {
		if after < step && before > after {
			-step
		} else {
			step
		}
	};
	vec2(step_toward_room(left, right), step_toward_room(top, bottom))
}

/// The selected fields on this page, in tab order, with their places.
fn selection(e: &Entry, d: &Designer, placed: &[(usize, Placement)]) -> Vec<(usize, Placement)> {
	placed.iter()
		.filter(|(i, _)| d.selected.contains(&e.form.fields[*i].field_id))
		.copied()
		.collect()
}

/// Save new places and sizes for some fields as one Undo step, then let
/// group boxes take in or let go of what was moved.
fn save_places(
	e: &mut Entry,
	d: &mut Designer,
	page: Rect,
	page_id: i64,
	changes: &[(usize, Placement)],
) -> Result<(), epi_data::DataError> {
	d.history.record_all(save_layout(e, page, page_id, changes)?);
	Ok(())
}

fn save_layout(
	e: &mut Entry,
	page: Rect,
	page_id: i64,
	changes: &[(usize, Placement)],
) -> Result<Vec<(StoredField, StoredField)>, epi_data::DataError> {
	let mut pairs = Vec::new();
	for &(i, at) in changes {
		let before = e.form.fields[i].clone();
		let prompt = if at.single { at.control } else { at.prompt };
		let size = (
			(at.size.x / page.width()).clamp(0.001, 1.0) as f64,
			(at.size.y / page.height()).clamp(0.001, 1.0) as f64,
		);
		e.project.position_and_size(
			&mut e.form.fields[i],
			clamp01(fraction(page, prompt)),
			clamp01(fraction(page, at.control)),
			size,
		)?;
		pairs.push((before, e.form.fields[i].clone()));
	}
	let moved: Vec<i64> = changes.iter().map(|(i, _)| e.form.fields[*i].field_id).collect();
	regroup(e, page, page_id, &moved, &mut pairs)?;
	Ok(pairs)
}

fn clamp01((x, y): (f64, f64)) -> (f64, f64) {
	(x.clamp(0.0, 1.0), y.clamp(0.0, 1.0))
}

/// After a move: a field put inside a group box joins it, one taken out
/// leaves it; a group moved or resized takes the fields now inside it.
fn regroup(
	e: &mut Entry,
	page: Rect,
	page_id: i64,
	moved: &[i64],
	pairs: &mut Vec<(StoredField, StoredField)>,
) -> Result<(), epi_data::DataError> {
	let placed = page_fields(&e.form, page_id, page);
	let rect_of = |i: usize| placed.iter().find(|(k, _)| *k == i).map(|(_, p)| *p);
	let groups: Vec<usize> = placed
		.iter()
		.filter(|(i, _)| e.form.fields[*i].def.kind == FieldType::Group)
		.map(|(i, _)| *i)
		.collect();
	for g in groups {
		let Some(area) = rect_of(g).map(|p| Rect::from_min_size(p.control, p.size)) else {
			continue;
		};
		let group = &e.form.fields[g];
		let whole = moved.contains(&group.field_id);
		let mut members = group.def.choices.clone();
		for (i, at) in &placed {
			let f = &e.form.fields[*i];
			if *i == g || (!whole && !moved.contains(&f.field_id)) {
				continue;
			}
			let inside =
				area.contains(Rect::from_min_size(at.control, at.size).center());
			let listed =
				members.iter().position(|m| m.eq_ignore_ascii_case(&f.def.name));
			match (inside, listed) {
				(true, None) => members.push(f.def.name.clone()),
				(false, Some(k)) => {
					members.remove(k);
				}
				_ => {}
			}
		}
		if members != group.def.choices {
			let before = group.clone();
			e.project.set_group_members(&mut e.form.fields[g], &members)?;
			let after = e.form.fields[g].clone();
			match pairs.iter_mut().find(|(b, _)| b.field_id == before.field_id) {
				Some(pair) => pair.1 = after,
				None => pairs.push((before, after)),
			}
		}
	}
	Ok(())
}

/// Fields that move with these: what is inside a moved group, its groups'
/// insides too.
fn with_members(form: &Form, ids: &[i64]) -> Vec<i64> {
	let mut all: Vec<i64> = ids.to_vec();
	let mut k = 0;
	while k < all.len() {
		let group = form
			.fields
			.iter()
			.find(|f| f.field_id == all[k] && f.def.kind == FieldType::Group);
		let inside: Vec<i64> = group
			.map(|g| {
				form.fields
					.iter()
					.filter(|f| {
						f.page_id == g.page_id
							&& g.def.choices.iter().any(|m| {
								f.def.name.eq_ignore_ascii_case(m)
							})
					})
					.map(|f| f.field_id)
					.collect()
			})
			.unwrap_or_default();
		for id in inside {
			if !all.contains(&id) {
				all.push(id);
			}
		}
		k += 1;
	}
	all
}

/// Align in column: a question beside its box keeps its place, and every
/// such box moves to one shared column (the widest question decides), so
/// questions and boxes both line up. A question above its box is left as is.
fn line_up_boxes(order: &mut [(usize, Placement)]) {
	let beside = |p: &Placement| !p.single && p.control.x + 4.0 >= p.prompt.x + p.label.x;
	let Some(column) = order
		.iter()
		.filter(|(_, p)| beside(p))
		.map(|(_, p)| p.control.x - p.prompt.x)
		.reduce(f32::max)
	else {
		return;
	};
	for (_, p) in order.iter_mut().filter(|(_, p)| beside(p)) {
		p.control.x = p.prompt.x + column;
	}
}

/// Align or size the selection, or copy / cut / delete / group it.
pub(super) fn arrange(
	e: &mut Entry,
	d: &mut Designer,
	page_id: i64,
	how: Arrange,
) -> Result<(), epi_data::DataError> {
	let _z = unzoomed();
	let page = Rect::from_min_size(Pos2::ZERO, page_size(&e.form));
	let placed = page_fields(&e.form, page_id, page);
	let chosen = selection(e, d, &placed);
	if chosen.is_empty() {
		d.message = tr("Select fields first: drag a box around them, or Ctrl-click each.")
			.into();
		return Ok(());
	}
	let mut changes: Vec<(usize, Placement)> = Vec::new();
	match how {
		Arrange::Stack | Arrange::Row => {
			let mut order = chosen.clone();
			if how == Arrange::Stack {
				order.sort_by(|a, b| a.1.rect().top().total_cmp(&b.1.rect().top()));
			} else {
				order.sort_by(|a, b| {
					a.1.rect().left().total_cmp(&b.1.rect().left())
				});
			}
			if how == Arrange::Stack {
				line_up_boxes(&mut order);
			}
			let first = order[0].1.rect();
			let mut next = first.min;
			for (i, at) in order {
				let r = at.rect();
				let moved = at.moved(next - r.min);
				changes.push((i, moved));
				next = if how == Arrange::Stack {
					pos2(first.left(), moved.rect().bottom() + 2.0 * GAP)
				} else {
					pos2(moved.rect().right() + 4.0 * GAP, first.top())
				};
			}
		}
		Arrange::LineUp(across) | Arrange::SpaceEvenly(across) => {
			changes = line_or_space(
				chosen,
				across,
				matches!(how, Arrange::SpaceEvenly(_)),
			);
		}
		Arrange::Width(_)
		| Arrange::Height(_)
		| Arrange::Size(_)
		| Arrange::MatchWidth
		| Arrange::MatchHeight => {
			changes = resize_selection(e, d, &chosen, how);
		}
		Arrange::Copy | Arrange::Cut => {
			d.clipboard =
				chosen.iter().map(|(i, _)| e.form.fields[*i].def.clone()).collect();
			if how == Arrange::Copy {
				d.message = tr("{n} field(s) copied. Right-click the page and choose Paste.")
					.replace("{n}", &chosen.len().to_string());
				return Ok(());
			}
			return remove_selected(e, d, &chosen);
		}
		Arrange::Delete => return remove_selected(e, d, &chosen),
		Arrange::Group => return make_group(e, d, page, page_id, &chosen),
		Arrange::Ungroup => return ungroup(e, d, &chosen),
	}
	if matches!(
		how,
		Arrange::LineUp(_)
			| Arrange::SpaceEvenly(_)
			| Arrange::MatchWidth | Arrange::MatchHeight
	) {
		changes.retain(|change| !placed.contains(change));
		if let Some(message) = arrangement_problem(&e.form, page, &placed, &changes) {
			d.message = tr(message).into();
			return Ok(());
		}
		d.message.clear();
	}
	save_places(e, d, page, page_id, &changes)?;
	e.reload()
}

fn line_or_space(
	mut fields: Vec<(usize, Placement)>,
	across: bool,
	distribute: bool,
) -> Vec<(usize, Placement)> {
	let start = |p: Placement| if across { p.rect().left() } else { p.rect().top() };
	let extent = |p: Placement| if across { p.rect().width() } else { p.rect().height() };
	fields.sort_by(|a, b| start(a.1).total_cmp(&start(b.1)));
	let mut next = start(fields[0].1);
	let gap = if distribute && fields.len() > 1 {
		let span = fields.iter().map(|(_, p)| start(*p) + extent(*p)).fold(next, f32::max)
			- next;
		(span - fields.iter().map(|(_, p)| extent(*p)).sum::<f32>())
			/ (fields.len() - 1) as f32
	} else {
		0.0
	};
	for (_, at) in &mut fields {
		let delta = next - start(*at);
		*at = at.moved(if across { vec2(delta, 0.0) } else { vec2(0.0, delta) });
		if distribute {
			next += extent(*at) + gap;
		}
	}
	fields
}

fn reference_box<'a>(
	form: &Form,
	selected: &[i64],
	placed: &'a [(usize, Placement)],
) -> Option<&'a (usize, Placement)> {
	selected.iter().find_map(|id| {
		placed.iter().find(|(i, _)| {
			let field = &form.fields[*i];
			field.field_id == *id && field.def.kind != FieldType::Label
		})
	})
}

fn resize_selection(
	e: &Entry,
	d: &Designer,
	chosen: &[(usize, Placement)],
	how: Arrange,
) -> Vec<(usize, Placement)> {
	let sized =
		|| chosen.iter().filter(|(i, _)| e.form.fields[*i].def.kind != FieldType::Label);
	let target = match how {
		Arrange::MatchWidth | Arrange::MatchHeight => {
			reference_box(&e.form, &d.selected, chosen).map(|(_, p)| p.size)
		}
		Arrange::Width(max) | Arrange::Height(max) | Arrange::Size(max) => {
			let pick = |a: f32, b: f32| if max { a.max(b) } else { a.min(b) };
			sized().map(|(_, p)| p.size)
				.reduce(|a, b| vec2(pick(a.x, b.x), pick(a.y, b.y)))
		}
		_ => unreachable!("a size action"),
	};
	let Some(target) = target else { return Vec::new() };
	sized().map(|&(i, at)| {
		let mut size = at.size;
		if matches!(how, Arrange::Width(_) | Arrange::Size(_) | Arrange::MatchWidth) {
			size.x = target.x;
		}
		if matches!(how, Arrange::Height(_) | Arrange::Size(_) | Arrange::MatchHeight) {
			size.y = target.y;
		}
		(i, Placement { size, ..at })
	})
	.collect()
}

fn arrangement_problem(
	form: &Form,
	page: Rect,
	placed: &[(usize, Placement)],
	changes: &[(usize, Placement)],
) -> Option<&'static str> {
	let overlap = |a: Rect, b: Rect| {
		let size = a.intersect(b).size().max(Vec2::ZERO);
		size.x * size.y
	};
	for &(i, after) in changes {
		let before = placed.iter().find(|(j, _)| *j == i).expect("placed field").1;
		let bounds = after.rect();
		if !page.union(before.rect()).expand(0.01).contains_rect(bounds) {
			return Some("That arrangement would move a field outside the page.");
		}
		for &(j, other) in placed {
			if i == j {
				continue;
			}
			let other_after =
				changes.iter().find(|(k, _)| *k == j).map_or(other, |(_, p)| *p);
			// The inside of a group box is available for questions.
			let area = |k: usize, p: Placement| {
				let rect = p.rect();
				if form.fields[k].def.kind == FieldType::Group {
					Rect::from_min_size(
						rect.min,
						vec2(rect.width(), p.label.y.min(rect.height())),
					)
				} else {
					rect
				}
			};
			if overlap(area(i, after), area(j, other_after))
				> overlap(area(i, before), area(j, other)) + 0.01
			{
				return Some("That arrangement would overlap fields.");
			}
		}
	}
	None
}

/// Cut or delete selected fields that hold no data (one Undo step); fields
/// with records are left, and named.
fn remove_selected(
	e: &mut Entry,
	d: &mut Designer,
	chosen: &[(usize, Placement)],
) -> Result<(), epi_data::DataError> {
	let mut gone = Vec::new();
	let mut kept = Vec::new();
	for (i, _) in chosen {
		let f = e.form.fields[*i].clone();
		if e.project.values_in(&e.form, f.field_id)? > 0 {
			kept.push(f.def.name.clone());
		} else {
			gone.push(f);
		}
	}
	for f in &gone {
		let form = e.project.form(&e.form.name)?;
		if form.field(&f.def.name).is_some() {
			e.project.delete_field(&form, f.field_id)?;
		}
	}
	d.selected.clear();
	if !kept.is_empty() {
		d.message = tr("Kept {fields} (they hold data; remove each one alone to confirm).")
			.replace("{fields}", &kept.join(", "));
	}
	if !gone.is_empty() {
		d.history.push(Step::Removed(gone));
	}
	e.reload()
}

/// Remove the selected group boxes, keeping their questions in place.
fn ungroup(
	e: &mut Entry,
	d: &mut Designer,
	chosen: &[(usize, Placement)],
) -> Result<(), epi_data::DataError> {
	let groups: Vec<_> = chosen
		.iter()
		.copied()
		.filter(|(i, _)| e.form.fields[*i].def.kind == FieldType::Group)
		.collect();
	if groups.is_empty() {
		return Ok(());
	}
	let fresh = e.project.form(&e.form.name)?;
	for (i, _) in &groups {
		guard_question_undo(e, &fresh, &e.form.fields[*i])?;
	}
	remove_selected(e, d, &groups)?;
	if d.draft.field_id.is_some_and(|id| !e.form.fields.iter().any(|f| f.field_id == id)) {
		d.open(crate::design::Draft::new_field());
	}
	Ok(())
}

/// Insert > Group around the selection: a box with a title, listing them.
fn make_group(
	e: &mut Entry,
	d: &mut Designer,
	page: Rect,
	page_id: i64,
	chosen: &[(usize, Placement)],
) -> Result<(), epi_data::DataError> {
	let around = chosen
		.iter()
		.map(|(_, p)| p.rect())
		.reduce(|a, b| a.union(b))
		.expect("a selection");
	let mut def = FieldDef::new(&free_name(&e.form, &[], "Group"), "Group", FieldType::Group);
	def.choices = chosen.iter().map(|(i, _)| e.form.fields[*i].def.name.clone()).collect();
	def.control_font = Some(FontSpec::new("Noto Sans", "Regular", 8.5));
	let title = prompt_size(&def).y;
	let area = Rect::from_min_max(
		around.min - vec2(8.0, title + 4.0),
		around.max + vec2(8.0, 8.0),
	)
	.intersect(page);
	def.prompt_position = Some(fraction(page, area.min));
	(def.left, def.top) = fraction(page, area.min);
	(def.width, def.height) =
		((area.width() / page.width()) as f64, (area.height() / page.height()) as f64);
	let made = e.project.add_field(&e.form.name, page_id, &def)?;
	d.selected = vec![made.field_id];
	d.history.push(Step::Added(vec![made.clone()]));
	e.reload()?;
	if let Some(f) = e.form.field(&made.def.name) {
		d.open(crate::design::Draft::of(f.field_id, &f.def));
		d.panel = true;
		d.message = tr("Group made. Type its title (the question) and save.").into();
	}
	Ok(())
}

fn page_menu(response: &egui::Response, e: &mut Entry, d: &mut Designer, page_id: i64) {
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

/// A Format menu dialog that is open.
#[derive(Clone, Debug, PartialEq)]
pub enum Format {
	PageSetup,
	Grid,
	Background { draft: Background, all_pages: bool },
	Font { input: bool, font: FontSpec },
}

fn format_menu(ui: &mut Ui, e: &mut Entry, d: &mut Designer, page_id: i64) {
	let mut align = None;
	let current =
		e.form.pages
			.iter()
			.find(|p| p.page_id == page_id)
			.and_then(|p| p.background.clone());
	let several = d.selected.len() > 1;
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
			if ui.button(tr(label)).clicked() {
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

/// Families offered for fonts. Sieben draws every family with Noto Sans
/// (and Noto Sans Myanmar); the name is kept so Epi Info 7 shows its own.
const FAMILIES: &[&str] = &[
	"Noto Sans",
	"Segoe UI",
	"Arial",
	"Microsoft Sans Serif",
	"Tahoma",
	"Times New Roman",
	"Courier New",
];

/// Choose a font: family, Bold / Italic, size in points. True when changed.
pub(super) fn font_picker(ui: &mut Ui, id: &str, font: &mut FontSpec) -> bool {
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
fn size_spinner(ui: &mut Ui, size: &mut f64) -> bool {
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
fn format_dialog(ui: &Ui, e: &mut Entry, d: &mut Designer, page_id: i64) {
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
fn page_setup_ui(ui: &mut Ui, e: &mut Entry, d: &mut Designer) -> bool {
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

fn paper_combo(ui: &mut Ui, paper: &mut (i64, i64)) {
	let name = PAPERS.iter().find(|(_, s)| s == paper).map_or("Custom", |(name, _)| *name);
	egui::ComboBox::from_id_salt("paper").selected_text(tr(name)).show_ui(ui, |ui| {
		for &(label, dimensions) in PAPERS {
			ui.selectable_value(paper, dimensions, tr(label));
		}
	});
}

/// Format > Grid Settings (saved for this computer). True when closed.
fn grid_ui(ui: &mut Ui, d: &mut Designer) -> bool {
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
fn background_ui(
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

fn colour_row(ui: &mut Ui, draft: &mut Background) {
	let [a, r, g, b] = draft.color.unwrap_or(0xFFFF_FFFF).to_be_bytes();
	let mut c = Color32::from_rgba_unmultiplied(r, g, b, a);
	if ui.color_edit_button_srgba(&mut c).changed() {
		draft.color = Some(u32::from_be_bytes([255, c.r(), c.g(), c.b()]));
	}
	if ui.add_enabled(draft.color.is_some(), egui::Button::new(tr("Clear Color"))).clicked() {
		draft.color = None;
	}
}

fn image_row(ui: &mut Ui, draft: &mut Background) {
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
fn default_font_ui(ui: &mut Ui, input: bool, font: &mut FontSpec) -> bool {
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

/// A drag in progress on the canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
	/// The question (or a group's title, a label): the whole field moves.
	Whole,
	/// The box alone (or, with Shift, the question alone).
	Control,
	Prompt,
	/// A resize grip: (width, height).
	Resize(bool, bool),
}

/// What happened to fields this frame.
#[derive(Default)]
struct Gestures {
	/// (field, part, delta so far, released)
	drag: Option<(usize, Part, Vec2, bool)>,
	click: Option<(usize, bool)>,
	double: Option<usize>,
	action: Option<(usize, FieldAction)>,
	arrange: Option<Arrange>,
	tab: Option<usize>,
	group_hover: Option<i64>,
}

fn grips(rect: Rect) -> [(Pos2, bool, bool, egui::CursorIcon); 3] {
	[
		(rect.right_center(), true, false, egui::CursorIcon::ResizeHorizontal),
		(rect.center_bottom(), false, true, egui::CursorIcon::ResizeVertical),
		(rect.max, true, true, egui::CursorIcon::ResizeNwSe),
	]
}

/// Give each field its handles: question, box, grips (a group: its title
/// strip and grips), and gather what the pointer did.
fn interact(ui: &mut Ui, e: &Entry, d: &Designer, placed: &[(usize, Placement)], g: &mut Gestures) {
	let editing_tabs = d.tabs.next.is_some();
	let selected_group = has_selected_group(&e.form, &d.selected);
	let several = d.selected.len() > 1;
	// groups first: fields inside them are on top and win the pointer
	let mut order: Vec<&(usize, Placement)> = placed.iter().collect();
	order.sort_by_key(|(i, _)| e.form.fields[*i].def.kind != FieldType::Group);
	for &(i, at) in order {
		let field = &e.form.fields[i];
		if editing_tabs {
			continue;
		}
		let id = egui::Id::unique(("designer-field", field.page_id, field.field_id));
		let group = field.def.kind == FieldType::Group;
		let parts: Vec<(Rect, Part)> = match field.def.kind {
			FieldType::Group => vec![(
				group_handle(Rect::from_min_size(at.control, at.size), &field.def),
				Part::Whole,
			)],
			_ if at.single || field.def.prompt.is_empty() => {
				vec![(Rect::from_min_size(at.control, at.size), Part::Whole)]
			}
			_ => vec![
				(Rect::from_min_size(at.control, at.size), Part::Control),
				(Rect::from_min_size(at.prompt, at.label), Part::Whole),
			],
		};
		for (rect, part) in parts {
			let r = ui
				.interact(
					rect,
					id.with(format!("{part:?}")),
					Sense::click_and_drag(),
				)
				.on_hover_cursor(if group {
					egui::CursorIcon::Move
				} else {
					egui::CursorIcon::Grab
				})
				.on_hover_text(&field.def.name);
			let selected = d.selected.contains(&field.field_id);
			if group && r.hovered() {
				g.group_hover = Some(field.field_id);
			}
			let (action, arranged) = field_menu(
				&r,
				several && selected,
				group || (selected && several && selected_group),
			);
			if r.secondary_clicked() && !selected {
				g.click = Some((i, false));
			}
			if let Some(a) = action {
				g.action = Some((i, a));
			}
			if arranged.is_some() {
				g.arrange = arranged;
			}
			if r.double_clicked() {
				g.double = Some(i);
			} else if r.clicked() {
				g.click = Some((
					i,
					ui.input(|x| x.modifiers.command || x.modifiers.ctrl),
				));
			}
			let shift = ui.input(|x| x.modifiers.shift);
			let part = match part {
				Part::Whole
					if shift && !at.single && !field.def.prompt.is_empty() =>
				{
					Part::Prompt
				}
				p => p,
			};
			if let Some(drag) = drag_of(ui, &r, i, part) {
				g.drag = Some(drag);
			}
		}
		let rect = Rect::from_min_size(at.control, at.size);
		// grips: on a selected field, or a field under the pointer (a group
		// only when selected: the pointer is inside it all the time)
		// grips on a selected field only, as Epi Info 7 shows them
		if !d.selected.contains(&field.field_id) {
			continue;
		}
		for (pos, w, h, cursor) in grips(rect) {
			let grip = Rect::from_center_size(pos, Vec2::splat(9.0));
			let r = ui
				.interact(grip, id.with(("resize", w, h)), Sense::drag())
				.on_hover_cursor(cursor);
			ui.painter().rect(
				grip.shrink(2.0),
				0.0,
				GRIP_FILL,
				egui::Stroke::new(1.0, ACTIVE),
				egui::StrokeKind::Inside,
			);
			if let Some(drag) = drag_of(ui, &r, i, Part::Resize(w, h)) {
				g.drag = Some(drag);
			}
		}
	}
}

/// The rectangles that move with a drag of `part`.
fn moving_rects(e: &Entry, i: usize, at: Placement, part: Part) -> Vec<Rect> {
	let control = Rect::from_min_size(at.control, at.size);
	let prompt = Rect::from_min_size(at.prompt, at.label);
	let has_prompt = !at.single && !e.form.fields[i].def.prompt.is_empty();
	match part {
		Part::Prompt => vec![prompt],
		Part::Control => vec![control],
		Part::Whole if has_prompt => vec![control, prompt],
		Part::Whole => vec![control],
		Part::Resize(..) => Vec::new(),
	}
}

/// What the guides show: alignment lines between fields that line up, and
/// equal-spacing marks in gaps of the same size.
#[derive(Default)]
struct Guides {
	lines: Vec<[Pos2; 2]>,
	page_lines: Vec<[Pos2; 2]>,
	gaps: Vec<[Pos2; 2]>,
}

/// One axis of a rectangle: (start, end) along x when `across`, else y.
fn span(r: &Rect, across: bool) -> (f32, f32) {
	if across {
		(r.left(), r.right())
	} else {
		(r.top(), r.bottom())
	}
}

/// Equal spacing, as draw.io's guides: among fields in the same row (or
/// column) as `b`, the start for `b` that makes its gap to a neighbour equal
/// to the next gap along (or centres it between two neighbours), if one is
/// within `tol`; and the gap marks for where `b` is now.
fn equal_gap(others: &[Rect], b: Rect, across: bool, tol: f32) -> (Option<f32>, Vec<[Pos2; 2]>) {
	let (lo, hi) = span(&b, across);
	let len = hi - lo;
	let cross = |r: &Rect| span(r, !across);
	let (c0, c1) = cross(&b);
	let row: Vec<(f32, f32)> = others
		.iter()
		.filter(|r| cross(r).0 <= c1 && cross(r).1 >= c0)
		.map(|r| span(r, across))
		.collect();
	let mut before: Vec<_> = row.iter().copied().filter(|r| r.1 <= lo - 4.0).collect();
	before.sort_by(|x, y| y.1.total_cmp(&x.1));
	let mut after: Vec<_> = row.iter().copied().filter(|r| r.0 >= hi + 4.0).collect();
	after.sort_by(|x, y| x.0.total_cmp(&y.0));
	// (start for b, the gaps that would be equal)
	let mut options: Vec<(f32, Vec<(f32, f32)>)> = Vec::new();
	if let (Some(l), Some(r)) = (before.first(), after.first()) {
		let start = (l.1 + r.0 - len) / 2.0;
		options.push((start, vec![(l.1, start), (start + len, r.0)]));
	}
	if let [l1, l2, ..] = before[..] {
		let gap = l1.0 - l2.1;
		if gap > 0.0 {
			options.push((l1.1 + gap, vec![(l2.1, l1.0), (l1.1, l1.1 + gap)]));
		}
	}
	if let [r1, r2, ..] = after[..] {
		let gap = r2.0 - r1.1;
		if gap > 0.0 {
			let start = r1.0 - gap - len;
			options.push((start, vec![(start + len, r1.0), (r1.1, r2.0)]));
		}
	}
	let Some((start, gaps)) = options
		.into_iter()
		.filter(|(start, _)| (start - lo).abs() <= tol)
		.min_by(|x, y| (x.0 - lo).abs().total_cmp(&(y.0 - lo).abs()))
	else {
		return (None, Vec::new());
	};
	let mid = (c0 + c1) / 2.0;
	let at = |v: f32| if across { pos2(v, mid) } else { pos2(mid, v) };
	(Some(start - lo), gaps.into_iter().map(|(x, y)| [at(x), at(y)]).collect())
}

/// The nearest alignment within `tol` along one axis, as draw.io: edges
/// meet edges and centres meet centres; on a tie the nearer field wins.
fn align_shift(mine: &[Rect], others: &[Rect], across: bool, tol: f32) -> Option<f32> {
	let mut best: Option<(f32, f32)> = None;
	for m in mine {
		let (m0, m1) = span(m, across);
		for o in others {
			let (o0, o1) = span(o, across);
			let far = (o.center() - m.center()).length_sq();
			let pairs = [
				(m0, o0),
				(m0, o1),
				(m1, o0),
				(m1, o1),
				((m0 + m1) / 2.0, (o0 + o1) / 2.0),
			];
			for (a, b) in pairs {
				let d = b - a;
				let better = match best {
					None => true,
					Some((bd, bfar)) => {
						d.abs() < bd.abs()
							|| (d.abs() == bd.abs() && far < bfar)
					}
				};
				if d.abs() <= tol && better {
					best = Some((d, far));
				}
			}
		}
	}
	best.map(|(d, _)| d)
}

/// The nearest page alignment, centre first; returns the shift and page coordinate.
fn page_alignment(mine: &[Rect], page: Rect, across: bool, tol: f32) -> Option<(f32, f32)> {
	let (p0, p1) = span(&page, across);
	let centre = (p0 + p1) / 2.0;
	let mut best: Option<(f32, f32, f32)> = None;
	for m in mine {
		let (m0, m1) = span(m, across);
		let mid = (m0 + m1) / 2.0;
		let far = (page.center() - m.center()).length_sq();
		let pairs = [(mid, centre), (m0, p0), (m0, p1), (m1, p0), (m1, p1)];
		for (a, b) in pairs {
			let d = b - a;
			let better = match best {
				None => true,
				Some((bd, _, bfar)) => {
					d.abs() < bd.abs() || (d.abs() == bd.abs() && far < bfar)
				}
			};
			if d.abs() <= tol && better {
				best = Some((d, b, far));
			}
		}
	}
	best.map(|(d, at, _)| (d, at))
}

/// Page matches win a tie with field matches.
fn prefer_page(field: Option<f32>, page: Option<(f32, f32)>) -> (Option<f32>, Option<f32>) {
	match (field, page) {
		(Some(f), Some((p, at))) if p.abs() <= f.abs() => (Some(p), Some(at)),
		(Some(f), Some(_)) => (Some(f), None),
		(None, Some((p, at))) => (Some(p), Some(at)),
		(field, None) => (field, None),
	}
}

fn page_line(page: Rect, at: f32, across: bool) -> [Pos2; 2] {
	if across {
		[pos2(at, page.top()), pos2(at, page.bottom())]
	} else {
		[pos2(page.left(), at), pos2(page.right(), at)]
	}
}

/// The nearest new position for a resizing field's moving right or bottom edge.
fn resize_shift(m: &Rect, others: &[Rect], across: bool, tol: f32) -> Option<f32> {
	let edge = if across { m.right() } else { m.bottom() };
	let mut best: Option<(f32, f32)> = None;
	for o in others {
		let (o0, o1) = span(o, across);
		let far = (o.center() - m.center()).length_sq();
		for other in [o0, o1] {
			let d = other - edge;
			let better = match best {
				None => true,
				Some((bd, bfar)) => {
					d.abs() < bd.abs() || (d.abs() == bd.abs() && far < bfar)
				}
			};
			if d.abs() <= tol && better {
				best = Some((d, far));
			}
		}
	}
	best.map(|(d, _)| d)
}

/// Resize guides: only the moving edge may snap, to either edge of another field.
fn resize_guides(
	at: Placement,
	others: &[Rect],
	page: Rect,
	w: bool,
	h: bool,
	delta: &mut Vec2,
	tol: f32,
) -> Guides {
	let resized = |d: Vec2| {
		let grow = vec2(if w { d.x } else { 0.0 }, if h { d.y } else { 0.0 });
		Rect::from_min_size(at.control, at.size + grow)
	};
	let mut guides = Guides::default();
	for across in [true, false] {
		if (across && !w) || (!across && !h) {
			continue;
		}
		let m = resized(*delta);
		let edge = if across { m.right() } else { m.bottom() };
		let page_match = resize_shift(&m, std::slice::from_ref(&page), across, tol)
			.map(|d| (d, edge + d));
		let (shift, on_page) =
			prefer_page(resize_shift(&m, others, across, tol), page_match);
		if let Some(s) = shift {
			if across {
				delta.x += s;
			} else {
				delta.y += s;
			}
		}
		if let Some(at) = on_page {
			guides.page_lines.push(page_line(page, at, across));
		}
	}
	let m = resized(*delta);
	for across in [true, false] {
		if (across && !w) || (!across && !h) {
			continue;
		}
		for o in others {
			// A zero-width/height rectangle makes line_between consider only
			// the moving edge, not an unrelated alignment at the fixed edge.
			let mut edge = m;
			if across {
				edge.min.x = m.right();
				edge.max.x = m.right();
			} else {
				edge.min.y = m.bottom();
				edge.max.y = m.bottom();
			}
			guides.lines.extend(line_between(&edge, o, across));
		}
	}
	guides
}

/// The guide line between `m` and `o` when an edge meets an edge (or a
/// centre a centre) along x (`across`) or y.
fn line_between(m: &Rect, o: &Rect, across: bool) -> Option<[Pos2; 2]> {
	let points = |r: &Rect| {
		let (a, b) = span(r, across);
		[a, b, (a + b) / 2.0]
	};
	let (mine, theirs) = (points(m), points(o));
	let (k, _) = (0..3)
		.flat_map(|k| (0..3).map(move |l| (k, l)))
		.filter(|&(k, l)| (k == 2) == (l == 2))
		.find(|&(k, l)| (mine[k] - theirs[l]).abs() < 0.5)?;
	let v = mine[k];
	let (c0, c1) = span(&m.union(*o), !across);
	// a little past both fields, as draw.io draws them
	let (c0, c1) = (c0 - 8.0, c1 + 8.0);
	Some(if across { [pos2(v, c0), pos2(v, c1)] } else { [pos2(c0, v), pos2(c1, v)] })
}

/// Guides while dragging, after draw.io's: equal spacing first, then edges
/// and centres; the snap reach is half a grid step at this zoom (2 px at
/// least), and nothing snaps with Snap off. Returns what to draw.
fn smart_guides(
	e: &Entry,
	placed: &[(usize, Placement)],
	page: Rect,
	drag: &mut (usize, Part, Vec2, bool),
	z: f32,
	snap: Option<f32>,
) -> Guides {
	let (i, part, delta, _) = drag;
	let Some(&(_, at)) = placed.iter().find(|(j, _)| *j == *i) else {
		return Guides::default();
	};
	let tol = snap.map_or(0.0, |grid| (grid / 2.0 * z).max(2.0));
	let others: Vec<Rect> = placed
		.iter()
		.filter(|(j, _)| *j != *i)
		.flat_map(|&(j, a)| moving_rects(e, j, a, Part::Whole))
		.collect();
	if let Part::Resize(w, h) = *part {
		return resize_guides(at, &others, page, w, h, delta, tol);
	}
	let mine = moving_rects(e, *i, at, *part);
	if mine.is_empty() {
		return Guides::default();
	}
	let whole: Vec<Rect> =
		placed.iter().filter(|(j, _)| *j != *i).map(|(_, a)| a.rect()).collect();
	let all = |d: Vec2| mine.iter().fold(Rect::NOTHING, |u, r| u.union(*r)).translate(d);
	let moved = |d: Vec2| mine.iter().map(|r| r.translate(d)).collect::<Vec<_>>();
	let mut guides = Guides::default();
	for across in [true, false] {
		let (shift, on_page) =
			if let Some(gap) = equal_gap(&whole, all(*delta), across, tol).0 {
				(Some(gap), None)
			} else {
				prefer_page(
					align_shift(&moved(*delta), &others, across, tol),
					page_alignment(&moved(*delta), page, across, tol),
				)
			};
		if let Some(s) = shift {
			if across {
				delta.x += s
			} else {
				delta.y += s
			}
		}
		if let Some(at) = on_page {
			guides.page_lines.push(page_line(page, at, across));
		}
	}
	for across in [true, false] {
		guides.gaps.extend(equal_gap(&whole, all(*delta), across, 0.5).1);
	}
	for m in moved(*delta) {
		for o in &others {
			guides.lines.extend([true, false]
				.into_iter()
				.filter_map(|x| line_between(&m, o, x)));
		}
	}
	guides
}

/// draw.io's helpers: the guide lines, a dashed outline round what is being
/// dragged, and a dark note by the pointer with X and Y (W and H while
/// resizing) in page pixels.
fn paint_guides(
	ui: &Ui,
	e: &Entry,
	page: Rect,
	placed: &[(usize, Placement)],
	guides: &Guides,
	(i, part, delta, _): (usize, Part, Vec2, bool),
	z: f32,
) {
	let painter = ui.painter_at(page);
	let stroke = egui::Stroke::new(1.0, GUIDE);
	for &line in &guides.lines {
		painter.line_segment(line, stroke);
	}
	for &line in &guides.page_lines {
		painter.line_segment(line, egui::Stroke::new(1.0, PAGE_GUIDE));
	}
	// equal gaps: |—| marks, as draw.io draws them
	for &[a, b] in &guides.gaps {
		let tick = if (a.y - b.y).abs() < 0.5 { vec2(0.0, 4.0) } else { vec2(4.0, 0.0) };
		painter.line_segment([a, b], stroke);
		painter.line_segment([a - tick, a + tick], stroke);
		painter.line_segment([b - tick, b + tick], stroke);
	}
	let Some(&(_, at)) = placed.iter().find(|(j, _)| *j == i) else { return };
	let control = Rect::from_min_size(at.control, at.size);
	let (outline, values) = match part {
		Part::Resize(w, h) => {
			let grow =
				vec2(if w { delta.x } else { 0.0 }, if h { delta.y } else { 0.0 });
			let r = Rect::from_min_size(control.min, control.size() + grow);
			(r, [("W", r.width() / z), ("H", r.height() / z)])
		}
		_ => {
			let rects = moving_rects(e, i, at, part);
			let r = rects
				.iter()
				.fold(Rect::NOTHING, |u, r| u.union(*r))
				.translate(delta);
			let p = (r.min - page.min) / z;
			(r, [("X", p.x), ("Y", p.y)])
		}
	};
	let dashed = egui::Shape::dashed_line(
		&[
			outline.left_top(),
			outline.right_top(),
			outline.right_bottom(),
			outline.left_bottom(),
			outline.left_top(),
		],
		egui::Stroke::new(1.0, ACTIVE),
		3.0,
		3.0,
	);
	painter.extend(dashed);
	// the note: dim letters, bright numbers, on a dark rounded pill
	let mut job = egui::text::LayoutJob::default();
	let font = egui::FontId::proportional(12.0);
	for (n, (letter, value)) in values.into_iter().enumerate() {
		let gap = if n == 0 { "" } else { "   " };
		job.append(
			&format!("{gap}{letter} "),
			0.0,
			egui::TextFormat::simple(font.clone(), Color32::from_gray(170)),
		);
		job.append(
			&format!("{value:.0}"),
			0.0,
			egui::TextFormat::simple(font.clone(), Color32::WHITE),
		);
	}
	let galley = ui.painter().layout_job(job);
	let pointer = ui.input(|x| x.pointer.latest_pos()).unwrap_or(outline.right_center());
	let pill = Rect::from_min_size(pointer + vec2(14.0, 10.0), galley.size() + vec2(16.0, 8.0));
	ui.painter().rect_filled(pill, 6.0, Color32::from_rgba_unmultiplied(40, 42, 48, 235));
	ui.painter().galley(pill.min + vec2(8.0, 4.0), galley, Color32::WHITE);
}

/// A drag on one handle: how far so far, and whether it was let go. egui
/// forgets the distance on the frame the button is released, so the last
/// one is kept.
fn drag_of(ui: &Ui, r: &egui::Response, i: usize, part: Part) -> Option<(usize, Part, Vec2, bool)> {
	if r.drag_stopped() {
		let delta = ui.data_mut(|m| m.remove_temp::<Vec2>(r.id)).or(r.total_drag_delta())?;
		return Some((i, part, delta, true));
	}
	if r.dragged() {
		let delta = r.total_drag_delta()?;
		ui.data_mut(|m| m.insert_temp(r.id, delta));
		return Some((i, part, delta, false));
	}
	None
}

/// Where fields stand while a drag is under way (or when it ends).
fn dragged_places(
	e: &Entry,
	d: &Designer,
	page: Rect,
	placed: &[(usize, Placement)],
	(i, part, delta, _): (usize, Part, Vec2, bool),
) -> Vec<(usize, Placement)> {
	let Some(&(_, at)) = placed.iter().find(|(k, _)| *k == i) else { return Vec::new() };
	let snap = Snap::of(d);
	let id = e.form.fields[i].field_id;
	match part {
		Part::Resize(w, h) => {
			let mut size = at.size;
			if w {
				size.x = (at.size.x + delta.x)
					.clamp(8.0, page.right() - at.control.x);
			}
			if h {
				size.y = (at.size.y + delta.y)
					.clamp(8.0, page.bottom() - at.control.y);
			}
			if snap.on && snap.field {
				let far = snap.point(page, at.control + size);
				size = (far - at.control).max(Vec2::splat(8.0));
			}
			vec![(i, Placement { size, ..at })]
		}
		Part::Control | Part::Prompt
			if d.selected.len() <= 1 || !d.selected.contains(&id) =>
		{
			let fixed = if part == Part::Prompt {
				Rect::from_min_size(at.control, at.size)
			} else {
				Rect::from_min_size(at.prompt, at.label)
			};
			let (origin, size) = if part == Part::Prompt {
				(at.prompt, at.label)
			} else {
				(at.control, at.size)
			};
			let mut target = origin + delta;
			if snap.on
				&& ((part == Part::Prompt && snap.prompt)
					|| (part == Part::Control && snap.field))
			{
				target = snap.point(page, target);
			}
			let pos = keep_near(page, target, size, fixed);
			let mut next = at;
			if part == Part::Prompt {
				next.prompt = pos;
			} else {
				next.control = pos;
			}
			vec![(i, next)]
		}
		_ => {
			let start: Vec<i64> = if d.selected.contains(&id) {
				d.selected.clone()
			} else {
				vec![id]
			};
			let ids = with_members(&e.form, &start);
			let set: Vec<(usize, Placement)> = placed
				.iter()
				.filter(|(k, _)| ids.contains(&e.form.fields[*k].field_id))
				.copied()
				.collect();
			let places: Vec<Placement> = set.iter().map(|(_, p)| *p).collect();
			let by = snapped(page, &places, at, delta, snap);
			set.into_iter().map(|(k, p)| (k, p.moved(by))).collect()
		}
	}
}

/// The next fixed zoom step from the current scale. At either end, keep
/// the current zoom setting.
fn zoom_step(current: Zoom, now: f32, up: bool) -> Zoom {
	let steps = ZOOMS.iter().filter_map(|&(_, mode)| match mode {
		Zoom::Fixed(scale) => Some(scale),
		_ => None,
	});
	let next = if up {
		steps.filter(|v| *v > now + 0.01).reduce(f32::min)
	} else {
		steps.filter(|v| *v < now - 0.01).reduce(f32::max)
	};
	next.map_or(current, Zoom::Fixed)
}

/// Ctrl + mouse wheel and Ctrl + / - / 0 zoom the page, as in a web browser.
/// The keys are taken before egui's own whole-window zoom sees them.
fn zoom_input(ui: &Ui, d: &mut Designer, paper: Vec2) {
	let ctx = ui.ctx();
	let mut up = None;
	if !ctx.egui_wants_keyboard_input() {
		ctx.input_mut(|i| {
			let cmd = egui::Modifiers::COMMAND;
			if i.consume_key(cmd, egui::Key::Num0) {
				d.zoom = Zoom::Fixed(1.0);
			}
			if i.consume_key(cmd, egui::Key::Plus)
				|| i.consume_key(cmd, egui::Key::Equals)
			{
				up = Some(true);
			}
			if i.consume_key(cmd, egui::Key::Minus) {
				up = Some(false);
			}
		});
	}
	if ui.rect_contains_pointer(ui.max_rect()) {
		// a wheel notch is one step; a touchpad's small steps add up first
		let id = egui::Id::unique("designer-zoom-wheel");
		let delta = ctx.input(|i| i.zoom_delta()).ln();
		let sum = ctx.data_mut(|m| {
			let sum = m.get_temp_mut_or(id, 0.0_f32);
			*sum += delta;
			std::mem::take(sum)
		});
		if sum.abs() >= 0.1 {
			up = Some(sum > 0.0);
		} else {
			ctx.data_mut(|m| m.insert_temp(id, sum));
		}
	}
	if let Some(up) = up {
		d.zoom = zoom_step(d.zoom, d.zoom.scale(paper, ui.available_size()), up);
	}
}

/// Alt suspends guides, except that Alt+Shift keeps them as draw.io does.
fn guides_enabled(m: egui::Modifiers) -> bool {
	!m.alt || m.shift
}

pub(super) fn designer(ui: &mut Ui, e: &mut Entry, d: &mut Designer) {
	let Some(page_id) = e.form.pages.get(d.page).map(|p| p.page_id) else { return };
	if d.tabs.page != Some(page_id) {
		if d.tabs.page.is_some() {
			d.selected.clear(); // another page: its own selection
		}
		d.tabs = Tabs { page: Some(page_id), ..Default::default() };
	}
	// a row that is too wide must not push the page over Properties
	let region = ui.available_rect_before_wrap();
	toolbar(ui, e, d, page_id);
	format_dialog(ui, e, d, page_id);
	tab_hint(ui, d);
	if !d.message.is_empty() {
		ui.label(&d.message);
	}
	let mut region = region.intersect(ui.available_rect_before_wrap());
	region.min.y = ui.cursor().top();
	let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(region));
	let paper = page_size(&e.form);
	zoom_input(ui, d, paper);
	let z = d.zoom.scale(paper, ui.available_size());
	let _z = set_zoom(z);
	// each page keeps its own place, so a new form starts at its top
	egui::ScrollArea::both().id_salt(("design-page", page_id)).show(ui, |ui| {
		let (page, response) = ui.allocate_exact_size(
			(page_size(&e.form) * z).round(),
			Sense::click_and_drag(),
		);
		ui.ctx().data_mut(|m| {
			m.insert_temp(egui::Id::unique("canvas-clipboard-focus"), response.id)
		});
		let background =
			e.form.pages
				.iter()
				.find(|p| p.page_id == page_id)
				.and_then(|p| p.background.as_ref());
		paint_background(ui, page, background);
		if d.grid.show {
			grid_dots(ui, page, d.grid.size * z);
		}
		let placed = page_fields(&e.form, page_id, page);
		d.selected
			.retain(|id| placed.iter().any(|(i, _)| e.form.fields[*i].field_id == *id));
		let reveal = d.reveal_field.take();
		if let Some((_, at)) =
			placed.iter().find(|(i, _)| Some(e.form.fields[*i].field_id) == reveal)
		{
			ui.scroll_to_rect(at.rect(), None);
		}
		let mut g = Gestures::default();
		interact(ui, e, d, &placed, &mut g);
		// Alt held: no guides; Alt+Shift keeps them, as draw.io does
		let free = ui.input(|x| !guides_enabled(x.modifiers));
		let reach = d.snap.then_some(d.grid.size);
		let guides =
			g.drag.as_mut()
				.filter(|_| !free)
				.map(|drag| smart_guides(e, &placed, page, drag, z, reach));
		g.tab = paint_page(ui, e, d, page, &placed, g.drag);
		if let Some(id) = g.group_hover.filter(|_| g.drag.is_none()) {
			paint_group_move(ui, &e.form, d, &placed, id);
		}
		if let (Some(guides), Some(drag)) = (&guides, g.drag) {
			paint_guides(ui, e, page, &placed, guides, drag, z);
		}
		ghost(ui, d, page, page_id, z);
		quick_card(ui, e, d, page, page_id, z);
		band_select(ui, e, d, &response, &placed);
		page_click(ui, e, d, &response, page, page_id);
		page_menu(&response, e, d, page_id);
		if (response.clicked()
			|| response.drag_stopped()
			|| g.click.is_some() || g.drag.is_some_and(|(_, _, _, done)| done))
			&& !egui::Popup::is_any_open(ui.ctx())
			&& !response.has_focus()
		{
			response.request_focus();
			d.history.nudging = false;
		}
		handle_gestures(e, d, page, page_id, &placed, g);
		clipboard_input(ui, e, d, &response, page_id);
		nudge_input(ui, e, d, &response, page_id);
	});
}

/// Keep native text clipboard behavior while giving the canvas the raw keys.
pub(super) fn route_text_clipboard(ctx: &egui::Context, input: &mut egui::RawInput) {
	let canvas_id =
		ctx.data(|m| m.get_temp::<egui::Id>(egui::Id::unique("canvas-clipboard-focus")));
	let canvas_focused = canvas_id.is_some_and(|id| ctx.memory(|m| m.has_focus(id)))
		&& !egui::Popup::is_any_open(ctx);
	input.events.retain_mut(|event| {
		let egui::Event::Key { key, modifiers, pressed: true, .. } = event else {
			return true;
		};
		if canvas_focused {
			return true;
		}
		let key = match *key {
			egui::Key::C if modifiers.command_only() => egui::Key::Copy,
			egui::Key::X if modifiers.command_only() => egui::Key::Cut,
			egui::Key::V if modifiers.command_only() => egui::Key::Paste,
			egui::Key::Insert if cfg!(windows) && modifiers.ctrl => egui::Key::Copy,
			egui::Key::Delete if cfg!(windows) && modifiers.shift => egui::Key::Cut,
			egui::Key::Insert if cfg!(windows) && modifiers.shift => egui::Key::Paste,
			key => key,
		};
		*event = match key {
			egui::Key::Copy => egui::Event::Copy,
			egui::Key::Cut => egui::Event::Cut,
			egui::Key::Paste => {
				ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
				return false;
			}
			_ => return true,
		};
		true
	});
}

fn clipboard_input(ui: &Ui, e: &mut Entry, d: &mut Designer, r: &egui::Response, page_id: i64) {
	// the selected question answers Ctrl/Cmd+D also when no widget has the
	// keyboard (after a toolbar button), but never while text is typed
	let elsewhere = ui.memory(|m| m.focused()).is_some_and(|id| id != r.id);
	if elsewhere
		|| d.tabs.next.is_some()
		|| d.format.is_some()
		|| egui::Popup::is_any_open(ui.ctx())
	{
		return;
	}
	let mut keys = Vec::new();
	// Held keys repeat, and one copy is enough. But a key-up can get lost (a
	// "d" typed just before), and then the first press looks like a repeat:
	// only a repeat after a copy made with this Ctrl/Cmd is left out.
	let held_id = r.id.with("copy-key-held");
	let mut held = ui.data(|m| m.get_temp::<bool>(held_id)).unwrap_or(false);
	ui.input_mut(|input| {
		held &= input.modifiers.command || input.modifiers.ctrl;
		input.events.retain(|event| {
			let egui::Event::Key { key, modifiers, pressed: true, repeat, .. } = event
			else {
				return true;
			};
			if !(modifiers.command || modifiers.ctrl)
				|| modifiers.shift || modifiers.alt
			{
				return true;
			}
			if !matches!(key, egui::Key::C | egui::Key::V | egui::Key::D) {
				return true;
			}
			if !repeat || !held {
				keys.push(*key);
				held = true;
			}
			false
		})
	});
	ui.data_mut(|m| m.insert_temp(held_id, held));
	for key in keys {
		let result = match key {
			egui::Key::C => {
				let defs = keyboard_fields(&e.form, d, page_id);
				if !defs.is_empty() {
					d.clipboard = defs;
					d.message = tr(COPY_STATUS).into();
				}
				Ok(())
			}
			egui::Key::V => {
				let pos = ui
					.input(|i| i.pointer.hover_pos())
					.filter(|_| ui.rect_contains_pointer(r.rect))
					.map(|p| (p - r.rect.min).to_pos2());
				paste_fields(e, d, page_id, pos, None)
			}
			egui::Key::D => duplicate(e, d, page_id),
			_ => unreachable!("clipboard key"),
		};
		if let Err(err) = result {
			d.message = err.to_string();
		}
	}
}

fn keyboard_fields(form: &Form, d: &Designer, page_id: i64) -> Vec<FieldDef> {
	let ids = with_members(form, &d.selected);
	form.fields
		.iter()
		.filter(|f| f.page_id == page_id && ids.contains(&f.field_id))
		.map(|f| f.def.clone())
		.collect()
}

pub(super) fn duplicate(e: &mut Entry, d: &mut Designer, page_id: i64) -> Result<(), epi_data::DataError> {
	let defs = keyboard_fields(&e.form, d, page_id);
	paste_fields(e, d, page_id, None, Some(&defs))
}

fn nudge_input(ui: &Ui, e: &mut Entry, d: &mut Designer, response: &egui::Response, page_id: i64) {
	if !response.has_focus()
		|| d.selected.is_empty()
		|| d.tabs.next.is_some()
		|| d.format.is_some()
		|| egui::Popup::is_any_open(ui.ctx())
	{
		d.history.nudging = false;
		return;
	}
	ui.memory_mut(|m| {
		m.set_focus_lock_filter(
			response.id,
			egui::EventFilter {
				horizontal_arrows: true,
				vertical_arrows: true,
				..Default::default()
			},
		)
	});
	let grid = d.grid.size.max(2.0);
	let mut moves = Vec::new();
	ui.input_mut(|input| {
		input.events.retain(|event| {
			let egui::Event::Key { key, pressed: true, modifiers, repeat, .. } = event
			else {
				return true;
			};
			if modifiers.ctrl || modifiers.command || modifiers.alt {
				return true;
			}
			let direction = match key {
				egui::Key::ArrowLeft => -Vec2::X,
				egui::Key::ArrowRight => Vec2::X,
				egui::Key::ArrowUp => -Vec2::Y,
				egui::Key::ArrowDown => Vec2::Y,
				_ => return true,
			};
			moves.push((direction * if modifiers.shift { grid } else { 1.0 }, *repeat));
			false
		})
	});
	if !moves.is_empty() {
		// A key on the first focused frame may already have requested egui focus movement.
		ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
	}
	for (delta, repeat) in moves {
		d.history.nudging &= repeat;
		match nudge(e, d, page_id, delta) {
			Ok(pairs) => d.history.record_nudge(pairs),
			Err(err) => {
				d.history.nudging = false;
				d.message = err.to_string();
				break;
			}
		}
	}
}

fn nudge(
	e: &mut Entry,
	d: &Designer,
	page_id: i64,
	delta: Vec2,
) -> Result<Vec<(StoredField, StoredField)>, epi_data::DataError> {
	let _z = unzoomed();
	let page = Rect::from_min_size(Pos2::ZERO, page_size(&e.form));
	let ids = with_members(&e.form, &d.selected);
	let mut fields = page_fields(&e.form, page_id, page);
	fields.retain(|(i, _)| ids.contains(&e.form.fields[*i].field_id));
	let places: Vec<_> = fields.iter().map(|(_, at)| *at).collect();
	let Some(bounds) = places.iter().map(Placement::rect).reduce(|a, b| a.union(b)) else {
		return Ok(Vec::new());
	};
	let by = snapped(
		page.union(bounds),
		&places,
		places[0],
		delta,
		Snap { on: false, ..Snap::of(d) },
	);
	if by == Vec2::ZERO {
		return Ok(Vec::new());
	}
	for (_, at) in &mut fields {
		*at = at.moved(by);
	}
	save_layout(e, page, page_id, &fields)
}

/// Where a quick-added question will go: its words (as typed in Properties)
/// and an outlined box, drawn at the right-clicked spot until it is added.
fn ghost(ui: &Ui, d: &Designer, page: Rect, page_id: i64, z: f32) {
	let Some((_, at)) = d.new_position.filter(|(id, _)| *id == page_id && (d.panel || d.quick))
	else {
		return;
	};
	if d.draft.field_id.is_some() {
		return;
	}
	let accent = ui.visuals().hyperlink_color;
	let painter = ui.painter_at(page);
	let words = if d.draft.prompt.trim().is_empty() {
		tr("New question")
	} else {
		d.draft.prompt.trim()
	};
	let font = egui::FontId::proportional(13.0 * z);
	let start = page.min + at.to_vec2() * z;
	let text = painter.text(start, egui::Align2::LEFT_TOP, words, font, accent);
	let input = Rect::from_min_size(
		pos2(text.right() + 12.0 * z, start.y - 2.0 * z),
		vec2(160.0 * z, 22.0 * z),
	);
	let dashed = egui::Shape::dashed_line(
		&[
			input.left_top(),
			input.right_top(),
			input.right_bottom(),
			input.left_bottom(),
			input.left_top(),
		],
		egui::Stroke::new(1.5, accent),
		6.0,
		4.0,
	);
	painter.extend(dashed);
}

/// The quick-add card under a right-clicked spot: type, question, name and
/// Required. Enter adds the field there and the card moves one row down for
/// the next question; More… opens every property; Esc or ✕ closes it.
fn quick_card(ui: &mut Ui, e: &mut Entry, d: &mut Designer, page: Rect, page_id: i64, z: f32) {
	if !d.quick || d.panel || d.draft.field_id.is_some() {
		return;
	}
	let Some((_, at)) = d.new_position.filter(|(id, _)| *id == page_id) else {
		d.quick = false;
		return;
	};
	let anchor = page.min + at.to_vec2() * z + vec2(0.0, 28.0 * z);
	let (mut add, mut more, mut close) = (false, false, false);
	egui::Area::new(egui::Id::unique("quick-add"))
		.order(egui::Order::Middle)
		.fixed_pos(anchor)
		.constrain(true)
		.show(ui.ctx(), |ui| {
			egui::Frame::popup(ui.style()).show(ui, |ui| {
				ui.set_width(300.0);
				ui.horizontal(|ui| {
					ui.strong(tr("New field"));
					crate::design::type_button(ui, &mut d.draft.kind);
					ui.with_layout(
						egui::Layout::right_to_left(egui::Align::Center),
						|ui| {
							close = ui
								.small_button("✕")
								.on_hover_text(tr("Close (Esc)"))
								.clicked();
						},
					);
				});
				let q = ui.add(egui::TextEdit::singleline(&mut d.draft.prompt)
					.hint_text(tr("Question (Enter adds it)"))
					.desired_width(f32::INFINITY));
				if std::mem::take(&mut d.draft.focus) {
					q.request_focus();
				}
				if q.changed() && d.draft.name_auto {
					let taken: Vec<String> =
						e.form.fields
							.iter()
							.map(|f| f.def.name.clone())
							.collect();
					d.draft.name = crate::design::name_from_question(
						&d.draft.prompt,
						&taken,
					);
				}
				add = q.lost_focus()
					&& ui.input(|i| i.key_pressed(egui::Key::Enter));
				ui.horizontal(|ui| {
					ui.label(tr("Name"));
					let n = ui.add(egui::TextEdit::singleline(
						&mut d.draft.name,
					)
					.hint_text(tr("from the question"))
					.desired_width(130.0));
					if n.changed() {
						d.draft.name_auto = d.draft.name.trim().is_empty();
					}
					if d.draft.kind.has_data() {
						ui.checkbox(&mut d.draft.required, tr("Required"));
					}
				});
				ui.horizontal(|ui| {
					add |= ui.button(tr("Add")).clicked();
					more = ui
						.button(tr("More…"))
						.on_hover_text(tr(
							"Every property: lists, rules, fonts",
						))
						.clicked();
				});
				if !d.message.is_empty() {
					ui.label(egui::RichText::new(&d.message).small().weak());
				}
			});
		});
	close |= ui.input(|i| i.key_pressed(egui::Key::Escape));
	if add {
		d.message = match crate::design::save_draft(e, d) {
			Ok(m) => m,
			Err(m) => {
				d.draft.focus = true;
				tr("Not added yet: {error}. More… has every setting.")
					.replace("{error}", &m)
			}
		};
	}
	if more {
		d.quick = false;
		d.panel = true;
	} else if close && crate::design::leave(e, d) {
		d.quick = false;
		d.new_position = None;
		d.open(crate::design::Draft::new_field());
	}
}

fn toolbar_arrange(ui: &mut Ui, e: &mut Entry, d: &mut Designer, page_id: i64) {
	let _z = unzoomed();
	let page = Rect::from_min_size(Pos2::ZERO, page_size(&e.form));
	let chosen = selection(e, d, &page_fields(&e.form, page_id, page));
	let has_group = chosen.iter().any(|(i, _)| e.form.fields[*i].def.kind == FieldType::Group);
	if chosen.len() < 2 && !has_group {
		return;
	}
	let reference = reference_box(&e.form, &d.selected, &chosen);
	let can_size = chosen
		.iter()
		.filter(|(i, _)| e.form.fields[*i].def.kind != FieldType::Label)
		.count() >= 2;
	let mut action = None;
	ui.menu_button(tr("Arrange"), |ui| {
		for (label, how, enabled) in [
			("Line up left", Arrange::LineUp(true), true),
			("Line up top", Arrange::LineUp(false), true),
			("Space evenly across", Arrange::SpaceEvenly(true), chosen.len() > 2),
			("Space evenly down", Arrange::SpaceEvenly(false), chosen.len() > 2),
			("Same width as {name}", Arrange::MatchWidth, can_size),
			("Same height as {name}", Arrange::MatchHeight, can_size),
		] {
			let label: String = reference.map_or_else(
				|| tr(label).into(),
				|(i, _)| {
					let def = &e.form.fields[*i].def;
					tr(label).replace(
						"{name}",
						if def.prompt.is_empty() {
							&def.name
						} else {
							&def.prompt
						},
					)
				},
			);
			if ui.add_enabled(chosen.len() >= 2 && enabled, egui::Button::new(label))
				.clicked()
			{
				action = Some(how);
				ui.close();
			}
		}
		if ungroup_button(ui, has_group) {
			action = Some(Arrange::Ungroup);
		}
	});
	if let Err(err) = action.map_or(Ok(()), |how| arrange(e, d, page_id, how)) {
		d.message = err.to_string();
	}
}

/// The first free spot on the page, below its last question (page units at
/// 100%): where "+ Add field" puts the quick card.
fn free_spot(form: &Form, page_id: i64) -> Pos2 {
	let page = Rect::from_min_size(Pos2::ZERO, page_size(form));
	let placed = page_fields(form, page_id, page);
	let left = placed.iter().map(|(_, p)| p.prompt.x).fold(f32::INFINITY, f32::min);
	let bottom = placed.iter().map(|(_, p)| p.rect().bottom()).fold(page.top(), f32::max);
	let x = if left.is_finite() { left } else { page.left() + 24.0 };
	Pos2::new(x, (bottom + 16.0).min(page.bottom() - 40.0))
}

fn toolbar(ui: &mut Ui, e: &mut Entry, d: &mut Designer, page_id: i64) {
	ui.horizontal_wrapped(|ui| {
		ui.heading(&e.form.pages[d.page].name);
		if ui
			.button(tr("+ Add field"))
			.on_hover_text(tr("Add a question below the last one (or right-click the page where it should go)"))
			.clicked() && crate::design::leave(e, d)
		{
			d.open(crate::design::Draft::new_field());
			d.new_position = Some((page_id, free_spot(&e.form, page_id)));
			d.quick = true;
			d.panel = false;
		}
		format_menu(ui, e, d, page_id);
		// the paper in plain sight (Format > Page Setup changes it)
		let paper = PAPERS.iter().find(|(_, size)| *size == e.form.paper).map_or("Custom", |(n, _)| *n);
		let turn = if e.form.landscape { "Landscape" } else { "Portrait" };
		if ui
			.button(format!("{} · {}", tr(paper), tr(turn)))
			.on_hover_text(tr("Page size and orientation (Format > Page Setup)"))
			.clicked()
		{
			d.format = Some(Format::PageSetup);
		}
		ui.menu_button(tr("Tabs"), |ui| d.tabs.menu(ui));
		let label = ZOOMS.iter().find(|(_, v)| *v == d.zoom).map_or("Zoom", |(n, _)| *n);
		egui::ComboBox::from_id_salt("designer-zoom").selected_text(tr(label)).width(90.0).show_ui(ui, |ui| {
			for &(name, value) in ZOOMS {
				ui.selectable_value(&mut d.zoom, value, tr(name));
			}
		});
		if ui
			.button(tr("Preview"))
			.on_hover_text(tr("This page as it will look, in the browser (fields work; Tab follows the tab order)"))
			.clicked()
		{
			d.message = crate::preview::open(e, page_id);
		}
		match d.history.toolbar(ui, e) {
			Ok(true) => {
				d.message.clear();
				if d.draft.field_id.is_some_and(|id| !e.form.fields.iter().any(|f| f.field_id == id)) {
					d.open(crate::design::Draft::new_field());
				}
			}
			Ok(false) => {}
			Err(err) => d.message = err.to_string(),
		}
		let hint = match d.selected.len() {
			0 => tr("Drag around questions to select them").to_string(),
			1 => tr("1 selected · right-click for more").to_string(),
			n => tr("{n} selected")
				.replace("{n}", &n.to_string()),
		};
		let gestures = tr(
			"Drag a question to move its field; drag the box (or Shift-drag the question) to move one part. \
			 Drag on an empty spot to select several; Ctrl-click adds one. Double-click opens Properties.",
		);
		let add_field = tr("Right-click the page or use + Add field");
		ui.add(egui::Label::new(hint).truncate())
			.on_hover_text(format!("{add_field}\n{gestures}"));
		toolbar_arrange(ui, e, d, page_id);
	});
}

fn tab_hint(ui: &mut Ui, d: &mut Designer) {
	let Some(next) = d.tabs.next else { return };
	ui.horizontal(|ui| {
		if d.tabs.anchor {
			ui.label(tr("Click the number to continue after."));
		} else {
			ui.label(tr("Click the field for tab position {n}.")
				.replace("{n}", &(next + 1).to_string()));
		}
		if ui.button(tr("Done")).clicked() {
			d.tabs.next = None;
			d.tabs.anchor = false;
		}
	});
}

fn paint_group_move(ui: &Ui, form: &Form, d: &Designer, placed: &[(usize, Placement)], id: i64) {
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
fn paint_page(
	ui: &mut Ui,
	e: &Entry,
	d: &Designer,
	page: Rect,
	placed: &[(usize, Placement)],
	drag: Option<(usize, Part, Vec2, bool)>,
) -> Option<usize> {
	let preview = drag.map(|drag| dragged_places(e, d, page, placed, drag)).unwrap_or_default();
	let shown = |i: usize, at: Placement| {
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
	let mut tab = None;
	let selection = egui::Stroke::new(1.5, ACTIVE);
	for &(i, at) in placed {
		let f = &e.form.fields[i];
		let at = shown(i, at);
		ui.expand_to_include_rect(at.rect());
		if f.def.kind == FieldType::Group {
			continue;
		}
		paint_field(ui, f, at);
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
	tab
}

/// A box drawn on an empty spot selects what it touches (Ctrl adds).
fn band_select(
	ui: &Ui,
	e: &Entry,
	d: &mut Designer,
	response: &egui::Response,
	placed: &[(usize, Placement)],
) {
	let band_id = response.id.with("band");
	if response.drag_started() && d.tabs.next.is_none() {
		let start =
			ui.input(|i| i.pointer.press_origin()).or(response.interact_pointer_pos());
		if let Some(p) = start {
			ui.data_mut(|m| m.insert_temp(band_id, p));
		}
	}
	let start = ui.data(|m| m.get_temp::<Pos2>(band_id));
	let (Some(start), Some(now)) = (start, ui.input(|i| i.pointer.interact_pos())) else {
		return;
	};
	let band = Rect::from_two_pos(start, now);
	if response.dragged() {
		let color = ui.visuals().selection.stroke.color;
		let stroke = egui::Stroke::new(1.0, color);
		ui.painter().rect(
			band,
			0.0,
			color.gamma_multiply(0.12),
			stroke,
			egui::StrokeKind::Inside,
		);
	}
	if !response.drag_stopped() {
		return;
	}
	ui.data_mut(|m| m.remove_temp::<Pos2>(band_id));
	if !ui.input(|i| i.modifiers.command || i.modifiers.ctrl) {
		d.selected.clear();
	}
	for &(i, at) in placed {
		let f = &e.form.fields[i];
		let touched = if f.def.kind == FieldType::Group {
			band.contains_rect(Rect::from_min_size(at.control, at.size))
		} else {
			band.intersects(at.rect())
		};
		if touched && !d.selected.contains(&f.field_id) {
			d.selected.push(f.field_id);
		}
	}
}

/// A click on an empty spot: clear the selection (and place the field open
/// in Properties there, if it has no place yet); a right-click remembers
/// where, for New Field and Paste.
fn page_click(
	ui: &Ui,
	e: &mut Entry,
	d: &mut Designer,
	response: &egui::Response,
	page: Rect,
	page_id: i64,
) {
	let Some(pos) = response.interact_pointer_pos() else { return };
	if response.secondary_clicked() {
		ui.data_mut(|m| m.insert_temp(response.id.with("new-field"), pos - page.min));
	}
	if !response.clicked() || d.tabs.next.is_some() {
		return;
	}
	d.selected.clear();
	let Some((i, next)) = place_selected(&e.form, d, page_id, page, pos) else { return };
	if let Err(err) = save_places(e, d, page, page_id, &[(i, next)]) {
		d.message = err.to_string();
	}
}

fn handle_gestures(
	e: &mut Entry,
	d: &mut Designer,
	page: Rect,
	page_id: i64,
	placed: &[(usize, Placement)],
	g: Gestures,
) {
	let mut problem = None;
	if let Some((i, add)) = g.click {
		let id = e.form.fields[i].field_id;
		if add {
			match d.selected.iter().position(|x| *x == id) {
				Some(k) => {
					d.selected.remove(k);
				}
				None => d.selected.push(id),
			}
		} else {
			d.selected = vec![id];
			// Properties, when open, shows the question outlined
			let shown = !d.panel || d.draft.field_id == Some(id);
			if !shown && crate::design::leave(e, d) {
				let i = e.form.fields.iter().position(|f| f.field_id == id);
				let at = placed.iter().find(|(k, _)| Some(*k) == i);
				if let Some(&(i, at)) = at {
					problem = apply_field_action(
						e,
						d,
						i,
						FieldAction::Properties,
						at,
						page,
					)
					.err();
				}
			} else if !shown {
				// the open question cannot be saved yet: stay on it
				d.selected = d.draft.field_id.into_iter().collect();
			}
		}
	}
	if let Some(i) = g.double {
		d.selected = vec![e.form.fields[i].field_id];
		if let Some(&(_, at)) = placed.iter().find(|(k, _)| *k == i) {
			problem = apply_field_action(e, d, i, FieldAction::Properties, at, page)
				.err();
		}
	}
	if let Some((i, part, delta, true)) = g.drag {
		let id = e.form.fields[i].field_id;
		if !d.selected.contains(&id) {
			d.selected = vec![id];
		}
		if delta != Vec2::ZERO || matches!(part, Part::Resize(..)) {
			let changes = dragged_places(e, d, page, placed, (i, part, delta, true));
			problem = save_places(e, d, page, page_id, &changes).err().or(problem);
		}
	}
	if let Some((i, action)) = g.action {
		d.selected = vec![e.form.fields[i].field_id];
		if let Some(&(_, at)) = placed.iter().find(|(k, _)| *k == i) {
			problem = apply_field_action(e, d, i, action, at, page).err().or(problem);
		}
	}
	if let Some(how) = g.arrange {
		problem = arrange(e, d, page_id, how).err().or(problem);
	}
	if let Some(i) = g.tab {
		problem = d.tabs.select(e, i).err().or(problem);
	}
	if let Some(err) = problem {
		d.message = err.to_string();
	}
}

/// Clicking the page puts the field open in Properties there, when it has
/// no place on the page yet.
fn place_selected(
	form: &Form,
	d: &mut Designer,
	page_id: i64,
	page: Rect,
	pos: Pos2,
) -> Option<(usize, Placement)> {
	let (i, field) =
		form.fields.iter().enumerate().find(|(_, f)| {
			f.page_id == page_id && Some(f.field_id) == d.draft.field_id
		})?;
	if field.def.prompt_position.is_some() {
		return None;
	}
	let start = initial(page, &field.def, form.label_beside);
	Some((i, start.shift(page, pos - start.prompt, Snap::of(d))))
}

/// A question's text, a label, or a related-form button, and its box.
fn paint_field(ui: &Ui, field: &StoredField, at: Placement) {
	let def = &field.def;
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
		FieldType::Label => {
			paint_text(ui, Rect::from_min_size(at.control, at.size), def, text, None)
		}
		FieldType::Checkbox if at.single => {
			draw_control(ui, at.control, at.size, def);
			let side = (at.size.y - 4.0).clamp(8.0, 18.0);
			let y = at.control.y + (at.size.y - at.label.y) / 2.0;
			let rect = Rect::from_min_size(
				pos2(at.control.x + side + 8.0, y),
				vec2(at.size.x - side - 8.0, at.label.y),
			);
			paint_text(ui, rect, def, text, None);
		}
		_ => {
			let control = Rect::from_min_size(at.control, at.size);
			paint_text(
				ui,
				Rect::from_min_size(at.prompt, at.label),
				def,
				text,
				Some(control),
			);
			draw_control(ui, at.control, at.size, def);
		}
	}
}

/// How wide a label's text may run: a line that nearly fits its box (a
/// title) stays whole; longer text wraps at the box's own width, so it never
/// crosses the box or a group's frame.
pub(super) fn label_wrap(stored: f32, natural: f32) -> f32 {
	if natural <= stored * 1.08 {
		f32::INFINITY
	} else {
		stored.max(40.0)
	}
}

/// Text at the top left of its place, in the field's font (Bold, Italic).
fn paint_text(ui: &Ui, rect: Rect, def: &FieldDef, text: &str, control: Option<Rect>) {
	if text.is_empty() {
		return;
	}
	// not cut to the estimated width: Windows labels grow to fit
	let painter = ui.painter().clone();
	let mut job = egui::text::LayoutJob::default();
	let format = egui::TextFormat {
		font_id: title_font(def),
		color: ui.visuals().text_color(),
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
	painter.galley(pos, galley, ui.visuals().text_color());
}

/// Draw the control face without giving a design click to a data-entry widget.
fn draw_control(ui: &Ui, pos: Pos2, size: Vec2, def: &FieldDef) {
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

/// Enter's group boxes, behind the fields: their stored colour, or the one
/// check code gave them; the name in a hover. Returns their lowest edge.
fn entry_groups(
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
fn outside_box(mut label: Rect, control: Rect) -> Rect {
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
fn note_place(page: Rect, rect: Rect, size: Vec2, others: &[Rect]) -> (f32, Pos2) {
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
fn mark_error(ui: &Ui, rect: Rect, why: &str, others: &[Rect]) {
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
fn yes_no_width(ui: &Ui, font: &egui::FontId) -> f32 {
	let pad = ui.spacing().button_padding.x * 2.0;
	let text = |t: &str| {
		ui.painter().layout_no_wrap(t.into(), font.clone(), Color32::PLACEHOLDER).size().x
	};
	text(tr("Yes")) + text(tr("No")) + 2.0 * pad + ui.spacing().item_spacing.x + 2.0
}

/// Text colour that reads on a group box's own fill: Epi Info 7 colours
/// stay as designed, so in the dark theme a light box keeps dark text.
fn ink_on(fill: Color32) -> Color32 {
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
fn ink_at(filled: &[(Rect, Color32)], at: Pos2) -> Option<Color32> {
	filled.iter()
		.filter(|(r, _)| r.contains(at))
		.min_by(|a, b| a.0.area().total_cmp(&b.0.area()))
		.map(|&(_, fill)| ink_on(fill))
}

/// Fit single-line text inside the imported box, allowing for the edit's
/// vertical padding. Checkbox labels and idle coordinates can also shrink
/// horizontally.
fn input_font(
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
fn on_box_line(ui: &Ui, at: Placement, pos: Pos2, font: &egui::FontId) -> Pos2 {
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

fn entry_error(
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
		let id = super::field_widget_id(key);
		let Some(response) = ui.ctx().read_response(id) else { return };
		if let Some(why) =
			text.and_then(|text| super::date_error(text, order, response.has_focus()))
		{
			mark_error(ui, response.rect, why, others);
		}
	}
}

fn entry_child(ui: &mut Ui, pos: Pos2, size: Vec2, font: egui::FontId, ink: Option<Color32>) -> Ui {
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

fn entry_prompt(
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

fn control_font(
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
			&& !ui.memory(|m| m.has_focus(super::field_widget_id(key)));
		input_font(ui, font, size, text, coordinate)
	} else {
		font
	}
}

/// The data-entry page laid out as designed: each question and box where
/// the Form Designer put it, in its stored font, with group boxes and the
/// page's background.
pub(super) fn entry(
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

#[cfg(test)]
mod tests {
	use super::*;
	use crate::model;
	use egui::{Context, Event, PointerButton, RawInput};
	use epi_data::project::Project;

	#[test]
	fn imported_single_line_input_fits_short_boxes_and_coordinates() {
		let ctx = Context::default();
		ctx.run_ui(Default::default(), |ui| {
			let font = egui::FontId::proportional(16.0);
			let size = vec2(110.0, 19.0);
			let value = "-123.1234567891234";
			let fitted = input_font(ui, font, size, value, true);
			let line = ui.painter().layout_no_wrap(
				value.into(),
				fitted,
				Color32::PLACEHOLDER,
			);
			assert!(line.size().x <= size.x - 2.0);
			assert!(line.size().y <= size.y - 2.0);
		})
		.textures_delta
		.clear();
	}

	fn frame(ctx: &Context, e: &mut Entry, d: &mut Designer, events: Vec<Event>) {
		frame_with(ctx, e, d, events, Default::default());
	}

	fn frame_with(
		ctx: &Context,
		e: &mut Entry,
		d: &mut Designer,
		events: Vec<Event>,
		modifiers: egui::Modifiers,
	) {
		let screen = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 1200.0));
		// egui 0.37 takes held keys as an event, not a RawInput field
		let events =
			std::iter::once(Event::ModifiersChanged(modifiers)).chain(events).collect();
		let input = RawInput { screen_rect: Some(screen), events, ..Default::default() };
		ctx.run_ui(input, |ui| designer(ui, e, d)).textures_delta.clear();
	}

	fn gesture(ctx: &Context, e: &mut Entry, d: &mut Designer, from: Pos2, to: Pos2) {
		gesture_with(ctx, e, d, from, to, Default::default());
	}

	fn gesture_with(
		ctx: &Context,
		e: &mut Entry,
		d: &mut Designer,
		from: Pos2,
		to: Pos2,
		modifiers: egui::Modifiers,
	) {
		let button = |pos, pressed| Event::PointerButton {
			pos,
			button: PointerButton::Primary,
			pressed,
			modifiers,
		};
		frame_with(ctx, e, d, vec![Event::PointerMoved(from)], modifiers);
		frame_with(ctx, e, d, vec![button(from, true)], modifiers);
		frame_with(ctx, e, d, vec![Event::PointerMoved(to)], modifiers);
		frame_with(ctx, e, d, vec![button(to, false)], modifiers);
	}
	#[test]
	fn tab_order_changes_keyboard_navigation_without_moving_fields() {
		use epi_data::project::FieldDef;
		let path =
			std::env::temp_dir().join(format!("sieben-tabs-{}.db", std::process::id()));
		let mut project = Project::create(&path, "Study").unwrap();
		let form = project.add_form("Cases").unwrap();
		let page_id = form.pages[0].page_id;
		for name in ["Sex", "Name", "Age"] {
			project.add_field(
				"Cases",
				page_id,
				&FieldDef::new(name, name, FieldType::Text),
			)
			.unwrap();
		}
		let other = project.add_page("Cases", "Followup").unwrap();
		project.add_field(
			"Cases",
			other.page_id,
			&FieldDef::new("Town", "Town", FieldType::Text),
		)
		.unwrap();
		let page = Rect::from_min_size(Pos2::ZERO, PAGE);
		let mut e = Entry::open(project, "Cases").unwrap();
		let positions = |form: &Form| -> std::collections::BTreeMap<_, _> {
			page_fields(form, page_id, page)
				.into_iter()
				.map(|(i, p)| {
					(form.fields[i].def.name.clone(), (p.prompt, p.control))
				})
				.collect()
		};
		let sex = e.form.fields.iter_mut().find(|f| f.def.name == "Sex").unwrap();
		e.project.position_field(sex, (0.05, 0.03), (0.20, 0.03)).unwrap();
		let before = positions(&e.form);
		assert!(before["Sex"].1.y < before["Age"].1.y);
		let ctx = Context::default();
		let mut d = Designer::default();
		d.tabs.show_on(page_id);
		d.tabs.next = Some(0);
		for name in ["Age", "Name", "Sex"] {
			frame(&ctx, &mut e, &mut d, vec![]);
			let field = e.form.field(name).unwrap();
			let id = egui::Id::unique(("designer-tab-order", page_id, field.field_id));
			let pos = ctx.read_response(id).unwrap().rect.center();
			gesture(&ctx, &mut e, &mut d, pos, pos);
		}
		assert!(d.tabs.next.is_none());
		let form = Project::open(&path).unwrap().form("Cases").unwrap();
		assert_eq!(positions(&form), before);
		assert_eq!(form.field("Town").unwrap().layout_index, None);
		assert_eq!(form.field("Sex").unwrap().tab_index, 3);
		let mut buf = vec![String::new(); form.fields.len()];
		let ctx = Context::default();
		let render = |ctx: &Context, buf: &mut [String], events| {
			ctx.run_ui(RawInput { events, ..Default::default() }, |ui| {
				super::super::fields_grid(
					ui,
					"fields",
					&form,
					Some(page_id),
					buf,
					&Extra::default(),
				);
			})
			.textures_delta
			.clear();
		};
		render(&ctx, &mut buf, vec![]);
		for name in ["Age", "Name", "Sex"] {
			render(
				&ctx,
				&mut buf,
				vec![Event::Key {
					key: egui::Key::Tab,
					physical_key: None,
					pressed: true,
					repeat: false,
					modifiers: Default::default(),
				}],
			);
			let i = form.fields.iter().position(|f| f.def.name == name).unwrap();
			assert!(ctx.memory(|m| m.has_focus(super::super::field_id(i))), "{name}");
		}
		std::fs::remove_file(path).unwrap();
	}

	#[test]
	fn empty_prompts_have_only_the_control_hit_area_and_preview_hover() {
		let path = std::env::temp_dir()
			.join(format!("sieben-no-prompt-{}.db", std::process::id()));
		let mut project = Project::create(&path, "Study").unwrap();
		let page = project.add_form("Cases").unwrap().pages[0].page_id;
		for (name, kind) in [
			("InternalValue", FieldType::Text),
			("InternalTitle", FieldType::Group),
			("InternalNote", FieldType::Label),
		] {
			let mut def = FieldDef::new(name, "", kind);
			def.prompt_position = Some((0.01, 0.01));
			def.left = 0.5;
			let f = project.add_field("Cases", page, &def).unwrap();
			let at =
				Placement::read(Rect::from_min_size(Pos2::ZERO, PAGE), &f).unwrap();
			assert_eq!(at.label, Vec2::ZERO);
			assert_eq!(at.rect(), Rect::from_min_size(at.control, at.size));
		}
		let html = crate::preview::html(&project.form("Cases").unwrap(), page);
		for name in ["InternalValue", "InternalTitle", "InternalNote"] {
			assert!(html.contains(&format!("title=\"{name}\"")));
			assert!(!html.contains(&format!(">{name}<")));
		}
		assert!(!html.contains("<div class=\"prompt\""));
		std::fs::remove_file(path).unwrap();
	}

	#[test]
	fn windows_fonts_draw_as_wide_as_in_epi_info_7_and_titles_stay_whole() {
		let segoe = FontSpec::new("Segoe UI", "Regular", 9.0);
		let noto = FontSpec::new("Noto Sans", "Regular", 9.0);
		assert!(font_of(Some(&segoe), "a").size < font_of(Some(&noto), "a").size);
		// a title a little wider than its box stays on one line; a paragraph wraps at the box
		assert_eq!(label_wrap(200.0, 210.0), f32::INFINITY);
		assert_eq!(label_wrap(200.0, 600.0), 200.0);
	}

	#[test]
	fn long_label_wraps_in_its_box_and_grips_only_when_selected() {
		let (path, mut e, page_id) = placed_project("wrap", &[]);
		let mut def = FieldDef::new(
			"About",
			"This view is used in tutorials and courses that teach advanced statistics, and survival analysis in particular.",
			FieldType::Label,
		);
		def.prompt_position = Some((0.1, 0.1));
		(def.left, def.top, def.width, def.height) = (0.1, 0.1, 0.3, 0.1);
		e.project.add_field("Cases", page_id, &def).unwrap();
		let mut age = FieldDef::new("Age", "Age", FieldType::Number);
		age.prompt_position = Some((0.1, 0.5));
		(age.left, age.top) = (0.1, 0.53);
		e.project.add_field("Cases", page_id, &age).unwrap();
		e.reload().unwrap();
		let ctx = Context::default();
		let mut d = Designer::default();
		let texts = |ctx: &Context, e: &mut Entry, d: &mut Designer| {
			let screen = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 1200.0));
			let mut out = ctx.run_ui(
				RawInput { screen_rect: Some(screen), ..Default::default() },
				|ui| designer(ui, e, d),
			);
			out.textures_delta.clear();
			out.shapes
				.iter()
				.filter_map(|s| match &s.shape {
					egui::Shape::Text(t) => {
						Some((t.galley.text().to_string(), t.galley.size()))
					}
					_ => None,
				})
				.collect::<Vec<_>>()
		};
		let shown = texts(&ctx, &mut e, &mut d);
		let (_, size) = shown.iter().find(|(t, _)| t.starts_with("This view")).unwrap();
		assert!(size.x <= 0.3 * PAGE.x + 1.0, "stays inside its box: {size:?}");
		assert!(size.y > 30.0, "wrapped onto lines: {size:?}");
		let age_id = e.form.field("Age").unwrap().field_id;
		let grip = |ctx: &Context| {
			ctx.read_response(
				egui::Id::unique(("designer-field", page_id, age_id))
					.with(("resize", true, true)),
			)
		};
		assert!(grip(&ctx).is_none(), "no grips before selecting");
		d.selected = vec![age_id];
		texts(&ctx, &mut e, &mut d);
		assert!(grip(&ctx).is_some(), "grips on the selected field");
		std::fs::remove_file(path).unwrap();
	}

	#[test]
	fn stored_field_size_survives_resize_and_reopening() {
		use epi_data::project::FieldDef;
		let path =
			std::env::temp_dir().join(format!("sieben-size-{}.db", std::process::id()));
		let mut project = Project::create(&path, "Study").unwrap();
		let form = project.add_form("Cases").unwrap();
		let mut def = FieldDef::new("Town", "Town", FieldType::Text);
		def.prompt_position = Some((0.05, 0.1));
		def.left = 0.2;
		def.top = 0.1;
		def.width = 0.25;
		def.height = 0.05;
		let mut field = project.add_field("Cases", form.pages[0].page_id, &def).unwrap();
		project.position_and_size(&mut field, (0.05, 0.1), (0.2, 0.1), (0.5, 0.125))
			.unwrap();
		let saved = Project::open(&path).unwrap().form("Cases").unwrap();
		let page = Rect::from_min_size(Pos2::ZERO, PAGE);
		let position = Placement::read(page, saved.field("Town").unwrap()).unwrap();
		assert_eq!(position.size, vec2(PAGE.x / 2.0, PAGE.y / 8.0));
		std::fs::remove_file(path).unwrap();
	}

	#[test]
	fn copy_paste_and_layout_history_reopen() {
		use epi_data::project::FieldDef;
		let path =
			std::env::temp_dir().join(format!("sieben-copy-{}.db", std::process::id()));
		let mut project = Project::create(&path, "Study").unwrap();
		let form = project.add_form("Cases").unwrap();
		let page_id = form.pages[0].page_id;
		project.add_field(
			"Cases",
			page_id,
			&FieldDef::new("Age", "Age", FieldType::Number),
		)
		.unwrap();
		let mut e = Entry::open(project, "Cases").unwrap();
		let mut d = Designer {
			clipboard: vec![e.form.fields[0].def.clone()],
			..Default::default()
		};
		paste(&mut e, &mut d, page_id, pos2(120.0, 160.0)).unwrap();
		paste(&mut e, &mut d, page_id, pos2(210.0, 210.0)).unwrap();
		assert_ne!(
			e.form.field("Age1").unwrap().field_id,
			e.form.field("Age2").unwrap().field_id
		);
		let f = &mut e.form.fields[0];
		let before = f.clone();
		e.project.position_and_size(f, (0.1, 0.1), (0.2, 0.1), (0.15, 0.05)).unwrap();
		let after = f.clone();
		d.history.record(before.clone(), f);
		for (redo, expected) in [(false, before), (true, after)] {
			d.history.step(&mut e, redo).unwrap();
			assert_eq!(
				Project::open(&path).unwrap().form("Cases").unwrap().field("Age"),
				Some(&expected)
			);
		}
		std::fs::remove_file(path).unwrap();
	}

	#[test]
	fn a4_landscape_survives_reopening() {
		let path = std::env::temp_dir()
			.join(format!("sieben-paper-{}.db", std::process::id()));
		let mut project = Project::create(&path, "Study").unwrap();
		let mut form = project.add_form("Cases").unwrap();
		let (_, a4) = PAPERS.iter().find(|(name, _)| *name == "A4").unwrap();
		project.set_paper(&mut form, *a4, true).unwrap();
		let saved = Project::open(&path).unwrap().form("Cases").unwrap();
		assert_eq!(page_size(&saved), vec2(a4.1 as f32, a4.0 as f32));
		std::fs::remove_file(path).unwrap();
	}

	#[test]
	fn age_prompt_stays_near_its_box() {
		let page = Rect::from_min_size(Pos2::ZERO, PAGE);
		let control = pos2(300.0, 300.0);
		let input = Rect::from_min_size(control, INPUT);
		for target in [page.min, page.max, input.center(), pos2(0.0, 310.0)] {
			let size = vec2(34.0, PROMPT.y);
			let label = Rect::from_min_size(keep_near(page, target, size, input), size);
			assert!(!input.intersects(label));
			assert!(input.expand(48.0).intersects(label));
		}
	}

	#[test]
	fn create_at_pointer_and_keep_position_after_edit() {
		let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
			.join("../../target/tmp-enter-tests");
		std::fs::create_dir_all(&dir).unwrap();
		let path = dir.join("create-on-canvas.db");
		let _ = std::fs::remove_file(&path);
		let mut project = Project::create(&path, "Study").unwrap();
		project.add_form("Cases").unwrap();
		let mut e = Entry::open(project, "Cases").unwrap();
		let mut d = Designer { arrange: true, ..Default::default() };
		let ctx = Context::default();
		let pos = pos2(180.0, 250.0);
		frame(&ctx, &mut e, &mut d, vec![]);
		frame(&ctx, &mut e, &mut d, vec![Event::PointerMoved(pos)]);
		for pressed in [true, false] {
			let click = Event::PointerButton {
				pos,
				button: PointerButton::Secondary,
				pressed,
				modifiers: Default::default(),
			};
			frame(&ctx, &mut e, &mut d, vec![click]);
		}
		gesture(&ctx, &mut e, &mut d, pos + vec2(30.0, 12.0), pos + vec2(30.0, 12.0));
		assert!(
			d.arrange && d.quick && !d.panel,
			"a quick-add card at the spot; the page keeps its room"
		);
		let (_, chosen) = d.new_position.unwrap();
		d.draft.name = "Village".into();
		d.draft.prompt = "Home village".into();
		crate::design::save_draft(&mut e, &mut d).unwrap();
		assert!(d.arrange);
		// typing a form fast: the next question waits one row lower
		let (_, next) = d.new_position.expect("the next question keeps a place");
		assert_eq!(next, chosen + vec2(0.0, 40.0));
		let f = e.form.field("Village").unwrap();
		let (x, y) = f.def.prompt_position.unwrap();
		assert!((x * PAGE.x as f64 - chosen.x as f64).abs() <= 4.1);
		assert!((y * PAGE.y as f64 - chosen.y as f64).abs() <= 4.1);
		let saved = (f.def.left, f.def.top);
		let mut def = f.def.clone();
		def.prompt = "Village of residence".into();
		def.left = 0.0;
		def.top = 0.0;
		e.project.update_field(&e.form, f.field_id, &def).unwrap();
		let form = Project::open(&path).unwrap().form("Cases").unwrap();
		let def = &form.field("Village").unwrap().def;
		assert_eq!((def.left, def.top), saved);
		assert_eq!(def.prompt_position, Some((x, y)));
	}

	#[test]
	fn place_and_drag_then_reopen() {
		let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
			.join("../../target/tmp-enter-tests");
		std::fs::create_dir_all(&dir).unwrap();
		let path = dir.join(format!("arrange-page-{}.db", std::process::id()));
		let _ = std::fs::remove_file(&path);
		model::create_demo(&path).unwrap();
		let mut e = Entry::open(Project::open(&path).unwrap(), "Outbreak").unwrap();
		let mut d = Designer::default();
		let field = e.form.field("Name").unwrap();
		d.draft.field_id = Some(field.field_id);
		d.page = e.form.pages.iter().position(|p| p.page_id == field.page_id).unwrap();
		d.snap = false;
		let ctx = Context::default();
		frame(&ctx, &mut e, &mut d, vec![]);
		let click = pos2(112.0, 420.0);
		gesture(&ctx, &mut e, &mut d, click, click);
		let field = e.form.field("Name").unwrap().clone();
		let prompt = field.def.prompt_position.expect("click placed the field");
		let control = click + vec2(10.0, 10.0);
		gesture(&ctx, &mut e, &mut d, control, control + vec2(30.0, 40.0));
		let moved = e.form.field("Name").unwrap().clone();
		let (x, y) = moved.def.prompt_position.unwrap();
		assert!(((x - prompt.0) * PAGE.x as f64 - 30.0).abs() < 0.1);
		assert!(((moved.def.top - field.def.top) * PAGE.y as f64 - 40.0).abs() < 0.1);
		// the box, from where the question now is (it moved with the drag)
		let page = Rect::from_min_size(Pos2::ZERO, PAGE);
		let offset = point(page, (moved.def.left, moved.def.top)) - point(page, (x, y));
		let label = click + vec2(30.0, 40.0) + offset + vec2(10.0, 8.0);
		gesture(&ctx, &mut e, &mut d, label, label + vec2(20.0, 12.0));
		let form = Project::open(&path).unwrap().form("Outbreak").unwrap();
		let saved = form.field("Name").unwrap();
		let (px, py) = saved.def.prompt_position.unwrap();
		assert_eq!((px, py), (x, y));
		assert!(((saved.def.left - moved.def.left) * PAGE.x as f64 - 20.0).abs() < 0.1);
		assert!(((saved.def.top - moved.def.top) * PAGE.y as f64 - 12.0).abs() < 0.1);
		assert_eq!(saved.tab_index, field.tab_index);
		assert!(form.field("CaseID").unwrap().def.prompt_position.is_none());
		let index = form.fields.iter().position(|f| f.field_id == saved.field_id).unwrap();
		let mut buf = vec![String::new(); form.fields.len()];
		let page_id = Some(saved.page_id);
		let mut origin = Pos2::ZERO;
		let ctx = Context::default();
		ctx.run_ui(RawInput::default(), |ui| {
			origin = ui.cursor().min;
			super::super::fields_grid(
				ui,
				"fields",
				&form,
				page_id,
				&mut buf,
				&Extra::default(),
			);
		})
		.textures_delta
		.clear();
		let box_rect = ctx.read_response(super::super::field_id(index)).unwrap().rect;
		let expected =
			point(Rect::from_min_size(origin, PAGE), (saved.def.left, saved.def.top));
		assert!(box_rect.min.distance(expected) < 2.0);
	}

	/// A project with fields placed at (prompt, box) fractions on page 1.
	fn placed_project(
		tag: &str,
		fields: &[(&str, FieldType, (f64, f64))],
	) -> (std::path::PathBuf, Entry, i64) {
		use epi_data::project::FieldDef;
		let path = std::env::temp_dir()
			.join(format!("sieben-{tag}-{}.db", std::process::id()));
		let _ = std::fs::remove_file(&path);
		let mut project = Project::create(&path, "Study").unwrap();
		let form = project.add_form("Cases").unwrap();
		let page_id = form.pages[0].page_id;
		for (name, kind, (x, y)) in fields {
			let mut def = FieldDef::new(name, name, *kind);
			def.prompt_position = Some((*x, *y));
			(def.left, def.top) = (*x, y + 0.03);
			(def.width, def.height) = (0.2, 0.03);
			project.add_field("Cases", page_id, &def).unwrap();
		}
		(
			path.clone(),
			Entry::open(Project::open(&path).unwrap(), "Cases").unwrap(),
			page_id,
		)
	}

	fn ids(e: &Entry, names: &[&str]) -> Vec<i64> {
		names.iter().map(|n| e.form.field(n).unwrap().field_id).collect()
	}

	#[test]
	fn equal_spacing_and_like_to_like_alignment() {
		let r = |x: f32, w: f32| Rect::from_min_size(pos2(x, 100.0), vec2(w, 20.0));
		// two fields 30 apart; a third dropped 3 px off the same gap after them
		let row = [r(0.0, 50.0), r(80.0, 50.0)];
		let (shift, gaps) = equal_gap(&row, r(163.0, 40.0), true, 4.0);
		assert_eq!(shift, Some(-3.0));
		assert_eq!(gaps.len(), 2, "marks for the snapped spot");
		let (_, gaps) = equal_gap(&row, r(160.0, 40.0), true, 0.5);
		assert_eq!(gaps.len(), 2, "both equal gaps are marked");
		// between two fields: centred in the space
		let (shift, _) =
			equal_gap(&[r(0.0, 50.0), r(200.0, 50.0)], r(101.0, 50.0), true, 4.0);
		assert_eq!(shift, Some(-1.0));
		// a left edge does not snap to another field's centre
		let other = [r(0.0, 100.0)];
		assert_eq!(align_shift(&[r(52.0, 10.0)], &other, true, 4.0), None);
		assert_eq!(align_shift(&[r(48.0, 4.0)], &other, true, 4.0), Some(0.0));
		assert_eq!(align_shift(&[r(2.0, 30.0)], &other, true, 4.0), Some(-2.0));
	}

	#[test]
	fn resizing_near_other_edges_snaps_and_draws_guides() {
		let (path, e, page_id) = placed_project(
			"resize-guides",
			&[
				("Age", FieldType::Number, (0.1, 0.1)),
				("Sex", FieldType::Text, (0.4, 0.3)),
			],
		);
		let page = Rect::from_min_size(Pos2::ZERO, PAGE);
		let placed = page_fields(&e.form, page_id, page);
		let i = e.form.fields.iter().position(|f| f.def.name == "Age").unwrap();
		let age = placed.iter().find(|(j, _)| *j == i).unwrap().1;
		let sex =
			placed.iter().find(|(j, _)| e.form.fields[*j].def.name == "Sex").unwrap().1;
		let raw = vec2(
			sex.control.x - age.control.x - age.size.x - 4.0,
			sex.control.y - age.control.y - age.size.y - 4.0,
		);
		let mut drag = (i, Part::Resize(true, true), raw, false);
		let guides = smart_guides(&e, &placed, page, &mut drag, 1.0, Some(10.0));
		assert!((drag.2.x - raw.x - 4.0).abs() < 0.01, "right edge snaps");
		assert!((drag.2.y - raw.y - 4.0).abs() < 0.01, "bottom edge snaps");
		assert!(guides
			.lines
			.iter()
			.any(|line| { line.iter().all(|p| (p.x - sex.control.x).abs() < 0.01) }));
		assert!(guides
			.lines
			.iter()
			.any(|line| { line.iter().all(|p| (p.y - sex.control.y).abs() < 0.01) }));

		let mut off = (i, Part::Resize(true, true), raw, false);
		let guides = smart_guides(&e, &placed, page, &mut off, 1.0, None);
		assert_eq!(off.2, raw, "Snap off leaves the size alone");
		assert!(guides.lines.is_empty());
		let _ = std::fs::remove_file(path);
	}

	#[test]
	fn page_centre_snaps_and_returns_a_full_page_orange_line() {
		let (path, e, page_id) =
			placed_project("page-guide", &[("Age", FieldType::Number, (0.1, 0.1))]);
		let page = Rect::from_min_size(Pos2::ZERO, PAGE);
		let placed = page_fields(&e.form, page_id, page);
		let i = e.form.fields.iter().position(|f| f.def.name == "Age").unwrap();
		let at = placed[0].1;
		let raw = vec2(page.center().x + 2.0 - (at.control.x + at.size.x / 2.0), 0.0);
		let mut drag = (i, Part::Control, raw, false);
		let guides = smart_guides(&e, &placed, page, &mut drag, 1.0, Some(10.0));
		assert_eq!(drag.2.x, raw.x - 2.0, "2 px off centre snaps onto it");
		assert_eq!(PAGE_GUIDE, Color32::from_rgb(0xFF, 0xA5, 0x00));
		assert!(guides.page_lines.iter().any(|line| {
			line.iter().all(|p| p.x == page.center().x)
				&& line[0].y == page.top() && line[1].y == page.bottom()
		}));
		assert_eq!(prefer_page(Some(2.0), Some((-2.0, 40.0))), (Some(-2.0), Some(40.0)));
		let _ = std::fs::remove_file(path);
	}

	#[test]
	fn alt_shift_keeps_guides_and_shift_drag_moves_only_the_prompt() {
		assert!(!guides_enabled(egui::Modifiers { alt: true, ..Default::default() }));
		assert!(guides_enabled(egui::Modifiers {
			alt: true,
			shift: true,
			..Default::default()
		}));
		let (path, mut e, page_id) =
			placed_project("shift-prompt", &[("Age", FieldType::Number, (0.1, 0.1))]);
		let before = e.form.field("Age").unwrap().def.clone();
		let ctx = Context::default();
		let mut d = Designer { snap: false, zoom: Zoom::Fixed(1.0), ..Default::default() };
		frame(&ctx, &mut e, &mut d, vec![]);
		let from = ctx
			.read_response(
				egui::Id::unique(("designer-field", page_id, ids(&e, &["Age"])[0]))
					.with("Whole"),
			)
			.unwrap()
			.rect
			.min + vec2(2.0, 2.0);
		gesture_with(
			&ctx,
			&mut e,
			&mut d,
			from,
			// up and right, away from its own box (a question may not cover it)
			from + vec2(20.0, -10.0),
			egui::Modifiers { alt: true, shift: true, ..Default::default() },
		);
		let after = &e.form.field("Age").unwrap().def;
		let prompt = after.prompt_position.unwrap();
		let old_prompt = before.prompt_position.unwrap();
		assert!((prompt.0 - old_prompt.0 - 20.0 / PAGE.x as f64).abs() < 0.001);
		assert!(
			(prompt.1 - old_prompt.1 + 10.0 / PAGE.y as f64).abs() < 0.001,
			"prompt moved {} px",
			(prompt.1 - old_prompt.1) * PAGE.y as f64
		);
		// the box stays (to well under a pixel: it is stored as a fraction)
		assert!(((after.left - before.left) * PAGE.x as f64).abs() < 0.5);
		assert!(((after.top - before.top) * PAGE.y as f64).abs() < 0.5);
		let _ = std::fs::remove_file(path);
	}

	#[test]
	fn zoom_fits_both_canvas_dimensions_and_steps_through_fixed_scales() {
		use Zoom::{FitPage, FitWidth, Fixed};
		assert_eq!(zoom_step(Fixed(1.0), 1.0, true), Fixed(1.25));
		assert_eq!(zoom_step(Fixed(1.25), 1.25, false), Fixed(1.0));
		assert_eq!(zoom_step(FitWidth, 0.9, true), Fixed(1.0));
		assert_eq!(zoom_step(FitWidth, 0.9, false), Fixed(0.75));
		assert_eq!(zoom_step(Fixed(2.0), 2.0, true), Fixed(2.0));
		assert_eq!(zoom_step(Fixed(0.5), 0.5, false), Fixed(0.5));
		assert_eq!(zoom_step(FitWidth, 2.5, true), FitWidth);
		assert_eq!(zoom_step(FitPage, 0.3, false), FitPage);
		let available = vec2(624.0, 324.0);
		assert_eq!(Zoom::FitPage.scale(vec2(800.0, 1200.0), available), 0.25);
		assert_eq!(Zoom::FitPage.scale(vec2(1200.0, 500.0), available), 0.5);
	}

	#[test]
	fn dragging_near_another_field_snaps_into_line() {
		let (path, mut e, page_id) = placed_project(
			"guides",
			&[
				("Age", FieldType::Number, (0.1, 0.1)),
				("Sex", FieldType::Text, (0.4, 0.3)),
			],
		);
		let ctx = Context::default();
		let mut d = Designer { snap: true, zoom: Zoom::Fixed(1.0), ..Default::default() };
		d.grid.snap_prompt = false;
		d.grid.snap_field = false;
		frame(&ctx, &mut e, &mut d, vec![]);
		let age = ctx
			.read_response(
				egui::Id::unique(("designer-field", page_id, ids(&e, &["Age"])[0]))
					.with("Whole"),
			)
			.unwrap()
			.rect
			.min;
		// 4 px short of Sex's left edge, and well away vertically
		let from = age + vec2(2.0, 2.0);
		let to = from + vec2(0.3 * PAGE.x + 4.0, 0.12 * PAGE.y);
		gesture(&ctx, &mut e, &mut d, from, to);
		let x = |n: &str| e.form.field(n).unwrap().def.prompt_position.unwrap().0;
		assert!(
			((x("Age") - x("Sex")) * PAGE.x as f64).abs() < 1.0,
			"Age's question lines up with Sex's: {} vs {}",
			x("Age"),
			x("Sex")
		);
		let _ = std::fs::remove_file(path);
	}

	#[test]
	fn canvas_arrows_use_page_pixels_and_undo_a_held_key_together() {
		let (path, mut e, page_id) =
			placed_project("nudge", &[("Age", FieldType::Number, (0.1, 0.1))]);
		let ctx = Context::default();
		let mut d = Designer { zoom: Zoom::Fixed(0.5), ..Default::default() };
		d.grid.size = 12.0;
		let field = e.form.field("Age").unwrap().clone();
		frame(&ctx, &mut e, &mut d, vec![]);
		let prompt = ctx
			.read_response(
				egui::Id::unique(("designer-field", page_id, field.field_id))
					.with("Whole"),
			)
			.unwrap()
			.rect
			.center();
		gesture(&ctx, &mut e, &mut d, prompt, prompt);
		assert_eq!(d.selected, vec![field.field_id]);
		let arrow = |pressed, modifiers| Event::Key {
			key: egui::Key::ArrowRight,
			physical_key: None,
			pressed,
			repeat: false,
			modifiers,
		};
		let x = |e: &Entry| (e.form.field("Age").unwrap().def.left * PAGE.x as f64).round();
		for _ in 0..3 {
			frame(&ctx, &mut e, &mut d, vec![arrow(true, Default::default())]);
		}
		assert_eq!(x(&e), 81.0);
		assert_eq!(d.history.undo.len(), 1);
		frame(&ctx, &mut e, &mut d, vec![arrow(false, Default::default())]);
		let shift = egui::Modifiers::SHIFT;
		frame_with(&ctx, &mut e, &mut d, vec![arrow(true, shift)], shift);
		assert_eq!(x(&e), 93.0);
		assert_eq!(d.history.undo.len(), 2);
		d.history.step(&mut e, false).unwrap();
		assert_eq!(x(&e), 81.0);
		d.history.step(&mut e, false).unwrap();
		assert_eq!(e.form.field("Age"), Some(&field));

		// An arrow in a focused text box must leave the selected field alone.
		let input = RawInput {
			events: vec![arrow(false, shift), arrow(true, Default::default())],
			..Default::default()
		};
		ctx.run_ui(input, |ui| {
			ui.text_edit_singleline(&mut String::from("Question")).request_focus();
			designer(ui, &mut e, &mut d);
		})
		.textures_delta
		.clear();
		assert_eq!(e.form.field("Age"), Some(&field));
		std::fs::remove_file(path).unwrap();
	}

	#[test]
	fn undo_and_redo_new_questions_from_both_add_paths() {
		let (path, mut e, page_id) = placed_project("undo-question", &[]);
		let mut d = Designer::default();
		for (name, position) in
			[("Age", None), ("Town", Some((page_id, pos2(100.0, 200.0))))]
		{
			d.new_position = position;
			d.draft.name = name.into();
			d.draft.prompt = name.into();
			crate::design::save_draft(&mut e, &mut d).unwrap();
			let added = e.form.field(name).unwrap().clone();
			d.history.step(&mut e, false).unwrap();
			assert!(e.form.field(name).is_none());
			d.history.step(&mut e, true).unwrap();
			assert_eq!(e.form.field(name), Some(&added));
		}
		std::fs::remove_file(path).unwrap();
	}

	#[test]
	fn undo_keeps_a_new_question_with_rules_or_data() {
		use epi_data::project::{FieldValue, RuleKind};

		let (path, mut e, _) = placed_project(
			"undo-question-in-use",
			&[("Other", FieldType::Text, (0.1, 0.1))],
		);
		let mut d = Designer::default();
		d.draft.name = "Town".into();
		d.draft.prompt = "Town".into();
		crate::design::save_draft(&mut e, &mut d).unwrap();
		e.project
			.set_rule(&e.form, "Other", RuleKind::Calculate, Some(("Town", "")))
			.unwrap();
		assert!(d
			.history
			.step(&mut e, false)
			.unwrap_err()
			.to_string()
			.contains("has rules"));
		assert_eq!(d.history.undo.len(), 1);
		e.project.set_rule(&e.form, "Other", RuleKind::Calculate, None).unwrap();
		e.project
			.save(&e.form, None, &[("Town".into(), FieldValue::Text("Example".into()))])
			.unwrap();
		assert!(d
			.history
			.step(&mut e, false)
			.unwrap_err()
			.to_string()
			.contains("has data"));
		assert_eq!(e.project.values_in(&e.form, ids(&e, &["Town"])[0]).unwrap(), 1);
		assert!(d.history.redo.is_empty());
		std::fs::remove_file(path).unwrap();
	}

	#[test]
	fn arrange_matches_first_box_and_refuses_overlap() {
		let (path, mut e, page_id) = placed_project(
			"arrange",
			&[
				("Age", FieldType::Number, (0.1, 0.1)),
				("Sex", FieldType::Text, (0.4, 0.3)),
				("Town", FieldType::Text, (0.64, 0.3)),
			],
		);
		let mut town = e.form.field("Town").unwrap().clone();
		e.project
			.position_and_size(&mut town, (0.64, 0.3), (0.64, 0.33), (0.35, 0.03))
			.unwrap();
		e.reload().unwrap();
		let mut d = Designer { selected: ids(&e, &["Town", "Age"]), ..Default::default() };
		arrange(&mut e, &mut d, page_id, Arrange::MatchWidth).unwrap();
		assert!((e.form.field("Age").unwrap().def.width - 0.35).abs() < 1e-6);
		d.history.step(&mut e, false).unwrap();
		d.selected = ids(&e, &["Sex", "Town"]);
		arrange(&mut e, &mut d, page_id, Arrange::LineUp(true)).unwrap();
		assert_eq!(d.message, "That arrangement would overlap fields.");
		assert!(d.history.undo.is_empty());
		std::fs::remove_file(path).unwrap();
	}

	#[test]
	fn arrange_spaces_edges_evenly() {
		let field = |x, y, w| Placement {
			prompt: pos2(x, y),
			control: pos2(x, y),
			size: vec2(w, 10.0),
			label: Vec2::ZERO,
			single: true,
		};
		let fields = vec![
			(1, field(10.0, 20.0, 20.0)),
			(2, field(40.0, 30.0, 10.0)),
			(3, field(80.0, 40.0, 30.0)),
		];
		let spaced = line_or_space(fields.clone(), true, true);
		assert_eq!(spaced[1].1.control, pos2(50.0, 30.0));
		assert_eq!(spaced[2].1.control, fields[2].1.control);
		let aligned = line_or_space(fields, false, false);
		assert_eq!(aligned[2].1.control, pos2(80.0, 20.0));
	}

	#[test]
	fn band_selects_then_align_stack_and_same_width_undo() {
		let (path, mut e, page_id) = placed_project(
			"band",
			&[
				("Age", FieldType::Number, (0.1, 0.1)),
				("Sex", FieldType::Text, (0.4, 0.3)),
				("Town", FieldType::Text, (0.7, 0.6)),
			],
		);
		let ctx = Context::default();
		let mut d = Designer { snap: false, ..Default::default() };
		frame(&ctx, &mut e, &mut d, vec![]);
		// a box from the page's top left around Age and Sex, not Town
		let page = ctx
			.read_response(
				egui::Id::unique(("designer-field", page_id, ids(&e, &["Age"])[0]))
					.with("Whole"),
			)
			.unwrap()
			.rect
			.min - vec2(0.1 * PAGE.x, 0.1 * PAGE.y);
		let from = page + vec2(4.0, 4.0);
		let to = page + vec2(0.62 * PAGE.x, 0.40 * PAGE.y);
		gesture(&ctx, &mut e, &mut d, from, to);
		let mut chosen = d.selected.clone();
		chosen.sort();
		let mut expect = ids(&e, &["Age", "Sex"]);
		expect.sort();
		assert_eq!(chosen, expect);
		arrange(&mut e, &mut d, page_id, Arrange::Stack).unwrap();
		let age = e.form.field("Age").unwrap().clone();
		let sex = e.form.field("Sex").unwrap().clone();
		assert_eq!(
			age.def.prompt_position.unwrap().0,
			sex.def.prompt_position.unwrap().0,
			"same column"
		);
		assert!((age.def.left - sex.def.left).abs() < 1e-3, "boxes line up too");
		assert!(sex.def.prompt_position.unwrap().1 > age.def.top, "Sex below Age");
		// make Age wider, then same width (maximum) widens Sex too; undo puts it back
		let wide = age.def.prompt_position.unwrap();
		let mut a = age.clone();
		e.project
			.position_and_size(&mut a, wide, (age.def.left, age.def.top), (0.5, 0.03))
			.unwrap();
		e.reload().unwrap();
		arrange(&mut e, &mut d, page_id, Arrange::Width(true)).unwrap();
		assert!((e.form.field("Sex").unwrap().def.width - 0.5).abs() < 1e-6);
		d.history.step(&mut e, false).unwrap();
		assert!((e.form.field("Sex").unwrap().def.width - 0.2).abs() < 1e-6);
		let saved = Project::open(&path).unwrap().form("Cases").unwrap();
		assert!((saved.field("Sex").unwrap().def.width - 0.2).abs() < 1e-6);
		std::fs::remove_file(path).unwrap();
	}

	#[test]
	fn ungroup_keeps_members_in_place_and_undo_restores_the_box() {
		let (path, mut e, page) = placed_project(
			"ungroup",
			&[
				("Milk", FieldType::Text, (0.1, 0.1)),
				("Water", FieldType::Text, (0.2, 0.2)),
			],
		);
		let members = e.form.fields.clone();
		let mut d = Designer {
			selected: members.iter().map(|f| f.field_id).collect(),
			..Default::default()
		};
		arrange(&mut e, &mut d, page, Arrange::Group).unwrap();
		let group =
			e.form.fields
				.iter()
				.find(|f| f.def.kind == FieldType::Group)
				.unwrap()
				.clone();
		arrange(&mut e, &mut d, page, Arrange::Ungroup).unwrap();
		assert_eq!(e.form.fields, members);
		d.history.step(&mut e, false).unwrap();
		assert_eq!(e.form.field(&group.def.name), Some(&group));
		d.history.step(&mut e, true).unwrap();
		assert_eq!(e.form.fields, members);
		drop(e);
		std::fs::remove_file(path).unwrap();
	}

	#[test]
	fn group_moves_its_fields_and_takes_in_a_dropped_one() {
		let (path, mut e, page_id) = placed_project(
			"group",
			&[
				("Milk", FieldType::YesNo, (0.1, 0.2)),
				("Water", FieldType::YesNo, (0.1, 0.3)),
				("Ham", FieldType::YesNo, (0.6, 0.6)),
			],
		);
		let mut d = Designer { snap: false, ..Default::default() };
		d.selected = ids(&e, &["Milk", "Water"]);
		arrange(&mut e, &mut d, page_id, Arrange::Group).unwrap();
		let group =
			e.form.fields
				.iter()
				.find(|f| f.def.kind == FieldType::Group)
				.unwrap()
				.clone();
		assert_eq!(group.def.choices, vec!["Milk".to_string(), "Water".to_string()]);
		let page = Rect::from_min_size(Pos2::ZERO, PAGE);
		let placed = page_fields(&e.form, page_id, page);
		let gi = e.form.fields.iter().position(|f| f.field_id == group.field_id).unwrap();
		d.selected.clear();
		// drag the group's title 40 px right: Milk and Water go with it
		let moves = dragged_places(
			&e,
			&d,
			page,
			&placed,
			(gi, Part::Whole, vec2(40.0, 0.0), true),
		);
		assert_eq!(moves.len(), 3);
		save_places(&mut e, &mut d, page, page_id, &moves).unwrap();
		e.reload().unwrap();
		let milk = e.form.field("Milk").unwrap();
		assert!((milk.def.left * PAGE.x as f64 - (0.1 * PAGE.x as f64 + 40.0)).abs() < 0.5);
		// drop Ham inside the box: it joins; take Water out: it leaves
		let placed = page_fields(&e.form, page_id, page);
		let g = e.form.fields.iter().find(|f| f.def.kind == FieldType::Group).unwrap();
		let inside = point(page, (g.def.left, g.def.top)) + vec2(20.0, 30.0);
		let hi = e.form.fields.iter().position(|f| f.def.name == "Ham").unwrap();
		let ham = placed.iter().find(|(k, _)| *k == hi).unwrap().1;
		let wi = e.form.fields.iter().position(|f| f.def.name == "Water").unwrap();
		let water = placed.iter().find(|(k, _)| *k == wi).unwrap().1;
		let changes = vec![
			(hi, ham.moved(inside - ham.control)),
			(wi, water.moved(vec2(0.0, 500.0))),
		];
		save_places(&mut e, &mut d, page, page_id, &changes).unwrap();
		let saved = Project::open(&path).unwrap().form("Cases").unwrap();
		let g = saved.fields.iter().find(|f| f.def.kind == FieldType::Group).unwrap();
		assert_eq!(g.def.choices, vec!["Milk".to_string(), "Ham".to_string()]);
		// undo puts the list back too
		d.history.step(&mut e, false).unwrap();
		let g = e.form.fields.iter().find(|f| f.def.kind == FieldType::Group).unwrap();
		assert_eq!(g.def.choices, vec!["Milk".to_string(), "Water".to_string()]);
		std::fs::remove_file(path).unwrap();
	}

	#[test]
	fn unsuccessful_multi_field_paste_leaves_no_fields_or_undo_step() {
		let (path, mut e, page) = placed_project("partial-paste", &[]);
		let text = FieldDef::new("Age", "Age", FieldType::Number);
		let mut mirror = FieldDef::new("Repeat", "Repeat", FieldType::Mirror);
		mirror.mirror_of = Some("DeletedSource".into());
		let mut d = Designer { clipboard: vec![text, mirror], ..Default::default() };
		let _z = set_zoom(1.5);
		assert!(paste(&mut e, &mut d, page, pos2(120.0, 150.0)).is_err());
		assert!(Project::open(&path).unwrap().form("Cases").unwrap().fields.is_empty());
		assert!(d.history.undo.is_empty());
		d.clipboard.pop();
		paste(&mut e, &mut d, page, pos2(120.0, 150.0)).unwrap();
		assert!(e.form.field("Age1").is_some());
		std::fs::remove_file(path).unwrap();
	}

	#[test]
	fn undo_delete_restores_tab_order_and_earlier_layout_history_after_reload() {
		let (path, mut e, page) = placed_project(
			"undo-reload-order",
			&[
				("First", FieldType::Text, (0.1, 0.1)),
				("Middle", FieldType::Number, (0.2, 0.2)),
				("Last", FieldType::Text, (0.3, 0.3)),
			],
		);
		let field = e.form.field("Middle").unwrap().clone();
		e.project.set_tab_position(&e.form, &field, 0).unwrap();
		e.reload().unwrap();
		let original = e.form.field("Middle").unwrap().clone();
		let mut moved = original.clone();
		e.project.position_field(&mut moved, (0.4, 0.4), (0.5, 0.4)).unwrap();
		let mut d = Designer::default();
		d.history.record(original.clone(), &moved);
		e.reload().unwrap();
		d.selected = vec![original.field_id];
		arrange(&mut e, &mut d, page, Arrange::Delete).unwrap();
		e.reload().unwrap();
		d.history.step(&mut e, false).unwrap();
		assert_eq!(e.form.field("Middle"), Some(&moved));
		d.history.step(&mut e, false).unwrap();
		assert_eq!(e.form.field("Middle"), Some(&original));
		std::fs::remove_file(path).unwrap();
	}

	#[test]
	fn an_error_covers_no_other_question() {
		let page = Rect::from_min_size(Pos2::ZERO, vec2(780.0, 1016.0));
		let date = Rect::from_min_size(pos2(200.0, 100.0), vec2(120.0, 24.0));
		let race = Rect::from_min_size(pos2(200.0, 130.0), vec2(300.0, 24.0));
		let size = vec2(240.0, 16.0);
		let at = |others: &[Rect]| {
			Rect::from_min_size(note_place(page, date, size, others).1, size)
		};
		assert!(at(&[]).top() > date.bottom(), "under the box when there is room");
		let beside = at(&[race]);
		assert!(beside.left() > date.right() && !beside.intersects(race));
		let sex = Rect::from_min_size(pos2(330.0, 100.0), vec2(200.0, 24.0));
		assert!(at(&[race, sex]).bottom() < date.top(), "above");
	}

	#[test]
	fn a_long_question_wraps_beside_its_box() {
		let (path, mut e, page_id) = placed_project("long-question", &[]);
		let text = "In the three days before the illness, how many meals were eaten away from home?";
		let mut def = FieldDef::new("Meals", text, FieldType::Number);
		def.prompt_position = Some((0.1, 0.3));
		(def.left, def.top) = (0.4, 0.3);
		e.project.add_field("Cases", page_id, &def).unwrap();
		e.reload().unwrap();
		let ctx = Context::default();
		let mut d = Designer::default();
		let mut out = ctx.run_ui(
			RawInput {
				screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 1200.0))),
				..Default::default()
			},
			|ui| designer(ui, &mut e, &mut d),
		);
		out.textures_delta.clear();
		let size = out
			.shapes
			.iter()
			.find_map(|s| match &s.shape {
				egui::Shape::Text(t) if t.galley.text() == text => Some(t.galley.size()),
				_ => None,
			})
			.unwrap();
		assert!(size.x <= 0.3 * PAGE.x && size.y > 30.0, "{size:?}");
		std::fs::remove_file(path).unwrap();
	}

	#[test]
	fn a_copy_covers_no_other_question() {
		let page = Rect::from_min_size(Pos2::ZERO, vec2(780.0, 1016.0));
		let name = Rect::from_min_size(pos2(20.0, 20.0), vec2(300.0, 24.0));
		let sex = name.translate(vec2(308.0, 0.0));
		let below = name.translate(vec2(0.0, 32.0));
		let by = free_offset(page, name, 8.0, &[name, sex, below], &[]).unwrap();
		assert_eq!(by, vec2(0.0, 64.0));
		// not across the edge of a group box either
		let group = Rect::from_min_size(pos2(10.0, 10.0), vec2(640.0, 90.0));
		let by = free_offset(page, name, 8.0, &[name, sex, below], &[group]).unwrap();
		let copy = name.translate(by);
		assert!(!group.intersects(copy) || group.contains_rect(copy), "{copy:?}");
		// nothing free in line: somewhere else on the page
		let column = Rect::from_min_max(pos2(0.0, 0.0), pos2(400.0, 1016.0));
		let short = Rect::from_min_size(pos2(200.0, 20.0), vec2(190.0, 24.0));
		let row = Rect::from_min_max(pos2(0.0, 0.0), pos2(780.0, 60.0));
		let by = free_offset(page, short, 8.0, &[column, row], &[]).unwrap();
		let copy = short.translate(by);
		let inside = copy.shrink(1.0);
		assert!(!inside.intersects(column) && !inside.intersects(row), "{copy:?}");
	}

	#[test]
	fn one_click_shows_the_question_in_open_properties() {
		let (path, mut e, page) = placed_project(
			"click-properties",
			&[
				("Age", FieldType::Number, (0.1, 0.1)),
				("Sex", FieldType::Text, (0.4, 0.4)),
			],
		);
		let mut d = Designer { panel: true, ..Default::default() };
		let area = Rect::from_min_size(Pos2::ZERO, PAGE);
		let click = |e: &mut Entry, d: &mut Designer, name: &str| {
			let i = e.form.fields.iter().position(|f| f.def.name == name).unwrap();
			let placed = page_fields(&e.form, page, area);
			let g = Gestures { click: Some((i, false)), ..Default::default() };
			handle_gestures(e, d, area, page, &placed, g);
		};
		click(&mut e, &mut d, "Age");
		assert_eq!(d.draft.name, "Age");
		click(&mut e, &mut d, "Sex");
		assert_eq!(d.draft.name, "Sex");
		assert_eq!(d.selected, ids(&e, &["Sex"]));
		std::fs::remove_file(path).unwrap();
	}

	#[test]
	fn duplicate_uses_unique_names_and_keeps_the_clipboard() {
		let (path, mut e, page) = placed_project(
			"duplicate",
			&[
				("Age", FieldType::Number, (0.1, 0.1)),
				("Age1", FieldType::Number, (0.4, 0.4)),
			],
		);
		e.project
			.set_rule(
				&e.form,
				"Age",
				epi_data::project::RuleKind::Default,
				Some(("42", "")),
			)
			.unwrap();
		e.project
			.save(
				&e.form,
				None,
				&[("Age".into(), epi_data::project::FieldValue::Number(42.0))],
			)
			.unwrap();
		let age = e.form.field("Age").unwrap().clone();
		let mut d = Designer {
			selected: vec![age.field_id],
			clipboard: vec![e.form.field("Age1").unwrap().def.clone()],
			..Default::default()
		};
		duplicate(&mut e, &mut d, page).unwrap();
		let copy = e.form.field("Age2").unwrap();
		assert_eq!(d.selected, vec![copy.field_id]);
		assert_eq!(copy.def.prompt, age.def.prompt);
		assert!(copy.def.left > age.def.left + age.def.width);
		assert_eq!(d.clipboard[0].name, "Age1");
		assert_eq!(e.project.values_in(&e.form, copy.field_id).unwrap(), 0);
		assert_eq!(e.project.values_in(&e.form, age.field_id).unwrap(), 1);
		let rules = e.project.rules(&e.form).unwrap();
		assert_eq!(rules.len(), 1);
		assert_eq!(rules[0].field, "Age");
		d.history.step(&mut e, false).unwrap();
		assert!(e.form.field("Age2").is_none());
		std::fs::remove_file(path).unwrap();
	}

	#[test]
	fn paste_several_keeps_layout_renames_group_and_undo_removes() {
		let (path, mut e, page_id) = placed_project(
			"paste",
			&[
				("Age", FieldType::Number, (0.1, 0.1)),
				("Sex", FieldType::Text, (0.1, 0.2)),
			],
		);
		let mut d = Designer { snap: false, ..Default::default() };
		d.selected = ids(&e, &["Age", "Sex"]);
		arrange(&mut e, &mut d, page_id, Arrange::Group).unwrap();
		d.selected = e.form.fields.iter().map(|f| f.field_id).collect();
		arrange(&mut e, &mut d, page_id, Arrange::Copy).unwrap();
		assert_eq!(d.clipboard.len(), 3);
		paste(&mut e, &mut d, page_id, pos2(300.0, 500.0)).unwrap();
		let (a, s) = (
			e.form.field("Age1").unwrap().clone(),
			e.form.field("Sex1").unwrap().clone(),
		);
		let gap = |f: &StoredField| f.def.prompt_position.unwrap().1;
		assert!(((gap(&s) - gap(&a)) - 0.1).abs() < 1e-3, "kept 0.1 apart");
		// the copy of Group1 is Group2, and lists the copies
		let copy = e.form.field("Group2").unwrap();
		assert!(copy.def.choices.contains(&"Age1".to_string())
			&& copy.def.choices.contains(&"Sex1".to_string()));
		assert_eq!(d.selected.len(), 3);
		d.history.step(&mut e, false).unwrap();
		assert!(e.form.field("Age1").is_none() && e.form.field("Group2").is_none());
		d.history.step(&mut e, true).unwrap();
		assert!(Project::open(&path)
			.unwrap()
			.form("Cases")
			.unwrap()
			.field("Sex1")
			.is_some());
		// delete an empty field, then undo brings it back where it was
		let before = e.form.field("Sex1").unwrap().def.clone();
		d.selected = ids(&e, &["Sex1"]);
		arrange(&mut e, &mut d, page_id, Arrange::Delete).unwrap();
		assert!(e.form.field("Sex1").is_none());
		d.history.step(&mut e, false).unwrap();
		let back = &e.form.field("Sex1").unwrap().def;
		assert_eq!(
			(back.left, back.top, back.prompt_position),
			(before.left, before.top, before.prompt_position)
		);
		std::fs::remove_file(path).unwrap();
	}

	#[test]
	fn picture_page_uses_dark_ink_in_a_dark_window() {
		let ctx = Context::default();
		ctx.set_theme(egui::ThemePreference::Dark);
		let image = Background { image: Some(vec![]), color: None, layout: "None".into() };
		ctx.run_ui(RawInput::default(), |ui| {
			let page = ui.max_rect();
			assert!(ui.visuals().dark_mode);
			paint_background(ui, page, Some(&image));
			assert!(!ui.visuals().dark_mode);
			let dark = Background { color: Some(0xff101010), ..image.clone() };
			paint_background(ui, page, Some(&dark));
			assert!(ui.visuals().dark_mode);
		})
		.textures_delta
		.clear();
	}

	#[test]
	fn background_fonts_and_label_align_round_trip() {
		use epi_data::project::{Background, FontSpec};
		let (path, mut e, page_id) =
			placed_project("format", &[("Age", FieldType::Number, (0.1, 0.1))]);
		let mut png = Vec::new();
		image::DynamicImage::new_rgba8(4, 3)
			.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
			.unwrap();
		let b = Background {
			color: Some(0xFFFF_EEDD),
			image: Some(png.clone()),
			layout: "Tile".into(),
		};
		e.project.set_background(page_id, Some(&b)).unwrap();
		e.project.set_label_align(&mut e.form, true).unwrap();
		let mut def = e.form.field("Age").unwrap().def.clone();
		def.prompt_font = Some(FontSpec::new("Segoe UI", "Bold, Italic", 12.0));
		def.control_font = Some(FontSpec::new("Courier New", "Regular", 9.0));
		let id = e.form.field("Age").unwrap().field_id;
		e.project.update_field(&e.form, id, &def).unwrap();
		let form = Project::open(&path).unwrap().form("Cases").unwrap();
		assert_eq!(form.pages[0].background.as_ref(), Some(&b));
		assert!(form.label_beside);
		let age = &form.field("Age").unwrap().def;
		assert_eq!(age.prompt_font, def.prompt_font);
		assert_eq!(age.control_font, def.control_font);
		assert!(age.prompt_font.as_ref().unwrap().bold()
			&& age.prompt_font.as_ref().unwrap().italic());
		// 12 pt at 96 dpi, drawn as wide as Segoe UI
		assert_eq!(
			font_of(age.prompt_font.as_ref(), "Age").size,
			16.0 * family_width("Segoe UI")
		);
		// a new field with Horizontal alignment gets its box to the right
		let mut new = epi_data::project::FieldDef::new("Town", "Town", FieldType::Text);
		place_new(
			&form,
			&mut new,
			pos2(100.0, 100.0),
			Snap { step: 8.0, on: false, prompt: true, field: true },
		);
		assert!(new.left > new.prompt_position.unwrap().0);
		assert!((new.top - new.prompt_position.unwrap().1).abs() < 1e-9);
		// clearing the background leaves a plain page
		e.project.set_background(page_id, None).unwrap();
		let form = Project::open(&path).unwrap().form("Cases").unwrap();
		assert_eq!(form.pages[0].background, None);
		std::fs::remove_file(path).unwrap();
	}
}
