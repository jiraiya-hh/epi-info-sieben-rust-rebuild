//! "Poisson (rare event vs. standard)": how likely is the observed number of
//! events if the expected number were right? Defaults are Epi Info's (6 vs 1.16).

use crate::widgets::{input, parse, ready, right};
use eframe::egui::{self, RichText};
use epi_stats::poisson::poisson_tails;

pub struct PoissonPanel {
    observed: String,
    expected: String,
}

impl Default for PoissonPanel {
    fn default() -> Self {
        Self { observed: "6".into(), expected: "1.16".into() }
    }
}

impl PoissonPanel {
    fn inputs(&self) -> Result<(u64, f64), String> {
        let x = self.observed.trim();
        if x.is_empty() || self.expected.trim().is_empty() {
            return Err(String::new());
        }
        let observed = x
            .parse::<u64>()
            .map_err(|_| "Observed events must be a whole number, 0 or more.".to_string())?;
        let expected = parse(&self.expected).ok_or("Expected events must be a number.")?;
        if !(expected > 0.0) {
            return Err("Expected events must be greater than 0.".into());
        }
        Ok((observed, expected))
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.heading("Poisson (rare event vs. standard)");
        ui.label("Is the number of events you observed unusual, given the number expected?");
        ui.add_space(12.0);

        egui::Grid::new("poisson_inputs").spacing([16.0, 8.0]).show(ui, |ui| {
            input(
                ui,
                "Observed number of events",
                "e.g. cases of a rare cancer in a town.",
                &mut self.observed,
                "",
            );
            input(
                ui,
                "Expected number of events",
                "e.g. from national rates × local population.",
                &mut self.expected,
                "",
            );
        });
        ui.add_space(8.0);
        if ui.button("Reset to example").clicked() {
            *self = Self::default();
        }
        ui.add_space(16.0);

        let Some((x, lambda)) = ready(ui, self.inputs()) else { return };
        let t = poisson_tails(x, lambda);

        ui.label(RichText::new("Probability that the number of events is").heading().size(16.0));
        ui.add_space(4.0);
        egui::Grid::new("poisson_results")
            .striped(true)
            .spacing([32.0, 6.0])
            .min_col_width(80.0)
            .show(ui, |ui| {
                for (sign, p, key) in [
                    ("<", t.less, false),
                    ("≤", t.less_equal, false),
                    ("=", t.equal, false),
                    ("≥", t.greater_equal, x as f64 > lambda),
                    (">", t.greater, false),
                ] {
                    let label = format!("{sign} {x}");
                    let value = fmt_p(p);
                    if key {
                        ui.label(RichText::new(label).strong());
                        right(ui, RichText::new(value).strong());
                    } else {
                        ui.label(label);
                        right(ui, value);
                    }
                    ui.end_row();
                }
            });
        ui.add_space(12.0);
        let note = if x as f64 > lambda {
            format!(
                "More events than expected: P(≥ {x}) = {} is the one-sided p-value for an excess.",
                fmt_p(t.greater_equal)
            )
        } else {
            format!(
                "Fewer events than expected: P(≤ {x}) = {} is the one-sided p-value for a deficit.",
                fmt_p(t.less_equal)
            )
        };
        ui.label(RichText::new(note).weak());
    }
}

fn fmt_p(p: f64) -> String {
    if p != 0.0 && p < 1e-6 {
        format!("{p:.3e}")
    } else {
        format!("{p:.7}")
    }
}
