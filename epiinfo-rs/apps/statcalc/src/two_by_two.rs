//! "Tables (2 x 2 x N)": type the four cells of each stratum; results update
//! as you type. With two or more strata a summary shows crude and adjusted
//! (Mantel–Haenszel and exact) estimates, as in Epi Info.

use eframe::egui::{self, Align, Layout, RichText};
use epi_stats::stratified::{analyze, StratifiedResults};
use epi_stats::table2x2::Estimate;
use epi_stats::{TwoByTwo, TwoByTwoResults};
use epi_ui::fonts::{SPACE, SPACE_L, SPACE_S};
use epi_ui::lang::tr;

use crate::result_export::ResultExport;

pub struct TwoByTwoPanel {
	/// Cells as typed, a, b, c, d, one array per stratum.
	strata: Vec<[String; 4]>,
	confidence: f64,
}

impl Default for TwoByTwoPanel {
	fn default() -> Self {
		Self { strata: vec![Default::default()], confidence: 0.95 }
	}
}

impl TwoByTwoPanel {
	/// The table Epi Info's own examples use.
	pub fn fill_example(&mut self) {
		self.strata = vec![["46".into(), "29".into(), "17".into(), "33".into()]];
	}

	/// Two strata, each with OR 1.5, where exposure differs by stratum: the
	/// crude odds ratio (about 5) is badly confounded.
	pub fn fill_strata_example(&mut self) {
		let s = |v: [u32; 4]| v.map(|x| x.to_string());
		self.strata = vec![s([40, 40, 10, 15]), s([5, 45, 20, 270])];
	}

	fn parsed(cells: &[String; 4]) -> Result<[f64; 4], String> {
		let mut out = [0.0; 4];
		for (i, s) in cells.iter().enumerate() {
			let s = s.trim();
			if s.is_empty() {
				return Err(String::new());
			}
			match s.parse::<u64>() {
				Ok(v) => out[i] = v as f64,
				Err(_) => {
					return Err(format!(
						"\"{s}\" is not a whole number of people."
					))
				}
			}
		}
		Ok(out)
	}

	pub fn ui(&mut self, ui: &mut egui::Ui, export: &mut ResultExport, menu_example: bool) {
		const INPUT_WIDTH: f32 = 320.0;
		// one table needs about 600; the stratified summary (Robins–Greenland–
		// Breslow…) 720. Narrower windows stack the results under the inputs,
		// never cut them.
		let result_width: f32 = if self.strata.len() > 1 { 720.0 } else { 600.0 };

		ui.add_space(SPACE);
		ui.heading(tr("Tables (2 x 2 x N)"));
		ui.label(tr("Counts of people by exposure and outcome, in one or more strata. Results update as you type."));
		ui.add_space(SPACE_L);

		let width = ui.available_width();
		if width >= INPUT_WIDTH + SPACE_L + result_width {
			ui.scope(|ui| self.side_by_side(ui, INPUT_WIDTH, export, menu_example));
		} else {
			self.inputs(ui);
			ui.add_space(SPACE_L);
			self.result_zone(ui, export, menu_example);
		}
	}

	/// The inputs, `input_width` wide, with the results to their right.
	fn side_by_side(
		&mut self,
		ui: &mut egui::Ui,
		input_width: f32,
		export: &mut ResultExport,
		menu_example: bool,
	) {
		let width = ui.available_width();
		ui.spacing_mut().item_spacing.x = SPACE_L;
		ui.horizontal_top(|ui| {
			ui.vertical(|ui| {
				ui.set_width(input_width);
				self.inputs(ui);
			});
			ui.vertical(|ui| {
				ui.set_width(width - input_width - SPACE_L);
				self.result_zone(ui, export, menu_example);
			});
		});
	}

	/// The confidence level, the examples, and the table of each stratum.
	fn inputs(&mut self, ui: &mut egui::Ui) {
		ui.horizontal_wrapped(|ui| {
			ui.label(tr("Confidence level:"));
			for c in [0.90, 0.95, 0.99] {
				epi_ui::radio_value(
					ui,
					&mut self.confidence,
					c,
					format!("{:.0}%", c * 100.0),
				);
			}
		});
		ui.horizontal_wrapped(|ui| {
			if epi_ui::primary_button(ui, tr("Example"))
				.on_hover_text("One table: 46, 29, 17, 33")
				.clicked()
			{
				self.fill_example();
			}
			if ui.button(tr("Stratified example")).clicked() {
				self.fill_strata_example();
			}
			if ui.button(tr("Clear")).clicked() {
				*self = Self { confidence: self.confidence, ..Default::default() };
			}
		});
		ui.add_space(SPACE_L);

		let multi = self.strata.len() > 1;
		let mut remove = None;
		let entry = egui::ScrollArea::horizontal().id_salt("strata");
		entry.auto_shrink([false, true]).show(ui, |ui| {
			for (k, cells) in self.strata.iter_mut().enumerate() {
				if k > 0 {
					ui.add_space(SPACE_L);
				}
				let parsed = Self::parsed(cells).ok();
				if stratum_input(ui, k, cells, parsed.as_ref(), multi) {
					remove = Some(k);
				}
			}
		});
		if let Some(k) = remove {
			self.strata.remove(k);
		}
		ui.add_space(SPACE_L);
		if ui.button(tr("Add stratum")).clicked() {
			self.strata.push(Default::default());
		}
	}

	fn result_zone(&self, ui: &mut egui::Ui, export: &mut ResultExport, menu_example: bool) {
		// Print first, then Save as picture, just above the tables they act on
		export.buttons(ui);
		ui.add_space(SPACE);
		let area = egui::ScrollArea::horizontal()
			.id_salt("results")
			.auto_shrink([false, true])
			.show(ui, |ui| ui.scope(|ui| self.show_results(ui)));
		export.menu(
			&area.inner.response,
			area.inner.response.rect.intersect(area.inner_rect),
			menu_example,
		);
	}

	fn show_results(&self, ui: &mut egui::Ui) {
		let parsed: Vec<_> = self.strata.iter().map(Self::parsed).collect();
		let multi = self.strata.len() > 1;
		if let Some((k, msg)) = parsed.iter().enumerate().find_map(|(k, p)| match p {
			Err(m) if !m.is_empty() => Some((k, m.clone())),
			_ => None,
		}) {
			let at = if multi { format!("Stratum {}: ", k + 1) } else { String::new() };
			ui.colored_label(ui.visuals().error_fg_color, format!("{at}{msg}"));
			return;
		}
		let tables: Vec<TwoByTwo> = parsed
			.iter()
			.filter_map(|p| p.as_ref().ok())
			.map(|c| TwoByTwo::new(c[0], c[1], c[2], c[3]))
			.collect();
		self.results_ui(ui, &tables, multi);
	}

	/// Results for one table, or the summary and each stratum for several.
	fn results_ui(&self, ui: &mut egui::Ui, tables: &[TwoByTwo], multi: bool) {
		match tables.len() {
			0 => {
				ui.label(RichText::new(tr("Enter all four cells to see results."))
					.weak());
			}
			1 if !multi => results(ui, &tables[0].analyze(self.confidence)),
			1 => {
				ui.label(RichText::new(tr(
					"Fill in at least two strata for the adjusted summary.",
				))
				.weak());
			}
			_ => {
				let r = analyze(tables, self.confidence);
				summary(ui, &r);
				for (k, s) in r.strata.iter().enumerate() {
					egui::CollapsingHeader::new(format!(
						"Stratum {} results",
						k + 1
					))
					.id_salt(("stratum", k))
					.show(ui, |ui| results(ui, s));
				}
				egui::CollapsingHeader::new(
					"Crude (all strata added together) results",
				)
				.id_salt("crude")
				.show(ui, |ui| results(ui, &r.crude));
			}
		}
	}
}

fn input_grid(ui: &mut egui::Ui, k: usize, cells: &mut [String; 4], parsed: Option<&[f64; 4]>) {
	let cell_w = 72.0;
	egui::Grid::new(("cells", k)).spacing([SPACE, SPACE]).show(ui, |ui| {
		ui.label("");
		right(ui, RichText::new(tr("Outcome +")).strong());
		right(ui, RichText::new(tr("Outcome −")).strong());
		right(ui, RichText::new(tr("Total")).strong());
		ui.end_row();

		for (row, name) in [(0, tr("Exposed +")), (1, tr("Exposed −"))] {
			ui.label(RichText::new(name).strong());
			for col in 0..2 {
				let i = row * 2 + col;
				ui.add(epi_ui::text_box(ui, &mut cells[i])
					.desired_width(cell_w)
					.align(egui::Align2::RIGHT_CENTER)
					.hint_text(["a", "b", "c", "d"][i]));
			}
			right(ui, total(parsed.map(|c| c[row * 2] + c[row * 2 + 1])));
			ui.end_row();
		}

		ui.label(RichText::new(tr("Total")).strong());
		right(ui, total(parsed.map(|c| c[0] + c[2])));
		right(ui, total(parsed.map(|c| c[1] + c[3])));
		right(ui, total(parsed.map(|c| c.iter().sum())));
		ui.end_row();
	});
}

/// Crude vs adjusted estimates and the Mantel–Haenszel test.
fn summary(ui: &mut egui::Ui, r: &StratifiedResults) {
	let pct = (r.crude.confidence * 100.0).round();
	epi_ui::section(ui, tr("Summary: crude and adjusted"));
	ui.add_space(SPACE_S);
	egui::Grid::new("strata_summary")
		.striped(true)
		.spacing([SPACE_L, SPACE_S])
		.min_col_width(80.0)
		.show(ui, |ui| {
			ui.label("");
			right(ui, RichText::new(tr("Estimate")).strong());
			bound_heading(ui, tr("Lower {pct}%"), pct);
			bound_heading(ui, tr("Upper {pct}%"), pct);
			ui.label("");
			ui.end_row();

			estimate_row(
				ui,
				"Crude odds ratio (cross product)",
				&r.crude.odds_ratio,
				"Taylor series",
			);
			if let Some(e) = r.crude.exact {
				estimate_row(
					ui,
					"Crude odds ratio (MLE)",
					&Estimate {
						value: Some(e.cmle),
						lower: Some(e.fisher_lower),
						upper: Some(e.fisher_upper),
					},
					"Fisher exact",
				);
			}
			bold_row(
				ui,
				"Adjusted odds ratio (MH)",
				&r.mh_odds_ratio,
				"Robins–Greenland–Breslow",
			);
			if let Some(e) = r.exact {
				bold_row(
					ui,
					"Adjusted odds ratio (MLE)",
					&Estimate {
						value: Some(e.cmle),
						lower: Some(e.fisher_lower),
						upper: Some(e.fisher_upper),
					},
					"Exact",
				);
			}
			estimate_row(ui, "Crude risk ratio", &r.crude.risk_ratio, "Taylor series");
			bold_row(
				ui,
				"Adjusted risk ratio (MH)",
				&r.mh_risk_ratio,
				"Greenland–Robins",
			);
		});

	ui.add_space(SPACE_L);
	egui::Grid::new("strata_tests")
		.striped(true)
		.spacing([SPACE_L, SPACE_S])
		.min_col_width(80.0)
		.show(ui, |ui| {
			ui.label("");
			right(ui, RichText::new("Chi-square").strong());
			right(ui, RichText::new("2-tailed p").strong());
			ui.end_row();
			for (name, x) in [
				("Mantel–Haenszel summary, uncorrected", r.mh_chi),
				("Mantel–Haenszel summary, corrected", r.mh_chi_corrected),
			] {
				ui.label(name);
				right(ui, num(x.value));
				right(ui, p(x.p));
				ui.end_row();
			}
		});

	if let (Some(c), Some(a)) = (r.crude.odds_ratio.value, r.mh_odds_ratio.value) {
		if c.is_finite() && a.is_finite() && a > 0.0 {
			let change = (c / a - 1.0) * 100.0;
			ui.add_space(SPACE);
			ui.label(RichText::new(format!(
					"The crude odds ratio is {:.0}% {} the adjusted one. A change of more than \
					 about 10–20% suggests the stratifying variable confounds the association.",
					change.abs(),
					if change >= 0.0 { "above" } else { "below" }
				))
			.weak());
		}
	}
	ui.add_space(SPACE_L);
}

fn bold_row(ui: &mut egui::Ui, name: &str, e: &Estimate, method: &str) {
	let f = |v: Option<f64>| v.map(num).unwrap_or_else(|| "Undefined".into());
	ui.label(RichText::new(name).strong());
	right(ui, RichText::new(f(e.value)).strong());
	right(ui, RichText::new(f(e.lower)).strong());
	right(ui, RichText::new(f(e.upper)).strong());
	ui.label(RichText::new(method).weak());
	ui.end_row();
}

fn total(v: Option<f64>) -> String {
	v.map(|x| format!("{x:.0}")).unwrap_or_default()
}

/// The results of one table: measures of association with their limits, the
/// tests, and a warning when an expected count is small.
fn results(ui: &mut egui::Ui, r: &TwoByTwoResults) {
	let pct = (r.confidence * 100.0).round();

	epi_ui::section(ui, tr("Measures of association"));
	ui.add_space(SPACE_S);
	egui::Grid::new("estimates")
		.striped(true)
		.spacing([SPACE_L, SPACE_S])
		.min_col_width(80.0)
		.show(ui, |ui| {
			ui.label("");
			right(ui, RichText::new(tr("Estimate")).strong());
			bound_heading(ui, tr("Lower {pct}%"), pct);
			bound_heading(ui, tr("Upper {pct}%"), pct);
			ui.label("");
			ui.end_row();

			estimate_row(
				ui,
				"Odds ratio (cross product)",
				&r.odds_ratio,
				"Taylor series",
			);
			if let Some(e) = r.exact {
				estimate_row(
					ui,
					"Odds ratio (MLE)",
					&Estimate {
						value: Some(e.cmle),
						lower: Some(e.midp_lower),
						upper: Some(e.midp_upper),
					},
					"Mid-p exact",
				);
				estimate_row(
					ui,
					"Odds ratio (MLE), Fisher",
					&Estimate {
						value: None,
						lower: Some(e.fisher_lower),
						upper: Some(e.fisher_upper),
					},
					"Fisher exact",
				);
			}
			estimate_row(ui, "Risk ratio (RR)", &r.risk_ratio, "Taylor series");
			estimate_row(
				ui,
				"Risk difference (RD %)",
				&r.risk_difference,
				"Taylor series",
			);
		});

	ui.add_space(SPACE_L);
	epi_ui::section(ui, tr("Statistical tests"));
	ui.add_space(SPACE_S);
	tests_grid(ui, r);

	ui.add_space(SPACE_L);
	if r.exact.is_none() {
		ui.label(RichText::new(tr(
			"Exact tests are not computed: a row or column is empty.",
		))
		.weak());
	}
	if r.exact.is_some() && r.odds_ratio.value.is_none_or(|v| !v.is_finite() || v == 0.0) {
		ui.label(RichText::new(tr(
			"A cell is 0: the cross-product odds ratio divides by 0, so it is Undefined; the MLE odds ratio is 0 or Infinity, and its exact limits still hold.",
		))
		.weak());
	}
	if r.lowest_expected < 5.0 {
		ui.colored_label(
			ui.visuals().warn_fg_color,
			format!(
				"An expected cell count is {:.2} (below 5). Use the exact results.",
				r.lowest_expected
			),
		);
	}
}

/// Chi-square, mid-p and Fisher tests for one 2 x 2 table.
fn tests_grid(ui: &mut egui::Ui, r: &TwoByTwoResults) {
	egui::Grid::new("tests")
		.striped(true)
		.spacing([SPACE_L, SPACE_S])
		.min_col_width(80.0)
		.show(ui, |ui| {
			ui.label("");
			right(ui, RichText::new("Chi-square").strong());
			right(ui, RichText::new("1-tailed p").strong());
			right(ui, RichText::new("2-tailed p").strong());
			ui.end_row();

			for (name, x) in [
				("Chi-square, uncorrected", r.chi_uncorrected),
				("Chi-square, Mantel-Haenszel", r.chi_mantel_haenszel),
				("Chi-square, corrected (Yates)", r.chi_yates),
			] {
				ui.label(name);
				right(ui, num(x.value));
				ui.label("");
				right(ui, p(x.p));
				ui.end_row();
			}
			if let Some(e) = r.exact {
				ui.label(tr("Mid-p exact"));
				ui.label("");
				right(ui, p(e.midp_one_tailed()));
				ui.label("");
				ui.end_row();
				ui.label("Fisher exact");
				ui.label("");
				right(ui, p(e.fisher_p_one_tailed()));
				right(ui, p(e.fisher_p_two_tailed));
				ui.end_row();
			}
		});
}

fn estimate_row(ui: &mut egui::Ui, name: &str, e: &Estimate, method: &str) {
	let f = |v: Option<f64>| v.map(num).unwrap_or_else(|| "Undefined".into());
	ui.label(name);
	let value = if name.is_empty() || name == "Odds ratio (MLE), Fisher" {
		String::new()
	} else {
		f(e.value)
	};
	right(ui, value);
	right(ui, f(e.lower));
	right(ui, f(e.upper));
	ui.label(RichText::new(method).weak());
	ui.end_row();
}

fn right(ui: &mut egui::Ui, text: impl Into<egui::WidgetText>) {
	ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
		ui.label(text);
	});
}

fn num(v: f64) -> String {
	if v.is_infinite() {
		"Infinity".into()
	} else if v.is_nan() {
		"Undefined".into()
	} else {
		format!("{v:.4}")
	}
}

fn p(v: f64) -> String {
	epi_stats::format_p(v)
}

/// "Stratum N" over a stratum's table; true when its Remove is clicked.
fn stratum_header(ui: &mut egui::Ui, k: usize) -> bool {
	ui.horizontal(|ui| {
		ui.label(RichText::new(format!("Stratum {}", k + 1)).strong());
		ui.small_button(tr("Remove")).clicked()
	})
	.inner
}

/// One stratum's table, with its "Stratum N" header when there are several;
/// true when its Remove is clicked.
fn stratum_input(
	ui: &mut egui::Ui,
	k: usize,
	cells: &mut [String; 4],
	parsed: Option<&[f64; 4]>,
	multi: bool,
) -> bool {
	ui.vertical(|ui| {
		let remove = multi && stratum_header(ui, k);
		input_grid(ui, k, cells, parsed);
		remove
	})
	.inner
}

/// A column heading such as "Lower 95%", from its translated pattern.
fn bound_heading(ui: &mut egui::Ui, pattern: &str, pct: f64) {
	right(ui, RichText::new(pattern.replace("{pct}", &pct.to_string())).strong());
}
