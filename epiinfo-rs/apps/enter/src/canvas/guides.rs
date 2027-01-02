//! Dragging: grips, moves, sizes and the guide lines.

use super::*;

pub(super) fn grips(rect: Rect) -> [(Pos2, bool, bool, egui::CursorIcon); 3] {
	[
		(rect.right_center(), true, false, egui::CursorIcon::ResizeHorizontal),
		(rect.center_bottom(), false, true, egui::CursorIcon::ResizeVertical),
		(rect.max, true, true, egui::CursorIcon::ResizeNwSe),
	]
}

/// Give each field its handles: question, box, grips (a group: its title
/// strip and grips), and gather what the pointer did.
pub(super) fn interact(
	ui: &mut Ui,
	e: &Entry,
	d: &Designer,
	page: Rect,
	placed: &[(usize, Placement)],
	g: &mut Gestures,
) {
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
			let apart =
				part == Part::Whole && !at.single && !field.def.prompt.is_empty();
			let part =
				if apart && shift_at_start(ui, &r) { Part::Prompt } else { part };
			if let Some(drag) = drag_of(ui, &r, page, i, part) {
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
			if let Some(drag) = drag_of(ui, &r, page, i, Part::Resize(w, h)) {
				g.drag = Some(drag);
			}
		}
	}
}

/// The rectangles that move with a drag of `part`.
pub(super) fn moving_rects(e: &Entry, i: usize, at: Placement, part: Part) -> Vec<Rect> {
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

/// One axis of a rectangle: (start, end) along x when `across`, else y.
pub(super) fn span(r: &Rect, across: bool) -> (f32, f32) {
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
pub(super) fn equal_gap(
	others: &[Rect],
	b: Rect,
	across: bool,
	tol: f32,
) -> (Option<f32>, Vec<[Pos2; 2]>) {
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
pub(super) fn align_shift(mine: &[Rect], others: &[Rect], across: bool, tol: f32) -> Option<f32> {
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
pub(super) fn page_alignment(
	mine: &[Rect],
	page: Rect,
	across: bool,
	tol: f32,
) -> Option<(f32, f32)> {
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
pub(super) fn prefer_page(
	field: Option<f32>,
	page: Option<(f32, f32)>,
) -> (Option<f32>, Option<f32>) {
	match (field, page) {
		(Some(f), Some((p, at))) if p.abs() <= f.abs() => (Some(p), Some(at)),
		(Some(f), Some(_)) => (Some(f), None),
		(None, Some((p, at))) => (Some(p), Some(at)),
		(field, None) => (field, None),
	}
}

pub(super) fn page_line(page: Rect, at: f32, across: bool) -> [Pos2; 2] {
	if across {
		[pos2(at, page.top()), pos2(at, page.bottom())]
	} else {
		[pos2(page.left(), at), pos2(page.right(), at)]
	}
}

/// The nearest new position for a resizing field's moving right or bottom edge.
pub(super) fn resize_shift(m: &Rect, others: &[Rect], across: bool, tol: f32) -> Option<f32> {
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
pub(super) fn resize_guides(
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
pub(super) fn line_between(m: &Rect, o: &Rect, across: bool) -> Option<[Pos2; 2]> {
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

/// The fields that go with a drag: the one held, or all that are selected, and
/// what is inside a group.
pub(super) fn moving(e: &Entry, selected: &[i64], drag: Drag) -> Vec<i64> {
	let id = e.form.fields[drag.field].field_id;
	let among = selected.contains(&id);
	match drag.part {
		Part::Resize(..) => vec![id],
		Part::Control | Part::Prompt if selected.len() <= 1 || !among => vec![id],
		_ if among => with_members(&e.form, selected),
		_ => with_members(&e.form, &[id]),
	}
}

/// What lines up with the guides: the parts of one field, or the box round
/// several, as draw.io does.
fn held_rects(e: &Entry, ids: &[i64], placed: &[(usize, Placement)], drag: Drag) -> Vec<Rect> {
	if ids.len() > 1 {
		let all = placed.iter().filter(|(j, _)| ids.contains(&e.form.fields[*j].field_id));
		return all
			.map(|(_, at)| at.rect())
			.reduce(|a, b| a.union(b))
			.into_iter()
			.collect();
	}
	let at = placed.iter().find(|(j, _)| *j == drag.field);
	at.map_or_else(Vec::new, |&(j, at)| moving_rects(e, j, at, drag.part))
}

/// Shift while dragging: straight across or straight down.
pub(super) fn straighten(drag: &mut Drag) {
	if matches!(drag.part, Part::Resize(..) | Part::Prompt) {
		return;
	}
	if drag.by.x.abs() > drag.by.y.abs() {
		drag.by.y = 0.0;
		drag.held[1] = true;
	} else {
		drag.by.x = 0.0;
		drag.held[0] = true;
	}
}

/// Guides while dragging, after draw.io's: equal spacing first, then edges
/// and centres; the snap reach is half a grid step at this zoom (2 px at
/// least), and nothing snaps with Snap off. What a guide holds is not put on
/// the grid afterwards. Returns what to draw.
pub(super) fn smart_guides(
	e: &Entry,
	selected: &[i64],
	placed: &[(usize, Placement)],
	page: Rect,
	drag: &mut Drag,
	z: f32,
	snap: Option<f32>,
) -> Guides {
	let Some(&(_, at)) = placed.iter().find(|(j, _)| *j == drag.field) else {
		return Guides::default();
	};
	let tol = snap.map_or(0.0, |grid| (grid / 2.0 * z).max(2.0));
	let ids = moving(e, selected, *drag);
	// what moves along is no guide; a copy may line up with what it came from
	let still: Vec<&(usize, Placement)> = placed
		.iter()
		.filter(|(j, _)| drag.copy || !ids.contains(&e.form.fields[*j].field_id))
		.collect();
	let others: Vec<Rect> =
		still.iter().flat_map(|&&(j, a)| moving_rects(e, j, a, Part::Whole)).collect();
	if let Part::Resize(w, h) = drag.part {
		let before = drag.by;
		let guides = resize_guides(at, &others, page, w, h, &mut drag.by, tol);
		drag.held = [drag.by.x != before.x, drag.by.y != before.y];
		return guides;
	}
	let mine = held_rects(e, &ids, placed, *drag);
	if mine.is_empty() {
		return Guides::default();
	}
	let whole: Vec<Rect> = still.iter().map(|(_, a)| a.rect()).collect();
	let all = |d: Vec2| mine.iter().fold(Rect::NOTHING, |u, r| u.union(*r)).translate(d);
	let moved = |d: Vec2| mine.iter().map(|r| r.translate(d)).collect::<Vec<_>>();
	let mut guides = Guides::default();
	for (axis, across) in [(0, true), (1, false)] {
		if drag.held[axis] {
			continue;
		}
		let (shift, on_page) =
			if let Some(gap) = equal_gap(&whole, all(drag.by), across, tol).0 {
				(Some(gap), None)
			} else {
				prefer_page(
					align_shift(&moved(drag.by), &others, across, tol),
					page_alignment(&moved(drag.by), page, across, tol),
				)
			};
		if let Some(s) = shift {
			drag.by[axis] += s;
			drag.held[axis] = true;
		}
		if let Some(at) = on_page {
			guides.page_lines.push(page_line(page, at, across));
		}
	}
	for across in [true, false] {
		guides.gaps.extend(equal_gap(&whole, all(drag.by), across, 0.5).1);
	}
	for m in moved(drag.by) {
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
pub(super) fn paint_guides(
	ui: &Ui,
	e: &Entry,
	selected: &[i64],
	page: Rect,
	placed: &[(usize, Placement)],
	guides: &Guides,
	drag: Drag,
) {
	let (z, delta) = (zoom(), drag.by);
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
	let Some(&(_, at)) = placed.iter().find(|(j, _)| *j == drag.field) else { return };
	let control = Rect::from_min_size(at.control, at.size);
	let (outline, values) = match drag.part {
		Part::Resize(w, h) => {
			let grow =
				vec2(if w { delta.x } else { 0.0 }, if h { delta.y } else { 0.0 });
			let r = Rect::from_min_size(control.min, control.size() + grow);
			(r, [("W", r.width() / z), ("H", r.height() / z)])
		}
		_ => {
			let rects = held_rects(e, &moving(e, selected, drag), placed, drag);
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

/// Whether Shift was down when the drag began: then the question moves
/// alone. Pressed later, it keeps the drag straight.
fn shift_at_start(ui: &Ui, r: &egui::Response) -> bool {
	let id = r.id.with("alone");
	if r.drag_started() {
		let shift = ui.input(|x| x.modifiers.shift);
		ui.data_mut(|m| m.insert_temp(id, shift));
	}
	ui.data(|m| m.get_temp::<bool>(id)).unwrap_or(false)
}

/// A drag on one handle: how far on the page so far (which may have been
/// scrolled meanwhile), and whether it was let go. egui forgets the distance
/// on the frame the button is released, so the last one is kept. Esc ends a
/// drag with nothing moved.
pub(super) fn drag_of(
	ui: &Ui,
	r: &egui::Response,
	page: Rect,
	field: usize,
	part: Part,
) -> Option<Drag> {
	let from = r.id.with("page");
	if r.drag_started_by(egui::PointerButton::Primary) {
		ui.data_mut(|m| m.insert_temp(from, page.min));
	}
	let began = ui.data(|m| m.get_temp::<Pos2>(from))?;
	let copy = !matches!(part, Part::Resize(..)) && ui.input(|i| i.modifiers.command);
	if r.drag_stopped() {
		let last = ui.data_mut(|m| {
			m.remove_temp::<Pos2>(from);
			m.remove_temp::<Vec2>(r.id)
		});
		if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
			return None;
		}
		let by = last.or(r.total_drag_delta())?;
		return Some(Drag { done: true, copy, ..Drag::new(field, part, by) });
	}
	if r.dragged() {
		let by = r.total_drag_delta()? + (began - page.min);
		ui.data_mut(|m| m.insert_temp(r.id, by));
		if copy {
			ui.ctx().set_cursor_icon(egui::CursorIcon::Copy);
		}
		return Some(Drag { copy, ..Drag::new(field, part, by) });
	}
	None
}

/// Where fields stand while a drag is under way (or when it ends).
pub(super) fn dragged_places(
	e: &Entry,
	d: &Designer,
	page: Rect,
	placed: &[(usize, Placement)],
	drag: Drag,
) -> Vec<(usize, Placement)> {
	let (i, part, delta) = (drag.field, drag.part, drag.by);
	let Some(&(_, at)) = placed.iter().find(|(k, _)| *k == i) else { return Vec::new() };
	let snap = Snap { held: drag.held, ..Snap::of(d) };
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
			let ids = moving(e, &d.selected, drag);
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

/// Where a quick-added question will go: its words (as typed in Properties)
/// and an outlined box, drawn at the right-clicked spot until it is added.
pub(super) fn ghost(ui: &Ui, d: &Designer, page: Rect, page_id: i64, z: f32) {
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

/// The fields a box drawn on the page touches (a group: holds whole).
fn touched(e: &Entry, placed: &[(usize, Placement)], band: Rect) -> Vec<(i64, Rect)> {
	placed.iter()
		.filter(|(i, at)| {
			if e.form.fields[*i].def.kind == FieldType::Group {
				band.contains_rect(Rect::from_min_size(at.control, at.size))
			} else {
				band.intersects(at.rect())
			}
		})
		.map(|(i, at)| (e.form.fields[*i].field_id, at.rect()))
		.collect()
}

/// A box drawn on an empty spot selects what it touches (Ctrl adds), shown
/// while it is drawn. Esc leaves the selection as it was.
pub(super) fn band_select(
	ui: &Ui,
	e: &Entry,
	d: &mut Designer,
	response: &egui::Response,
	placed: &[(usize, Placement)],
) {
	// kept from the page's corner, which moves when the page is scrolled
	let band_id = response.id.with("band");
	let corner = response.rect.min;
	if response.drag_started_by(egui::PointerButton::Primary) && d.tabs.next.is_none() {
		let start =
			ui.input(|i| i.pointer.press_origin()).or(response.interact_pointer_pos());
		if let Some(p) = start {
			ui.data_mut(|m| m.insert_temp(band_id, p - corner));
		}
	}
	let start = ui.data(|m| m.get_temp::<Vec2>(band_id));
	let (Some(start), Some(now)) = (start, ui.input(|i| i.pointer.interact_pos())) else {
		return;
	};
	let band = Rect::from_two_pos(corner + start, now);
	if response.dragged() {
		let stroke = egui::Stroke::new(1.0, ui.visuals().selection.stroke.color);
		let fill = stroke.color.gamma_multiply(0.12);
		ui.painter().rect(band, 0.0, fill, stroke, egui::StrokeKind::Inside);
		for (_, rect) in touched(e, placed, band) {
			let active = egui::Stroke::new(1.5, ACTIVE);
			let round = rect.expand(2.0);
			ui.painter().rect_stroke(round, 2.0, active, egui::StrokeKind::Outside);
		}
		scroll_at_edge(ui);
	}
	if !response.drag_stopped() {
		return;
	}
	ui.data_mut(|m| m.remove_temp::<Vec2>(band_id));
	if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
		return;
	}
	if !ui.input(|i| i.modifiers.command || i.modifiers.ctrl) {
		d.selected.clear();
	}
	for (id, _) in touched(e, placed, band) {
		if !d.selected.contains(&id) {
			d.selected.push(id);
		}
	}
}

/// A click on an empty spot: clear the selection (and place the field open
/// in Properties there, if it has no place yet); a right-click remembers
/// where, for New Field and Paste.
pub(super) fn page_click(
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

/// Carry out what the mouse did on the page in this frame: select, open
/// Properties, move, resize, arrange or set the tab order.
pub(super) fn handle_gestures(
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
	if let Some(drag) = g.drag.filter(|drag| drag.done) {
		let id = e.form.fields[drag.field].field_id;
		if !d.selected.contains(&id) {
			d.selected = vec![id];
		}
		if drag.by != Vec2::ZERO || matches!(drag.part, Part::Resize(..)) {
			let changes = dragged_places(e, d, page, placed, drag);
			let saved = if drag.copy {
				drop_copies(e, d, page, page_id, &changes)
			} else {
				save_places(e, d, page, page_id, &changes)
			};
			problem = saved.err().or(problem);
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

/// Ctrl-drag: copies where the pointer let go, and the questions as they were.
fn drop_copies(
	e: &mut Entry,
	d: &mut Designer,
	page: Rect,
	page_id: i64,
	places: &[(usize, Placement)],
) -> Result<(), epi_data::DataError> {
	let Some(all) = places.iter().map(|(_, at)| at.rect()).reduce(|a, b| a.union(b)) else {
		return Ok(());
	};
	let defs: Vec<FieldDef> =
		places.iter().map(|(i, _)| e.form.fields[*i].def.clone()).collect();
	// the drag has put them on the grid or on a guide already
	let snap = std::mem::replace(&mut d.snap, false);
	let pasted = paste_fields(e, d, page_id, Some((all.min - page.min).to_pos2()), Some(&defs));
	d.snap = snap;
	pasted?;
	d.message = tr(COPY_STATUS).into();
	Ok(())
}

/// Clicking the page puts the field open in Properties there, when it has
/// no place on the page yet.
pub(super) fn place_selected(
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
