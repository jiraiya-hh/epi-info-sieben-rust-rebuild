//! The control for each type of question.

use super::*;

/// A button per choice; returns the one clicked.
pub(super) fn choice_buttons(ui: &mut egui::Ui, items: &[String]) -> Option<String> {
	let mut clicked = None;
	for c in items {
		if ui.button(c).clicked() {
			clicked = Some(c.clone());
		}
	}
	clicked
}

/// The options of a drop-down list, one per line.
pub(super) fn choose_text(ui: &mut egui::Ui, value: &mut String, options: &[String]) {
	for f in options {
		ui.selectable_value(value, f.clone(), f);
	}
}

/// Yes and No as toggles: a click picks one, a second click clears it.
/// True when clicked.
pub(super) fn yes_no_toggle(ui: &mut egui::Ui, text: &mut String) -> bool {
	let mut clicked = false;
	for v in ["Yes", "No"] {
		// framed both ways, so they read as buttons, not words
		if ui.add(egui::Button::new(v).selected(text == v)).clicked() {
			clicked = true;
			*text = if text == v { String::new() } else { v.into() };
		}
	}
	clicked
}

/// A Date or Date-time field.
pub(super) fn date_widget(
	ui: &mut egui::Ui,
	id: egui::Id,
	d: &epi_data::project::FieldDef,
	text: &mut String,
) {
	let order = epi_ui::fonts::date_order(ui.ctx());
	let compact = d.prompt_position.is_some();
	let size = ui.available_size();
	let row = ui.horizontal(|ui| {
		let hint = if d.kind == FieldType::Date {
			order.label().to_string()
		} else {
			format!("{} HH:MM", order.label())
		};
		// the box shows the date in the Display order; the record keeps
		// YYYY-MM-DD. While typing, what was typed stays as it is.
		let shown_id = id.with("shown");
		let focused = ui.memory(|m| m.has_focus(id));
		let mut shown = ui
			.data(|m| m.get_temp::<String>(shown_id))
			.filter(|_| focused)
			.unwrap_or_else(|| local_date(text, order));
		let response = ui.add(egui::TextEdit::singleline(&mut shown)
			.id(id)
			.desired_width(if compact {
				ui.available_width()
			} else {
				160.0 * canvas::zoom()
			})
			.min_size(if compact { size } else { egui::Vec2::ZERO })
			.align(if compact {
				egui::Align2::LEFT_CENTER
			} else {
				egui::Align2::LEFT_TOP
			})
			.hint_text(hint));
		if response.changed() {
			let (date_part, rest) =
				shown.trim().split_once(' ').unwrap_or((shown.trim(), ""));
			*text = match order.read(date_part) {
				Some(day) if rest.is_empty() => day.to_string(),
				Some(day) => format!("{day} {rest}"),
				None => shown.trim().to_string(),
			};
		}
		if response.has_focus() {
			ui.data_mut(|m| m.insert_temp(shown_id, shown.clone()));
		} else {
			ui.data_mut(|m| m.remove::<String>(shown_id));
		}
		date_note(ui, &response, text, order, compact);
		let mut today;
		if compact {
			today = today_in_box(ui, &response, &shown);
			response.context_menu(|ui| {
				if ui.button(tr("Today")).clicked() {
					today = true;
					ui.close();
				}
			});
		} else {
			today = ui.small_button(tr("Today")).clicked();
		}
		if today {
			ui.data_mut(|m| m.remove::<String>(shown_id));
			let now = epi_data::DateTime::local_now();
			*text = if d.kind == FieldType::Date {
				now.date().to_string()
			} else {
				now.to_string()
			};
		}
		response
	});
	let response = row.inner;
	if compact {
		return;
	}
	if let Some(why) = date_error(text, order, response.has_focus()) {
		ui.painter().rect_stroke(
			response.rect.expand(1.0),
			3.0,
			egui::Stroke::new(2.0, ui.visuals().error_fg_color),
			egui::StrokeKind::Outside,
		);
		ui.colored_label(ui.visuals().error_fg_color, why);
	}
}

/// The day portion of a Date or Date-time field.
pub(super) fn entered_day(text: &str, order: epi_data::DateOrder) -> Option<epi_data::Date> {
	let text = text.trim();
	order.read(text.split_once(' ').map_or(text, |(day, _)| day))
}

/// Today, at the right inside a date box that has its place on the page: there
/// while the box is in use or under the pointer, if it covers nothing typed.
/// Tab goes past it, to the next question. True when clicked.
fn today_in_box(ui: &mut egui::Ui, date: &egui::Response, shown: &str) -> bool {
	let button = egui::Button::new(egui::RichText::new(tr("Today")).small())
		.small()
		.sense(egui::Sense::CLICK);
	let font = egui::TextStyle::Body.resolve(ui.style());
	let wide = |text: &str| {
		let galley =
			ui.painter().layout_no_wrap(text.into(), font.clone(), egui::Color32::RED);
		galley.size().x
	};
	let size = egui::vec2(wide(tr("Today")) + 8.0, date.rect.height() - 4.0);
	let right = date.rect.right_center() - egui::vec2(3.0 + size.x / 2.0, 0.0);
	let place = egui::Rect::from_center_size(right, size);
	let used = date.has_focus() || ui.rect_contains_pointer(date.rect);
	if !used || !date.enabled() || date.rect.left() + wide(shown) + 12.0 > place.left() {
		return false;
	}
	ui.place(place, button).clicked()
}

pub(super) fn date_error(
	text: &str,
	order: epi_data::DateOrder,
	focused: bool,
) -> Option<&'static str> {
	(!focused && !text.trim().is_empty() && entered_day(text, order).is_none())
		.then(|| tr("Not a real date: check the day and month"))
}

/// Under or on a date box: the date in words or "after today".
pub(super) fn date_note(
	ui: &mut egui::Ui,
	response: &egui::Response,
	text: &str,
	order: epi_data::DateOrder,
	compact: bool,
) {
	match entered_day(text, order) {
		Some(day) if compact => {
			let future = day > epi_data::DateTime::local_now().date();
			if future {
				ui.painter().rect_stroke(
					response.rect.expand(1.0),
					3.0,
					egui::Stroke::new(1.5, ui.visuals().warn_fg_color),
					egui::StrokeKind::Outside,
				);
			}
			let tip = if future {
				format!("{} · {}", day.words(), tr("after today"))
			} else {
				day.words()
			};
			response.clone().on_hover_text(tip);
		}
		Some(day) => {
			ui.label(egui::RichText::new(day.words()).weak());
			// a soft check, never a block: a birth or onset date after
			// today is usually a typing slip
			if day > epi_data::DateTime::local_now().date() {
				ui.colored_label(ui.visuals().warn_fg_color, tr("after today"));
			}
		}
		None => {}
	}
}

/// A stored YYYY-MM-DD (with any time after it) in the Display order;
/// anything else as it is.
pub(super) fn local_date(text: &str, order: epi_data::DateOrder) -> String {
	let (date_part, rest) = text.split_once(' ').unwrap_or((text, ""));
	match epi_data::Date::parse(date_part) {
		Some(day) if rest.is_empty() => order.write(day),
		// a time of 00:00:00 from an old Access record says nothing
		Some(day) if rest.trim() == "00:00:00" => order.write(day),
		Some(day) => format!("{} {rest}", order.write(day)),
		None => text.to_string(),
	}
}

/// Read a typed letter only while this list has keyboard focus.
pub(super) fn typed_letter(response: &egui::Response) -> Option<char> {
	if !response.has_focus() {
		return None;
	}
	response.ctx.input(|input| {
		input.events.iter().find_map(|event| {
			let egui::Event::Text(s) = event else { return None };
			let mut chars = s.chars();
			let c = chars.next()?;
			(chars.next().is_none() && c.is_alphanumeric()).then_some(c)
		})
	})
}

/// Search after the current choice and wrap once at the end.
pub(super) fn next_choice<'a>(
	choices: impl Iterator<Item = (usize, &'a str)>,
	current: Option<usize>,
	letter: char,
	comment: bool,
) -> Option<usize> {
	let prefix = letter.to_lowercase().to_string();
	let mut first = None;
	for (i, value) in choices {
		let caption = if comment {
			value.split_once('-').map_or(value, |(_, label)| label.trim())
		} else {
			value
		};
		if !value.to_lowercase().starts_with(&prefix)
			&& !caption.to_lowercase().starts_with(&prefix)
		{
			continue;
		}
		if current.is_none_or(|at| i > at) {
			return Some(i);
		}
		first.get_or_insert(i);
	}
	first
}

/// A list of choices (legal values or comment legal). True when chosen.
pub(super) fn legal_widget(
	ui: &mut egui::Ui,
	i: (&str, usize),
	d: &epi_data::project::FieldDef,
	text: &mut String,
) -> bool {
	let mut choice = false;
	let shown = if text.is_empty() { "choose…".to_string() } else { text.clone() };
	// on a laid-out form: as wide as its box, so the ▼ is not cut off
	let width = if d.prompt_position.is_some() {
		ui.available_width()
	} else {
		240.0 * canvas::zoom()
	};
	let combo = egui::ComboBox::from_id_salt(("combo", i.0, i.1))
		.width(width)
		.selected_text(shown)
		.show_ui(ui, |ui| {
			choice |= ui.selectable_value(text, String::new(), "(blank)").clicked();
			for c in &d.choices {
				choice |= ui
					.selectable_value(text, c.clone(), c)
					.on_hover_text(if d.kind == FieldType::CommentLegal {
						format!("stored as {}", comment_code(c))
					} else {
						String::new()
					})
					.clicked();
			}
		});
	if let Some(letter) = typed_letter(&combo.response) {
		let current = d.choices.iter().position(|c| c == text);
		let choices = d.choices.iter().map(String::as_str).enumerate();
		if let Some(i) =
			next_choice(choices, current, letter, d.kind == FieldType::CommentLegal)
		{
			text.clone_from(&d.choices[i]);
			return true;
		}
	}
	choice
}

/// A Time field.
pub(super) fn time_widget(ui: &mut egui::Ui, id: egui::Id, text: &mut String) {
	ui.horizontal(|ui| {
		ui.add(egui::TextEdit::singleline(text)
			.id(id)
			.desired_width(90.0 * canvas::zoom())
			.hint_text("HH:MM"));
		if ui.small_button(tr("Now")).clicked() {
			let t = epi_data::DateTime::local_now().to_string();
			*text = t
				.split(' ')
				.nth(1)
				.map(|x| x.chars().take(5).collect())
				.unwrap_or_default();
		}
	});
}

/// A Codes field: pick a code; the linked fields fill in. True when picked.
pub(super) fn codes_widget(
	ui: &mut egui::Ui,
	i: (&str, usize),
	d: &epi_data::project::FieldDef,
	text: &mut String,
	narrow: bool,
	only: Option<&[String]>,
) -> bool {
	let mut choice = false;
	let placed = d.prompt_position.is_some().then(|| ui.available_size());
	let w = |x: f32| {
		placed.map_or(x * canvas::zoom() * if narrow { 0.6 } else { 1.0 }, |size| size.x)
	};

	let shown = if text.is_empty() { "choose…".to_string() } else { text.clone() };
	let rows = || {
		let mut seen = std::collections::HashSet::new();
		d.code_table.iter().skip(1).filter(move |row| {
			row.first().is_some_and(|v| {
				!v.trim().is_empty()
					&& only.is_none_or(|o| o.contains(v))
					&& seen.insert(v.as_str())
			})
		})
	};
	let combo = egui::ComboBox::from_id_salt(("codes", i.0, i.1))
		.width(w(240.0))
		.selected_text(shown)
		.show_ui(ui, |ui| {
			choice |= ui.selectable_value(text, String::new(), "(blank)").clicked();
			let head = d.code_table.first().cloned().unwrap_or_default();
			// each choice once (a state has a row per county), and only
			// those allowed by the field that narrows it
			for row in rows() {
				let v = &row[0];
				// what else this choice fills, as a hint
				let fills: Vec<String> = head
					.iter()
					.zip(row)
					.skip(1)
					.map(|(h, c)| format!("{h}: {c}"))
					.collect();
				choice |= ui
					.selectable_value(text, v.clone(), v)
					.on_hover_text(fills.join(", "))
					.clicked();
			}
		});
	if let Some(letter) = typed_letter(&combo.response) {
		let values: Vec<_> = rows().map(|r| r[0].as_str()).collect();
		let current = values.iter().position(|&v| v == text.as_str());
		if let Some(i) =
			next_choice(values.iter().copied().enumerate(), current, letter, false)
		{
			*text = values[i].to_owned();
			return true;
		}
	}
	choice
}

/// Options display their labels and store their positions, starting at zero.
pub(super) fn option_widget(ui: &mut egui::Ui, choices: &[String], text: &mut String) -> bool {
	let mut changed = false;
	ui.horizontal_wrapped(|ui| {
		for (i, label) in choices.iter().enumerate() {
			let radio = ui.radio(text.parse().ok() == Some(i), label);
			let index = if radio.clicked() {
				Some(i)
			} else {
				typed_letter(&radio).and_then(|letter| {
					next_choice(
						choices.iter().map(String::as_str).enumerate(),
						text.parse().ok(),
						letter,
						false,
					)
				})
			};
			if let Some(index) = index {
				*text = index.to_string();
				changed = true;
			}
		}
		if !text.is_empty() && ui.small_button(tr("clear")).clicked() {
			text.clear();
			changed = true;
		}
	});
	changed
}

/// The input for one field; edits `text` (see model::Buffer).
pub(super) fn field_widget(
	ui: &mut egui::Ui,
	key: (&str, usize),
	d: &epi_data::project::FieldDef,
	text: &mut String,
	narrow: bool,
	only: Option<&[String]>,
) -> bool {
	let mut choice = false;
	let id = field_widget_id(key);
	let i = key;
	// side by side: inputs take less room
	let placed = d.prompt_position.is_some().then(|| ui.available_size());
	let w = |x: f32| {
		placed.map_or(x * canvas::zoom() * if narrow { 0.6 } else { 1.0 }, |size| size.x)
	};
	let minimum = placed.unwrap_or(egui::Vec2::ZERO);
	match d.kind {
		FieldType::Text | FieldType::Uppercase | FieldType::Number | FieldType::Phone => {
			// a number keeps room for a coordinate (16.674123) even side by side
			let w = if d.kind == FieldType::Number && placed.is_none() {
				w(140.0).max(110.0 * canvas::zoom())
			} else if d.kind == FieldType::Phone {
				placed.map_or(200.0 * canvas::zoom(), |size| size.x)
			} else {
				w(360.0)
			};
			let hint = match (d.kind, &d.lower, &d.upper) {
				(FieldType::Number, Some(l), Some(u)) => format!("{l} – {u}"),
				(FieldType::Phone, _, _) => "e.g. +95 9 123 456 789".into(),
				_ => String::new(),
			};
			let font = ui
				.style()
				.override_font_id
				.clone()
				.unwrap_or_else(|| epi_ui::fonts::entry_font(ui, text));
			let edit = egui::TextEdit::singleline(text)
				.font(font)
				.id(id)
				.desired_width(w)
				.min_size(minimum)
				.align(if placed.is_some() {
					egui::Align2::LEFT_CENTER
				} else {
					egui::Align2::LEFT_TOP
				})
				.hint_text(hint);
			if placed.is_some() {
				ui.add(edit.margin(egui::Margin::symmetric(1, 1)))
					.on_hover_text(text.as_str());
			} else {
				ui.add(edit);
			}
			if d.kind == FieldType::Uppercase && text.chars().any(|c| c.is_lowercase())
			{
				*text = text.to_uppercase();
			}
		}
		FieldType::Multiline => {
			let font = epi_ui::fonts::entry_font(ui, text);
			ui.add(egui::TextEdit::multiline(text)
				.font(font)
				.id(id)
				.desired_width(w(360.0))
				.min_size(minimum)
				.desired_rows(if placed.is_some() { 1 } else { 3 }));
		}
		FieldType::Date | FieldType::DateTime => date_widget(ui, id, d, text),
		FieldType::YesNo => choice |= ui.horizontal(|ui| yes_no_toggle(ui, text)).inner,
		FieldType::Checkbox => {
			let mut on = text == "Yes";
			if ui.checkbox(&mut on, "").changed() {
				choice = true;
				*text = if on { "Yes".into() } else { "No".into() };
			}
		}
		FieldType::Option => choice |= option_widget(ui, &d.choices, text),
		FieldType::LegalValues | FieldType::CommentLegal => {
			choice |= legal_widget(ui, i, d, text)
		}
		FieldType::Time => time_widget(ui, id, text),
		FieldType::AutoId => {
			ui.label(egui::RichText::new(if text.is_empty() {
				"made when the record starts"
			} else {
				text.as_str()
			})
			.monospace()
			.weak());
		}
		FieldType::Codes => choice |= codes_widget(ui, i, d, text, narrow, only),
		FieldType::Grid => grid_widget(ui, i, d, text),
		FieldType::Label
		| FieldType::Related
		| FieldType::Image
		| FieldType::Group
		| FieldType::CommandButton
		| FieldType::Mirror => {}
	}
	choice
}

/// The grid's table: headings, then one row each with a ✕ to remove it.
pub(super) fn grid_table(
	ui: &mut egui::Ui,
	key: (&str, usize),
	d: &epi_data::project::FieldDef,
	rows: &mut [Vec<String>],
	changed: &mut bool,
	remove: &mut Option<usize>,
) {
	egui::Grid::new(("grid", key.0, key.1))
		.num_columns(d.grid.len() + 1)
		.spacing([8.0, 4.0])
		.striped(true)
		.show(ui, |ui| {
			for c in &d.grid {
				ui.label(egui::RichText::new(&c.text).small().strong());
			}
			ui.label("");
			ui.end_row();
			for (r, row) in rows.iter_mut().enumerate() {
				for (c, cell) in d.grid.iter().zip(row.iter_mut()) {
					let before = cell.clone();
					grid_cell(ui, key, r, c, cell);
					*changed |= *cell != before;
				}
				if ui.small_button(tr("✕"))
					.on_hover_text(tr("Remove this row"))
					.clicked()
				{
					*remove = Some(r);
				}
				ui.end_row();
			}
		});
}

/// Yes and No as two buttons; clicking the chosen one clears it.
pub(super) fn yes_no(ui: &mut egui::Ui, cell: &mut String) {
	ui.horizontal(|ui| {
		for v in ["Yes", "No"] {
			if ui.selectable_label(cell.as_str() == v, v).clicked() {
				*cell = if cell.as_str() == v { String::new() } else { v.into() };
			}
		}
	});
}

/// One cell of a grid row: Yes/No buttons, a list of choices, or a box.
pub(super) fn grid_cell(
	ui: &mut egui::Ui,
	key: (&str, usize),
	r: usize,
	c: &epi_data::project::GridColumn,
	cell: &mut String,
) {
	match c.kind {
		FieldType::YesNo => yes_no(ui, cell),
		FieldType::LegalValues if !c.choices.is_empty() => {
			egui::ComboBox::from_id_salt(("gridc", key.0, key.1, r, &c.name))
				.width(120.0)
				.selected_text(if cell.is_empty() {
					"…".to_string()
				} else {
					cell.clone()
				})
				.show_ui(ui, |ui| {
					ui.selectable_value(cell, String::new(), "(blank)");
					for ch in &c.choices {
						ui.selectable_value(cell, ch.clone(), ch);
					}
				});
		}
		k => {
			let (w, hint) = match k {
				FieldType::Number => (70.0, ""),
				FieldType::Date => (100.0, "YYYY-MM-DD"),
				_ => (140.0, ""),
			};
			ui.add_sized([w, 20.0], egui::TextEdit::singleline(cell).hint_text(hint));
		}
	}
}

/// A Grid field: a small table — a row per item, + Row, ✕ to remove.
pub(super) fn grid_widget(
	ui: &mut egui::Ui,
	key: (&str, usize),
	d: &epi_data::project::FieldDef,
	text: &mut String,
) {
	let n = d.grid.len();
	let mut rows = model::grid_buffer_rows(text, n);
	let mut changed = false;
	let mut remove = None;
	egui::Frame::group(ui.style()).inner_margin(6.0).show(ui, |ui| {
		// wide tables scroll sideways rather than squeeze their cells
		egui::ScrollArea::horizontal().id_salt(("grid-scroll", key.0, key.1)).show(
			ui,
			|ui| {
				grid_table(ui, key, d, &mut rows, &mut changed, &mut remove);
			},
		);
		if ui.small_button(tr("+ Row")).clicked() {
			rows.push(vec![String::new(); n + 1]);
			changed = true;
		}
	});
	if let Some(r) = remove {
		rows.remove(r);
		changed = true;
	}
	if changed {
		*text = model::grid_text(&rows);
	}
}

/// An image field: the picture, a box for a file path (or drop a picture
/// on the window), Remove.
pub(super) fn photo_widget(
	ui: &mut egui::Ui,
	key: (&str, usize),
	text: &mut String,
	stored: Option<&Vec<u8>>,
) {
	let t = text.trim().to_string();
	let is_stored = t.starts_with(model::STORED);
	let pic: Option<Result<egui::TextureHandle, String>> = if is_stored {
		stored.map(|b| thumbnail(ui.ctx(), b))
	} else if !t.is_empty() {
		Some(model::read_picture(&t).and_then(|b| thumbnail(ui.ctx(), &b)))
	} else {
		None
	};
	match &pic {
		Some(Ok(tex)) => {
			ui.add(egui::Image::new(tex)
				.max_size(egui::vec2(240.0, 180.0))
				.corner_radius(4.0));
		}
		Some(Err(m)) if !is_stored => {
			ui.label(egui::RichText::new(m).small().color(ui.visuals().warn_fg_color));
		}
		_ => {}
	}
	ui.horizontal(|ui| {
		if is_stored {
			ui.label(egui::RichText::new(&t).small().weak());
		} else {
			ui.add(egui::TextEdit::singleline(text)
				.id(egui::Id::unique(("photo", key.0, key.1)))
				.desired_width(300.0)
				.hint_text("picture file, or drop one on the window"));
		}
		if !text.is_empty() && ui.small_button(tr("Remove")).clicked() {
			text.clear();
		}
	});
}

/// A picture made small for the form, kept between frames.
pub(super) fn thumbnail(ctx: &egui::Context, bytes: &[u8]) -> Result<egui::TextureHandle, String> {
	use std::hash::{Hash, Hasher};
	let mut h = std::collections::hash_map::DefaultHasher::new();
	bytes.len().hash(&mut h);
	bytes[..bytes.len().min(65536)].hash(&mut h);
	bytes[bytes.len().saturating_sub(65536)..].hash(&mut h);
	let id = egui::Id::unique(("thumb", h.finish()));
	if let Some(r) = ctx.data(|d| d.get_temp::<Result<egui::TextureHandle, String>>(id)) {
		return r;
	}
	let r = image::load_from_memory(bytes)
		.map_err(|_| "this picture could not be read".to_string())
		.map(|img| {
			let small = img.thumbnail(480, 480).to_rgba8();
			let size = [small.width() as usize, small.height() as usize];
			ctx.load_texture(
				format!("thumb{}", h.finish()),
				egui::ColorImage::from_rgba_unmultiplied(size, small.as_raw()),
				Default::default(),
			)
		});
	ctx.data_mut(|d| d.insert_temp(id, r.clone()));
	r
}
