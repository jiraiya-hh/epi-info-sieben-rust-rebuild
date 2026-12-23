//! New variables made in the dashboard.

use super::*;

/// An expression recode's "= expression" box; true when it was edited.
pub(super) fn expression_row(ui: &mut egui::Ui, r: &mut model::Recode) -> bool {
	ui.horizontal(|ui| {
		ui.label("=");
		ui.add(egui::TextEdit::singleline(&mut r.expr)
			.hint_text("AGE, AGE * 12, YEARS(DOB, VISITDATE), FIRST & \" \" & LAST")
			.desired_width(420.0))
			.lost_focus()
	})
	.inner
}

/// A recoded variable's first row: its name, how it is made, its source
/// A recoded variable's first rows: its name and Delete, how it is made,
/// then its source and "holds numbers". Short rows, so they fit the side
/// panel. Returns (changed, Delete clicked).
pub(super) fn recode_header(
	ui: &mut egui::Ui,
	k: usize,
	r: &mut model::Recode,
	vars: &[String],
) -> (bool, bool) {
	let mut changed = false;
	let mut delete = false;
	ui.horizontal(|ui| {
		ui.label(tr("New variable"));
		changed |= ui
			.add(egui::TextEdit::singleline(&mut r.name)
				.hint_text(tr("e.g. AgeGroup"))
				.desired_width(130.0))
			.lost_focus();
		delete = ui.small_button(tr("Delete")).clicked();
	});
	let mut how = r.how;
	ui.horizontal_wrapped(|ui| {
		for h in model::How::ALL {
			ui.selectable_value(&mut how, h, tr(h.label()));
		}
	});
	if how != r.how {
		r.how = how;
		changed = true;
		if how == model::How::Clusters && r.name.is_empty() {
			r.name = "ClusterID".into();
		}
		if how == model::How::Nearest && r.name.is_empty() {
			r.name = "DistKm".into();
		}
		if how == model::How::Nearest && r.nearest == model::Nearest::default() {
			r.nearest.name_variable = "NearestFacility".into();
		}
	}
	ui.horizontal(|ui| {
		if r.how == model::How::Ranges {
			ui.label(tr("from"));
			let own: Vec<String> = vars
				.iter()
				.filter(|v| !v.eq_ignore_ascii_case(&r.name))
				.cloned()
				.collect();
			changed |= pick(ui, (k, "recode-src"), &mut r.source, &own, false);
		}
		if !matches!(r.how, model::How::Nearest | model::How::Clusters) {
			changed |= ui.checkbox(&mut r.numeric, tr("holds numbers")).changed();
		}
	});
	(changed, delete)
}

pub(super) fn cluster_rows(
	ui: &mut egui::Ui,
	i: usize,
	c: &mut model::ClusterFields,
	vars: &[String],
) -> bool {
	let mut changed = false;
	egui::Grid::new(("cluster_fields", i)).show(ui, |ui| {
		for (key, field) in [
			("Latitude", &mut c.lat),
			("Longitude", &mut c.lon),
			("Date field", &mut c.date),
		] {
			ui.label(tr(key));
			changed |= pick(ui, (i, key), field, vars, false);
			ui.end_row();
		}
		ui.label(tr("Distance (km)"));
		changed |= ui
			.add(egui::DragValue::new(&mut c.km).speed(0.1).range(0.0..=f64::MAX))
			.changed();
		ui.end_row();
		ui.label(tr("Days"));
		changed |= ui.add(egui::DragValue::new(&mut c.days)).changed();
		ui.end_row();
		ui.label(tr("Minimum cases"));
		changed |= ui
			.add(egui::DragValue::new(&mut c.min_cases).range(1..=u32::MAX))
			.changed();
		ui.end_row();
	});
	changed
}

pub(super) fn nearest_rows(
	ui: &mut egui::Ui,
	i: usize,
	n: &mut model::Nearest,
	vars: &[String],
	attrs: Option<&Result<Vec<String>, String>>,
) -> (bool, bool) {
	let mut changed = false;
	ui.label(tr("Straight-line distance in km"));
	egui::Grid::new(("nearest_coordinates", i)).show(ui, |ui| {
		ui.label(tr("Latitude"));
		changed |= pick(ui, (i, "nearest-lat"), &mut n.lat, vars, false);
		ui.end_row();
		ui.label(tr("Longitude"));
		changed |= pick(ui, (i, "nearest-lon"), &mut n.lon, vars, false);
		ui.end_row();
	});
	let (edited, browse) = ui
		.push_id("nearest", |ui| {
			facility_settings(ui, i, &mut n.file, &mut n.name_field, attrs)
		})
		.inner;
	changed |= edited;
	ui.horizontal(|ui| {
		ui.label(tr("Name variable (optional)"));
		changed |= ui.text_edit_singleline(&mut n.name_variable).lost_focus();
	});
	(changed, browse)
}

/// A recode row's new value with its ✕ beside it, in one grid cell.
/// Returns (value edited, ✕ clicked).
pub(super) fn value_and_drop(ui: &mut egui::Ui, v: &mut String, width: f32) -> (bool, bool) {
	ui.horizontal(|ui| {
		let edited =
			ui.add(egui::TextEdit::singleline(v).desired_width(width)).lost_focus();
		(edited, ui.add(icons::icon_button(ui, Icon::X)).clicked())
	})
	.inner
}

/// A conditional recode's rows: the first condition that holds gives the value.
pub(super) fn conditional_rows(ui: &mut egui::Ui, k: usize, r: &mut model::Recode) -> bool {
	let mut changed = false;
	let mut drop_row = None;
	egui::Grid::new(("cond-rows", k)).num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
		ui.label(egui::RichText::new(tr("When (the first that holds)")).weak());
		ui.label(egui::RichText::new(tr("Value")).weak());
		ui.end_row();
		for (j, (c, _, v)) in r.rows.iter_mut().enumerate() {
			changed |= ui
				.add(egui::TextEdit::singleline(c)
					.hint_text(tr("e.g. AGE < 5 AND ILL = (+)"))
					.desired_width(220.0))
				.lost_focus();
			let (edited, drop) = value_and_drop(ui, v, 120.0);
			changed |= edited;
			if drop {
				drop_row = Some(j);
			}
			ui.end_row();
		}
	});
	if let Some(j) = drop_row {
		r.rows.remove(j);
		changed = true;
	}
	ui.horizontal(|ui| {
		if ui.small_button(tr("+ Condition")).clicked() {
			r.rows.push(Default::default());
		}
		ui.label(tr("Otherwise"));
		changed |= ui
			.add(egui::TextEdit::singleline(&mut r.otherwise)
				.hint_text(tr("(left empty)"))
				.desired_width(140.0))
			.lost_focus();
	});
	changed
}

/// A range recode's rows, the "Fill ranges" helper and the value for anything else.
pub(super) fn range_rows(
	ui: &mut egui::Ui,
	k: usize,
	r: &mut model::Recode,
	fill: &mut std::collections::HashMap<usize, (String, String, String)>,
	status: &mut String,
) -> bool {
	let mut changed = false;
	let mut drop_row = None;
	egui::Grid::new(("recode-rows", k))
		.num_columns(3)
		.spacing([8.0, 4.0])
		.min_col_width(80.0)
		.show(ui, |ui| {
			ui.label(egui::RichText::new(tr("From")).weak());
			ui.label(egui::RichText::new(tr("To (not included)")).weak());
			ui.label(egui::RichText::new(tr("New value")).weak());
			ui.end_row();
			for (j, (f, t, v)) in r.rows.iter_mut().enumerate() {
				changed |= ui
					.add(egui::TextEdit::singleline(f).desired_width(80.0))
					.lost_focus();
				changed |= ui
					.add(egui::TextEdit::singleline(t).desired_width(90.0))
					.lost_focus();
				let (edited, drop) = value_and_drop(ui, v, 90.0);
				changed |= edited;
				if drop {
					drop_row = Some(j);
				}
				ui.end_row();
			}
		});
	if let Some(j) = drop_row {
		r.rows.remove(j);
		changed = true;
	}
	if ui.small_button(tr("+ Row")).clicked() {
		r.rows.push(Default::default());
	}
	ui.horizontal(|ui| {
		let (a, b, c) =
			fill.entry(k).or_insert_with(|| ("0".into(), "65".into(), "5".into()));
		ui.label(tr("Fill ranges from"));
		ui.add(egui::TextEdit::singleline(a).desired_width(44.0));
		ui.label(tr("to"));
		ui.add(egui::TextEdit::singleline(b).desired_width(44.0));
		ui.label(tr("by"));
		ui.add(egui::TextEdit::singleline(c).desired_width(36.0));
		if ui.small_button(tr("Fill"))
			.on_hover_text(tr("Rows 0-4, 5-9, … and one for the rest (65+)"))
			.clicked()
		{
			match (
				a.trim().parse::<f64>(),
				b.trim().parse::<f64>(),
				c.trim().parse::<f64>(),
			) {
				(Ok(x), Ok(y), Ok(z)) => match r.fill_ranges(x, y, z) {
					Ok(()) => changed = true,
					Err(e) => *status = e,
				},
				_ => *status = "Fill ranges needs three numbers.".into(),
			}
		}
	});
	ui.horizontal(|ui| {
		ui.label(tr("Any other value becomes"));
		changed |= ui
			.add(egui::TextEdit::singleline(&mut r.otherwise)
				.hint_text(tr("(left empty)"))
				.desired_width(140.0))
			.lost_focus();
	});
	changed
}
