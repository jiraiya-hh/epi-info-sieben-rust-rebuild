//! Small UI helpers shared by the calculator screens.

use eframe::egui::{self, Align, Layout, RichText};
use epi_stats::sample_size::GroupSizes;

/// Confidence levels StatCalc offers in its sample-size drop-downs.
pub const CONFIDENCE: [f64; 6] = [0.80, 0.90, 0.95, 0.99, 0.999, 0.9999];

/// Parse a typed number; `None` if empty or not a number.
pub fn parse(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Up to 4 decimals, trailing zeros dropped (2.1111, 10, 57.1429).
pub fn short(v: f64) -> String {
    let s = format!("{v:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// "95%", "99.9%".
pub fn level(c: f64) -> String {
    let p = c * 100.0;
    if (p - p.round()).abs() < 1e-9 {
        format!("{p:.0}%")
    } else {
        format!("{}%", short(p))
    }
}

/// Confidence-level drop-down row for a grid.
pub fn confidence_row(ui: &mut egui::Ui, id: &str, value: &mut f64) {
    ui.label("Two-sided confidence level");
    egui::ComboBox::from_id_salt(id).selected_text(level(*value)).show_ui(ui, |ui| {
        for c in CONFIDENCE {
            ui.selectable_value(value, c, level(c));
        }
    });
    ui.end_row();
}

/// A labelled text field row for a grid; returns true if the user changed it.
pub fn input(ui: &mut egui::Ui, label: &str, help: &str, value: &mut String, unit: &str) -> bool {
    let l = ui.label(label);
    if !help.is_empty() {
        l.on_hover_text(help);
    }
    let changed = ui
        .horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(value)
                    .desired_width(100.0)
                    .align(egui::Align2::RIGHT_CENTER),
            );
            ui.label(RichText::new(unit).weak());
            r.changed()
        })
        .inner;
    ui.end_row();
    changed
}

/// Right-aligned cell.
pub fn right(ui: &mut egui::Ui, text: impl Into<egui::WidgetText>) {
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.label(text);
    });
}

/// Kelsey / Fleiss / Fleiss-with-CC result table with the two group names.
pub fn sizes_table(
    ui: &mut egui::Ui,
    id: &str,
    group1: &str,
    group2: &str,
    rows: [(&str, &GroupSizes); 3],
) {
    egui::Grid::new(id).striped(true).spacing([32.0, 6.0]).min_col_width(90.0).show(ui, |ui| {
        ui.label("");
        right(ui, RichText::new(group1).strong());
        right(ui, RichText::new(group2).strong());
        right(ui, RichText::new("Total").strong());
        ui.end_row();
        for (i, (name, g)) in rows.iter().enumerate() {
            let bold = i == 2;
            let t = |s: String| if bold { RichText::new(s).strong() } else { RichText::new(s) };
            ui.label(t(name.to_string()));
            right(ui, t(g.n1.to_string()));
            right(ui, t(g.n2.to_string()));
            right(ui, t(g.total.to_string()));
            ui.end_row();
        }
    });
}

/// Shows the "fill in" hint or the error; returns the value if it is ready.
pub fn ready<T>(ui: &mut egui::Ui, r: Result<T, String>) -> Option<T> {
    match r {
        Ok(v) => Some(v),
        Err(msg) if msg.is_empty() => {
            ui.label(RichText::new("Fill in every field to see results.").weak());
            None
        }
        Err(msg) => {
            ui.colored_label(ui.visuals().error_fg_color, msg);
            None
        }
    }
}
