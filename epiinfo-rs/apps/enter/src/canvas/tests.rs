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
