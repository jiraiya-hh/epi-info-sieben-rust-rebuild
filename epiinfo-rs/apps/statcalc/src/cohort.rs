//! "Cohort or cross-sectional": sample size to detect a difference in the
//! outcome between exposed and unexposed groups.
//!
//! As in Epi Info, the effect can be typed as a risk ratio, an odds ratio or
//! the % outcome in the exposed group; the other two follow.

use crate::widgets::{confidence_row, input, parse, ready, short, sizes_table};
use eframe::egui::{self, RichText};
use epi_stats::sample_size::{odds_ratio, p1_from_odds_ratio, p1_from_risk_ratio, TwoProportions};

#[derive(Clone, Copy, PartialEq)]
enum Effect {
    RiskRatio,
    OddsRatio,
    PercentExposed,
}

pub struct CohortPanel {
    confidence: f64,
    power: String,
    ratio: String,
    pct_unexposed: String,
    risk_ratio: String,
    odds_ratio: String,
    pct_exposed: String,
    /// The effect field the user typed last; the other two are derived.
    anchor: Effect,
}

impl Default for CohortPanel {
    fn default() -> Self {
        let mut p = Self {
            confidence: 0.95,
            power: "80".into(),
            ratio: "1".into(),
            pct_unexposed: "5".into(),
            risk_ratio: "2".into(),
            odds_ratio: String::new(),
            pct_exposed: String::new(),
            anchor: Effect::RiskRatio,
        };
        p.sync_effects();
        p
    }
}

impl CohortPanel {
    /// p1 (exposed) from whichever effect field is the anchor.
    fn p_exposed(&self) -> Option<f64> {
        let p2 = parse(&self.pct_unexposed)? / 100.0;
        match self.anchor {
            Effect::RiskRatio => Some(p1_from_risk_ratio(p2, parse(&self.risk_ratio)?)),
            Effect::OddsRatio => Some(p1_from_odds_ratio(p2, parse(&self.odds_ratio)?)),
            Effect::PercentExposed => Some(parse(&self.pct_exposed)? / 100.0),
        }
    }

    /// Rewrite the two non-anchor effect fields from the anchor.
    fn sync_effects(&mut self) {
        let (Some(p1), Some(p2)) =
            (self.p_exposed(), parse(&self.pct_unexposed).map(|v| v / 100.0))
        else {
            return;
        };
        if self.anchor != Effect::RiskRatio {
            self.risk_ratio = short(p1 / p2);
        }
        if self.anchor != Effect::OddsRatio {
            self.odds_ratio =
                if p1 > 0.0 && p1 < 1.0 { short(odds_ratio(p1, p2)) } else { String::new() };
        }
        if self.anchor != Effect::PercentExposed {
            self.pct_exposed = short(p1 * 100.0);
        }
    }

    fn inputs(&self) -> Result<TwoProportions, String> {
        let need = |s: &str| parse(s).ok_or_else(String::new);
        let s = TwoProportions {
            confidence: self.confidence,
            power: need(&self.power)? / 100.0,
            ratio: need(&self.ratio)?,
            p1: self.p_exposed().ok_or_else(String::new)?,
            p2: need(&self.pct_unexposed)? / 100.0,
        };
        s.validate().map_err(str::to_string)?;
        Ok(s)
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.heading("Cohort or cross-sectional");
        ui.label(
            "Sample size to detect a difference in outcome between exposed and unexposed people.",
        );
        ui.add_space(12.0);

        let mut changed: Option<Effect> = None;
        let mut p2_changed = false;
        egui::Grid::new("cohort_inputs").spacing([16.0, 8.0]).show(ui, |ui| {
            confidence_row(ui, "cohort_conf", &mut self.confidence);

            input(
                ui,
                "Power",
                "Chance of detecting the difference if it is real. 80% is usual.",
                &mut self.power,
                "%",
            );
            input(
                ui,
                "Ratio (unexposed : exposed)",
                "1 for equal groups; 2 means twice as many unexposed.",
                &mut self.ratio,
                "",
            );
            if input(
                ui,
                "% outcome in unexposed group",
                "Expected risk without the exposure.",
                &mut self.pct_unexposed,
                "%",
            ) {
                p2_changed = true;
            }

            ui.label(RichText::new("Effect to detect (any one):").weak());
            ui.end_row();
            if input(ui, "Risk ratio", "", &mut self.risk_ratio, "") {
                changed = Some(Effect::RiskRatio);
            }
            if input(ui, "Odds ratio", "", &mut self.odds_ratio, "") {
                changed = Some(Effect::OddsRatio);
            }
            if input(ui, "% outcome in exposed group", "", &mut self.pct_exposed, "%") {
                changed = Some(Effect::PercentExposed);
            }
        });
        if let Some(e) = changed {
            self.anchor = e;
        }
        if changed.is_some() || p2_changed {
            self.sync_effects();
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
            "cohort_results",
            "Exposed",
            "Unexposed",
            [("Kelsey", &r.kelsey), ("Fleiss", &r.fleiss), ("Fleiss with CC", &r.fleiss_cc)],
        );
        ui.add_space(12.0);
        ui.label(
            RichText::new(
                "CC = continuity correction; it gives the largest, most conservative sample. \
                 Add extra for expected loss to follow-up.",
            )
            .weak(),
        );
    }
}
