use super::*;
use crate::dialogs::{Variable, Vars};

const LABELS: [&str; 19] = [
	"KEEP",
	"DESCRIBE",
	"DEFINE",
	"ASSIGN",
	"DELETE",
	"UNDELETE",
	CHANGE_TYPE,
	"RECODE",
	"TABLE1",
	"MATCH",
	"RENAME",
	"CLEANAGE",
	"CLEANDATE",
	"IF",
	"RESHAPE",
	"MAP (areas)",
	"MAP (points)",
	"NEAREST",
	"CLUSTERS",
];

fn vars() -> Vars {
	let v = |name: &str, kind| Variable { name: name.into(), kind, prompt: None };
	Vars {
		list: vec![v("Age", "number"), v("Onset Date", "text"), v("ILL", "yes/no")],
		values: vec![("Onset Date".into(), vec!["18-Dec-17".into(), "-".into()])],
	}
}

#[test]
fn dialogs_write_the_commands_users_type() {
	let vs = names_of(&vars());
	let cmd = |d: VarDialog| d.command(&vs);
	assert_eq!(
		cmd(VarDialog::Pick(Pick {
			command: "KEEP",
			all: false,
			vars: vec!["Age".into(), "Onset Date".into()],
			by: String::new()
		})),
		Ok("KEEP Age [Onset Date]".into())
	);
	assert_eq!(
		cmd(VarDialog::Pick(Pick {
			command: "DESCRIBE",
			all: true,
			vars: vec![],
			by: "ILL".into()
		})),
		Ok("DESCRIBE * BY ILL".into())
	);
	assert_eq!(
		cmd(VarDialog::Define(Define { name: "AgeGroup".into(), kind: 1 })),
		Ok("DEFINE AgeGroup TEXTINPUT".into())
	);
	assert!(cmd(VarDialog::Define(Define { name: "age".into(), kind: 0 })).is_err());
	assert_eq!(
		cmd(VarDialog::Assign(Assign {
			target: "Months".into(),
			kind: 0,
			expression: "Age * 12".into(),
			round: Some(1),
		})),
		Ok("DEFINE Months NUMERIC\nASSIGN Months = ROUND(Age * 12, 1)".into())
	);
	assert_eq!(
		cmd(VarDialog::Assign(Assign {
			target: "Age".into(),
			kind: 0,
			expression: "Age + 1".into(),
			round: None,
		})),
		Ok("ASSIGN Age = Age + 1".into())
	);
	assert_eq!(
		cmd(VarDialog::ChangeType(ChangeType {
			source: "Weight kg".into(),
			result: String::new(),
			replace: true
		})),
		Ok("DEFINE [Weight kg_new] NUMERIC\nASSIGN [Weight kg_new] = TXTTONUM([Weight kg])\nDROP [Weight kg]\nRENAME [Weight kg_new] TO [Weight kg]".into())
	);
	assert_eq!(
		cmd(VarDialog::Recode(Recode {
			source: "Age".into(),
			result: "AgeGroup".into(),
			rows: vec![["".into(), "14".into(), "Child".into()], ["15".into(), "".into(), "Adult".into()], Default::default()],
			other: String::new(),
		})),
		Ok("RECODE Age TO AgeGroup\n  LOVALUE - 14 = \"Child\"\n  15 - HIVALUE = \"Adult\"\nEND".into())
	);
	assert_eq!(
		cmd(VarDialog::Delete(Delete {
			undelete: false,
			all: false,
			condition: "Age < 0".into()
		})),
		Ok("DELETE Age < 0".into())
	);
	assert_eq!(
		cmd(VarDialog::Delete(Delete {
			undelete: true,
			all: true,
			condition: String::new()
		})),
		Ok("UNDELETE *".into())
	);
	assert_eq!(
		cmd(VarDialog::Table1(Table1 {
			vars: vec!["Age".into()],
			by: "ILL".into(),
			median: true,
			pvalue: true
		})),
		Ok("TABLE1 Age BY ILL STATISTIC=MEDIAN PVALUE".into())
	);
	assert_eq!(
		cmd(VarDialog::Match(Match {
			exposure: "Age".into(),
			outcome: "ILL".into(),
			set: "Pair".into()
		})),
		Ok("MATCH Age ILL MATCHVAR = Pair".into())
	);
}

#[test]
fn generated_commands_parse() {
	let vs = names_of(&vars());
	for label in LABELS {
		let mut d = VarDialog::for_command(label).unwrap();
		match &mut d {
			VarDialog::Pick(Pick { vars, .. })
			| VarDialog::Table1(Table1 { vars, .. }) => vars.push("Age".into()),
			VarDialog::Rename(Rename { from, to }) => {
				(*from, *to) = ("Age".into(), "Years".into())
			}
			VarDialog::Define(Define { name, .. }) => *name = "X".into(),
			VarDialog::Assign(Assign { target, expression, .. }) => {
				(*target, *expression) = ("X".into(), "Age * 2".into())
			}
			VarDialog::Delete(Delete { condition, .. }) => {
				*condition = "Age < 0".into()
			}
			VarDialog::ChangeType(ChangeType { source, .. }) => {
				*source = "Onset Date".into()
			}
			VarDialog::Recode(Recode { source, result, rows, .. }) => {
				(*source, *result) = ("Age".into(), "G".into());
				rows[0] = ["0".into(), "14".into(), "Child".into()];
			}
			VarDialog::Match(Match { exposure, outcome, set }) => {
				(*exposure, *outcome, *set) =
					("Age".into(), "ILL".into(), "Pair".into())
			}
			VarDialog::CleanAge(CleanAge { source, result, .. }) => {
				(*source, *result) = ("Onset Date".into(), "AgeYears".into())
			}
			VarDialog::CleanDate(CleanDate {
				source,
				result,
				before,
				swap,
				short_years,
				at_most,
				..
			}) => {
				(*source, *result) = ("Onset Date".into(), "OnsetClean".into());
				(*before, *swap) = ("Visit Date".into(), true);
				(*short_years, *at_most) = (true, true);
			}
			VarDialog::If(If { condition, target, then, otherwise }) => {
				(*condition, *target, *then, *otherwise) = (
					"Age >= 15".into(),
					"Adult".into(),
					"Yes".into(),
					"No".into(),
				)
			}
			VarDialog::Reshape(Reshape { vars, id, .. }) => {
				*vars = vec!["Age".into(), "ILL".into()];
				*id = "Age".into();
			}
			VarDialog::MapAreas(MapAreas { area, file, key, .. }) => {
				(*area, *file, *key) = ("ILL".into(), "d.kml".into(), "Name".into())
			}
			VarDialog::MapPoints(MapPoints { lat, lon, .. }) => {
				(*lat, *lon) = ("Age".into(), "Age".into())
			}
			VarDialog::Nearest(Nearest { lat, lon, file, .. }) => {
				(*lat, *lon, *file) = ("Age".into(), "Age".into(), "f.csv".into())
			}
			VarDialog::Clusters(Clusters { lat, lon, date, .. }) => {
				(*lat, *lon, *date) =
					("Age".into(), "Age".into(), "Onset Date".into())
			}
		}
		let c = d.command(&vs).unwrap_or_else(|e| panic!("{label}: {e}"));
		epi_analysis::program::parser::parse(&c)
			.unwrap_or_else(|e| panic!("{label}: {c}\n{e:?}"));
	}
}

/// Every dialog draws, and says what it is.
#[test]
fn every_dialog_draws() {
	let ctx = egui::Context::default();
	for label in LABELS {
		let mut d = VarDialog::for_command(label).unwrap();
		assert!(!d.title().is_empty(), "{label}");
		let mut out = ctx.run_ui(Default::default(), |ui| {
			egui::Grid::new(label).show(ui, |ui| d.ui(ui, &vars()));
		});
		out.textures_delta.clear();
		assert!(!out.shapes.is_empty(), "{label}");
	}
}
