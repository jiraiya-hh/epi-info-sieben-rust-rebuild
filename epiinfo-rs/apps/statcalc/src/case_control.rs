//! "Unmatched case-control": sample size to detect an odds ratio.
//! Same formulas as the cohort screen (Epi Info's code is identical); here the
//! groups are cases and controls and the proportions are % exposed.

use crate::widgets::{confidence_row, input, parse, ready, short, sizes_table};
use eframe::egui::{self, RichText};
use epi_stats::sample_size::{odds_ratio, p1_from_odds_ratio, TwoProportions};

pub struct CaseControlPanel {
    confidence: f64,
    power: String,
    ratio: String,
    pct_controls_exposed: String,
    odds_ratio: String,
    pct_cases_exposed: String,
    /// True when the user last typed % cases exposed (else the odds ratio).
    anchor_cases: bool,
}

impl Default for CaseControlPanel {
    fn default() -> Self {
        let mut p = Self {
            confidence: 0.95,
            power: "80".into(),
            ratio: "1".into(),
            pct_controls_exposed: "30".into(),
            odds_ratio: "2".into(),
            pct_cases_exposed: String::new(),
            anchor_cases: false,
        };
        p.sync();
        p
    }
}

impl CaseControlPanel {
    fn p_cases(&self) -> Option<f64> {
        let p2 = parse(&self.pct_controls_exposed)? / 100.0;
        if self.anchor_cases {
            Some(parse(&self.pct_cases_exposed)? / 100.0)
        } else {
            Some(p1_from_odds_ratio(p2, parse(&self.odds_ratio)?))
        }
    }

    fn sync(&mut self) {
        let (Some(p1), Some(p2)) =
            (self.p_cases(), parse(&self.pct_controls_exposed).map(|v| v / 100.0))
        else {
            return;
        };
        if self.anchor_cases {
            if p1 > 0.0 && p1 < 1.0 && p2 > 0.0 && p2 < 1.0 {
                self.odds_ratio = short(odds_ratio(p1, p2));
            }
        } else {
            self.pct_cases_exposed = short(p1 * 100.0);
        }
    }

    fn inputs(&self) -> Result<TwoProportions, String> {
        let need = |s: &str| parse(s).ok_or_else(String::new);
        let s = TwoProportions {
            confidence: self.confidence,
            power: need(&self.power)? / 100.0,
            ratio: need(&self.ratio)?,
            p1: self.p_cases().ok_or_else(String::new)?,
            p2: need(&self.pct_controls_exposed)? / 100.0,
        };
        s.validate().map_err(str::to_string)?;
        Ok(s)
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.heading("Unmatched case-control");
        ui.label("Sample size to detect an association between an exposure and being a case.");
        ui.add_space(12.0);

        let mut resync = false;
        egui::Grid::new("cc_inputs").spacing([16.0, 8.0]).show(ui, |ui| {
            confidence_row(ui, "cc_conf", &mut self.confidence);
            input(
                ui,
                "Power",
                "Chance of detecting the association if it is real. 80% is usual.",
                &mut self.power,
                "%",
            );
            input(
                ui,
                "Ratio of controls to cases",
                "1 for one control per case; up to 4 adds power.",
                &mut self.ratio,
                "",
            );
            resync |= input(
                ui,
                "% of controls exposed",
                "Expected exposure in the source population.",
                &mut self.pct_controls_exposed,
                "%",
            );
            ui.label(RichText::new("Effect to detect (either one):").weak());
            ui.end_row();
            if input(ui, "Odds ratio", "", &mut self.odds_ratio, "") {
                self.anchor_cases = false;
                resync = true;
            }
            if input(ui, "% of cases exposed", "", &mut self.pct_cases_exposed, "%") {
                self.anchor_cases = true;
                resync = true;
            }
        });
        if resync {
            self.sync();
        }

        ui.add_space(8.0);
        if ui.button("Reset to example").clicked() {
            *self = Self::default();
        }
        ui.add_space(16.0);

        let Some(s) = ready(ui, self.inputs()) else { return };
        let r = s.sizes();
        ui.label(RichText::new("Sample size").heading().size(16.0));
        ui.add_space(4.0);
        sizes_table(
            ui,
            "cc_results",
            "Cases",
            "Controls",
            [("Kelsey", &r.kelsey), ("Fleiss", &r.fleiss), ("Fleiss with CC", &r.fleiss_cc)],
        );
        ui.add_space(12.0);
        ui.label(
            RichText::new(
                "CC = continuity correction; it gives the largest, most conservative sample.",
            )
            .weak(),
        );
    }
}
