//! "Clean text": the different words of a column with their records. The
//! person types a correction beside a word, and it writes CLEANTEXT.

use super::{combo, egui, q, tr};
use epi_analysis::program::{
	tidy::{in_use, tidy, words, Word},
	Session,
};
use epi_data::{ColumnData, Dataset};

/// More rows than this are not shown at once.
const SHOWN: usize = 300;

#[derive(Debug, Clone, Default)]
pub struct CleanText {
	source: String,
	result: String,
	proposed: String,
	columns: Vec<String>,
	taken: Vec<String>,
	/// The column `rows` is about.
	asked: String,
	rows: Vec<Row>,
	/// Records whose capitals or spaces will change without a correction.
	united: usize,
	find: String,
}

#[derive(Debug, Clone)]
struct Row {
	word: Word,
	new: String,
}

impl CleanText {
	pub(super) fn command(&self) -> Result<String, String> {
		if self.source.is_empty() {
			return Err(tr("Choose the text to clean").into());
		}
		let result = self.result.trim();
		if result.is_empty() {
			return Err(tr("Type a name for the new variable").into());
		}
		if self.taken.iter().any(|name| name.eq_ignore_ascii_case(result)) {
			return Err(tr("{name} already exists: choose another name")
				.replace("{name}", result));
		}
		let mut command = format!("CLEANTEXT {} TO {}", q(&self.source), q(result));
		let fixes = self.rows.iter().filter(|row| !row.new.trim().is_empty());
		let mut any = false;
		for row in fixes {
			let new = row.new.trim();
			if new.contains('"') || row.word.text.contains('"') {
				return Err(tr("a value cannot hold the sign \" here").into());
			}
			let new = if new == "." { "(.)".into() } else { format!("\"{new}\"") };
			command += &format!("\n  \"{}\" = {new}", row.word.text);
			any = true;
		}
		if any {
			command += "\nEND";
		}
		Ok(command)
	}

	fn look(&mut self, data: &Dataset, now: &[bool]) {
		if self.columns.is_empty() {
			let text = data
				.columns
				.iter()
				.filter(|c| matches!(c.data, ColumnData::Text(_)));
			self.columns = text.map(|c| c.name.clone()).collect();
			self.taken = data.names().iter().map(|n| n.to_string()).collect();
		}
		if self.asked == self.source {
			return;
		}
		self.asked = self.source.clone();
		self.find.clear();
		if let Some(ColumnData::Text(values)) = data.column(&self.source).map(|c| &c.data) {
			let values = in_use(values, now);
			let tidied = tidy(&values, &[], &vec![true; values.len()]);
			self.united = tidied.changed.iter().map(|(_, _, n)| n).sum();
			let mut found = words(&tidied.values);
			// likely misspellings first: these are the ones to look at
			found.sort_by_key(|w| w.like.is_none());
			self.rows = found
				.into_iter()
				.map(|word| Row { word, new: String::new() })
				.collect();
		}
	}

	pub fn ui(&mut self, ui: &mut egui::Ui, session: Option<&Session>) {
		let Some((session, data)) = session.and_then(|s| Some((s, s.data.as_ref()?)))
		else {
			ui.label(tr("Run the program first, so the records can be shown."));
			return;
		};
		self.look(data, &session.selection());
		ui.set_min_width(480.0);
		egui::Grid::new("clean-text").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
			ui.label(tr("Text as written"));
			combo(ui, "clean-text-source", &mut self.source, &self.columns, false);
			ui.end_row();
			super::propose(&mut self.result, &mut self.proposed, &self.source, "Clean");
			ui.label(tr("New variable"));
			ui.text_edit_singleline(&mut self.result);
			ui.end_row();
		});
		if !self.rows.is_empty() {
			self.word_list(ui);
		}
	}

	fn word_list(&mut self, ui: &mut egui::Ui) {
		ui.add_space(8.0);
		if self.united > 0 {
			ui.weak(tr("{n} records differ only in capitals or spaces: they are fixed for you.")
				.replace("{n}", &self.united.to_string()));
		}
		ui.weak(tr("Type a correction only where a word is wrong. A dot means missing."));
		if self.rows.len() > 12 {
			ui.horizontal(|ui| {
				ui.label(tr("Find"));
				ui.text_edit_singleline(&mut self.find);
			});
		}
		ui.add_space(4.0);
		let find = self.find.trim().to_lowercase();
		let mut shown: Vec<&mut Row> = self
			.rows
			.iter_mut()
			.filter(|row| row.word.text.to_lowercase().contains(&find))
			.collect();
		let more = shown.len().saturating_sub(SHOWN);
		egui::ScrollArea::vertical()
			.id_salt("clean-words")
			.max_height(280.0)
			.auto_shrink([false, true])
			.show(ui, |ui| {
				egui::Grid::new("clean-word-grid")
					.num_columns(4)
					.spacing([12.0, 6.0])
					.show(ui, |ui| {
						ui.strong(tr("Written"));
						ui.strong(tr("Records"));
						ui.strong(tr("Correct to"));
						ui.end_row();
						for row in shown.iter_mut().take(SHOWN) {
							word_row(ui, row);
						}
					});
			});
		if more > 0 {
			ui.weak(tr("{n} more words: use Find").replace("{n}", &more.to_string()));
		}
	}
}

fn word_row(ui: &mut egui::Ui, row: &mut Row) {
	// a grid gives new cells little room, so the widths are set here
	ui.add(egui::Label::new(&row.word.text).extend());
	ui.label(row.word.records.to_string());
	let edit = egui::TextEdit::singleline(&mut row.new)
		.id_salt(&row.word.text)
		.hint_text(tr("(unchanged)"));
	ui.add_sized([150.0, ui.spacing().interact_size.y], edit);
	if let Some(like) = &row.word.like {
		if ui.button(format!("{like}?"))
			.on_hover_text(tr("Looks almost the same. Click to use it."))
			.clicked()
		{
			row.new.clone_from(like);
		}
	}
	ui.end_row();
}

#[cfg(test)]
mod tests {
	use super::*;
	use epi_analysis::program::parse;

	fn session() -> (tempfile::TempDir, Session) {
		let dir = tempfile::tempdir().unwrap();
		std::fs::write(
			dir.path().join("a.csv"),
			"ID,Home village\n1,Riverside\n2,Riverside\n3,riverside\n4,Riversde\n5,??\n6,Hill\n",
		)
		.unwrap();
		let mut s = Session::new(dir.path());
		s.run(&parse("READ {a.csv}").unwrap()).unwrap();
		(dir, s)
	}

	fn draw(d: &mut CleanText, s: Option<&Session>) {
		let ctx = egui::Context::default();
		for _ in 0..2 {
			let mut out = ctx.run_ui(Default::default(), |ui| d.ui(ui, s));
			out.textures_delta.clear();
		}
	}

	#[test]
	fn it_lists_the_words_and_writes_the_corrections() {
		let (_dir, mut s) = session();
		let mut d = CleanText::default();
		draw(&mut d, None);
		draw(&mut d, Some(&s));
		assert_eq!(d.columns, ["Home village"], "only text");
		assert!(d.command().is_err());
		d.source = "Home village".into();
		draw(&mut d, Some(&s));
		assert_eq!(d.united, 1);
		assert_eq!(d.rows[0].word.text, "Riversde", "the likely mistake is first");
		assert_eq!(d.rows[0].word.like.as_deref(), Some("Riverside"));
		assert_eq!(d.command().unwrap(), "CLEANTEXT [Home village] TO [Home villageClean]");
		d.result = "Village".into();
		d.rows[0].new = "Riverside".into();
		d.rows.iter_mut().find(|r| r.word.text == "??").unwrap().new = " . ".into();
		draw(&mut d, Some(&s));
		let command = d.command().unwrap();
		assert_eq!(
			command,
			"CLEANTEXT [Home village] TO Village\n  \"Riversde\" = \"Riverside\"\n  \"??\" = (.)\nEND"
		);
		s.run(&parse(&command).unwrap()).unwrap();
		let village = s.data.as_ref().unwrap().column("Village").unwrap();
		let values: Vec<_> = (0..6).map(|i| village.data.display(i)).collect();
		assert_eq!(values.iter().flatten().filter(|v| *v == "Riverside").count(), 4);
		assert_eq!(values[4], None);
		d.result = "id".into();
		assert!(d.command().unwrap_err().contains("already exists"));
	}
}
