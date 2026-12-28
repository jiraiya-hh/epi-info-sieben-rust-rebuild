//! The T-Test window: one door for both kinds of t-test.

use super::*;

/// The two kinds of t-test. They answer different questions, so the window
/// asks which one is meant and chooses neither by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
	/// Separate people in two groups: MEANS, which has this t-test.
	Groups,
	/// Two measurements on the same record: TTEST.
	Paired,
}

#[derive(Debug, Clone, Default)]
pub struct TTestD {
	pub kind: Option<Kind>,
	/// Two groups: the number, and the variable that makes the groups.
	pub var: String,
	pub by: String,
	/// Same people: the two measurements.
	pub first: String,
	pub second: String,
	pub checks: bool,
}

impl TTestD {
	pub fn command(&self) -> Result<String, String> {
		let checks = if self.checks { " CHECKS=ON" } else { "" };
		match self.kind {
			None => Err("choose two groups, or the same people twice".into()),
			Some(Kind::Groups) => {
				need(&self.var, "a numeric variable")?;
				need(&self.by, "the groups")?;
				Ok(format!("MEANS {} {}{checks}", q(&self.var), q(&self.by)))
			}
			Some(Kind::Paired) => {
				need(&self.first, "the first measurement")?;
				need(&self.second, "the second measurement")?;
				Ok(format!("TTEST {} {}{checks}", q(&self.first), q(&self.second)))
			}
		}
	}

	pub(super) fn rows(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		ui.label(tr("Compare"));
		ui.vertical(|ui| {
			let groups = tr("Two separate groups");
			ui.radio_value(&mut self.kind, Some(Kind::Groups), groups)
				.on_hover_text(tr("e.g. the weight of men and women"));
			let paired = tr("The same people twice");
			ui.radio_value(&mut self.kind, Some(Kind::Paired), paired).on_hover_text(
				tr("e.g. before and after treatment. Also for other pairs: one record holds both numbers."),
			);
		});
		ui.end_row();
		match self.kind {
			None => return,
			Some(Kind::Groups) => self.group_rows(ui, vars),
			Some(Kind::Paired) => self.paired_rows(ui, vars),
		}
		checks_row(ui, &mut self.checks);
	}

	fn group_rows(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		ui.label(tr("Means of"));
		variable_combo(ui, "tt-var", &mut self.var, &vars.names(numeric), false);
		ui.end_row();
		ui.label(tr("Grouped by"));
		variable_combo(ui, "tt-by", &mut self.by, &vars.names(any), false);
		ui.end_row();
		if let Some(note) = groups_note(&self.by, vars.values_of(&self.by).len()) {
			ui.label("");
			ui.label(note);
			ui.end_row();
		}
	}

	fn paired_rows(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		ui.label(tr("First measurement"));
		variable_combo(ui, "tt-first", &mut self.first, &vars.names(numeric), false);
		ui.end_row();
		ui.label(tr("Second measurement"));
		variable_combo(ui, "tt-second", &mut self.second, &vars.names(numeric), false);
		ui.end_row();
	}
}

/// What to say when `by` does not make two groups. MEANS then runs an ANOVA,
/// which is right, but it is not the t-test that was asked for.
pub(super) fn groups_note(by: &str, groups: usize) -> Option<String> {
	let text = match groups {
		// none: the values are not known
		0 | 2 => return None,
		1 => tr("{by} has one group only: there is nothing to compare."),
		_ => tr("{by} has {n} groups. This runs an ANOVA, not a t-test.\nTo compare two groups, use Select first."),
	};
	let n = if groups < MOST_VALUES { groups.to_string() } else { format!("{MOST_VALUES}+") };
	Some(text.replace("{by}", by).replace("{n}", &n))
}
