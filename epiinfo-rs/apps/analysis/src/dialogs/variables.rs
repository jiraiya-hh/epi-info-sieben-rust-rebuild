//! Dialogs for the Variables, Data and Output commands that used to drop a
//! template into the program: pick from lists, type only names and values.
//! Each writes the same command a user would type (Epi Info 7's way: the
//! program shows what ran).

use super::{any, checklist, egui, propose, q, tr, variable_combo, Vars};
use change_type::ChangeType;
pub(crate) use change_type::Preview;
use clean_date::CleanDate;
use edit::{Assign, CleanAge, Define, Delete, If, Pick, Recode, Rename};
use maps::{Clusters, MapAreas, MapPoints, Nearest};
use tables::{Match, Reshape, Table1};

mod change_type;
mod clean_date;
mod edit;
mod maps;
mod tables;
#[cfg(test)]
mod tests;

/// The new-variable types DEFINE knows, as shown and as written.
pub const KINDS: [(&str, &str); 4] =
	[("Number", "NUMERIC"), ("Text", "TEXTINPUT"), ("Date", "DATEFORMAT"), ("Yes/No", "YN")];

/// A file window to open: its title and the file types.
pub type Browse = (&'static str, (&'static str, &'static [&'static str]));

/// What every dialog can do. One type per dialog, holding what was chosen.
trait CommandForm {
	fn title(&self) -> &'static str;

	/// The command as a user would type it, or what is still to fill in.
	/// `known`: the names in use.
	fn command(&self, known: &[String]) -> Result<String, String>;

	/// The rows of the dialog.
	fn ui(&mut self, ui: &mut egui::Ui, vars: &Vars);

	/// The file window this dialog asked for, if any.
	fn take_browse(&mut self) -> Option<Browse> {
		None
	}

	/// The file chosen in the file window.
	fn set_file(&mut self, _path: String) {}
}

#[derive(Debug, Clone)]
pub enum VarDialog {
	Pick(Pick),
	Rename(Rename),
	Define(Define),
	Assign(Assign),
	Delete(Delete),
	ChangeType(ChangeType),
	Recode(Recode),
	Table1(Table1),
	Match(Match),
	CleanAge(CleanAge),
	CleanDate(CleanDate),
	If(If),
	Reshape(Reshape),
	MapAreas(MapAreas),
	MapPoints(MapPoints),
	Nearest(Nearest),
	Clusters(Clusters),
}

impl VarDialog {
	/// The empty dialog of a command that works on variables, or `None` when the
	/// command has no dialog of this kind.
	pub(super) fn for_command(label: &str) -> Option<Self> {
		Some(match label {
			"KEEP" => pick("KEEP"),
			"DROP" => pick("DROP"),
			"HIDE" => pick("HIDE"),
			"UNHIDE" => pick("UNHIDE"),
			"UNDEFINE" => pick("UNDEFINE"),
			"DESCRIBE" => Self::Pick(Pick {
				command: "DESCRIBE",
				all: true,
				..Default::default()
			}),
			"RENAME" => Self::Rename(Rename::default()),
			"DEFINE" => Self::Define(Define::default()),
			"ASSIGN" => Self::Assign(Assign::default()),
			"DELETE" => Self::Delete(Delete::default()),
			"UNDELETE" => Self::Delete(Delete {
				undelete: true,
				all: true,
				..Default::default()
			}),
			CHANGE_TYPE => Self::ChangeType(ChangeType::default()),
			"RECODE" => Self::Recode(Recode {
				rows: vec![Default::default(); 2],
				..Default::default()
			}),
			"TABLE1" => Self::Table1(Table1 { pvalue: true, ..Default::default() }),
			"MATCH" => Self::Match(Match::default()),
			"CLEANAGE" => Self::CleanAge(CleanAge::default()),
			"CLEANDATE" => Self::CleanDate(CleanDate::default()),
			"IF" => Self::If(If::default()),
			"RESHAPE" => Self::Reshape(Reshape {
				long: true,
				names: "Column".into(),
				values: "Value".into(),
				..Default::default()
			}),
			"MAP (areas)" => Self::MapAreas(MapAreas::default()),
			"MAP (points)" => Self::MapPoints(MapPoints::default()),
			"NEAREST" => Self::Nearest(Nearest {
				distance: "DistKm".into(),
				place: "NearestFacility".into(),
				..Default::default()
			}),
			"CLUSTERS" => Self::Clusters(Clusters {
				result: "ClusterID".into(),
				km: "1".into(),
				days: "14".into(),
				..Default::default()
			}),
			_ => return None,
		})
	}
	fn form(&self) -> &dyn CommandForm {
		match self {
			Self::Pick(form) => form,
			Self::Rename(form) => form,
			Self::Define(form) => form,
			Self::Assign(form) => form,
			Self::Delete(form) => form,
			Self::ChangeType(form) => form,
			Self::Recode(form) => form,
			Self::Table1(form) => form,
			Self::Match(form) => form,
			Self::CleanAge(form) => form,
			Self::CleanDate(form) => form,
			Self::If(form) => form,
			Self::Reshape(form) => form,
			Self::MapAreas(form) => form,
			Self::MapPoints(form) => form,
			Self::Nearest(form) => form,
			Self::Clusters(form) => form,
		}
	}

	fn form_mut(&mut self) -> &mut dyn CommandForm {
		match self {
			Self::Pick(form) => form,
			Self::Rename(form) => form,
			Self::Define(form) => form,
			Self::Assign(form) => form,
			Self::Delete(form) => form,
			Self::ChangeType(form) => form,
			Self::Recode(form) => form,
			Self::Table1(form) => form,
			Self::Match(form) => form,
			Self::CleanAge(form) => form,
			Self::CleanDate(form) => form,
			Self::If(form) => form,
			Self::Reshape(form) => form,
			Self::MapAreas(form) => form,
			Self::MapPoints(form) => form,
			Self::Nearest(form) => form,
			Self::Clusters(form) => form,
		}
	}

	pub(super) fn title(&self) -> &'static str {
		self.form().title()
	}

	pub(super) fn command(&self, known: &[String]) -> Result<String, String> {
		self.form().command(known)
	}

	pub(super) fn ui(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		self.form_mut().ui(ui, vars);
		if let Self::ChangeType(form) = self {
			if let Some(dialog) = form.next_dialog(vars) {
				*self = dialog;
			}
		}
	}

	pub fn take_browse(&mut self) -> Option<Browse> {
		self.form_mut().take_browse()
	}

	pub fn set_file(&mut self, path: String) {
		self.form_mut().set_file(path);
	}
}

fn pick(command: &'static str) -> VarDialog {
	VarDialog::Pick(Pick { command, ..Default::default() })
}

/// The menu label for the type-change dialog (added in Sieben).
pub const CHANGE_TYPE: &str = "Change type";

/// The dataset's variable names, kept with the dialog for its checks.
pub fn names_of(vars: &Vars) -> Vec<String> {
	vars.list.iter().map(|v| v.name.clone()).collect()
}

/// The text typed or chosen; empty: `what` still has to be done.
fn need(s: &str, what: &str) -> Result<String, String> {
	if s.trim().is_empty() {
		Err(tr(what).to_string())
	} else {
		Ok(s.trim().to_string())
	}
}

/// Variable names as a command lists them.
fn names_list(names: &[String]) -> String {
	names.iter().map(|n| q(n)).collect::<Vec<_>>().join(" ")
}

fn exists(known: &[String], name: &str) -> Result<(), String> {
	if is_new(known, name) {
		Ok(())
	} else {
		Err(tr("{name} already exists: choose another name").replace("{name}", name))
	}
}

fn is_new(known: &[String], name: &str) -> bool {
	!known.iter().any(|v| v.eq_ignore_ascii_case(name.trim()))
}

/// A grey line of help under the fields (only when there is one).
pub(super) fn hint(ui: &mut egui::Ui, text: &str) {
	if text.is_empty() {
		return;
	}
	ui.label("");
	// wrapped at a calm width, so a long hint never stretches the dialog
	ui.scope(|ui| {
		ui.set_max_width(360.0);
		ui.add(egui::Label::new(egui::RichText::new(tr(text)).small().weak()).wrap());
	});
	ui.end_row();
}
