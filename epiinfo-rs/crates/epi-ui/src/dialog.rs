//! Movable command windows.

use eframe::egui::{self, AreaState, Context, Id, LayerId, Order, Ui, Vec2};

/// Start each opening in the middle. Keep the top left corner fixed while the
/// contents change, so a longer list does not pull the title away from the mouse.
pub fn dialog(ctx: &Context, title: impl AsRef<str>, body: impl FnOnce(&mut Ui)) {
	let title = title.as_ref();
	let id = Id::unique(("dialog", title));
	let layer = LayerId::new(Order::Middle, id);
	let bounds = ctx.content_rect();
	let opening = !ctx.memory(|m| m.areas().visible_last_frame(&layer));
	if opening {
		// Forget only this window. An unknown size gives it an invisible sizing pass.
		ctx.memory_mut(|m| m.areas_mut().set_state(layer, AreaState::default()));
	}
	let size = ctx.memory(|m| m.area_rect(id)).map(|r| r.size()).unwrap_or_default();
	// Allow for pixel rounding at the edge of a full scroll area.
	let scroll = [size.x.ceil() >= bounds.width(), size.y.ceil() >= bounds.height()];
	let mut content = Vec2::ZERO;
	egui::Window::new(title)
		.id(id)
		.collapsible(false)
		.resizable(false)
		.constrain_to(bounds)
		.show(ctx, |ui| {
			// Keep the same parent for the grid as scrolling turns on and off.
			// The clipped height can stay the same while rows are still settling.
			content = egui::ScrollArea::new(scroll).show(ui, body).content_size;
		});
	let Some(mut area) = AreaState::load(ctx, id) else { return };
	let measured = area.rect().size();
	if opening {
		// A grid can be much taller in the invisible pass. Compare only visible sizes.
		ctx.data_mut(|d| d.insert_temp(id, Vec2::ZERO));
		ctx.request_discard("Place the measured dialog");
	} else {
		if measured != size {
			// egui constrains the previous size. Let the next frame fit the new one.
			ctx.request_repaint();
		}
		let Some(last) = ctx.data(|d| d.get_temp::<Vec2>(id)) else { return };
		if content == last || ctx.dragged_id().is_some() {
			ctx.data_mut(|d| d.remove::<Vec2>(id));
			return;
		}
		ctx.data_mut(|d| d.insert_temp(id, content));
	}
	let center = bounds.center() - egui::vec2(0.0, 40.0);
	area.set_left_top_pos((center - measured * 0.5).max(bounds.min));
	ctx.memory_mut(|m| m.areas_mut().set_state(layer, area));
}

#[cfg(test)]
mod tests {
	use super::*;
	use egui::{vec2, Event, Pos2, RawInput, Rect};

	const TITLE: &str = "Choose a group";
	const LARGE: Vec2 = vec2(1000.0, 720.0);

	fn button(pos: Pos2, pressed: bool) -> Event {
		Event::PointerButton {
			pos,
			button: egui::PointerButton::Primary,
			pressed,
			modifiers: Default::default(),
		}
	}

	struct Frame {
		window: Rect,
		picker: Rect,
		list: Option<Rect>,
		passes: usize,
	}

	fn frame(ctx: &Context, size: Vec2, height: f32, events: Vec<Event>) -> Frame {
		let input = RawInput {
			screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
			events,
			..Default::default()
		};
		let mut picker = Rect::NOTHING;
		let mut list = None;
		let mut output = ctx.run_ui(input, |ui| {
			dialog(ui.ctx(), TITLE, |ui| {
				ui.set_min_width(220.0);
				let combo = egui::ComboBox::from_id_salt("group")
					.selected_text("Group");
				picker = combo
					.show_ui(ui, |ui| {
						list = Some(ui.label("North").rect);
					})
					.response
					.rect;
				ui.add_space(height);
				ui.label("Done");
			});
		});
		output.textures_delta.clear();
		let id = Id::unique(("dialog", TITLE));
		let window = ctx.memory(|m| m.area_rect(id)).unwrap();
		Frame { window, picker, list, passes: output.platform_output.num_completed_passes }
	}

	fn drag(ctx: &Context) -> Frame {
		let first = frame(ctx, LARGE, 60.0, vec![]).window;
		let center = Pos2::ZERO + LARGE * 0.5 - vec2(0.0, 40.0);
		assert!(first.center().distance(center) < 1.0, "{first:?}");
		assert_eq!(frame(ctx, LARGE, 60.0, vec![]).window, first);
		let start = first.center_top() + vec2(0.0, 12.0);
		let end = start + vec2(180.0, 100.0);
		frame(ctx, LARGE, 60.0, vec![Event::PointerMoved(start)]);
		frame(ctx, LARGE, 60.0, vec![button(start, true)]);
		frame(ctx, LARGE, 60.0, vec![Event::PointerMoved(end)]);
		frame(ctx, LARGE, 60.0, vec![button(end, false)]);
		let moved = frame(ctx, LARGE, 60.0, vec![]);
		assert_eq!(moved.window.min, first.min + (end - start));
		moved
	}

	#[test]
	fn dragged_window_stays_put_until_reopened() {
		let ctx = Context::default();
		let moved = drag(&ctx);
		for height in [160.0, 40.0] {
			assert_eq!(frame(&ctx, LARGE, height, vec![]).window.min, moved.window.min);
		}
		let mut closed = ctx.run_ui(Default::default(), |_| {});
		closed.textures_delta.clear();
		let reopened = frame(&ctx, LARGE, 90.0, vec![]).window;
		assert!(reopened.center().distance(egui::pos2(500.0, 320.0)) < 1.0);
	}

	#[test]
	fn smaller_viewport_keeps_the_dialog_inside() {
		let ctx = Context::default();
		drag(&ctx);
		let size = vec2(480.0, 300.0);
		let screen = Rect::from_min_size(Pos2::ZERO, size);
		for height in [60.0, 140.0, 500.0] {
			frame(&ctx, size, height, vec![]);
			let rect = frame(&ctx, size, height, vec![]).window;
			assert!(screen.contains_rect(rect), "{rect:?}");
		}
	}

	#[test]
	fn oversized_dialog_settles_in_one_pass_per_frame() {
		let ctx = Context::default();
		// Even the title and minimum scroll area together exceed this height.
		let size = vec2(480.0, 90.0);
		for _ in 0..4 {
			frame(&ctx, size, 500.0, vec![]);
		}
		for _ in 0..5 {
			assert_eq!(frame(&ctx, size, 500.0, vec![]).passes, 1);
		}
	}

	#[test]
	fn oversized_dialog_does_not_flicker() {
		let ctx = Context::default();
		let size = vec2(480.0, 300.0);
		for height in (100..320).step_by(10) {
			for _ in 0..3 {
				frame(&ctx, size, height as f32, vec![]);
			}
			let still = frame(&ctx, size, height as f32, vec![]);
			for _ in 0..4 {
				let next = frame(&ctx, size, height as f32, vec![]);
				assert_eq!(next.window, still.window, "height {height}");
				assert_eq!(next.picker, still.picker, "height {height}");
			}
		}
	}

	#[test]
	fn list_opens_beside_the_moved_picker() {
		let ctx = Context::default();
		let picker = drag(&ctx).picker;
		let at = picker.center();
		frame(&ctx, LARGE, 60.0, vec![Event::PointerMoved(at), button(at, true)]);
		frame(&ctx, LARGE, 60.0, vec![button(at, false)]);
		let list = frame(&ctx, LARGE, 60.0, vec![]).list.unwrap();
		assert!((list.left() - picker.left()).abs() < 20.0);
		assert!((list.top() - picker.bottom()).abs() < 20.0);
	}
}
