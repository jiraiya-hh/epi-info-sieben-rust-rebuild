//! The Correlation window: tick two or more numbers.

use super::*;

#[derive(Debug, Clone, Default)]
pub struct CorrelateD {
	pub vars: Vec<String>,
}

impl CorrelateD {
	pub fn command(&self) -> Result<String, String> {
		if self.vars.len() < 2 {
			return Err(tr("Choose at least two numbers.").to_string());
		}
		let names = self.vars.iter().map(|v| q(v)).collect::<Vec<_>>();
		Ok(format!("CORRELATE {}", names.join(" ")))
	}

	pub(super) fn rows(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		ui.label(tr("Variables"));
		checklist(ui, "correlate-vars", &mut self.vars, &vars.names(numeric));
		ui.end_row();
	}
}
