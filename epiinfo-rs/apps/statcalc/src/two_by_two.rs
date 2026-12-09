//! "Tables (2 x 2 x N)": type the four cells of each stratum; results update
//! as you type. With two or more strata a summary shows crude and adjusted
//! (Mantel–Haenszel and exact) estimates, as in Epi Info.

use eframe::egui::{self, Align, Layout, RichText};
use epi_stats::stratified::{analyze, StratifiedResults};
use epi_stats::table2x2::Estimate;
use epi_stats::{TwoByTwo, TwoByTwoResults};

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
                Err(_) => return Err(format!("\"{s}\" is not a whole number of people.")),
            }
        }
        Ok(out)
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.heading("Tables (2 x 2 x N)");
        ui.label("Counts of people by exposure and outcome, in one or more strata. Results update as you type.");
        ui.add_space(12.0);

        ui.horizontal(|ui| {
            ui.label("Confidence level:");
            for c in [0.90, 0.95, 0.99] {
                ui.radio_value(&mut self.confidence, c, format!("{:.0}%", c * 100.0));
            }
            ui.add_space(24.0);
            if ui.button("Example").on_hover_text("One table: 46, 29, 17, 33").clicked() {
                self.fill_example();
            }
            if ui.button("Stratified example").clicked() {
                self.fill_strata_example();
            }
            if ui.button("Clear").clicked() {
                *self = Self { confidence: self.confidence, ..Default::default() };
            }
        });
        ui.add_space(12.0);

        let parsed: Vec<Result<[f64; 4], String>> = self.strata.iter().map(Self::parsed).collect();
        let multi = self.strata.len() > 1;
        let mut remove = None;
        ui.horizontal_wrapped(|ui| {
            for (k, cells) in self.strata.iter_mut().enumerate() {
                ui.vertical(|ui| {
                    if multi {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("Stratum {}", k + 1)).strong());
                            if ui.small_button("Remove").clicked() {
                                remove = Some(k);
                            }
                        });
                    }
                    input_grid(ui, k, cells, parsed[k].as_ref().ok());
                });
                ui.add_space(24.0);
            }
        });
        if let Some(k) = remove {
            self.strata.remove(k);
            return;
        }
        ui.add_space(8.0);
        if ui.button("Add stratum").clicked() {
            self.strata.push(Default::default());
        }
        ui.add_space(16.0);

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
        match tables.len() {
            0 => {
                ui.label(RichText::new("Enter all four cells to see results.").weak());
            }
            1 if !multi => results(ui, &tables[0].analyze(self.confidence)),
            1 => {
                ui.label(
                    RichText::new("Fill in at least two strata for the adjusted summary.").weak(),
                );
            }
            _ => {
                let r = analyze(&tables, self.confidence);
                summary(ui, &r);
                for (k, s) in r.strata.iter().enumerate() {
                    egui::CollapsingHeader::new(format!("Stratum {} results", k + 1))
                        .id_salt(("stratum", k))
                        .show(ui, |ui| results(ui, s));
                }
                egui::CollapsingHeader::new("Crude (all strata added together) results")
                    .id_salt("crude")
                    .show(ui, |ui| results(ui, &r.crude));
            }
        }
    }
}

fn input_grid(ui: &mut egui::Ui, k: usize, cells: &mut [String; 4], parsed: Option<&[f64; 4]>) {
    let cell_w = 80.0;
    egui::Grid::new(("cells", k)).spacing([10.0, 8.0]).show(ui, |ui| {
        ui.label("");
        ui.label(RichText::new("Outcome +").strong());
        ui.label(RichText::new("Outcome −").strong());
        ui.label(RichText::new("Total").strong());
        ui.end_row();

        for (row, name) in [(0, "Exposed +"), (1, "Exposed −")] {
            ui.label(RichText::new(name).strong());
            for col in 0..2 {
                let i = row * 2 + col;
                ui.add(
                    egui::TextEdit::singleline(&mut cells[i])
                        .desired_width(cell_w)
                        .align(egui::Align2::RIGHT_CENTER)
                        .hint_text(["a", "b", "c", "d"][i]),
                );
            }
            ui.label(total(parsed.map(|c| c[row * 2] + c[row * 2 + 1])));
            ui.end_row();
        }

        ui.label(RichText::new("Total").strong());
        ui.label(total(parsed.map(|c| c[0] + c[2])));
        ui.label(total(parsed.map(|c| c[1] + c[3])));
        ui.label(total(parsed.map(|c| c.iter().sum())));
        ui.end_row();
    });
}

/// Crude vs adjusted estimates and the Mantel–Haenszel test.
fn summary(ui: &mut egui::Ui, r: &StratifiedResults) {
    let pct = (r.crude.confidence * 100.0).round();
    ui.label(RichText::new("Summary: crude and adjusted").heading().size(16.0));
    ui.add_space(4.0);
    egui::Grid::new("strata_summary").striped(true).spacing([24.0, 6.0]).min_col_width(80.0).show(
        ui,
        |ui| {
            ui.label("");
            right(ui, RichText::new("Estimate").strong());
            right(ui, RichText::new(format!("Lower {pct}%")).strong());
            right(ui, RichText::new(format!("Upper {pct}%")).strong());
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
            bold_row(ui, "Adjusted odds ratio (MH)", &r.mh_odds_ratio, "Robins–Greenland–Breslow");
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
            bold_row(ui, "Adjusted risk ratio (MH)", &r.mh_risk_ratio, "Greenland–Robins");
        },
    );

    ui.add_space(12.0);
    egui::Grid::new("strata_tests").striped(true).spacing([24.0, 6.0]).min_col_width(80.0).show(
        ui,
        |ui| {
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
        },
    );

    if let (Some(c), Some(a)) = (r.crude.odds_ratio.value, r.mh_odds_ratio.value) {
        if c.is_finite() && a.is_finite() && a > 0.0 {
            let change = (c / a - 1.0) * 100.0;
            ui.add_space(8.0);
            ui.label(
                RichText::new(format!(
                    "The crude odds ratio is {:.0}% {} the adjusted one. A change of more than \
                     about 10–20% suggests the stratifying variable confounds the association.",
                    change.abs(),
                    if change >= 0.0 { "above" } else { "below" }
                ))
                .weak(),
            );
        }
    }
    ui.add_space(12.0);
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

fn results(ui: &mut egui::Ui, r: &TwoByTwoResults) {
    let pct = (r.confidence * 100.0).round();

    ui.label(RichText::new("Measures of association").heading().size(16.0));
    ui.add_space(4.0);
    egui::Grid::new("estimates").striped(true).spacing([24.0, 6.0]).min_col_width(80.0).show(
        ui,
        |ui| {
            ui.label("");
            right(ui, RichText::new("Estimate").strong());
            right(ui, RichText::new(format!("Lower {pct}%")).strong());
            right(ui, RichText::new(format!("Upper {pct}%")).strong());
            ui.label("");
            ui.end_row();

            estimate_row(ui, "Odds ratio (cross product)", &r.odds_ratio, "Taylor series");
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
                    "",
                    &Estimate {
                        value: None,
                        lower: Some(e.fisher_lower),
                        upper: Some(e.fisher_upper),
                    },
                    "Fisher exact",
                );
            }
            estimate_row(ui, "Risk ratio (RR)", &r.risk_ratio, "Taylor series");
            estimate_row(ui, "Risk difference (RD %)", &r.risk_difference, "Taylor series");
        },
    );

    ui.add_space(16.0);
    ui.label(RichText::new("Statistical tests").heading().size(16.0));
    ui.add_space(4.0);
    egui::Grid::new("tests").striped(true).spacing([24.0, 6.0]).min_col_width(80.0).show(
        ui,
        |ui| {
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
                ui.label("Mid-p exact");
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
        },
    );

    ui.add_space(12.0);
    if r.exact.is_none() {
        ui.label(RichText::new("Exact tests are not computed: a row or column is empty.").weak());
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

fn estimate_row(ui: &mut egui::Ui, name: &str, e: &Estimate, method: &str) {
    let f = |v: Option<f64>| v.map(num).unwrap_or_else(|| "Undefined".into());
    ui.label(name);
    right(ui, if name.is_empty() { String::new() } else { f(e.value) });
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
    if v.is_nan() {
        "Undefined".into()
    } else if v < 1e-4 {
        format!("{v:.2e}")
    } else {
        format!("{v:.4}")
    }
}
