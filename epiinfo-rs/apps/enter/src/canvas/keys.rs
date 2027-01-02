//! Zoom, clipboard and arrow keys.

use super::*;

/// The next fixed zoom step from the current scale. At either end, keep
/// the current zoom setting.
pub(super) fn zoom_step(current: Zoom, now: f32, up: bool) -> Zoom {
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

/// Who gets the keys on the designer's page.
#[derive(Clone, Copy)]
struct Keys {
	page: egui::Id,
	/// The frame the page was last drawn in.
	frame: u64,
	/// Something is selected or copied.
	useful: bool,
}

fn keys_id() -> egui::Id {
	egui::Id::unique("designer-keys")
}

pub(super) fn keep_keys(ctx: &egui::Context, page: egui::Id, useful: bool) {
	let keys = Keys { page, frame: ctx.cumulative_frame_nr(), useful };
	ctx.data_mut(|m| m.insert_temp(keys_id(), keys));
}

/// Is a text box, or anything else than the page, waiting for keys?
pub(super) fn typing(ctx: &egui::Context) -> bool {
	let page = ctx.data(|m| m.get_temp::<Keys>(keys_id())).map(|k| k.page);
	ctx.memory(|m| m.focused()).is_some_and(|id| Some(id) != page)
}

/// Keep Space for moving the page: egui would take it as a click on it.
pub(super) fn take_space(ui: &Ui) {
	if typing(ui.ctx()) {
		return;
	}
	ui.input_mut(|i| {
		i.events.retain(|event| {
			!matches!(
				event,
				egui::Event::Key { key: egui::Key::Space, pressed: true, .. }
			)
		})
	});
}

/// The page's scale after turning the wheel or pinching by `sum` (a
/// logarithm), or `None` until that makes one whole percent.
pub(super) fn pinched(now: f32, sum: f32) -> Option<f32> {
	let to = ((now * sum.exp()).clamp(now.min(0.5), 3.0) * 100.0).round() / 100.0;
	(to != (now * 100.0).round() / 100.0).then_some(to)
}

/// Ctrl + mouse wheel (or a pinch) and Ctrl + / - / 0 zoom the page, as in a
/// web browser. The keys are taken before egui's own whole-window zoom sees
/// them. Returns the spot to keep under the pointer.
pub(super) fn zoom_input(ui: &Ui, d: &mut Designer, paper: Vec2) -> Option<Pos2> {
	let ctx = ui.ctx();
	let mut up = None;
	if !typing(ctx) {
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
		// a touchpad's smallest steps add up first
		let id = egui::Id::unique("designer-zoom-wheel");
		let delta = ctx.input(|i| i.zoom_delta()).ln();
		let sum = ctx.data_mut(|m| {
			let sum = m.get_temp_mut_or(id, 0.0_f32);
			*sum += delta;
			std::mem::take(sum)
		});
		if let Some(to) = pinched(d.zoom.scale(paper, ui.available_size()), sum) {
			d.zoom = Zoom::Fixed(to);
			return ctx.input(|i| i.pointer.latest_pos());
		}
		ctx.data_mut(|m| m.insert_temp(id, sum));
	}
	if let Some(up) = up {
		d.zoom = zoom_step(d.zoom, d.zoom.scale(paper, ui.available_size()), up);
	}
	None
}

/// Alt suspends guides, except that Alt+Shift keeps them as draw.io does.
pub(super) fn guides_enabled(m: egui::Modifiers) -> bool {
	!m.alt || m.shift
}

/// Keep native text clipboard behavior while giving the canvas the raw keys.
pub(crate) fn route_text_clipboard(ctx: &egui::Context, input: &mut egui::RawInput) {
	// with the keyboard nowhere, the page answers for what is selected on it
	let canvas_focused = ctx.data(|m| m.get_temp::<Keys>(keys_id())).is_some_and(|keys| {
		let drawn = ctx.cumulative_frame_nr().saturating_sub(keys.frame) <= 2;
		match ctx.memory(|m| m.focused()) {
			Some(id) => id == keys.page,
			None => drawn && keys.useful,
		}
	}) && !egui::Popup::is_any_open(ctx);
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

/// Ctrl/Cmd with C, V and D: copy, paste and duplicate the selected questions.
pub(super) fn clipboard_input(
	ui: &Ui,
	e: &mut Entry,
	d: &mut Designer,
	r: &egui::Response,
	page_id: i64,
) {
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

/// Delete removes the selected questions, as the right-click menu does, and
/// Ctrl/Cmd+A selects every question on the page.
pub(super) fn edit_input(
	ui: &Ui,
	e: &mut Entry,
	d: &mut Designer,
	r: &egui::Response,
	(page, page_id): (Rect, i64),
	placed: &[(usize, Placement)],
) {
	if ui.memory(|m| m.focused()).is_some_and(|id| id != r.id)
		|| d.tabs.next.is_some()
		|| d.format.is_some()
		|| d.ask.is_some()
		|| egui::Popup::is_any_open(ui.ctx())
	{
		return;
	}
	let none = egui::Modifiers::NONE;
	let (all, delete) = ui.input_mut(|i| {
		(
			i.consume_key(egui::Modifiers::COMMAND, egui::Key::A),
			i.consume_key(none, egui::Key::Delete)
				|| i.consume_key(none, egui::Key::Backspace),
		)
	});
	if all {
		d.selected = placed.iter().map(|(i, _)| e.form.fields[*i].field_id).collect();
	}
	if !delete {
		return;
	}
	let result = match d.selected[..] {
		[] => Ok(()),
		[id] => placed
			.iter()
			.find(|(i, _)| e.form.fields[*i].field_id == id)
			.map_or(Ok(()), |&(i, at)| {
				apply_field_action(e, d, i, FieldAction::Delete, at, page)
			}),
		_ => arrange(e, d, page_id, Arrange::Delete),
	};
	if let Err(err) = result {
		d.message = err.to_string();
	}
}

pub(super) fn keyboard_fields(form: &Form, d: &Designer, page_id: i64) -> Vec<FieldDef> {
	let ids = with_members(form, &d.selected);
	form.fields
		.iter()
		.filter(|f| f.page_id == page_id && ids.contains(&f.field_id))
		.map(|f| f.def.clone())
		.collect()
}

pub(crate) fn duplicate(
	e: &mut Entry,
	d: &mut Designer,
	page_id: i64,
) -> Result<(), epi_data::DataError> {
	let defs = keyboard_fields(&e.form, d, page_id);
	paste_fields(e, d, page_id, None, Some(&defs))
}

/// The arrow keys move the selected questions by one point, with Shift by one
/// step of the grid. Holding a key down is one step for Undo.
pub(super) fn nudge_input(
	ui: &Ui,
	e: &mut Entry,
	d: &mut Designer,
	response: &egui::Response,
	page_id: i64,
) {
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

pub(super) fn nudge(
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
