//! "Matched pair case-control": a 2 x 2 table of pairs (case exposure ×
//! control exposure). Only the discordant pairs enter the statistics.

use crate::widgets::right;
use eframe::egui::{self, Align, RichText};
use epi_stats::matched::MatchedPairs;

pub struct MatchedPairPanel {
    /// Both exposed, case only, control only, neither — as typed.
    cells: [String; 4],
}

impl Default for MatchedPairPanel {
    fn default() -> Self {
        Self { cells: ["20".into(), "30".into(), "10".into(), "40".into()] }
    }
}

impl MatchedPairPanel {
    fn parsed(&self) -> Result<[u64; 4], String> {
        let mut out = [0; 4];
        for (i, s) in self.cells.iter().enumerate() {
            let t = s.trim();
            if t.is_empty() {
                return Err(String::new());
            }
            out[i] = t.parse().map_err(|_| format!("\"{t}\" is not a whole number of pairs."))?;
        }
        Ok(out)
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.heading("Matched pair case-control");
        ui.label("Counts of case-control pairs (1:1 matching) by who was exposed.");
        ui.add_space(12.0);

        let parsed = self.parsed();
        egui::Grid::new("mp_cells").spacing([12.0, 8.0]).min_col_width(90.0).show(ui, |ui| {
            ui.label("");
            ui.label(RichText::new("Control exposed").strong());
            ui.label(RichText::new("Control unexposed").strong());
            ui.end_row();
            for (row, name) in [(0, "Case exposed"), (1, "Case unexposed")] {
                ui.label(RichText::new(name).strong());
                for col in 0..2 {
                    let i = row * 2 + col;
                    ui.add(
                        egui::TextEdit::singleline(&mut self.cells[i])
                            .desired_width(90.0)
                            .align(egui::Align2::RIGHT_CENTER),
                    );
                }
                ui.end_row();
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("Reset to example").clicked() {
                *self = Self::default();
            }
            if ui.button("Clear").clicked() {
                self.cells = Default::default();
            }
        });
        ui.add_space(16.0);

        let c = match parsed {
            Ok(c) => c,
            Err(msg) if msg.is_empty() => {
                ui.label(RichText::new("Fill in all four cells to see results.").weak());
                return;
            }
            Err(msg) => {
                ui.colored_label(ui.visuals().error_fg_color, msg);
                return;
            }
        };
        let pairs = MatchedPairs { x: c[1], y: c[2] };
        let Some(r) = pairs.analyze() else {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "There are no discordant pairs, so there is nothing to compare.",
            );
            return;
        };

        ui.label(RichText::new("Odds ratio").heading().size(16.0));
        ui.add_space(4.0);
        egui::Grid::new("mp_or").striped(true).spacing([32.0, 6.0]).min_col_width(80.0).show(
            ui,
            |ui| {
                ui.label("");
                right(ui, RichText::new("Estimate").strong());
                right(ui, RichText::new("Lower 95%").strong());
                right(ui, RichText::new("Upper 95%").strong());
                ui.label("");
                ui.end_row();
                ui.label("Odds ratio");
                right(ui, num(r.odds_ratio));
                let (tl, tu) = r
                    .taylor
                    .map(|(a, b)| (num(a), num(b)))
                    .unwrap_or(("Undefined".into(), "Undefined".into()));
                right(ui, tl);
                right(ui, tu);
                ui.label(RichText::new("Taylor series").weak());
                ui.end_row();
                ui.label("");
                ui.label("");
                right(ui, num(r.exact.0));
                right(ui, num(r.exact.1));
                ui.label(RichText::new("Exact").weak());
                ui.end_row();
            },
        );

        ui.add_space(16.0);
        ui.label(RichText::new("Statistical tests").heading().size(16.0));
        ui.add_space(4.0);
        egui::Grid::new("mp_tests").striped(true).spacing([32.0, 6.0]).min_col_width(80.0).show(
            ui,
            |ui| {
                ui.label("");
                right(ui, RichText::new("Chi-square").strong());
                right(ui, RichText::new("1-tailed p").strong());
                right(ui, RichText::new("2-tailed p").strong());
                ui.end_row();
                ui.label("McNemar, uncorrected");
                right(ui, format!("{:.4}", r.mcnemar));
                ui.label("");
                right(ui, p(r.mcnemar_p));
                ui.end_row();
                ui.label("McNemar, corrected");
                right(ui, format!("{:.4}", r.mcnemar_corrected));
                ui.label("");
                right(ui, p(r.mcnemar_corrected_p));
                ui.end_row();
                ui.label("Mid-p exact");
                ui.label("");
                right(ui, p(r.mid_p_one_tailed));
                right(ui, p(r.mid_p_two_tailed));
                ui.end_row();
                ui.label("Fisher exact");
                ui.label("");
                right(ui, p(r.exact_p_one_tailed));
                right(ui, p(r.exact_p_two_tailed));
                ui.end_row();
            },
        );

        ui.add_space(12.0);
        let d = pairs.discordant();
        let total: u64 = c.iter().sum();
        let advice = if d < 20 {
            "Fewer than 20, so use only the exact results."
        } else {
            "20 or more, so the McNemar test can be used."
        };
        ui.with_layout(egui::Layout::top_down(Align::Min), |ui| {
            ui.label(RichText::new(format!("{d} of {total} pairs are discordant. {advice}")).weak());
            if pairs.x == 0 || pairs.y == 0 {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    "One discordant cell is 0, so the odds ratio is 0 or infinite; use the exact limits.",
                );
            }
        });
    }
}

fn num(v: f64) -> String {
    if v.is_infinite() {
        "Infinity".into()
    } else {
        format!("{v:.4}")
    }
}

fn p(v: f64) -> String {
    if v < 1e-4 {
        format!("{v:.2e}")
    } else {
        format!("{v:.4}")
    }
}
