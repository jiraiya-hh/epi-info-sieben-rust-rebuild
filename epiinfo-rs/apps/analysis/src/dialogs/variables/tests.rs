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
		..Default::default()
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
		cmd(VarDialog::Recode(Recode {
			source: "Age".into(),
			result: "AgeGroup".into(),
			rows: vec![["".into(), "14".into(), "Child".into()], ["15".into(), "".into(), "Adult".into()], Default::default()],
			other: String::new(),
			..Default::default()
		})),
		Ok("RECODE Age TO AgeGroup ORDER=ON\n  LOVALUE - 14 = \"Child\"\n  15 - HIVALUE = \"Adult\"\nEND".into())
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
			pvalue: true,
			..Default::default()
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
			VarDialog::ChangeType(form) => {
				form.source = "Onset Date".into();
				form.change_source(&vars());
				form.target = Some(change_type::Target::Number);
				form.result = "Day".into();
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
			VarDialog::If(If { condition, target, then, otherwise, .. }) => {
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

fn coded_vars() -> Vars {
	use epi_data::{Column, ColumnData::*, Dataset};
	let data = Dataset {
		columns: vec![
			Column::new("Code", Number(vec![Some(10.), Some(2.), Some(2.)])),
			Column::new("Word", Text(vec![Some("A".into()), Some("B".into()), None])),
			Column::new("Flag", YesNo(vec![Some(true), Some(false), None])),
		],
	};
	crate::vars_of(&data, &vec![true; data.rows()])
}

#[test]
fn recode_names_all_values_and_keeps_one_type() {
	let vars = coded_vars();
	let mut form = Recode::default();
	for (source, first, second, rules) in [
		("Code", "Two", "", "2 = \"Two\"\n  10 = \"10\""),
		("Word", "North", "North", "\"A\" = \"North\"\n  \"B\" = \"North\""),
		("Flag", "0", "1", "(-) = 0\n  (+) = 1"),
		("Code", "1", "", "2 = 1\n  10 = 10"),
		("Word", "A\"B", "", "\"A\" = \"A\"\"B\"\n  \"B\" = \"B\""),
	] {
		form.source = source.into();
		form.change_source(&vars);
		assert!(form.command(&[]).is_err());
		form.names[0].name = first.into();
		form.names[1].name = second.into();
		let cmd = form.command(&[]).unwrap();
		let order = if rules.contains("= \"") { " ORDER=ON" } else { "" };
		assert_eq!(cmd, format!("RECODE {source} TO {source}Name{order}\n  {rules}\nEND"));
		epi_analysis::program::parse(&cmd).unwrap();
	}
}

#[test]
fn table_counts_codes_until_unticked() {
	let vars = coded_vars();
	let mut form = Table1 { vars: vec!["Code".into(), "Word".into()], ..Default::default() };
	let ctx = egui::Context::default();
	let mut out = ctx.run_ui(Default::default(), |ui| {
		egui::Grid::new("table").show(ui, |ui| form.ui(ui, &vars));
	});
	out.textures_delta.clear();
	assert_eq!(form.command(&[]).unwrap(), "TABLE1 (Code) Word");
	form.grouped.insert("Code".into(), false);
	assert_eq!(form.command(&[]).unwrap(), "TABLE1 Code Word");
}

#[test]
fn recode_keeps_ranges_for_many_or_labelled_numbers() {
	use epi_data::{Column, ColumnData::Number, Dataset, ValueLabels};
	let scores = |most: i32| Dataset {
		columns: vec![Column::new(
			"Score",
			Number((1..=most).map(|i| Some(f64::from(i))).collect()),
		)],
	};
	let mut form = Recode { source: "Score".into(), ..Default::default() };
	form.change_source(&crate::vars_of(&scores(13), &[true; 13]));
	assert_eq!(form.result, "ScoreGroup");
	assert!(form.names.is_empty());
	let mut data = scores(12);
	form.change_source(&crate::vars_of(&data, &vec![true; data.rows()]));
	assert_eq!(form.result, "ScoreName");
	assert_eq!(form.names.len(), 12);
	data.columns[0].labels = Some(ValueLabels(vec![("1".into(), "One".into())]));
	form.change_source(&crate::vars_of(&data, &vec![true; data.rows()]));
	assert!(form.names.is_empty());
}

#[test]
fn groups_to_compare_with_come_from_the_selected_records() {
	use epi_data::{Column, ColumnData, Dataset};
	let values = ["Low", "Middle", "High"].map(|v| Some(v.to_string()));
	let mut column = Column::new("Level", ColumnData::Text(values.to_vec()));
	column.text_order = Some(vec!["Low".into(), "Middle".into(), "High".into()]);
	let data = Dataset { columns: vec![column] };
	let all = crate::vars_of(&data, &[true; 3]);
	assert_eq!(all.groups["Level"], ["Low", "Middle", "High"]);
	let some = crate::vars_of(&data, &[false, true, true]);
	assert_eq!(some.groups["Level"], ["Middle", "High"]);
}

#[test]
fn reshape_names_the_old_headings_and_their_values() {
	let vars = vars();
	let Some(VarDialog::Reshape(mut form)) = VarDialog::for_command("RESHAPE") else {
		panic!("missing Reshape window")
	};
	assert_eq!(tables::value_column(&form.vars, &vars), "Column for the values");
	form.vars.push("Age".into());
	assert_eq!(tables::value_column(&form.vars, &vars), "Column for the numbers");
	form.vars.push("ILL".into());
	assert_eq!(tables::value_column(&form.vars, &vars), "Column for the values");
	form.vars = vec!["Day1".into(), "Day2".into()];
	form.id = "Site".into();
	assert_eq!(form.command(&[]).unwrap(), "RESHAPE LONG Day1 Day2 TO Column Value ID=Site");
}

#[test]
fn if_writes_yes_no_only_for_a_new_or_yes_no_variable() {
	use epi_analysis::program::{parse, Session};
	use epi_data::{Column, ColumnData::*, Dataset};
	let data = Dataset {
		columns: vec![
			Column::new("Age", Number(vec![Some(18.), Some(12.)])),
			Column::new("Flag", YesNo(vec![None, None])),
			Column::new("Word", Text(vec![None, None])),
		],
	};
	let vars = crate::vars_of(&data, &[true, true]);
	for (name, other) in [("Adult", "No"), ("Older", ""), ("Flag", "No"), ("Word", "No")] {
		let mut form = If {
			target: name.into(),
			condition: "Age >= 15".into(),
			then: "yES".into(),
			otherwise: other.into(),
			..Default::default()
		};
		let ctx = egui::Context::default();
		let mut out = ctx.run_ui(Default::default(), |ui| {
			egui::Grid::new("if").show(ui, |ui| form.ui(ui, &vars));
		});
		out.textures_delta.clear();
		let command = form.command(&names_of(&vars)).unwrap();
		if matches!(name, "Adult" | "Older") {
			assert!(command.starts_with(&format!("DEFINE {name} YN\n")));
		}
		let mut session = Session::default();
		session.data = Some(data.clone());
		session.run(&parse(&command).unwrap()).unwrap();
		let result = session.data.unwrap();
		let expected = match name {
			"Word" => Text(vec![Some("yES".into()), Some("No".into())]),
			"Older" => YesNo(vec![Some(true), None]),
			_ => YesNo(vec![Some(true), Some(false)]),
		};
		assert_eq!(result.column(name).unwrap().data, expected, "{command}");
	}
}
