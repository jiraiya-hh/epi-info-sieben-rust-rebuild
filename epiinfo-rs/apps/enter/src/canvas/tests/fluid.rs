use super::*;

const OFF: egui::Modifiers = egui::Modifiers::NONE;

fn key(key: egui::Key) -> Event {
	Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: OFF }
}

fn button(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
	Event::PointerButton { pos, button, pressed, modifiers: OFF }
}

/// The designer with no grid, at 100%, drawn once.
fn open(tag: &str, grid: bool) -> (std::path::PathBuf, Entry, i64, Designer, Context) {
	let (path, mut e, page_id) = placed_project(
		tag,
		&[
			("Age", FieldType::Number, (0.1, 0.1)),
			("Sex", FieldType::Text, (0.5, 0.3)),
			("Town", FieldType::Text, (0.1, 0.5)),
		],
	);
	let mut d = Designer { snap: grid, zoom: Zoom::Fixed(1.0), ..Default::default() };
	d.grid.size = 8.0;
	let ctx = Context::default();
	frame(&ctx, &mut e, &mut d, vec![]);
	frame(&ctx, &mut e, &mut d, vec![]);
	(path, e, page_id, d, ctx)
}

/// Where a question's words are on the screen.
fn question(ctx: &Context, e: &Entry, page_id: i64, name: &str) -> Rect {
	let id = egui::Id::unique(("designer-field", page_id, ids(e, &[name])[0]));
	ctx.read_response(id.with("Whole")).unwrap().rect
}

/// Where a question is on the page, in points at 100%.
fn spot(e: &Entry, name: &str) -> Pos2 {
	let (x, y) = e.form.field(name).unwrap().def.prompt_position.unwrap();
	pos2(x as f32 * PAGE.x, y as f32 * PAGE.y)
}

/// The corner of the page on the screen, moved by scrolling.
fn corner(ctx: &Context, e: &Entry, page_id: i64, z: f32) -> Pos2 {
	question(ctx, e, page_id, "Age").min - spot(e, "Age").to_vec2() * z
}

#[test]
fn quick_questions_never_cover_each_other() {
	for beside in [false, true] {
		let tag = if beside { "next-beside" } else { "next-below" };
		let (path, mut e, page_id) = placed_project(tag, &[]);
		e.form.label_beside = beside;
		let mut d = Designer { snap: true, ..Default::default() };
		let mut at = pos2(40.0, 40.0);
		for n in 0..30 {
			let mut def = FieldDef::new(&format!("Q{n}"), "Question", FieldType::Text);
			place_new(&e.form, &mut def, at, Snap::of(&d));
			e.project.add_field("Cases", page_id, &def).unwrap();
			e.reload().unwrap();
			e.form.label_beside = beside;
			at = next_spot(&e.form, page_id, &def, d.grid.size).unwrap();
			d.selected.clear();
		}
		let page = Rect::from_min_size(Pos2::ZERO, page_size(&e.form));
		let placed = page_fields(&e.form, page_id, page);
		let mut columns = std::collections::BTreeSet::new();
		for (n, (_, a)) in placed.iter().enumerate() {
			columns.insert(a.prompt.x as i32);
			assert!(page.contains_rect(a.rect()), "{beside}, {n}: {:?}", a.rect());
			for (_, b) in &placed[n + 1..] {
				let both = a.rect().shrink(0.5).intersects(b.rect());
				assert!(!both, "{beside}, {n}: {:?} {:?}", a.rect(), b.rect());
			}
		}
		assert!(beside || columns.len() > 1, "a full page goes on beside: {columns:?}");
		let _ = std::fs::remove_file(path);
	}
}

#[test]
fn a_place_held_by_a_guide_is_not_put_back_on_the_grid() {
	let (path, mut e, page_id, mut d, ctx) = open("held", true);
	let sex = spot(&e, "Sex");
	assert!(sex.x % 8.0 > 0.5, "Sex stands off the grid: {sex:?}");
	let from = question(&ctx, &e, page_id, "Age").min + vec2(2.0, 2.0);
	let to = from + vec2(sex.x - spot(&e, "Age").x + 3.0, 60.0);
	gesture(&ctx, &mut e, &mut d, from, to);
	assert!((spot(&e, "Age").x - sex.x).abs() < 0.6, "{:?} {sex:?}", spot(&e, "Age"));
	let _ = std::fs::remove_file(path);
}

#[test]
fn ctrl_drag_leaves_the_question_and_drops_a_copy() {
	let (path, mut e, page_id, mut d, ctx) = open("ctrl-drag", false);
	let (age, count) = (spot(&e, "Age"), e.form.fields.len());
	let from = question(&ctx, &e, page_id, "Age").min + vec2(2.0, 2.0);
	let ctrl = egui::Modifiers { ctrl: true, command: true, ..OFF };
	gesture_with(&ctx, &mut e, &mut d, from, from + vec2(20.0, 130.0), ctrl);
	assert_eq!(e.form.fields.len(), count + 1, "{}", d.message);
	assert_eq!(spot(&e, "Age"), age);
	let copy = e.form.fields.iter().max_by_key(|f| f.field_id).unwrap();
	assert_eq!(copy.def.prompt, "Age");
	let at = spot(&e, &copy.def.name.clone());
	assert!((at - age - vec2(20.0, 130.0)).length() < 8.0, "{at:?} {age:?}");
	let _ = std::fs::remove_file(path);
}

#[test]
fn shift_pressed_in_a_drag_keeps_it_straight() {
	let (path, mut e, page_id, mut d, ctx) = open("straight", false);
	let age = spot(&e, "Age");
	let from = question(&ctx, &e, page_id, "Age").min + vec2(2.0, 2.0);
	let to = from + vec2(11.0, 120.0);
	frame(&ctx, &mut e, &mut d, vec![Event::PointerMoved(from)]);
	frame(&ctx, &mut e, &mut d, vec![button(from, PointerButton::Primary, true)]);
	frame(&ctx, &mut e, &mut d, vec![Event::PointerMoved(from + vec2(4.0, 30.0))]);
	let shift = egui::Modifiers::SHIFT;
	frame_with(&ctx, &mut e, &mut d, vec![Event::PointerMoved(to)], shift);
	let up = vec![button(to, PointerButton::Primary, false)];
	frame_with(&ctx, &mut e, &mut d, up, shift);
	let now = spot(&e, "Age");
	assert!((now.x - age.x).abs() < 0.1 && now.y > age.y + 100.0, "{age:?} {now:?}");
	let _ = std::fs::remove_file(path);
}

#[test]
fn escape_puts_a_drag_back_and_leaves_the_selection() {
	let (path, mut e, page_id, mut d, ctx) = open("escape", false);
	let age = spot(&e, "Age");
	let words = question(&ctx, &e, page_id, "Age").min + vec2(2.0, 2.0);
	d.selected = ids(&e, &["Town"]);
	let empty = corner(&ctx, &e, page_id, 1.0) + vec2(20.0, 20.0);
	for (from, by) in [(words, vec2(40.0, 50.0)), (empty, vec2(600.0, 500.0))] {
		frame(&ctx, &mut e, &mut d, vec![Event::PointerMoved(from)]);
		frame(&ctx, &mut e, &mut d, vec![button(from, PointerButton::Primary, true)]);
		frame(&ctx, &mut e, &mut d, vec![Event::PointerMoved(from + by)]);
		frame(&ctx, &mut e, &mut d, vec![key(egui::Key::Escape)]);
		frame(&ctx, &mut e, &mut d, vec![Event::PointerMoved(from + by * 1.1)]);
		let up = button(from + by * 1.1, PointerButton::Primary, false);
		frame(&ctx, &mut e, &mut d, vec![up]);
		assert_eq!(spot(&e, "Age"), age);
		assert_eq!(d.selected, ids(&e, &["Town"]));
	}
	let _ = std::fs::remove_file(path);
}

#[test]
fn zooming_keeps_the_spot_under_the_pointer() {
	let at = vec2(300.0, 200.0);
	let most = vec2(4000.0, 4000.0);
	let now = scrolled(vec2(100.0, 50.0), at, 1.5, most);
	assert_eq!((now + at) / 1.5, vec2(400.0, 250.0));
	assert_eq!(scrolled(Vec2::ZERO, at, 0.5, vec2(-10.0, 90.0)), Vec2::ZERO);

	let (path, mut e, page_id, mut d, ctx) = open("zoom-spot", false);
	d.zoom = Zoom::Fixed(2.0);
	frame(&ctx, &mut e, &mut d, vec![]);
	let pointer = pos2(520.0, 640.0);
	frame(&ctx, &mut e, &mut d, vec![Event::PointerMoved(pointer)]);
	let under = |ctx: &Context, e: &Entry, z: f32| (pointer - corner(ctx, e, page_id, z)) / z;
	let before = under(&ctx, &e, 2.0);
	frame(&ctx, &mut e, &mut d, vec![Event::Zoom(1.25)]);
	frame(&ctx, &mut e, &mut d, vec![]);
	let Zoom::Fixed(z) = d.zoom else { panic!("a fixed zoom") };
	assert!((z - 2.5).abs() < 0.011, "{z}");
	let after = under(&ctx, &e, z);
	assert!((after - before).length() < 1.0, "{before:?} {after:?}");
	let _ = std::fs::remove_file(path);
}

#[test]
fn space_or_the_middle_button_moves_the_page_alone() {
	let (path, mut e, page_id, mut d, ctx) = open("pan", false);
	d.zoom = Zoom::Fixed(2.0);
	frame(&ctx, &mut e, &mut d, vec![]);
	frame(&ctx, &mut e, &mut d, vec![]);
	let places = ["Age", "Sex", "Town"].map(|n| spot(&e, n));
	for which in [PointerButton::Middle, PointerButton::Primary] {
		let space = which == PointerButton::Primary;
		// there and back, so that neither stops at the page's end
		let way = if space { vec2(-40.0, -80.0) } else { vec2(40.0, 80.0) };
		let was = corner(&ctx, &e, page_id, 2.0);
		let from = pos2(500.0, 700.0);
		frame(&ctx, &mut e, &mut d, vec![Event::PointerMoved(from)]);
		if space {
			frame(&ctx, &mut e, &mut d, vec![key(egui::Key::Space)]);
		}
		frame(&ctx, &mut e, &mut d, vec![button(from, which, true)]);
		for n in 1..=4 {
			let to = from - way * (n as f32 / 4.0);
			frame(&ctx, &mut e, &mut d, vec![Event::PointerMoved(to)]);
		}
		let to = from - way;
		frame(&ctx, &mut e, &mut d, vec![button(to, which, false)]);
		let up = Event::Key {
			key: egui::Key::Space,
			physical_key: None,
			pressed: false,
			repeat: false,
			modifiers: OFF,
		};
		frame(&ctx, &mut e, &mut d, vec![up]);
		frame(&ctx, &mut e, &mut d, vec![]);
		let by = corner(&ctx, &e, page_id, 2.0) - was;
		assert!((by + way).length() < 1.0, "{which:?}: {by:?}");
		assert!(d.selected.is_empty());
	}
	assert_eq!(["Age", "Sex", "Town"].map(|n| spot(&e, n)), places);
	let _ = std::fs::remove_file(path);
}

#[test]
fn delete_and_select_all_work_on_the_page_only() {
	let (path, mut e, page_id, mut d, ctx) = open("delete-key", false);
	let ctrl = egui::Modifiers { ctrl: true, command: true, ..OFF };
	let all = Event::Key {
		key: egui::Key::A,
		physical_key: None,
		pressed: true,
		repeat: false,
		modifiers: ctrl,
	};
	frame_with(&ctx, &mut e, &mut d, vec![all], ctrl);
	assert_eq!(d.selected.len(), 3);
	d.selected = ids(&e, &["Sex"]);
	frame(&ctx, &mut e, &mut d, vec![key(egui::Key::Delete)]);
	assert!(e.form.field("Sex").is_none(), "{}", d.message);
	assert_eq!(e.form.fields.len(), 2);
	// while something else has the keyboard, the keys are not the page's
	d.selected = ids(&e, &["Age"]);
	ctx.memory_mut(|m| m.request_focus(egui::Id::unique("a text box")));
	let _ = page_id;
	frame(&ctx, &mut e, &mut d, vec![key(egui::Key::Backspace)]);
	assert!(e.form.field("Age").is_some());
	let _ = std::fs::remove_file(path);
}

#[test]
fn copy_works_when_the_keyboard_is_nowhere() {
	let (path, mut e, _, mut d, ctx) = open("copy-nowhere", false);
	let ctrl = egui::Modifiers { ctrl: true, command: true, ..OFF };
	let press = || RawInput {
		events: vec![Event::Key {
			key: egui::Key::C,
			physical_key: None,
			pressed: true,
			repeat: false,
			modifiers: ctrl,
		}],
		..Default::default()
	};
	let mut input = press();
	route_text_clipboard(&ctx, &mut input);
	assert!(matches!(input.events[0], Event::Copy), "nothing selected: text copy");
	d.selected = ids(&e, &["Age"]);
	frame(&ctx, &mut e, &mut d, vec![]);
	assert!(ctx.memory(|m| m.focused()).is_none());
	let mut input = press();
	route_text_clipboard(&ctx, &mut input);
	frame_with(&ctx, &mut e, &mut d, input.events, ctrl);
	assert_eq!(d.clipboard.len(), 1, "{}", d.message);
	let _ = std::fs::remove_file(path);
}

#[test]
fn f11_and_escape_go_to_the_full_screen_and_back() {
	let (path, mut e, _, mut d, ctx) = open("full", false);
	frame(&ctx, &mut e, &mut d, vec![key(egui::Key::Escape)]);
	assert!(!d.full);
	frame(&ctx, &mut e, &mut d, vec![key(egui::Key::F11)]);
	assert!(d.full);
	// Esc closes what is open first
	d.quick = true;
	d.new_position = Some((e.form.pages[0].page_id, pos2(80.0, 80.0)));
	frame(&ctx, &mut e, &mut d, vec![key(egui::Key::Escape)]);
	assert!(d.full && !d.quick);
	frame(&ctx, &mut e, &mut d, vec![]);
	frame(&ctx, &mut e, &mut d, vec![key(egui::Key::Escape)]);
	assert!(!d.full);
	let _ = std::fs::remove_file(path);
}
