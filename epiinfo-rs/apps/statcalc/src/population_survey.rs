//! "Population survey": sample size for a descriptive study, optionally
//! with cluster sampling. Same inputs and defaults as Epi Info 7.

use eframe::egui::{self, Align, Layout, RichText};
use epi_stats::sample_size::PopulationSurvey;

pub struct PopulationSurveyPanel {
    population: String,
    expected: String,
    margin: String,
    design_effect: String,
    clusters: String,
}

impl Default for PopulationSurveyPanel {
    fn default() -> Self {
        Self {
            population: "999999".into(),
            expected: "50".into(),
            margin: "5".into(),
            design_effect: "1.0".into(),
            clusters: "1".into(),
        }
    }
}

impl PopulationSurveyPanel {
    fn parsed(&self) -> Result<PopulationSurvey, String> {
        fn num(s: &str, name: &str) -> Result<f64, String> {
            let t = s.trim().replace(',', "");
            t.parse::<f64>().map_err(|_| {
                if t.is_empty() {
                    String::new()
                } else {
                    format!("{name}: \"{t}\" is not a number.")
                }
            })
        }
        let clusters = num(&self.clusters, "Number of clusters")?;
        if clusters.fract() != 0.0 || clusters < 1.0 {
            return Err("Number of clusters must be a whole number, 1 or more.".into());
        }
        let s = PopulationSurvey {
            population: num(&self.population, "Population size")?,
            expected_percent: num(&self.expected, "Expected frequency")?,
            margin_percent: num(&self.margin, "Margin of error")?,
            design_effect: num(&self.design_effect, "Design effect")?,
            clusters: clusters as u32,
        };
        s.validate().map_err(str::to_string)?;
        Ok(s)
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.heading("Population survey");
        ui.label("Sample size for estimating a proportion, e.g. the prevalence of a condition.");
        ui.add_space(12.0);

        egui::Grid::new("survey_inputs").spacing([16.0, 8.0]).show(ui, |ui| {
            let field =
                |ui: &mut egui::Ui, label: &str, help: &str, value: &mut String, unit: &str| {
                    ui.label(label).on_hover_text(help);
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(value)
                                .desired_width(100.0)
                                .align(egui::Align2::RIGHT_CENTER),
                        );
                        ui.label(RichText::new(unit).weak());
                    });
                    ui.end_row();
                };
            field(
                ui,
                "Population size",
                "Number of people the sample is drawn from.",
                &mut self.population,
                "",
            );
            field(
                ui,
                "Expected frequency",
                "Your best guess of the proportion. 50% gives the largest, safest sample.",
                &mut self.expected,
                "%",
            );
            field(
                ui,
                "Margin of error",
                "Acceptable distance from the true value: 5 means ±5 percentage points.",
                &mut self.margin,
                "± %",
            );
            field(
                ui,
                "Design effect",
                "1.0 for simple random sampling; often 1.5–2 for cluster surveys.",
                &mut self.design_effect,
                "",
            );
            field(
                ui,
                "Number of clusters",
                "1 if the sample is not clustered.",
                &mut self.clusters,
                "",
            );
        });

        ui.add_space(8.0);
        if ui.button("Reset to defaults").clicked() {
            *self = Self::default();
        }
        ui.add_space(16.0);

        let s = match self.parsed() {
            Ok(s) => s,
            Err(msg) if msg.is_empty() => {
                ui.label(RichText::new("Fill in every field to see results.").weak());
                return;
            }
            Err(msg) => {
                ui.colored_label(ui.visuals().error_fg_color, msg);
                return;
            }
        };

        ui.label(RichText::new("Sample size").heading().size(16.0));
        ui.add_space(4.0);
        let clustered = s.clusters > 1;
        egui::Grid::new("survey_results")
            .striped(true)
            .spacing([32.0, 6.0])
            .min_col_width(90.0)
            .show(ui, |ui| {
                ui.label(RichText::new("Confidence level").strong());
                if clustered {
                    right(ui, RichText::new("Per cluster").strong());
                }
                right(ui, RichText::new("Total sample").strong());
                ui.end_row();
                for size in s.sizes() {
                    let level = size.confidence * 100.0;
                    let text = if level.fract() == 0.0 {
                        format!("{level:.0}%")
                    } else {
                        format!("{level}%")
                    };
                    let row = if size.confidence == 0.95 {
                        RichText::new(text).strong()
                    } else {
                        RichText::new(text)
                    };
                    ui.label(row);
                    if clustered {
                        right(ui, thousands(size.per_cluster));
                    }
                    let total = thousands(size.total);
                    right(
                        ui,
                        if size.confidence == 0.95 {
                            RichText::new(total).strong()
                        } else {
                            RichText::new(total)
                        },
                    );
                    ui.end_row();
                }
            });
        ui.add_space(12.0);
        ui.label(
            RichText::new(
                "n = z²·p(100 − p)/d², corrected for population size, × design effect. \
                 Add extra for expected non-response.",
            )
            .weak(),
        );
    }
}

fn right(ui: &mut egui::Ui, text: impl Into<egui::WidgetText>) {
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.label(text);
    });
}

fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}
