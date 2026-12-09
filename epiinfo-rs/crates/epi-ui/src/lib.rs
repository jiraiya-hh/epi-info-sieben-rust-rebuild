//! What the Epi Info Sieben windows share: fonts, the file window, portable
//! mode, the recent-projects list, launching, settings and crash logs.

pub mod crash;
pub mod files;
pub mod fonts;
pub mod launch;
pub mod portable;
pub mod recent;
pub mod settings;

/// Show a result table with numeric columns aligned and its copyable text below.
pub fn report(ui: &mut eframe::egui::Ui, rows: &[Vec<String>], missing: u64, plain: &str) {
    use eframe::egui;
    egui::Grid::new(ui.next_auto_id()).striped(true).show(ui, |ui| {
        for (r, row) in rows.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                if r == 0 {
                    ui.strong(cell);
                } else if c == 0 {
                    ui.label(cell);
                } else {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.monospace(cell)
                    });
                }
            }
            ui.end_row();
        }
    });
    if missing > 0 {
        ui.label(format!("{missing} missing, excluded"));
    }
    ui.collapsing("Plain text", |ui| ui.monospace(plain.trim()));
}
