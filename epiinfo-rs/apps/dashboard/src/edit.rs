//! Settings of a card.

use super::*;

/// A variable picker; `optional` adds "(none)". True if changed.
pub(super) fn pick(
	ui: &mut egui::Ui,
	id: (usize, &str),
	value: &mut String,
	vars: &[String],
	optional: bool,
) -> bool {
	let before = value.clone();
	let shown = if value.is_empty() {
		if optional { "(none)" } else { "choose…" }.to_string()
	} else {
		value.clone()
	};
	// a search line on top for long lists; typing goes straight into it
	let find_id = egui::Id::unique((id.0, id.1, "find"));
	egui::ComboBox::from_id_salt(id).width(170.0).height(420.0).selected_text(shown).show_ui(
		ui,
		|ui| {
			let mut find: String =
				ui.data_mut(|d| d.get_temp(find_id).unwrap_or_default());
			if vars.len() > 8 {
				let r = ui.add(egui::TextEdit::singleline(&mut find)
					.hint_text(tr("Find a variable"))
					.desired_width(160.0));
				if !r.has_focus() && find.is_empty() {
					r.request_focus();
				}
				ui.data_mut(|d| d.insert_temp(find_id, find.clone()));
			}
			let find = find.to_lowercase();
			if optional && find.is_empty() {
				ui.selectable_value(value, String::new(), "(none)");
			}
			for v in vars.iter().filter(|v| v.to_lowercase().contains(&find)) {
				ui.selectable_value(value, v.clone(), v);
			}
		},
	);
	if *value != before {
		ui.data_mut(|d| d.remove::<String>(find_id));
	}
	*value != before
}

pub(super) fn time_settings(ui: &mut egui::Ui, i: usize, c: &mut Card, dates: &[String]) -> bool {
	ui.label(tr("Time field"));
	let mut changed = pick(ui, (i, "time_field"), &mut c.time_field, dates, true);
	ui.end_row();
	if !c.time_field.is_empty() {
		ui.label(tr("Time step"));
		let before = c.time_step.clone();
		egui::ComboBox::from_id_salt((i, "time_step")).selected_text(&c.time_step).show_ui(
			ui,
			|ui| {
				for step in ["Day", "Week", "Month"] {
					ui.selectable_value(&mut c.time_step, step.into(), step);
				}
			},
		);
		changed |= c.time_step != before;
		ui.end_row();
		ui.label(tr("Show"));
		changed |= ui
			.selectable_value(&mut c.time_cumulative, true, "Up to this date")
			.changed();
		changed |= ui
			.selectable_value(&mut c.time_cumulative, false, "This period only")
			.changed();
		ui.end_row();
	}
	changed
}

/// Map card: coordinates, colour, clusters and distance rings.
pub(super) fn map_point_rows(
	ui: &mut egui::Ui,
	i: usize,
	c: &mut Card,
	vars: &[String],
	groups: &[String],
) -> bool {
	let mut changed = false;
	ui.label(tr("Latitude"));
	changed |= pick(ui, (i, "a"), &mut c.a, vars, false);
	ui.end_row();
	ui.label(tr("Longitude"));
	changed |= pick(ui, (i, "b"), &mut c.b, vars, false);
	ui.end_row();
	ui.label(tr("Colour by"));
	if pick(ui, (i, "c"), &mut c.c, vars, true) {
		c.radius_group.clear();
		changed = true;
	}
	ui.end_row();
	ui.label(tr("Rings"));
	changed |= ui
		.add_enabled(
			!c.c.trim().is_empty(),
			egui::Checkbox::new(&mut c.group_rings, tr("Ring each group")),
		)
		.changed();
	ui.end_row();
	ui.label(tr("Clusters"));
	changed |= ui.checkbox(&mut c.cluster, tr("Group records close together")).changed();
	ui.end_row();
	ui.label(tr("Rings (km)"));
	changed |= ui
		.add(egui::DragValue::new(&mut c.radius).range(0.0..=1_000_000.0).speed(0.1))
		.on_hover_text(tr("0 draws no rings"))
		.changed();
	ui.end_row();
	if c.radius > 0.0 && c.facilities.trim().is_empty() && !c.c.is_empty() {
		ui.label(tr("Ring centre group"));
		changed |= pick(ui, (i, "radius_group"), &mut c.radius_group, groups, true);
		ui.end_row();
	}
	changed
}

/// Map card: area values or dot density, and records on top.
pub(super) fn map_area_rows(ui: &mut egui::Ui, i: usize, c: &mut Card, vars: &[String]) -> bool {
	let mut changed = false;
	let dots = c.chart == "Dot density";
	if !dots {
		changed |= map_shade_row(ui, i, c);
	}
	ui.label(if dots { tr("Count") } else { tr("Variable") });
	changed |= pick(ui, (i, "a"), &mut c.a, vars, false);
	ui.end_row();
	if dots {
		ui.label(tr("One dot ="));
		ui.horizontal(|ui| {
			changed |= ui
				.add(egui::DragValue::new(&mut c.dot_value).range(1..=1_000_000))
				.changed();
			ui.label(tr("records"));
		});
		ui.end_row();
	}
	ui.label(tr("Area variable"));
	changed |= pick(ui, (i, "b"), &mut c.b, vars, false);
	ui.end_row();
	ui.label(tr("Records on top"));
	ui.horizontal(|ui| {
		changed |= pick(ui, (i, "lat"), &mut c.lat, vars, true);
		changed |= pick(ui, (i, "lon"), &mut c.lon, vars, true);
	})
	.response
	.on_hover_text(tr("Latitude and longitude: the records as points over the shaded areas"));
	ui.end_row();
	if !c.lat.is_empty() && !c.lon.is_empty() {
		ui.label(tr("Colour points by"));
		changed |= pick(ui, (i, "point_group"), &mut c.point_group, vars, true);
		ui.end_row();
	}
	changed
}

pub(super) fn map_shade_row(ui: &mut egui::Ui, i: usize, c: &mut Card) -> bool {
	ui.label(tr("Shade by"));
	let selected = if c.population_rate {
		tr("Rate per population")
	} else if c.agg == "COUNT" {
		tr("Count")
	} else {
		&c.agg
	};
	let mut changed = false;
	egui::ComboBox::from_id_salt((i, "agg")).selected_text(selected).show_ui(ui, |ui| {
		for agg in AGGS {
			let label = if agg == "COUNT" { tr("Count") } else { agg };
			if ui.selectable_label(!c.population_rate && c.agg == agg, label).clicked()
			{
				changed |= c.population_rate || c.agg != agg;
				c.population_rate = false;
				c.agg = agg.into();
			}
		}
		if ui.selectable_label(c.population_rate, tr("Rate per population")).clicked() {
			changed |= !c.population_rate;
			c.population_rate = true;
			if c.agg != "COUNT" && c.agg != "SUM" {
				c.agg = "COUNT".into();
			}
		}
	});
	ui.end_row();
	changed
}

pub(super) fn population_rows(ui: &mut egui::Ui, i: usize, c: &mut Card, attrs: &[String]) -> bool {
	ui.label(tr("Population attribute"));
	let mut changed = pick(ui, (i, "population"), &mut c.population, attrs, false);
	ui.end_row();
	ui.label(tr("Per"));
	let scales = [(100, "100"), (1000, "1,000"), (10000, "10,000"), (100000, "100,000")];
	let current =
		scales.iter().find(|&&(per, _)| per == c.per).map_or("1,000", |&(_, label)| label);
	egui::ComboBox::from_id_salt((i, "per")).selected_text(current).show_ui(ui, |ui| {
		for (per, label) in scales {
			changed |= ui.selectable_value(&mut c.per, per, label).changed();
		}
	});
	ui.end_row();
	ui.label("");
	changed |= ui.checkbox(&mut c.smooth, tr("Smooth small areas (empirical Bayes)")).changed();
	ui.end_row();
	changed
}

pub(super) fn facility_settings(
	ui: &mut egui::Ui,
	i: usize,
	file: &mut String,
	name: &mut String,
	attrs: Option<&Result<Vec<String>, String>>,
) -> (bool, bool) {
	let mut changed = false;
	let mut browse = false;
	ui.horizontal(|ui| {
		ui.label(tr("Facilities file"));
		browse = ui.button(tr("Choose…")).clicked();
		if let Some(filename) = std::path::Path::new(file).file_name() {
			ui.label(filename.to_string_lossy());
			if ui.add(icons::icon_button(ui, Icon::X)).clicked() {
				file.clear();
				name.clear();
				changed = true;
			}
		}
	});
	if !file.is_empty() {
		match attrs {
			Some(Ok(fields)) => {
				ui.horizontal(|ui| {
					ui.label(tr("Facility name"));
					changed |=
						pick(ui, (i, "facility-name"), name, fields, true);
				});
			}
			Some(Err(err)) => {
				ui.label(err);
			}
			None => {}
		}
	}
	(changed, browse)
}

/// Map card: the map file; returns (changed, Choose… clicked).
pub(super) fn map_file_row(ui: &mut egui::Ui, c: &mut Card, points: bool) -> (bool, bool) {
	let mut changed = false;
	let mut browse = false;
	ui.label(if points { "Areas under (optional)" } else { "Map file" });
	ui.horizontal(|ui| {
		browse = ui
			.button(tr("Choose…"))
			.on_hover_text(tr("A .kml, .geojson or .shp file of the areas"))
			.clicked();
		let countries = c.file == epi_map::COUNTRIES;
		if ui.add(egui::Button::selectable(countries, tr("Built-in countries"))).clicked() {
			c.file = epi_map::COUNTRIES.into();
			c.population.clear();
			if !points {
				c.c = "country".into();
			}
			changed = true;
		}
		let name = std::path::Path::new(c.file.trim())
			.file_name()
			.map(|n| n.to_string_lossy().to_string())
			.unwrap_or_default();
		if !countries {
			ui.label(if name.is_empty() { "none".to_string() } else { name });
		}
		if points && !c.file.is_empty() && ui.add(icons::icon_button(ui, Icon::X)).clicked()
		{
			c.file.clear();
			changed = true;
		}
	});
	ui.end_row();
	(changed, browse)
}

/// Map card: the map's attribute that matches the area variable.
pub(super) fn map_match_row(
	ui: &mut egui::Ui,
	i: usize,
	c: &mut Card,
	attrs: Option<&Result<Vec<String>, String>>,
) -> bool {
	let mut changed = false;
	ui.label(tr("Matches the map's"));
	match attrs {
		Some(Ok(a)) if !a.is_empty() => changed |= pick(ui, (i, "c"), &mut c.c, a, false),
		Some(Err(e)) => {
			ui.label(egui::RichText::new(e).color(ui.visuals().warn_fg_color));
		}
		_ => {
			ui.label(egui::RichText::new(tr("choose the map file first")).weak());
		}
	}
	ui.end_row();
	changed
}

/// Map card settings; returns (changed, Choose… clicked).
pub(super) fn edit_map(
	ui: &mut egui::Ui,
	i: usize,
	c: &mut Card,
	vars: &[String],
	groups: &[String],
	attrs: Option<&Result<Vec<String>, String>>,
) -> (bool, bool) {
	let mut changed = false;
	ui.label(tr("Map"));
	ui.horizontal(|ui| {
		for m in MAPS {
			if ui.selectable_label(c.chart == m, m).clicked() && c.chart != m {
				c.chart = m.to_string();
				(c.a, c.b, c.c) = (String::new(), String::new(), String::new());
				changed = true;
			}
		}
	});
	ui.end_row();
	let points = c.chart == "Points";
	if points {
		changed |= map_point_rows(ui, i, c, vars, groups);
	} else {
		changed |= map_area_rows(ui, i, c, vars);
	}
	let (ch, browse) = map_file_row(ui, c, points);
	changed |= ch;
	if !points {
		changed |= map_match_row(ui, i, c, attrs);
		if c.chart == "Shaded areas" {
			ui.label("");
			changed |= ui
				.checkbox(&mut c.hotspots, tr("Show hotspots (Getis-Ord Gi*)"))
				.changed();
			ui.end_row();
		}
		if c.chart == "Shaded areas" && c.population_rate {
			let names = attrs
				.and_then(|result| result.as_ref().ok())
				.map_or(&[][..], Vec::as_slice);
			changed |= population_rows(ui, i, c, names);
		}
	}
	(changed, browse)
}

/// Chart card settings; returns (changed, stop: growth charts end the
/// card's settings there, without the card filter).
pub(super) fn edit_chart(
	ui: &mut egui::Ui,
	i: usize,
	c: &mut Card,
	vars: &[String],
	children: &[String],
) -> (bool, bool) {
	let mut changed = false;
	ui.label(tr("Chart"));
	let before = c.chart.clone();
	egui::ComboBox::from_id_salt((i, "chart")).selected_text(&c.chart).show_ui(ui, |ui| {
		for k in CHARTS {
			ui.selectable_value(&mut c.chart, k.to_string(), k);
		}
	});
	changed |= c.chart != before;
	ui.end_row();
	if c.chart == "Growth chart" {
		use epi_analysis::graph::{indicators, REFERENCES};
		let g = &mut c.growth;
		if !REFERENCES.contains(&g.reference.as_str()) {
			g.reference = REFERENCES[0].into();
		}
		let mut menu =
			|ui: &mut egui::Ui, label: &str, value: &mut String, options: &[&str]| {
				ui.label(label);
				egui::ComboBox::from_id_salt((i, label))
					.selected_text(if value.is_empty() {
						"Choose…"
					} else {
						value.as_str()
					})
					.show_ui(ui, |ui| {
						for &option in options {
							changed |= ui
								.selectable_value(
									value,
									option.to_owned(),
									option,
								)
								.changed();
						}
					});
				ui.end_row();
			};
		menu(ui, "Reference", &mut g.reference, &REFERENCES);
		let options = indicators(&g.reference);
		if !options.contains(&g.indicator.as_str()) {
			g.indicator = options[0].into();
		}
		menu(ui, "Indicator", &mut g.indicator, options);
		menu(ui, "Reference sex", &mut g.sex, &["Boys", "Girls"]);
		for (label, field) in [
			("Age (months)", &mut c.a),
			("Measurement", &mut c.b),
			("Child ID field", &mut g.id_field),
		] {
			ui.label(label);
			if pick(ui, (i, label), field, vars, false) {
				changed = true;
				if label == "Child ID field" {
					g.child.clear();
					g.name.clear();
				}
			}
			ui.end_row();
		}
		if let Some(label) = epi_analysis::graph::size_axis(&g.indicator) {
			ui.label(label);
			changed |= pick(ui, (i, "size"), &mut c.c, vars, false);
			ui.end_row();
		}
		ui.label(tr("Child ID"));
		if pick(ui, (i, "child"), &mut g.child, children, false) {
			// another child: the name no longer fits
			g.name.clear();
			changed = true;
		}
		ui.end_row();
		return (changed, true);
	}
	ui.label(match c.chart.as_str() {
		"Epi Curve" => "Date",
		"Scatter" => "Across (a number)",
		_ => "Variable",
	});
	changed |= pick(ui, (i, "a"), &mut c.a, vars, false);
	ui.end_row();
	let scatter = c.chart == "Scatter";
	ui.label(if scatter { "Up the side (a number)" } else { "Split by" });
	changed |= pick(ui, (i, "b"), &mut c.b, vars, !scatter);
	ui.end_row();
	if c.chart == "Epi Curve" {
		ui.label(tr("Interval"));
		let r = ui.add(egui::TextEdit::singleline(&mut c.interval)
			.hint_text(tr("1 day, 1 week, 2 hours"))
			.desired_width(120.0));
		changed |= r.lost_focus();
		ui.end_row();
	}
	(changed, false)
}

/// The card's settings: (something changed, Choose… pressed for a map file).
pub(super) fn edit_card(
	ui: &mut egui::Ui,
	i: usize,
	c: &mut Card,
	vars: &[String],
	(children, groups, dates): (&[String], &[String], &[String]),
	attrs: Option<&Result<Vec<String>, String>>,
) -> (bool, bool) {
	let mut changed = false;
	let mut browse = false;
	egui::Grid::new(("edit", i)).num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
		match c.kind {
			Kind::Frequency => {
				ui.label(tr("Variable"));
				let mut name = model::names_in(&c.a).join(" ");
				if pick(ui, (i, "a"), &mut name, vars, false) {
					c.a = model::names_text(&[name]);
					changed = true;
				}
				ui.end_row();
			}
			Kind::CombinedFrequency | Kind::Rates | Kind::Aberration => {
				changed |= surveillance_settings(ui, i, c, vars, dates);
			}
			Kind::Table => {
				ui.label(tr("Exposure (rows)"));
				changed |= pick(ui, (i, "a"), &mut c.a, vars, false);
				ui.end_row();
				ui.label(tr("Outcome (columns)"));
				changed |= pick(ui, (i, "b"), &mut c.b, vars, false);
				ui.end_row();
			}
			Kind::Means => {
				ui.label(tr("Number variable"));
				changed |= pick(ui, (i, "a"), &mut c.a, vars, false);
				ui.end_row();
				ui.label(tr("By group"));
				changed |= pick(ui, (i, "b"), &mut c.b, vars, true);
				ui.end_row();
			}
			Kind::Chart => {
				let (ch, stop) = edit_chart(ui, i, c, vars, children);
				changed |= ch;
				if stop {
					return;
				}
			}
			Kind::Map => {
				let (ch, br) = edit_map(ui, i, c, vars, groups, attrs);
				changed |= ch;
				browse = br;
				if c.chart == "Points" {
					changed |= time_settings(ui, i, c, dates);
				}
			}
			Kind::Logistic | Kind::Linear => {
				ui.label(if c.kind == Kind::Logistic {
					"Outcome (yes/no)"
				} else {
					"Outcome (a number)"
				});
				changed |= pick(ui, (i, "a"), &mut c.a, vars, false);
				ui.end_row();
				ui.label(tr("Exposures"));
				ui.vertical(|ui| {
					let r = ui.add(egui::TextEdit::singleline(&mut c.b)
						.hint_text(tr("names; (GROUP) for categories"))
						.desired_width(260.0));
					changed |= r.lost_focus();
					let mut add = String::new();
					if pick(ui, (i, "addx"), &mut add, vars, false) {
						let add = model::names_text(&[add]);
						c.b = format!("{} {add}", c.b.trim())
							.trim()
							.to_string();
						changed = true;
					}
				});
				ui.end_row();
			}
			Kind::List => {
				ui.label(tr("Variables"));
				ui.vertical(|ui| {
					let r = ui.add(egui::TextEdit::singleline(&mut c.a)
						.hint_text(tr("* for all, or names"))
						.desired_width(260.0));
					changed |= r.lost_focus();
					let mut add = String::new();
					if pick(ui, (i, "add"), &mut add, vars, false) {
						let add = model::names_text(&[add]);
						c.a = format!("{} {add}", c.a.trim())
							.trim()
							.to_string();
						changed = true;
					}
				});
				ui.end_row();
			}
		}
		// every card: its own filter, added to the dashboard's
		ui.label(tr("Only where"));
		let r = ui.add(egui::TextEdit::singleline(&mut c.filter)
			.hint_text(tr("this card only, e.g. ILL = (+)"))
			.desired_width(220.0));
		changed |= r.lost_focus();
		ui.end_row();
	});
	(changed, browse)
}

pub(super) fn surveillance_settings(
	ui: &mut egui::Ui,
	i: usize,
	c: &mut Card,
	vars: &[String],
	dates: &[String],
) -> bool {
	match c.kind {
		Kind::CombinedFrequency => combined_settings(ui, i, c, vars),
		Kind::Rates => rate_settings(ui, i, c, vars),
		Kind::Aberration => aberration_settings(ui, i, c, vars, dates),
		_ => false,
	}
}

pub(super) fn aberration_settings(
	ui: &mut egui::Ui,
	i: usize,
	c: &mut Card,
	vars: &[String],
	dates: &[String],
) -> bool {
	let settings = &mut c.surveillance;
	ui.label(tr("Date field"));
	let mut changed = pick(ui, (i, "aberration_date"), &mut settings.date_field, dates, false);
	ui.end_row();
	ui.label(tr("Count field"));
	changed |= pick(ui, (i, "aberration_count"), &mut settings.count_field, vars, true);
	ui.end_row();
	ui.label(tr("Lag (days)"));
	changed |= ui.add(egui::DragValue::new(&mut settings.lag).range(0..=365)).changed();
	ui.end_row();
	ui.label(tr("Baseline (days)"));
	changed |= ui.add(egui::DragValue::new(&mut settings.baseline).range(2..=3650)).changed();
	ui.end_row();
	changed
}

pub(super) fn aggregate_settings(
	ui: &mut egui::Ui,
	i: usize,
	label: &str,
	spec: &mut surveillance::Aggregate,
	vars: &[String],
) -> bool {
	let mut changed = false;
	ui.label(format!("{label} field"));
	changed |= pick(ui, (i, label), &mut spec.field, vars, false);
	ui.end_row();
	ui.label(format!("{label} aggregation"));
	ui.horizontal(|ui| {
		changed |= ui.selectable_value(&mut spec.sum, false, "COUNT").changed();
		changed |= ui.selectable_value(&mut spec.sum, true, "SUM").changed();
	});
	ui.end_row();
	ui.label(format!("{label} only where"));
	changed |= ui
		.add(egui::TextEdit::singleline(&mut spec.condition).desired_width(220.0))
		.lost_focus();
	ui.end_row();
	changed
}

pub(super) fn rate_settings(ui: &mut egui::Ui, i: usize, c: &mut Card, vars: &[String]) -> bool {
	let settings = &mut c.surveillance;
	let mut changed = aggregate_settings(ui, i, "Numerator", &mut settings.numerator, vars);
	changed |= aggregate_settings(ui, i, "Denominator", &mut settings.denominator, vars);
	ui.label(tr("Multiplier"));
	let before = settings.multiplier;
	egui::ComboBox::from_id_salt((i, "multiplier"))
		.selected_text(epi_data::number_text(before))
		.show_ui(ui, |ui| {
			for value in [100.0, 1_000.0, 100_000.0] {
				ui.selectable_value(
					&mut settings.multiplier,
					value,
					epi_data::number_text(value),
				);
			}
		});
	changed |= settings.multiplier != before;
	ui.end_row();
	ui.label(tr("By group"));
	changed |= pick(ui, (i, "rate_group"), &mut settings.group, vars, true);
	ui.end_row();
	changed
}

pub(super) fn toggle_field(fields: &mut Vec<String>, var: &str, chosen: bool) {
	if chosen {
		fields.push(var.into());
	} else {
		fields.retain(|field| field != var);
	}
}

pub(super) fn field_menu(ui: &mut egui::Ui, fields: &mut Vec<String>, vars: &[String]) -> bool {
	let mut changed = false;
	ui.menu_button(tr("Choose fields…"), |ui| {
		for var in vars {
			let mut chosen = fields.contains(var);
			if ui.checkbox(&mut chosen, var).changed() {
				toggle_field(fields, var, chosen);
				changed = true;
			}
		}
	});
	changed
}

pub(super) fn combined_settings(
	ui: &mut egui::Ui,
	i: usize,
	c: &mut Card,
	vars: &[String],
) -> bool {
	let mut changed = false;
	ui.label(tr("Fields"));
	ui.vertical(|ui| {
		let fields = &mut c.surveillance.fields;
		let menu = ui.push_id(("combined", i), |ui| field_menu(ui, fields, vars));
		changed |= menu.inner;
		ui.label(if fields.is_empty() {
			"None selected".into()
		} else {
			fields.join(", ")
		});
		changed |= ui
			.checkbox(&mut c.surveillance.high_to_low, tr("Highest count first"))
			.changed();
	});
	ui.end_row();
	changed
}
