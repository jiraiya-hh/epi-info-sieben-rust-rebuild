//! Page coordinates follow the original Form Designer: fractions of the page size.
use super::{cell_input, cell_prompt, Designer, Entry, Extra};
use eframe::egui::{self, pos2, vec2, Pos2, Rect, Sense, Ui, UiBuilder, Vec2};
use epi_data::project::{FieldType, Form, StoredField};

const GRID: f32 = 8.0;
#[cfg(test)]
const PAGE: Vec2 = vec2(780.0, 1016.0);
const PROMPT: Vec2 = vec2(180.0, 28.0);
#[cfg(test)]
const INPUT: Vec2 = vec2(240.0, 28.0);

fn point(page: Rect, (x, y): (f64, f64)) -> Pos2 {
	page.min + vec2(x as f32 * page.width(), y as f32 * page.height())
}

fn fraction(page: Rect, p: Pos2) -> (f64, f64) {
	(((p.x - page.left()) / page.width()) as f64, ((p.y - page.top()) / page.height()) as f64)
}

#[derive(Clone, Copy)]
struct Placement {
	prompt: Pos2,
	control: Pos2,
	size: Vec2,
}

fn control_size(page: Rect, def: &epi_data::project::FieldDef) -> Vec2 {
	let dimension = |fraction: f64, length: f32, fallback: f32| {
		if fraction.is_finite() && fraction > 0.0 {
			(fraction as f32 * length).clamp(1.0, length)
		} else {
			fallback.min(length)
		}
	};
	vec2(dimension(def.width, page.width(), 240.0), dimension(def.height, page.height(), 28.0))
}

impl Placement {
	fn read(page: Rect, field: &StoredField) -> Option<Self> {
		Some(Self {
			prompt: point(page, field.def.prompt_position?),
			control: point(page, (field.def.left, field.def.top)),
			size: control_size(page, &field.def),
		})
	}

	fn shift(self, page: Rect, delta: Vec2, prompt_only: bool, snap: bool) -> Self {
		let anchor = if prompt_only { self.prompt } else { self.control };
		let mut target = anchor + delta;
		if snap {
			let p = target - page.min;
			target = page.min
				+ vec2((p.x / GRID).round() * GRID, (p.y / GRID).round() * GRID);
		}
		let mut min = page.min - self.prompt;
		let mut max = page.max - PROMPT - self.prompt;
		if !prompt_only {
			min = min.max(page.min - self.control);
			max = max.min(page.max - self.size - self.control);
		}
		let movement = (target - anchor).max(min).min(max);
		Self {
			size: self.size,
			prompt: self.prompt + movement,
			control: if prompt_only { self.control } else { self.control + movement },
		}
	}
}

fn single(kind: FieldType) -> bool {
	matches!(kind, FieldType::Label | FieldType::Group | FieldType::Related)
}

// Match the visible label for short prompts such as "Age".
fn prompt_width(def: &epi_data::project::FieldDef) -> f32 {
	let label = if def.prompt.is_empty() { &def.name } else { &def.prompt };
	(16.0 + 9.0 * label.chars().count() as f32).min(PROMPT.x)
}

fn initial(page: Rect, def: &epi_data::project::FieldDef) -> Placement {
	let offset = if single(def.kind) { 0.0 } else { prompt_width(def) + 8.0 };
	Placement {
		prompt: page.min,
		control: page.min + vec2(offset, 0.0),
		size: control_size(page, def),
	}
}

// Pick the closest legal position on one of the four sides of the input.
fn keep_near(page: Rect, target: Pos2, size: Vec2, box_rect: Rect) -> Pos2 {
	const GAP: f32 = 48.0;
	const PAD: f32 = 4.0;
	let bounds = Rect::from_min_max(page.min, page.max - size);
	let left = box_rect.left() - size.x;
	let above = box_rect.top() - size.y;
	let right = box_rect.right();
	let below = box_rect.bottom();
	let regions = [
		Rect::from_min_max(pos2(left - GAP, above), pos2(left - PAD, below)),
		Rect::from_min_max(pos2(right + PAD, above), pos2(right + GAP, below)),
		Rect::from_min_max(pos2(left, above - GAP), pos2(right, above - PAD)),
		Rect::from_min_max(pos2(left, below + PAD), pos2(right, below + GAP)),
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

fn page_size(form: &Form) -> Vec2 {
	let (w, h) = form.paper;
	if form.landscape {
		vec2(h as f32, w as f32)
	} else {
		vec2(w as f32, h as f32)
	}
}

fn paper_menu(ui: &mut Ui, e: &mut Entry, d: &mut Designer) {
	let mut paper = e.form.paper;
	let mut landscape = e.form.landscape;
	let name = PAPERS.iter().find(|(_, s)| *s == paper).map_or("Custom", |(name, _)| *name);
	ui.menu_button(format!("Page setup · {name}"), |ui| {
		egui::ComboBox::from_label("Paper size").selected_text(name).show_ui(ui, |ui| {
			for &(label, dimensions) in PAPERS {
				ui.selectable_value(&mut paper, dimensions, label);
			}
		});
		ui.horizontal(|ui| {
			ui.selectable_value(&mut landscape, false, "Portrait");
			ui.selectable_value(&mut landscape, true, "Landscape");
		});
	});
	if (paper, landscape) != (e.form.paper, e.form.landscape) {
		if let Err(err) = e.project.set_paper(&mut e.form, paper, landscape) {
			d.message = err.to_string();
		}
	}
}

pub(super) fn place_new(form: &Form, def: &mut epi_data::project::FieldDef, pos: Pos2, snap: bool) {
	let page = Rect::from_min_size(Pos2::ZERO, page_size(form));
	let at = initial(page, def).shift(page, pos.to_vec2(), false, snap);
	def.prompt_position = Some(fraction(page, at.prompt));
	(def.left, def.top) = fraction(page, at.control);
}

fn grid_dots(ui: &Ui, page: Rect) {
	let visible = page.intersect(ui.clip_rect());
	let offset = visible.min - page.min;
	let first = page.min + vec2((offset.x / GRID).ceil(), (offset.y / GRID).ceil()) * GRID;
	let color = ui.visuals().weak_text_color().gamma_multiply(0.45);
	let mut mesh = egui::Mesh::default();
	let mut y = first.y;
	while y <= visible.bottom() {
		let mut x = first.x;
		while x <= visible.right() {
			mesh.add_colored_rect(
				Rect::from_center_size(pos2(x, y), Vec2::splat(1.0)),
				color,
			);
			x += GRID;
		}
		y += GRID;
	}
	ui.painter().add(mesh);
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
		if ui.checkbox(&mut self.show, "Show Tab Order").changed() {
			self.next = None;
			self.anchor = false;
			ui.close();
		}
		for (label, anchor) in
			[("Start New Tab Order", false), ("Continue Tab Order", true)]
		{
			if ui.button(label).clicked() {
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
		.map(|p| (p.prompt.y + PROMPT.y).max(p.control.y + p.size.y))
		.fold(page.top(), f32::max)
		+ 12.0;
	let mut placed: Vec<_> = fields
		.into_iter()
		.map(|(i, f)| {
			let at = Placement::read(page, f).unwrap_or_else(|| {
				let mut at = initial(page, &f.def);
				let delta = vec2(12.0, row - page.top());
				at.prompt += delta;
				at.control += delta;
				row += at.size.y.max(PROMPT.y) + 6.0;
				at
			});
			(i, at)
		})
		.collect();
	placed.sort_by_key(|(i, _)| *i); // register input widgets in saved tab order
	placed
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
		egui::Color32::from_rgb(178, 34, 34)
	} else {
		egui::Color32::BLACK
	};
	ui.painter().rect_filled(rect, 0.0, color);
	ui.painter().text(
		rect.center(),
		egui::Align2::CENTER_CENTER,
		label,
		egui::FontId::proportional(14.0),
		egui::Color32::WHITE,
	);
	if !editing {
		return false;
	}
	let control = Rect::from_min_size(place.control, place.size).union(rect);
	let prompt = Rect::from_min_size(place.prompt, vec2(prompt_width(&field.def), PROMPT.y));
	let id = egui::Id::unique(("designer-tab-order", field.page_id, field.field_id));
	ui.interact(control, id, Sense::click()).clicked()
		|| ui.interact(prompt, id.with("prompt"), Sense::click()).clicked()
}

#[derive(Default)]
pub struct History {
	undo: Vec<(StoredField, StoredField)>,
	redo: Vec<(StoredField, StoredField)>,
}

impl History {
	fn record(&mut self, before: StoredField, after: &StoredField) {
		if before != *after {
			self.undo.push((before, after.clone()));
			self.redo.clear();
		}
	}

	fn step(&mut self, e: &mut Entry, redo: bool) -> Result<(), epi_data::DataError> {
		let (from, to) = if redo {
			(&mut self.redo, &mut self.undo)
		} else {
			(&mut self.undo, &mut self.redo)
		};
		let Some((before, after)) = from.last() else { return Ok(()) };
		let (expected, target) = if redo { (before, after) } else { (after, before) };
		let fresh = e.project.form(&e.form.name)?;
		if fresh.field(&expected.def.name) != Some(expected) {
			return Err(epi_data::DataError::Format(
				"The field has changed since this action.".into(),
			));
		}
		e.project.restore_layout(target)?;
		to.push(from.pop().unwrap());
		e.reload()
	}

	fn toolbar(&mut self, ui: &mut Ui, e: &mut Entry) -> Result<(), epi_data::DataError> {
		for (label, key, redo, available) in [
			("Undo", egui::Key::Z, false, !self.undo.is_empty()),
			("Redo", egui::Key::Y, true, !self.redo.is_empty()),
		] {
			let clicked = ui.add_enabled(available, egui::Button::new(label)).clicked();
			if available
				&& (clicked
					|| ui.input_mut(|i| {
						i.consume_key(egui::Modifiers::CTRL, key)
					})) {
				return self.step(e, redo);
			}
		}
		Ok(())
	}
}

#[derive(Clone, Copy)]
enum FieldAction {
	Properties,
	Delete,
	Copy,
	Cut,
	Align,
}

fn field_menu(r: &egui::Response) -> Option<FieldAction> {
	let mut action = None;
	r.context_menu(|ui| {
		for (label, value) in [
			("Properties", FieldAction::Properties),
			("Delete", FieldAction::Delete),
			("Copy", FieldAction::Copy),
			("Cut", FieldAction::Cut),
			("Default Prompt Align", FieldAction::Align),
		] {
			if ui.button(label).clicked() {
				action = Some(value);
				ui.close();
			}
		}
	});
	action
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
			d.arrange = false;
		}
		FieldAction::Copy => d.clipboard = Some(f.def.clone()),
		FieldAction::Cut | FieldAction::Delete => {
			let used = e.project.values_in(&e.form, f.field_id)?;
			let cut = matches!(action, FieldAction::Cut);
			if used > 0 {
				if cut {
					d.message = "This field contains data. Use Copy to keep its records.".into();
				} else {
					d.ask = Some(Ask::DeleteFieldData(
						f.field_id,
						f.def.name.clone(),
						used,
					));
				}
				return Ok(());
			}
			let def = f.def.clone();
			e.project.delete_field(&e.form, f.field_id)?;
			if cut {
				d.clipboard = Some(def);
			}
			d.open(Draft::new_field());
			e.reload()?;
		}
		FieldAction::Align => {
			let before = f.clone();
			let prompt =
				(at.control - vec2(prompt_width(&f.def) + GRID, 0.0)).max(page.min);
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

fn paste(e: &mut Entry, d: &Designer, page_id: i64, pos: Pos2) -> Result<(), epi_data::DataError> {
	let Some(mut def) = d.clipboard.clone() else { return Ok(()) };
	let original = def.name.clone();
	for n in 1.. {
		def.name = format!("{original}{n}");
		if e.form.field(&def.name).is_none() {
			break;
		}
	}
	place_new(&e.form, &mut def, pos, d.snap);
	e.project.add_field(&e.form.name, page_id, &def)?;
	e.reload()
}

fn page_menu(response: &egui::Response, e: &mut Entry, d: &mut Designer, page_id: i64) {
	response.context_menu(|ui| {
		if ui.button("New Field").clicked() && crate::design::leave(e, d) {
			let pos = ui.data(|m| m.get_temp::<Vec2>(response.id.with("new-field")));
			d.open(crate::design::Draft::new_field());
			d.new_position = pos.map(|p| (page_id, p.to_pos2()));
			d.arrange = false;
			ui.close();
		}
		if ui.add_enabled(d.clipboard.is_some(), egui::Button::new("Paste")).clicked() {
			let offset = ui
				.data(|m| m.get_temp::<Vec2>(response.id.with("new-field")))
				.unwrap_or_default();
			if let Err(err) = paste(e, d, page_id, offset.to_pos2()) {
				d.message = err.to_string();
			}
			ui.close();
		}
		ui.menu_button("Tabs", |ui| d.tabs.menu(ui));
	});
}

pub(super) fn designer(ui: &mut Ui, e: &mut Entry, d: &mut Designer) {
	let Some(page_id) = e.form.pages.get(d.page).map(|p| p.page_id) else { return };
	ui.horizontal(|ui| {
		ui.heading(&e.form.pages[d.page].name);
		if d.tabs.page != Some(page_id) {
			d.tabs = Tabs { page: Some(page_id), ..Default::default() };
		}
		ui.menu_button("Tabs", |ui| d.tabs.menu(ui));
		paper_menu(ui, e, d);
		if let Err(err) = d.history.toolbar(ui,e) { d.message = err.to_string(); }
		ui.checkbox(&mut d.snap, "Snap to grid");
		ui.label("Right-click to add a field").on_hover_text("Drag a prompt to move the field. Drag the box or Shift-drag the prompt to adjust their spacing.");
	});
	if let Some(next) = d.tabs.next {
		ui.horizontal(|ui| {
			if d.tabs.anchor {
				ui.label("Click the number to continue after.");
			} else {
				ui.label(format!("Click the field for tab position {}.", next + 1));
			}
			if ui.button("Done").clicked() {
				d.tabs.next = None;
				d.tabs.anchor = false;
			}
		});
	}
	if !d.message.is_empty() {
		ui.label(&d.message);
	}
	egui::ScrollArea::both().id_salt("design-page").show(ui, |ui| {
		let (page, response) = ui.allocate_exact_size(page_size(&e.form), Sense::click());
		ui.painter().rect_filled(page, 0.0, ui.visuals().extreme_bg_color);
		grid_dots(ui, page);
		let mut change = None;
		let mut selected = None;
		let mut command = None;
		for (i, place) in page_fields(&e.form, page_id, page) {
			let field = &e.form.fields[i];
			ui.expand_to_include_rect(Rect::from_min_size(place.control, place.size));
			let (movement, action) =
				handles(ui, page, field, place, d.snap, d.tabs.next.is_none());
			if let Some(next) = movement {
				change = Some((i, next));
			}
			if let Some(action) = action {
				command = Some((i, action, place));
			}
			if d.tabs.show
				&& field.def.kind != FieldType::Group
				&& tab_marker(ui, field, place, d.tabs.next.is_some())
			{
				selected = Some(i);
			}
		}
		if let Some((i, action, place)) = command {
			if let Err(err) = apply_field_action(e, d, i, action, place, page) {
				d.message = err.to_string();
			}
		}
		if let Some(i) = selected {
			if let Err(err) = d.tabs.select(e, i) {
				d.message = err.to_string();
			}
		}
		if let Some(pos) = response.interact_pointer_pos() {
			if response.secondary_clicked() {
				ui.data_mut(|m| {
					m.insert_temp(response.id.with("new-field"), pos - page.min)
				});
			}
			if response.clicked() && d.tabs.next.is_none() {
				change = place_selected(&e.form, d, page_id, page, pos);
			}
		}
		page_menu(&response, e, d, page_id);
		if let Some((i, next)) = change {
			let before = e.form.fields[i].clone();
			d.message = match e.project.position_and_size(
				&mut e.form.fields[i],
				fraction(page, next.prompt),
				fraction(page, next.control),
				(
					next.size.x as f64 / page.width() as f64,
					next.size.y as f64 / page.height() as f64,
				),
			) {
				Ok(()) => {
					d.history.record(before, &e.form.fields[i]);
					String::new()
				}
				Err(err) => err.to_string(),
			};
		}
	});
}

fn place_selected(
	form: &Form,
	d: &mut Designer,
	page_id: i64,
	page: Rect,
	pos: Pos2,
) -> Option<(usize, Placement)> {
	let Some((i, field)) =
		form.fields.iter().enumerate().find(|(_, f)| {
			f.page_id == page_id && Some(f.field_id) == d.draft.field_id
		})
	else {
		d.message = "Select a saved field on this page first.".into();
		return None;
	};
	let start = Placement::read(page, field).unwrap_or_else(|| initial(page, &field.def));
	Some((i, start.shift(page, pos - start.prompt, false, d.snap)))
}

/// The edge and corner grips resize independently of the prompt.
fn resize(ui: &mut Ui, page: Rect, field: &StoredField, place: Placement) -> Option<(Vec2, bool)> {
	let rect = Rect::from_min_size(place.control, place.size);
	let grips = [
		(rect.right_center(), true, false, egui::CursorIcon::ResizeHorizontal),
		(rect.center_bottom(), false, true, egui::CursorIcon::ResizeVertical),
		(rect.max, true, true, egui::CursorIcon::ResizeNwSe),
	];
	for (pos, horizontal, vertical, cursor) in grips {
		let id = ui.scope_id().with(("resize", field.field_id, horizontal, vertical));
		let grip = Rect::from_center_size(pos, Vec2::splat(9.0));
		let r = ui.interact(grip, id, Sense::drag()).on_hover_cursor(cursor);
		if r.dragged() || r.drag_stopped() || ui.rect_contains_pointer(rect.expand(6.0)) {
			ui.painter().rect_filled(grip.shrink(2.0), 0.0, ui.visuals().text_color());
		}
		if r.dragged() || r.drag_stopped() {
			let pointer = r.interact_pointer_pos()?;
			let mut size = place.size;
			if horizontal {
				size.x = (pointer.x.min(page.right()) - rect.left()).max(8.0);
			}
			if vertical {
				size.y = (pointer.y.min(page.bottom()) - rect.top()).max(8.0);
			}
			return Some((size, r.drag_stopped()));
		}
	}
	None
}

fn handles(
	ui: &mut Ui,
	page: Rect,
	field: &StoredField,
	place: Placement,
	snap: bool,
	drag: bool,
) -> (Option<Placement>, Option<FieldAction>) {
	let mut action = None;
	let prompt = if field.def.prompt.is_empty() { &field.def.name } else { &field.def.prompt };
	let mut next = place;
	let mut save = false;
	let paired = !single(field.def.kind);
	for prompt_only in [false, true] {
		if !drag || (prompt_only && !paired) {
			continue;
		}
		let (origin, size) = if prompt_only {
			(place.prompt, vec2(prompt_width(&field.def), PROMPT.y))
		} else {
			(place.control, place.size)
		};
		let id = ui.scope_id().with((field.page_id, field.field_id, prompt_only));
		let r = ui
			.interact(Rect::from_min_size(origin, size), id, Sense::drag())
			.on_hover_cursor(egui::CursorIcon::Grab);
		action = field_menu(&r).or(action);
		let delta = if r.drag_stopped() {
			save = true;
			ui.data_mut(|m| m.remove_temp::<Vec2>(id))
		} else {
			r.total_drag_delta().inspect(|d| {
				ui.data_mut(|m| m.insert_temp(id, *d));
			})
		};
		let Some(delta) = delta else { continue };
		if !paired || (prompt_only && !ui.input(|i| i.modifiers.shift)) {
			next = place.shift(page, delta, false, snap);
			continue;
		}
		let fixed = if prompt_only {
			Rect::from_min_size(place.control, place.size)
		} else {
			Rect::from_min_size(place.prompt, vec2(prompt_width(&field.def), PROMPT.y))
		};
		let mut target = origin + delta;
		if snap {
			let p = target - page.min;
			target = page.min + vec2((p.x / GRID).round(), (p.y / GRID).round()) * GRID;
		}
		let pos = keep_near(page, target, size, fixed);
		if prompt_only {
			next.prompt = pos;
		} else {
			next.control = pos;
		}
	}
	if let Some((size, released)) = drag.then(|| resize(ui, page, field, place)).flatten() {
		next.size = size;
		save = released;
	}

	if paired {
		handle(ui, next.prompt, vec2(prompt_width(&field.def), PROMPT.y), prompt);
		draw_control(ui, next.control, next.size, &field.def);
	} else {
		let rect = Rect::from_min_size(next.control, next.size);
		match field.def.kind {
			FieldType::Related => {
				let button = &ui.visuals().widgets.inactive;
				ui.painter().rect(
					rect,
					2.0,
					button.bg_fill,
					button.bg_stroke,
					egui::StrokeKind::Inside,
				);
			}
			FieldType::Group => {
				ui.painter().rect_stroke(
					rect,
					2.0,
					ui.visuals().widgets.inactive.bg_stroke,
					egui::StrokeKind::Inside,
				);
			}
			_ => {}
		}
		handle(ui, next.control, next.size, prompt);
	}
	(save.then_some(next), action)
}

/// Draw the control face without giving a design click to a data-entry widget.
fn draw_control(ui: &Ui, pos: Pos2, size: Vec2, def: &epi_data::project::FieldDef) {
	let rect = Rect::from_min_size(pos, size);
	let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
	let stroke = egui::Stroke::new(1.0, ui.visuals().weak_text_color());
	let ink = ui.visuals().text_color();
	let font = egui::TextStyle::Body.resolve(ui.style());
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
	match def.kind {
		FieldType::Checkbox => {
			outline(Rect::from_min_size(pos + vec2(2.0, 5.0), Vec2::splat(18.0)))
		}
		FieldType::Option => {
			let mut x = 4.0;
			for label in &def.choices {
				painter.circle_stroke(pos + vec2(x + 6.0, 14.0), 6.0, stroke);
				let r = painter.text(
					pos + vec2(x + 16.0, 14.0),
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
			let mid = rect.right_center() - vec2(12.0, 0.0);
			painter.add(egui::Shape::convex_polygon(
				vec![
					mid + vec2(-4.0, -2.0),
					mid + vec2(4.0, -2.0),
					mid + vec2(0.0, 3.0),
				],
				ink,
				egui::Stroke::NONE,
			));
		}
		FieldType::Grid => {
			outline(rect);
			painter.hline(rect.x_range(), rect.center().y, stroke);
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
			text(
				6.0,
				match def.kind {
					FieldType::Time => "hh:mm",
					FieldType::DateTime => "yyyy-mm-dd  hh:mm",
					_ => "yyyy-mm-dd",
				},
			);
		}
		_ => outline(rect),
	}
}

fn handle(ui: &Ui, pos: Pos2, size: Vec2, text: &str) {
	let rect = Rect::from_min_size(pos, size);
	let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));

	painter.text(
		rect.left_center() + vec2(5.0, 0.0),
		egui::Align2::LEFT_CENTER,
		text,
		egui::TextStyle::Body.resolve(ui.style()),
		ui.visuals().text_color(),
	);
}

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
	let page = Rect::from_min_size(start, page_size(form));
	let mut bottom = start.y;
	let mut clicked = None;
	let page_id = page_id?;
	let custom = form.fields.iter().any(|f| f.page_id == page_id && f.layout_index.is_some());
	for (i, place) in page_fields(form, page_id, page) {
		let f = &form.fields[i];
		if (!custom && f.def.prompt_position.is_none())
			|| !extra.shown.get(i).copied().unwrap_or(true)
		{
			continue;
		}
		let mut child = |pos, size| {
			ui.new_child(
				UiBuilder::new()
					.max_rect(Rect::from_min_size(pos, size))
					.layout(egui::Layout::top_down(egui::Align::Min)),
			)
		};
		if f.def.kind != FieldType::Related {
			let pos = if single(f.def.kind) { place.control } else { place.prompt };
			let mut prompt = child(pos, PROMPT);
			cell_prompt(&mut prompt, &f.def, extra, i);
			bottom = bottom.max(prompt.min_rect().bottom());
		}
		if !matches!(f.def.kind, FieldType::Label | FieldType::Group) {
			let mut control = child(place.control, place.size);
			if cell_input(&mut control, (id, i), form, buf, extra, gps, true) {
				clicked = Some(i);
			}
			bottom = bottom.max(control.min_rect().bottom());
			ui.expand_to_include_rect(control.min_rect());
		}
	}
	ui.advance_cursor_after_rect(Rect::from_min_max(start, pos2(page.right(), bottom)));
	clicked
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::model;
	use egui::{Context, Event, PointerButton, RawInput};
	use epi_data::project::Project;

	fn frame(ctx: &Context, e: &mut Entry, d: &mut Designer, events: Vec<Event>) {
		let screen = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 1200.0));
		let input = RawInput { screen_rect: Some(screen), events, ..Default::default() };
		ctx.run_ui(input, |ui| designer(ui, e, d)).textures_delta.clear();
	}

	fn gesture(ctx: &Context, e: &mut Entry, d: &mut Designer, from: Pos2, to: Pos2) {
		let button = |pos, pressed| Event::PointerButton {
			pos,
			button: PointerButton::Primary,
			pressed,
			modifiers: Default::default(),
		};
		frame(ctx, e, d, vec![Event::PointerMoved(from)]);
		frame(ctx, e, d, vec![button(from, true)]);
		frame(ctx, e, d, vec![Event::PointerMoved(to)]);
		frame(ctx, e, d, vec![button(to, false)]);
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
		let mut d = Designer::default();
		d.clipboard = Some(e.form.fields[0].def.clone());
		paste(&mut e, &d, page_id, pos2(120.0, 160.0)).unwrap();
		paste(&mut e, &d, page_id, pos2(210.0, 210.0)).unwrap();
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
		assert!(!d.arrange);
		let (_, chosen) = d.new_position.unwrap();
		d.draft.name = "Village".into();
		d.draft.prompt = "Home village".into();
		crate::design::save_draft(&mut e, &mut d).unwrap();
		assert!(d.arrange);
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
		let label = click + vec2(prompt_width(&field.def) + 48.0, 50.0);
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
}
