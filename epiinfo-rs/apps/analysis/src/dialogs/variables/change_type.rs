//! Preview the selected records and write ordinary Analysis commands.

use super::*;
use crate::dialogs::MOST_NUMBERS;
use epi_data::{Column, ColumnData};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default)]
pub(crate) struct Preview {
	read: usize,
	total: usize,
	unread: Vec<(String, usize)>,
	more: usize,
	labelled: bool,
	values: Vec<String>,
}

impl Preview {
	pub(crate) fn new(column: &Column, rows: &[usize]) -> Option<Self> {
		match &column.data {
			ColumnData::Text(words) => Some(Self::text(words, rows)),
			ColumnData::Number(numbers) => {
				let mut unique = Vec::new();
				for n in rows.iter().filter_map(|&i| numbers[i]) {
					if !unique.contains(&n) {
						unique.push(n);
					}
					if unique.len() > MOST_NUMBERS {
						break;
					}
				}
				unique.sort_by(f64::total_cmp);
				Some(Self {
					values: unique.iter().map(ToString::to_string).collect(),
					labelled: column.labels.is_some(),
					..Default::default()
				})
			}
			_ => None,
		}
	}

	fn text(words: &[Option<String>], rows: &[usize]) -> Self {
		let mut preview = Self::default();
		let mut bad = BTreeMap::new();
		let mut distinct = BTreeMap::new();
		for word in rows.iter().filter_map(|&i| words[i].as_deref()) {
			preview.total += 1;
			if epi_analysis::program::text_to_number(word).is_some() {
				preview.read += 1;
			} else {
				*bad.entry(word).or_insert(0) += 1;
			}
			// RECODE compares text without regard to case.
			if distinct.len() <= MOST_NUMBERS {
				distinct.entry(word.to_lowercase()).or_insert(word);
			}
		}
		preview.values = distinct.into_values().map(str::to_owned).collect();
		preview.more = bad.len().saturating_sub(5);
		preview.unread = bad.into_iter().take(5).map(|(s, n)| (s.to_owned(), n)).collect();
		preview
	}

	fn numbers(&self, ui: &mut egui::Ui) {
		ui.label(tr("{read} of {total} values can be read.")
			.replace("{read}", &self.read.to_string())
			.replace("{total}", &self.total.to_string()));
		if self.unread.is_empty() {
			return;
		}
		let mut examples = Vec::new();
		for (word, count) in &self.unread {
			let label = shown(word);
			examples.push(if *count == 1 {
				label
			} else {
				format!("{label} ({count})")
			});
		}
		let mut list = examples.join(" · ");
		if self.more > 0 {
			list.push(' ');
			list += &tr("and {n} more").replace("{n}", &self.more.to_string());
		}
		ui.label(tr("Cannot be read: {values}").replace("{values}", &list));
		ui.label(tr("They become missing in the new variable."));
	}
}

fn shown(word: &str) -> String {
	if !word.is_empty() && word.trim() == word {
		word.to_owned()
	} else {
		format!("“{word}”")
	}
}

/// Cut a long value by letters: a grid cell gives egui's own truncate() no
/// width, and then every value is only "...".
fn short(word: &str) -> String {
	const MOST_LETTERS: usize = 24;
	let mut text = shown(word);
	if let Some((end, _)) = text.char_indices().nth(MOST_LETTERS) {
		text.truncate(end);
		text.push('…');
	}
	text
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Target {
	Number,
	Text,
	YesNo,
	Date,
	Groups,
}

use Target::*;

impl Target {
	fn choices(kind: &str) -> &'static [Self] {
		match kind {
			"text" => &[Number, YesNo, Date, Groups],
			"number" => &[Text, YesNo, Date, Groups],
			"yes/no" => &[Number, Text, Groups],
			"date-time" => &[Text, Date],
			_ => &[Text],
		}
	}

	fn label(self) -> &'static str {
		match self {
			Number => "Number",
			Text => "Text",
			YesNo => "Yes/No",
			Date => "Date",
			Groups => "Groups",
		}
	}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answer {
	Yes,
	No,
	Missing,
}

#[derive(Debug, Clone, Default)]
pub struct ChangeType {
	pub(super) source: String,
	pub(super) result: String,
	replace: bool,
	pub(super) target: Option<Target>,
	kind: &'static str,
	proposed: String,
	partial: bool,
	choices: Vec<(String, Option<Answer>)>,
}

const FEW: &str = "Yes/No needs a variable with few values. Use Recode.";
const ALL: &str = "Select all records before replacing a variable.";

impl ChangeType {
	pub(super) fn change_source(&mut self, vars: &Vars) {
		self.kind = vars.list.iter().find(|v| v.name == self.source).map_or("", |v| v.kind);
		self.partial = vars.partial;
		self.replace = false;
		self.target = None;
		self.choices.clear();
		let Some(preview) = vars.previews.get(&self.source) else { return };
		for word in &preview.values {
			let answer = match word.trim() {
				"1" => Some(true),
				"0" => Some(false),
				s => epi_data::csv_reader::yes_no(s),
			};
			let choice = answer.map(|yes| if yes { Answer::Yes } else { Answer::No });
			self.choices.push((word.clone(), choice));
		}
	}

	pub(super) fn next_dialog(&self, vars: &Vars) -> Option<VarDialog> {
		match self.target? {
			Date => {
				let mut form = CleanDate::default();
				form.source.clone_from(&self.source);
				Some(VarDialog::CleanDate(form))
			}
			Groups => {
				let mut form = Recode::default();
				form.source.clone_from(&self.source);
				form.change_source(vars);
				Some(VarDialog::Recode(form))
			}
			_ => None,
		}
	}

	fn recode(&self, src: &str, new: &str) -> Result<String, String> {
		if self.choices.len() > MOST_NUMBERS {
			return Err(tr(FEW).into());
		}
		if self.choices.is_empty() {
			return Err(tr("No values to convert.").into());
		}
		let mut command = format!("DEFINE {new} YN\nRECODE {src} TO {new}");
		for (value, answer) in &self.choices {
			if value.contains(['\n', '\r'])
				|| (self.kind == "number"
					&& matches!(value.as_str(), "NaN" | "inf" | "-inf"))
			{
				return Err(tr("RECODE cannot write this value.").into());
			}
			let literal = if self.kind == "text" {
				edit::quote_value(value)
			} else {
				value.clone()
			};
			let code = match answer {
				Some(Answer::Missing) => "(.)",
				Some(Answer::Yes) => "(+)",
				Some(Answer::No) => "(-)",
				None => {
					return Err(tr("Choose Yes, No or Missing for each value.")
						.into())
				}
			};
			command.push_str(&format!("\n  {literal} = {code}"));
		}
		Ok(command + "\nEND")
	}

	fn answers(&mut self, ui: &mut egui::Ui) {
		if self.choices.len() > MOST_NUMBERS {
			ui.label(tr(FEW));
		} else if self.choices.len() <= 8 {
			self.rows(ui);
		} else {
			let scroll = egui::ScrollArea::vertical().id_salt("yes-no-values");
			scroll.min_scrolled_height(260.0).max_height(260.0).show(ui, |ui| {
				ui.vertical(|ui| self.rows(ui));
			});
		}
	}

	fn rows(&mut self, ui: &mut egui::Ui) {
		egui::Grid::new("yes-no").min_col_width(0.0).show(ui, |ui| {
			for (word, answer) in &mut self.choices {
				ui.label(short(word)).on_hover_text(word.as_str());
				ui.radio_value(answer, Some(Answer::Yes), tr("Yes"));
				ui.radio_value(answer, Some(Answer::No), tr("No"));
				ui.radio_value(answer, Some(Answer::Missing), tr("Missing"));
				ui.end_row();
			}
		});
	}
}

impl CommandForm for ChangeType {
	fn title(&self) -> &'static str {
		CHANGE_TYPE
	}

	fn command(&self, known: &[String]) -> Result<String, String> {
		let source = need(&self.source, "Choose the variable to change")?;
		let target = self.target.ok_or_else(|| tr("Choose a new type.").to_owned())?;
		if self.replace && self.partial {
			return Err(tr(ALL).into());
		}
		let name = if self.replace {
			if source.contains('*') {
				return Err(
					tr("Use a new name when the variable contains *.").into()
				);
			}
			format!("{source}_new")
		} else {
			need(&self.result, "Type a name for the new variable")?
		};
		exists(known, &name)?;
		let (src, new) = (q(&source), q(&name));
		let mut command = match target {
			Number => {
				let expr = if self.kind == "text" {
					format!("TXTTONUM({src})")
				} else {
					src.clone()
				};
				format!("DEFINE {new} NUMERIC\nASSIGN {new} = {expr}")
			}
			Text => format!("DEFINE {new} TEXTINPUT\nASSIGN {new} = {src}"),
			YesNo => self.recode(&src, &new)?,
			Date | Groups => return Err(tr("Choose a new type.").into()),
		};
		if self.replace {
			command.push_str(&format!("\nDROP {src}\nRENAME {new} TO {src}"));
		}
		Ok(command)
	}

	fn ui(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		ui.label(tr("Variable"));
		let old = self.source.clone();
		variable_combo(ui, "change-source", &mut self.source, &vars.names(any), false);
		ui.end_row();
		if self.source != old {
			self.change_source(vars);
		}
		if self.kind.is_empty() {
			return;
		}
		ui.label(tr("Now:"));
		ui.label(tr(if self.kind == "date-time" { "date and time" } else { self.kind }));
		ui.end_row();
		ui.label(tr("Change to:"));
		ui.horizontal(|ui| {
			for &target in Target::choices(self.kind) {
				ui.radio_value(&mut self.target, Some(target), tr(target.label()));
			}
		});
		ui.end_row();
		let Some(target) = self.target else { return };
		if matches!(target, Date | Groups) {
			return;
		}
		ui.label("");
		ui.vertical(|ui| {
			ui.set_width(360.0);
			self.preview(ui, target, vars.previews.get(&self.source));
		});
		ui.end_row();
		self.destination(ui, target);
	}
}

impl ChangeType {
	fn destination(&mut self, ui: &mut egui::Ui, target: Target) {
		let ending = if target == YesNo { "YesNo" } else { target.label() };
		propose(&mut self.result, &mut self.proposed, &self.source, ending);
		ui.label(tr("New variable name"));
		ui.add_enabled(!self.replace, egui::TextEdit::singleline(&mut self.result));
		ui.end_row();
		ui.label("");
		ui.add_enabled(
			!self.partial,
			egui::Checkbox::new(
				&mut self.replace,
				tr("Replace the old variable (same name)"),
			),
		);
		ui.end_row();
		if self.partial {
			hint(ui, ALL);
		}
	}

	fn preview(&mut self, ui: &mut egui::Ui, target: Target, preview: Option<&Preview>) {
		match target {
			Number if self.kind == "text" => {
				if let Some(p) = preview {
					p.numbers(ui);
				}
			}
			Number => {
				ui.label(tr("Yes = 1, No = 0. Missing stays missing."));
			}
			Text if preview.is_some_and(|p| p.labelled) => {
				ui.label(tr("The text will contain the number, not its label."));
			}
			Text => {
				ui.label(tr("Every value is kept as it is shown."));
			}
			YesNo => self.answers(ui),
			Date | Groups => {}
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use epi_analysis::program::{parse, Session};
	use epi_data::Dataset;

	fn words(values: &[&str]) -> ColumnData {
		ColumnData::Text(values.iter().map(|v| Some((*v).to_owned())).collect())
	}

	fn setup(data: ColumnData, target: Target) -> (Dataset, ChangeType) {
		let data = Dataset { columns: vec![Column::new("Old value", data)] };
		let vars = crate::vars_of(&data, &vec![true; data.rows()]);
		let mut form = ChangeType {
			source: "Old value".into(),
			result: "New value".into(),
			..Default::default()
		};
		form.change_source(&vars);
		form.target = Some(target);
		(data, form)
	}

	fn run(data: Dataset, form: &ChangeType) -> ColumnData {
		let cmd = form.command(std::slice::from_ref(&form.source)).unwrap();
		let mut session = Session::default();
		session.data = Some(data);
		session.run(&parse(&cmd).unwrap()).unwrap();
		let result = session.data.unwrap();
		assert_eq!(result.columns.len(), if form.replace { 1 } else { 2 });
		let name = if form.replace { &form.source } else { &form.result };
		result.column(name).unwrap().data.clone()
	}

	#[test]
	fn text_numbers_and_replacement() {
		let values = ColumnData::Text(vec![
			Some("1,200".into()),
			Some(" 7 ".into()),
			Some("n/a".into()),
			Some(String::new()),
			None,
			Some("NaN".into()),
			Some("inf".into()),
		]);
		let (data, mut form) = setup(values, Number);
		let expected =
			ColumnData::Number(vec![None, Some(7.), None, None, None, None, None]);
		assert_eq!(run(data.clone(), &form), expected);
		form.replace = true;
		assert!(form.command(&["Old value_new".into()]).is_err());
		assert_eq!(run(data, &form), expected);
	}

	#[test]
	fn failed_define_leaves_the_source_in_place() {
		let (mut data, mut form) = setup(words(&["7"]), Number);
		form.replace = true;
		let cmd = form.command(&[]).unwrap();
		// The name was still free when the program was written.
		data.columns.push(Column::new("Old value_new", words(&["taken"])));
		let mut session = Session::default();
		session.data = Some(data);
		assert!(session.run(&parse(&cmd).unwrap()).is_err());
		let after = session.data.unwrap();
		assert_eq!(after.column("Old value").unwrap().data, words(&["7"]));
		assert_eq!(after.column("Old value_new").unwrap().data, words(&["taken"]));
	}

	#[test]
	fn preview_counts_only_selected_values_and_limits_examples() {
		let (data, mut form) =
			setup(words(&["7", "8", "1,200", "a", "b", "c", "d", "e", "a"]), Number);
		let vars = crate::vars_of(
			&data,
			&[true, false, true, true, true, true, true, true, true],
		);
		let p = &vars.previews["Old value"];
		assert_eq!((p.read, p.total, p.more), (1, 8, 1));
		assert_eq!(p.unread.len(), 5);
		assert_eq!(p.unread[1], ("a".into(), 2));
		form.change_source(&vars);
		form.target = Some(Number);
		form.replace = true;
		assert!(form.command(&[]).is_err());
	}

	#[test]
	fn yes_no_defaults_and_choices() {
		let expected = ColumnData::YesNo(vec![Some(true), Some(false)]);
		for input in [
			ColumnData::Number(vec![Some(1.), Some(0.)]),
			words(&["Y", "N"]),
			words(&["1", "0"]),
		] {
			let (data, form) = setup(input, YesNo);
			assert_eq!(run(data, &form), expected);
		}
		let (data, mut form) = setup(words(&["Oui", "Non", "?", "OUI"]), YesNo);
		assert!(form.command(&[]).is_err());
		for (word, choice) in &mut form.choices {
			*choice = Some(match word.as_str() {
				"Oui" => Answer::Yes,
				"Non" => Answer::No,
				_ => Answer::Missing,
			});
		}
		assert_eq!(
			run(data, &form),
			ColumnData::YesNo(vec![Some(true), Some(false), None, Some(true)])
		);
	}

	#[test]
	fn long_values_are_cut_and_short_ones_are_not() {
		assert_eq!(short("Oui"), "Oui");
		assert_eq!(short(&"é".repeat(30)), format!("{}…", "é".repeat(24)));
	}

	#[test]
	fn too_many_values_need_recode() {
		let input = ColumnData::Number((0..13).map(|n| Some(f64::from(n))).collect());
		let (_, form) = setup(input, YesNo);
		assert_eq!(form.command(&[]).unwrap_err(), tr(FEW));
	}

	#[test]
	fn yes_no_and_numbers_use_the_stored_value() {
		let flags = ColumnData::YesNo(vec![Some(true), Some(false), None]);
		let (data, form) = setup(flags.clone(), Number);
		assert_eq!(run(data, &form), ColumnData::Number(vec![Some(1.), Some(0.), None]));
		let (data, form) = setup(flags, Text);
		assert_eq!(
			run(data, &form),
			ColumnData::Text(vec![Some("Yes".into()), Some("No".into()), None])
		);
		let (mut data, form) =
			setup(ColumnData::Number(vec![Some(12.), Some(12.5), Some(-3.)]), Text);
		data.columns[0].labels =
			Some(epi_data::ValueLabels(vec![("12".into(), "Twelve".into())]));
		assert_eq!(run(data, &form), words(&["12", "12.5", "-3"]));
	}

	#[test]
	fn dates_as_text_and_shortcuts() {
		let date = epi_data::Date::from_ymd(2024, 3, 25).unwrap();
		let (data, form) = setup(ColumnData::Date(vec![Some(date)]), Text);
		assert_eq!(run(data, &form), words(&[&date.to_string()]));
		let time = epi_data::DateTime::new(date, 11, 22, 33).unwrap();
		let (data, form) = setup(ColumnData::DateTime(vec![Some(time)]), Text);
		assert_eq!(run(data, &form), words(&[&time.to_string()]));
		let (data, mut form) = setup(words(&["25/03/2024"]), Date);
		let vars = crate::vars_of(&data, &[true]);
		let Some(VarDialog::CleanDate(mut clean)) = form.next_dialog(&vars) else {
			panic!()
		};
		assert_eq!(clean.source, form.source);
		clean.result = "Day".into();
		let mut session = Session::default();
		session.data = Some(data);
		session.run(&parse(&clean.command(&[]).unwrap()).unwrap()).unwrap();
		form.target = Some(Groups);
		let Some(VarDialog::Recode(mut recode)) = form.next_dialog(&vars) else { panic!() };
		assert_eq!(recode.source, form.source);
		assert_eq!(recode.names.len(), 1);
		recode.names[0].name = "Spring".into();
		session.run(&parse(&recode.command(&[]).unwrap()).unwrap()).unwrap();
		let result = session.data.unwrap();
		assert_eq!(result.column("Day").unwrap().data, ColumnData::Date(vec![Some(date)]));
		assert_eq!(result.column(&recode.result).unwrap().data, words(&["Spring"]));
	}
}
