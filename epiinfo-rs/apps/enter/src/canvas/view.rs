//! Looking at the page: zoom at the pointer, pan, and scroll at the edges,
//! as draw.io does.

use super::*;

/// What the page looked like when it was last drawn.
#[derive(Clone, Copy)]
struct View {
	zoom: f32,
	offset: Vec2,
	room: Rect,
}

fn view_id(page_id: i64) -> egui::Id {
	egui::Id::unique(("designer-view", page_id))
}

/// Where to scroll after the zoom changed to `z`, so that the spot under
/// `anchor` (else the middle; the page's corner when it is fitted) stays there.
pub(super) fn kept_spot(
	ui: &Ui,
	page_id: i64,
	z: f32,
	paper: Vec2,
	zoom: Zoom,
	anchor: Option<Pos2>,
) -> Option<Vec2> {
	let was = ui.data(|m| m.get_temp::<View>(view_id(page_id)))?;
	if was.zoom == z {
		return None;
	}
	let at = match (anchor, zoom) {
		(Some(p), _) => p - was.room.min,
		(None, Zoom::Fixed(_)) => was.room.size() / 2.0,
		(None, _) => Vec2::ZERO,
	};
	Some(scrolled(was.offset, at, z / was.zoom, paper * z - was.room.size()))
}

/// The new offset when everything grows `by` around `at`; `most` is as far
/// as the page can be scrolled.
pub(super) fn scrolled(offset: Vec2, at: Vec2, by: f32, most: Vec2) -> Vec2 {
	((offset + at) * by - at).min(most).max(Vec2::ZERO)
}

pub(super) fn remember_view(ui: &Ui, page_id: i64, zoom: f32, offset: Vec2, room: Rect) {
	ui.data_mut(|m| m.insert_temp(view_id(page_id), View { zoom, offset, room }));
}

/// Space and drag, or the middle button, moves the page. True while it does:
/// then the pointer touches no question.
pub(super) fn pan(ui: &Ui) -> bool {
	let id = egui::Id::unique("designer-pan");
	let was = ui.data(|m| m.get_temp::<bool>(id)).unwrap_or(false);
	let space = !typing(ui.ctx()) && ui.input(|i| i.key_down(egui::Key::Space));
	let over = |at: Option<Pos2>| at.is_some_and(|p| ui.clip_rect().contains(p));
	let (pressed, middle, started, pointer, delta) = ui.input(|i| {
		let p = &i.pointer;
		(p.primary_down(), p.middle_down(), p.press_origin(), p.latest_pos(), p.delta())
	});
	// Space in the middle of a drag does not turn it into another one
	let hand = space && (was || !pressed) && (was || over(pointer));
	let moving = (hand && pressed) || (middle && over(started));
	ui.data_mut(|m| m.insert_temp(id, hand));
	if moving {
		ui.scroll_with_delta_animation(delta, egui::style::ScrollAnimation::none());
	}
	if hand || moving {
		ui.ctx().set_cursor_icon(if moving {
			egui::CursorIcon::Grabbing
		} else {
			egui::CursorIcon::Grab
		});
	}
	hand || moving
}

/// A drag near the edge of what is seen brings the rest of the page.
pub(super) fn scroll_at_edge(ui: &Ui) {
	/// How near the edge, in points, and points a second for each of them.
	const EDGE: f32 = 24.0;
	const SPEED: f32 = 20.0;
	let Some(p) = ui.input(|i| i.pointer.latest_pos()) else { return };
	let past = p - ui.clip_rect().shrink(EDGE).clamp(p);
	if past == Vec2::ZERO {
		return;
	}
	let time = ui.input(|i| i.stable_dt).min(0.05);
	let by = past.clamp(Vec2::splat(-EDGE * 2.0), Vec2::splat(EDGE * 2.0)) * SPEED * time;
	ui.scroll_with_delta_animation(-by, egui::style::ScrollAnimation::none());
	ui.ctx().request_repaint();
}
