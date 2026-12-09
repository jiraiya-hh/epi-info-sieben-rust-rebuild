//! "Binomial (proportion vs. standard)": is the observed proportion unusual
//! for the expected percentage? Defaults are Epi Info's (8 of 16 vs 23.5%).

use crate::widgets::{input, parse, ready, right, short};
use eframe::egui::{self, RichText};
use epi_stats::binomial::binomial;

pub struct BinomialPanel {
    numerator: String,
    total: String,
    expected: String,
}

impl Default for BinomialPanel {
    fn default() -> Self {
        Self { numerator: "8".into(), total: "16".into(), expected: "23.5".into() }
    }
}

impl BinomialPanel {
    fn inputs(&self) -> Result<(u64, u64, f64), String> {
        if [&self.numerator, &self.total, &self.expected].iter().any(|s| s.trim().is_empty()) {
            return Err(String::new());
        }
        let whole = |s: &str, name: &str| {
            s.trim()
                .parse::<u64>()
                .map_err(|_| format!("{name} must be a whole number, 0 or more."))
        };
        let x = whole(&self.numerator, "Numerator")?;
        let n = whole(&self.total, "Total observations")?;
        let pct = parse(&self.expected).ok_or("Expected percentage must be a number.")?;
        if n == 0 {
            return Err("Total observations must be at least 1.".into());
        }
        if x > n {
            return Err("The numerator cannot be larger than the total.".into());
        }
        if !(pct > 0.0 && pct < 100.0) {
            return Err("Expected percentage must be between 0 and 100.".into());
        }
        Ok((x, n, pct / 100.0))
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.heading("Binomial (proportion vs. standard)");
        ui.label("Is the proportion you observed unusual, given the percentage expected?");
        ui.add_space(12.0);

        egui::Grid::new("binom_inputs").spacing([16.0, 8.0]).show(ui, |ui| {
            input(
                ui,
                "Numerator",
                "Number with the characteristic, e.g. cases.",
                &mut self.numerator,
                "",
            );
            input(ui, "Total observations", "Number observed in all.", &mut self.total, "");
            input(
                ui,
                "Expected percentage",
                "The standard to compare against.",
                &mut self.expected,
                "%",
            );
        });
        ui.add_space(8.0);
        if ui.button("Reset to example").clicked() {
            *self = Self::default();
        }
        ui.add_space(16.0);

        let Some((x, n, p)) = ready(ui, self.inputs()) else { return };
        let r = binomial(n, x, p);
        let observed_pct = 100.0 * x as f64 / n as f64;
        ui.label(format!("Observed: {x} of {n} = {}%", short(observed_pct)));
        ui.add_space(8.0);

        ui.label(RichText::new("Probability that the number of cases is").heading().size(16.0));
        ui.add_space(4.0);
        egui::Grid::new("binom_results")
            .striped(true)
            .spacing([32.0, 6.0])
            .min_col_width(80.0)
            .show(ui, |ui| {
                for (sign, v) in [
                    ("<", r.less),
                    ("≤", r.less_equal),
                    ("=", r.equal),
                    ("≥", r.greater_equal),
                    (">", r.greater),
                ] {
                    ui.label(format!("{sign} {x}"));
                    right(ui, fmt_p(v));
                    ui.end_row();
                }
                ui.label(RichText::new("Two-tailed p-value").strong());
                right(ui, RichText::new(fmt_p(r.p_two_tailed)).strong());
                ui.end_row();
            });

        ui.add_space(16.0);
        let (lo, hi) = r.ci_counts(n);
        egui::Grid::new("binom_ci").spacing([32.0, 6.0]).show(ui, |ui| {
            ui.label(RichText::new("95% confidence interval").strong());
            right(
                ui,
                RichText::new(format!(
                    "{}% – {}%",
                    short(100.0 * r.ci_lower),
                    short(100.0 * r.ci_upper)
                ))
                .strong(),
            );
            ui.end_row();
            ui.label(RichText::new("as numbers of cases (Epi Info style)").weak());
            right(ui, format!("{lo} – {hi} of {n}"));
            ui.end_row();
        });
        ui.add_space(12.0);
        ui.label(
            RichText::new(
                "Exact (Clopper–Pearson) interval for the true proportion. The two-tailed \
                 p-value is twice the smaller tail, as in Epi Info.",
            )
            .weak(),
        );
    }
}

fn fmt_p(p: f64) -> String {
    if p != 0.0 && p < 1e-6 {
        format!("{p:.3e}")
    } else {
        format!("{p:.7}")
    }
}
