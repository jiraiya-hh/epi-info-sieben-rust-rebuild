use super::{any, checklist, egui, q, tr, Vars};

#[derive(Debug, Clone)]
pub enum Cleaning {
	CleanNames { snake: bool },
	RemoveEmpty,
	Duplicates { all: bool, vars: Vec<String> },
}

impl Cleaning {
	pub(super) fn for_command(label: &str) -> Option<Self> {
		Some(match label {
			"CLEANNAMES" => Self::CleanNames { snake: false },
			"REMOVE EMPTY" => Self::RemoveEmpty,
			"DUPLICATES" => Self::Duplicates { all: true, vars: Vec::new() },
			_ => return None,
		})
	}

	pub(super) fn title(&self) -> &'static str {
		super::super::tree_name(match self {
			Self::CleanNames { .. } => "CLEANNAMES",
			Self::RemoveEmpty => "REMOVE EMPTY",
			Self::Duplicates { .. } => "DUPLICATES",
		})
	}

	pub(super) fn command(&self) -> Result<String, String> {
		match self {
			Self::CleanNames { snake } => {
				let style = if *snake { "SNAKE" } else { "PASCAL" };
				Ok(format!("CLEANNAMES STYLE={style}"))
			}
			Self::RemoveEmpty => Ok("REMOVE EMPTY".into()),
			Self::Duplicates { all: true, .. } => Ok("DUPLICATES *".into()),
			Self::Duplicates { vars, .. } if vars.is_empty() => {
				Err(tr("Choose at least one variable").into())
			}
			Self::Duplicates { vars, .. } => {
				let names = vars.iter().map(|name| q(name)).collect::<Vec<_>>();
				Ok(format!("DUPLICATES {}", names.join(" ")))
			}
		}
	}

	pub(super) fn ui(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		match self {
			Self::CleanNames { snake } => {
				ui.label(tr("Write names as"));
				ui.vertical(|ui| {
					ui.radio_value(snake, false, "PatientLastName")
						.on_hover_text(tr(
						"As Epi Info advises, and as Form Designer does",
					));
					ui.radio_value(snake, true, "patient_last_name")
						.on_hover_text(tr("As is usual in R and REDCap"));
				});
				ui.end_row();
			}
			Self::RemoveEmpty => {
				ui.label(tr("Remove entirely missing records and variables."));
				ui.end_row();
			}
			Self::Duplicates { all, vars: chosen } => {
				ui.checkbox(all, tr("Compare all variables"));
				ui.end_row();
				if !*all {
					ui.label(tr("Variables"));
					checklist(
						ui,
						"duplicate-variables",
						chosen,
						&vars.names(any),
					);
					ui.end_row();
				}
			}
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{dialogs::Dialog, COMMANDS, NOT_IN_EPI_INFO_7};

	#[test]
	fn cleaning_commands_have_dialogs_in_clean() {
		let (_, commands) = COMMANDS.iter().find(|(group, _)| *group == "Clean").unwrap();
		for label in ["CLEANNAMES", "REMOVE EMPTY", "DUPLICATES"] {
			assert!(commands.iter().any(|(key, ..)| *key == label), "{label}");
			let dialog = Dialog::for_command(label).unwrap();
			assert_eq!(dialog.title(), crate::tree_name(label));
			assert!(NOT_IN_EPI_INFO_7.iter().any(|(tag, _)| *tag == dialog.title()));
		}
	}

	#[test]
	fn cleaning_dialogs_generate_classic_analysis_programs() {
		let selected =
			Cleaning::Duplicates { all: false, vars: vec!["Case Number".into()] };
		for (dialog, expected) in [
			(Cleaning::for_command("CLEANNAMES").unwrap(), "CLEANNAMES STYLE=PASCAL"),
			(Cleaning::CleanNames { snake: true }, "CLEANNAMES STYLE=SNAKE"),
			(Cleaning::RemoveEmpty, "REMOVE EMPTY"),
			(Cleaning::for_command("DUPLICATES").unwrap(), "DUPLICATES *"),
			(selected, "DUPLICATES [Case Number]"),
		] {
			let source = dialog.command().unwrap();
			assert_eq!(source, expected);
			epi_analysis::program::parse(&source).unwrap();
		}
	}
}
