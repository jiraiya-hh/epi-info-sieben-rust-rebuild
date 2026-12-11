//! "Chi square for trend": are cases more common at higher exposure levels?
//! As in Epi Info, the complete rows from the top are used and each level's
//! odds ratio is shown against the first level.

mod import;

use crate::widgets::help_label;
use crate::widgets::{parse, right};
use eframe::egui::{self, RichText};
use epi_stats::trend::{chi_square_for_trend, validate, TrendLevel};

pub struct TrendPanel {
	/// Score, cases, controls as typed.
	rows: Vec<[String; 3]>,
	files: epi_ui::files::FileWindow,
	error: String,
}

impl Default for TrendPanel {
	fn default() -> Self {
		Self {
			rows: vec![Default::default(); 5],
			files: Default::default(),
			error: String::new(),
		}
	}
}

impl TrendPanel {
	pub fn fill_example(&mut self) {
		self.error.clear();
		let ex = [(0, 10, 50), (1, 20, 45), (2, 30, 40), (3, 45, 30)];
		self.rows = vec![Default::default(); 5];
		for (row, (s, a, b)) in self.rows.iter_mut().zip(ex) {
			*row = [s.to_string(), a.to_string(), b.to_string()];
		}
	}

	/// Complete rows from the top, stopping at the first incomplete one.
	fn levels(&self) -> Result<Vec<TrendLevel>, String> {
		let mut out = Vec::new();
		for (i, r) in self.rows.iter().enumerate() {
			if r.iter().all(|c| c.trim().is_empty()) {
				break;
			}
			let (Some(score), Some(cases), Some(controls)) =
				(parse(&r[0]), parse(&r[1]), parse(&r[2]))
			else {
				if r.iter().any(|c| !c.trim().is_empty() && parse(c).is_none()) {
					return Err(format!(
						"Row {} has something that is not a number.",
						i + 1
					));
				}
				break;
			};
			out.push(TrendLevel { score, cases, controls });
		}
		Ok(out)
	}

	fn receive(&mut self, ui: &egui::Ui) {
		let editing = ui
			.memory(|m| m.focused())
			.and_then(|id| egui::TextEdit::load_state(ui.ctx(), id))
			.is_some();
		let pasted = ui.input_mut(|input| {
			let index = input.events.iter().position(|event| {
				matches!(event,
				egui::Event::Paste(text) if !editing || text.lines().count() > 1)
			})?;
			let egui::Event::Paste(text) = input.events.remove(index) else {
				unreachable!()
			};
			Some(text)
		});
		let imported = self
			.files
			.take()
			.map(|(_, path)| import::file(&path))
			.or_else(|| pasted.map(|text| import::paste(&text)));
		match imported {
			Some(Ok(rows)) => {
				self.rows = rows;
				self.error.clear();
			}
			Some(Err(error)) => self.error = error,
			None => {}
		}
	}

	fn buttons(&mut self, ui: &mut egui::Ui) {
		ui.horizontal(|ui| {
			if ui.button("Add row").clicked() {
				self.rows.push(Default::default());
			}
			if self.rows.len() > 2 && ui.button("Remove last row").clicked() {
				self.rows.pop();
			}
			if ui.button("Example").clicked() {
				self.fill_example();
			}
			if ui.button("From a file…").clicked() {
				self.files.show(
					ui.ctx(),
					"trend",
					"Choose trend data",
					epi_ui::files::start_dir(""),
					("CSV and spreadsheets", &["csv", "xlsx", "xls", "ods"]),
					None,
				);
			}
			if ui.button("Clear").clicked() {
				*self = Self::default();
			}
		});
		ui.weak("Or paste three columns from a spreadsheet: Exposure score, Cases, Controls.");
		if !self.error.is_empty() {
			ui.colored_label(ui.visuals().error_fg_color, &self.error);
		}
	}

	pub fn ui(&mut self, ui: &mut egui::Ui, frame: &eframe::Frame) {
		self.files.set_parent(frame);
		self.receive(ui);
		ui.add_space(8.0);
		ui.heading("Chi square for trend");
		ui.label(
			"Case-control counts at ordered exposure levels. Is there a dose-response?",
		);
		ui.add_space(12.0);

		let levels = self.levels();
		let result = match &levels {
			Ok(l) if validate(l).is_ok() => Some(chi_square_for_trend(l)),
			_ => None,
		};

		egui::Grid::new("trend_rows").spacing([12.0, 6.0]).min_col_width(90.0).show(
			ui,
			|ui| {
				for (h, help) in [
					("Exposure score", "A number showing the level of exposure for this row."),
					("Cases", "Count people with the outcome at this exposure level."),
					("Controls", "Count people without the outcome at this exposure level."),
				] {
					help_label(ui, RichText::new(h).strong(), help);
				}
				help_label(ui, RichText::new("Odds ratio").strong(), "Compares the odds of the outcome at this level with the odds in the first row.");
				ui.end_row();
				for (i, row) in self.rows.iter_mut().enumerate() {
					for cell in row.iter_mut() {
						ui.add(egui::TextEdit::singleline(cell)
							.desired_width(90.0)
							.align(egui::Align2::RIGHT_CENTER));
					}
					let or = result
						.as_ref()
						.and_then(|r| r.odds_ratios.get(i).copied());
					right(ui, or.map(fmt_or).unwrap_or_default());
					ui.end_row();
				}
			},
		);

		ui.add_space(8.0);
		self.buttons(ui);
		ui.add_space(16.0);

		match (&levels, &result) {
			(Err(msg), _) => {
				ui.colored_label(ui.visuals().error_fg_color, msg);
			}
			(Ok(l), None) => {
				let msg = validate(l).err().unwrap_or("");
				if l.len() < 2 {
					ui.label(RichText::new(
						"Fill in at least two rows to see results.",
					)
					.weak());
				} else {
					ui.colored_label(ui.visuals().error_fg_color, msg);
				}
			}
			(Ok(_), Some(r)) => {
				egui::Grid::new("trend_result")
					.striped(true)
					.spacing([32.0, 6.0])
					.show(ui, |ui| {
						help_label(ui, "Chi square for trend", "Tests whether the proportion of cases rises or falls as the exposure score increases.");
						right(
							ui,
							RichText::new(format!(
								"{:.4}",
								r.chi_square
							))
							.strong(),
						);
						ui.end_row();
						ui.label("p-value");
						right(ui, RichText::new(fmt_p(r.p)).strong());
						ui.end_row();
					});
				ui.add_space(12.0);
				ui.label(
					RichText::new(
						"Mantel's extension test, 1 degree of freedom. Odds ratios are \
						 against the first row.",
					)
					.weak(),
				);
			}
		}
	}
}

fn fmt_or(v: f64) -> String {
	if v.is_finite() {
		format!("{v:.3}")
	} else {
		"Undefined".into()
	}
}

fn fmt_p(p: f64) -> String {
	if p < 1e-4 {
		format!("{p:.2e}")
	} else {
		format!("{p:.4}")
	}
}
