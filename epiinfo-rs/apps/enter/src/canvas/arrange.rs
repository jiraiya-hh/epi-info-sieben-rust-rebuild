//! Copy, paste, line up, group and remove fields.

use super::*;

pub(super) fn arrange_menu(ui: &mut Ui, several: bool, has_group: bool) -> Option<Arrange> {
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

pub(super) fn ungroup_button(ui: &mut Ui, has_group: bool) -> bool {
	if has_group && ui.button(tr("Ungroup")).clicked() {
		ui.close();
		return true;
	}
	false
}

pub(super) fn has_selected_group(form: &Form, ids: &[i64]) -> bool {
	form.fields.iter().any(|f| f.def.kind == FieldType::Group && ids.contains(&f.field_id))
}

/// Right-click on a field: its own menu, or the selection's when it is
/// one of several selected.
pub(super) fn field_menu(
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
pub(super) fn default_prompt(place: Placement, beside: bool, page: Rect) -> Pos2 {
	let p = if beside {
		place.control - vec2(place.label.x + LABEL_GAP, 0.0)
	} else {
		place.control - vec2(0.0, place.label.y + LABEL_GAP / 4.0)
	};
	p.max(page.min)
}

/// Carry out a choice from a question's right-click menu. A field that holds
/// data cannot be cut, and deleting it is asked about first.
pub(super) fn apply_field_action(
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
pub(super) fn free_name(form: &Form, taken: &[String], original: &str) -> String {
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
pub(super) fn paste(
	e: &mut Entry,
	d: &mut Designer,
	page_id: i64,
	pos: Pos2,
) -> Result<(), epi_data::DataError> {
	paste_fields(e, d, page_id, Some(pos), None)
}

pub(super) const COPY_STATUS: &str = "Records and check code references are not copied.";

/// Copy questions onto the page: at `pos`, or else where there is room. With
/// `defs` they are those (Duplicate), without it the clipboard. Names are made
/// free, and a copied group holds the copies.
pub(super) fn paste_fields(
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
			let background =
				e.form.pages
					.iter()
					.find(|p| p.page_id == page_id)
					.and_then(|p| p.background.as_ref());
			let free = || {
				// clear of the page's picture too, unless it fills the page
				let ink = picture_ink(page, background);
				let all = [others.as_slice(), ink.as_slice()].concat();
				free_offset(page, bounds, step, &all, &groups).or_else(|| {
					free_offset(page, bounds, step, &others, &groups)
				})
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
pub(super) fn free_offset(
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

pub(super) fn copy_offset(page: Rect, bounds: Rect, step: f32, beside: bool) -> Vec2 {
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
pub(super) fn selection(
	e: &Entry,
	d: &Designer,
	placed: &[(usize, Placement)],
) -> Vec<(usize, Placement)> {
	placed.iter()
		.filter(|(i, _)| d.selected.contains(&e.form.fields[*i].field_id))
		.copied()
		.collect()
}

/// Save new places and sizes for some fields as one Undo step, then let
/// group boxes take in or let go of what was moved.
pub(super) fn save_places(
	e: &mut Entry,
	d: &mut Designer,
	page: Rect,
	page_id: i64,
	changes: &[(usize, Placement)],
) -> Result<(), epi_data::DataError> {
	d.history.record_all(save_layout(e, page, page_id, changes)?);
	Ok(())
}

pub(super) fn save_layout(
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

pub(super) fn clamp01((x, y): (f64, f64)) -> (f64, f64) {
	(x.clamp(0.0, 1.0), y.clamp(0.0, 1.0))
}

/// After a move: a field put inside a group box joins it, one taken out
/// leaves it; a group moved or resized takes the fields now inside it.
pub(super) fn regroup(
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
pub(super) fn with_members(form: &Form, ids: &[i64]) -> Vec<i64> {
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
pub(super) fn line_up_boxes(order: &mut [(usize, Placement)]) {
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
pub(crate) fn arrange(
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

pub(super) fn line_or_space(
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

pub(super) fn reference_box<'a>(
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

pub(super) fn resize_selection(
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

/// Why these moves cannot be made: a question would leave the page or cover
/// more of another than it does now.
pub(super) fn arrangement_problem(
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
pub(super) fn remove_selected(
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
pub(super) fn ungroup(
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
pub(super) fn make_group(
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
