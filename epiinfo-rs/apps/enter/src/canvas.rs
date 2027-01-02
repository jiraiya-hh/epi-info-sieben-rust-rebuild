//! The Form Designer's page, as Epi Info 7's MakeView canvas: positions are
//! fractions of the page size, fonts are points at 96 dpi, and a group is a
//! titled box whose List names the fields inside it.
mod arrange;
mod entry;
mod guides;
mod history;
mod keys;
mod paint;
mod place;
mod settings;
mod view;

pub(crate) use arrange::*;
pub(crate) use entry::*;
use guides::*;
pub(crate) use keys::*;
pub(crate) use paint::*;
pub(crate) use place::*;
pub use settings::*;
use view::*;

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

/// How a move snaps to the grid.
#[derive(Clone, Copy)]
pub(super) struct Snap {
	step: f32,
	on: bool,
	prompt: bool,
	field: bool,
	/// Held by a guide, across and down: that place is exact already.
	held: [bool; 2],
}

impl Snap {
	pub(super) fn of(d: &Designer) -> Snap {
		Snap {
			step: d.grid.size.max(2.0) * zoom(),
			on: d.snap,
			prompt: d.grid.snap_prompt,
			field: d.grid.snap_field,
			held: [false; 2],
		}
	}

	fn point(self, page: Rect, p: Pos2) -> Pos2 {
		let q = p - page.min;
		let on_grid = |v: f32, held: bool| {
			if held {
				v
			} else {
				(v / self.step).round() * self.step
			}
		};
		page.min + vec2(on_grid(q.x, self.held[0]), on_grid(q.y, self.held[1]))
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

/// Epi Info 7 keeps font sizes in points; its canvas is drawn at 96 dpi.
const DEFAULT_POINTS: f64 = 10.0;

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

/// A page as the Designer lays it out, in Epi Info 7's pixels: for each
/// field its question's box, its own box, and whether it is one box only
/// (a label, group, related-form button or Epi Info 7 check box).
pub(super) struct Laid {
	pub index: usize,
	pub prompt: Rect,
	pub control: Rect,
	pub single: bool,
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

/// A Format menu dialog that is open.
#[derive(Clone, Debug, PartialEq)]
pub enum Format {
	PageSetup,
	Grid,
	Background { draft: Background, all_pages: bool },
	Font { input: bool, font: FontSpec },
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

/// What a drag takes hold of.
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

/// A drag in progress on the canvas, or just let go.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Drag {
	field: usize,
	part: Part,
	/// How far on the page so far.
	by: Vec2,
	done: bool,
	/// Ctrl (⌘) held: the questions stay, and copies go with the pointer.
	copy: bool,
	/// Held by a guide, or by Shift, across and down.
	held: [bool; 2],
}

impl Drag {
	fn new(field: usize, part: Part, by: Vec2) -> Drag {
		Drag { field, part, by, done: false, copy: false, held: [false; 2] }
	}
}

/// What happened to fields this frame.
#[derive(Default)]
struct Gestures {
	drag: Option<Drag>,
	click: Option<(usize, bool)>,
	double: Option<usize>,
	action: Option<(usize, FieldAction)>,
	arrange: Option<Arrange>,
	tab: Option<usize>,
	group_hover: Option<i64>,
}

/// What the guides show: alignment lines between fields that line up, and
/// equal-spacing marks in gaps of the same size.
#[derive(Default)]
struct Guides {
	lines: Vec<[Pos2; 2]>,
	page_lines: Vec<[Pos2; 2]>,
	gaps: Vec<[Pos2; 2]>,
}

/// The form designer: its toolbar, and the page where questions are placed with
/// the mouse and the keyboard.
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
	full_keys(ui, d);
	let paper = page_size(&e.form);
	take_space(ui);
	let anchor = zoom_input(ui, d, paper);
	let z = d.zoom.scale(paper, ui.available_size());
	let _z = set_zoom(z);
	// each page keeps its own place, so a new form starts at its top
	let mut area = egui::ScrollArea::both().id_salt(("design-page", page_id));
	if let Some(offset) = kept_spot(ui, page_id, z, paper, d.zoom, anchor) {
		area = area.scroll_offset(offset);
	}
	let shown = area.show(ui, |ui| {
		let (page, response) = ui.allocate_exact_size(
			(page_size(&e.form) * z).round(),
			Sense::click_and_drag(),
		);
		keep_keys(ui.ctx(), response.id, !d.selected.is_empty() || !d.clipboard.is_empty());
		let panning = pan(ui);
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
		if !panning {
			interact(ui, e, d, page, &placed, &mut g);
		}
		// Alt held: no guides; Alt+Shift keeps them, as draw.io does
		let free = ui.input(|x| !guides_enabled(x.modifiers));
		let reach = d.snap.then_some(d.grid.size);
		if let Some(drag) = &mut g.drag {
			if ui.input(|x| x.modifiers.shift) {
				straighten(drag);
			}
			if !drag.done {
				scroll_at_edge(ui);
			}
		}
		let guides =
			g.drag.as_mut().filter(|_| !free).map(|drag| {
				smart_guides(e, &d.selected, &placed, page, drag, z, reach)
			});
		g.tab = paint_page(ui, e, d, page, &placed, g.drag);
		if let Some(id) = g.group_hover.filter(|_| g.drag.is_none()) {
			paint_group_move(ui, &e.form, d, &placed, id);
		}
		if let (Some(guides), Some(drag)) = (&guides, g.drag) {
			paint_guides(ui, e, &d.selected, page, &placed, guides, drag);
		}
		ghost(ui, d, page, page_id, z);
		quick_card(ui, e, d, page, page_id, z);
		if !panning {
			band_select(ui, e, d, &response, &placed);
			page_click(ui, e, d, &response, page, page_id);
		}
		page_menu(&response, e, d, page_id);
		if (response.clicked()
			|| response.drag_stopped()
			|| g.click.is_some() || g.drag.is_some_and(|drag| drag.done))
			&& !egui::Popup::is_any_open(ui.ctx())
			&& !response.has_focus()
		{
			response.request_focus();
			d.history.nudging = false;
		}
		handle_gestures(e, d, page, page_id, &placed, g);
		clipboard_input(ui, e, d, &response, page_id);
		edit_input(ui, e, d, &response, (page, page_id), &placed);
		nudge_input(ui, e, d, &response, page_id);
	});
	remember_view(ui, page_id, z, shown.state.clamped_offset(), shown.inner_rect);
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

/// The Arrange menu, shown when several questions or a group are selected.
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

/// The designer's toolbar: add a field, format, page size, tab order, zoom,
/// preview, undo and redo, and a hint about the selection.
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
		let now = ZOOMS.iter().find(|(_, v)| *v == d.zoom).map(|(n, _)| tr(n).to_string());
		let now = now.unwrap_or_else(|| match d.zoom {
			Zoom::Fixed(scale) => format!("{:.0}%", scale * 100.0),
			_ => tr("Zoom").into(),
		});
		egui::ComboBox::from_id_salt("designer-zoom").selected_text(now).width(90.0).show_ui(ui, |ui| {
			for &(name, value) in ZOOMS {
				ui.selectable_value(&mut d.zoom, value, tr(name));
			}
		});
		full_screen_button(ui, d);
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
		let more = tr("Ctrl-drag copies. While dragging, Shift keeps a straight line, Alt leaves the guides and Esc puts everything back. \
			 Hold Space and drag to move the page; Ctrl and the wheel zoom.");
		ui.add(egui::Label::new(hint).truncate())
			.on_hover_text(format!("{add_field}\n{gestures}\n{more}"));
		toolbar_arrange(ui, e, d, page_id);
	});
}

/// The page on the whole screen, and back.
fn full_screen_button(ui: &mut Ui, d: &mut Designer) {
	let (label, hint) = if d.full {
		("Leave full screen", "Back to the window (Esc or F11)")
	} else {
		("Full screen", "Only the page and its tools, on the whole screen (F11)")
	};
	if ui.button(tr(label)).on_hover_text(tr(hint)).clicked() {
		set_full(ui.ctx(), d, !d.full);
	}
}

fn set_full(ctx: &egui::Context, d: &mut Designer, full: bool) {
	d.full = full;
	ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(full));
}

/// F11 goes to the full screen and back. Esc goes back too, when there is
/// nothing else for it to close.
fn full_keys(ui: &Ui, d: &mut Designer) {
	let busy =
		d.quick || d.panel
			|| d.format.is_some() || d.tabs.next.is_some()
			|| d.check_code.is_some()
			|| typing(ui.ctx()) || ui.input(|i| i.pointer.any_down())
			|| egui::Popup::is_any_open(ui.ctx());
	let none = egui::Modifiers::NONE;
	let f11 = ui.input_mut(|i| i.consume_key(none, egui::Key::F11));
	if f11 || (d.full && !busy && ui.input(|i| i.key_pressed(egui::Key::Escape))) {
		set_full(ui.ctx(), d, !d.full);
	}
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

#[cfg(test)]
mod tests;
