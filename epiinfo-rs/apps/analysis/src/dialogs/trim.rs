//! "Trim and capitals": extra spaces and one way of writing capitals, for
//! several text variables at once. It writes one ASSIGN line for each.

use super::{egui, q, tr};
use epi_analysis::program::{
	tidy::{proper_case, squish},
	Session,
};
use epi_data::{ColumnData, Dataset};

pub const LABEL: &str = "Trim and capitals";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Capitals {
	#[default]
	Keep,
	All,
	None,
	EachWord,
}

impl Capitals {
	const CHOICES: [(Capitals, &'static str); 4] = [
		(Capitals::Keep, "Leave capitals as they are"),
		(Capitals::All, "NORTH HILL"),
		(Capitals::None, "north hill"),
		(Capitals::EachWord, "North Hill"),
	];

	fn function(self) -> Option<&'static str> {
		match self {
			Self::Keep => None,
			Self::All => Some("UPPERCASE"),
			Self::None => Some("LOWERCASE"),
			Self::EachWord => Some("PROPERCASE"),
		}
	}

	/// What the command will make of a value.
	fn write(self, text: &str) -> String {
		let text = squish(text);
		match self {
			Self::Keep => text,
			Self::All => text.to_uppercase(),
			Self::None => text.to_lowercase(),
			Self::EachWord => proper_case(&text),
		}
	}
}

#[derive(Debug, Clone, Default)]
pub struct Trim {
	capitals: Capitals,
	/// The capitals `rows` were counted for.
	counted: Option<Capitals>,
	rows: Vec<Row>,
}

#[derive(Debug, Clone)]
struct Row {
	name: String,
	chosen: bool,
	changes: usize,
}

impl Trim {
	pub(super) fn command(&self) -> Result<String, String> {
		let lines: Vec<String> = self
			.rows
			.iter()
			.filter(|row| row.chosen)
			.map(|row| {
				let name = q(&row.name);
				match self.capitals.function() {
					Some(f) => format!("ASSIGN {name} = {f}(TRIM({name}))"),
					None => format!("ASSIGN {name} = TRIM({name})"),
				}
			})
			.collect();
		if lines.is_empty() {
			return Err(tr("Choose at least one variable").into());
		}
		Ok(lines.join("\n"))
	}

	/// Count, for each text variable, the records that will change.
	fn look(&mut self, data: &Dataset, now: &[bool]) {
		if self.counted == Some(self.capitals) {
			return;
		}
		self.counted = Some(self.capitals);
		let chosen: Vec<String> =
			self.rows.iter().filter(|r| r.chosen).map(|r| r.name.clone()).collect();
		self.rows = data
			.columns
			.iter()
			.filter_map(|column| {
				let ColumnData::Text(values) = &column.data else { return None };
				let used = values.iter().zip(now).filter(|(_, now)| **now);
				let changes = used
					.filter_map(|(value, _)| value.as_deref())
					.filter(|value| self.capitals.write(value) != **value)
					.count();
				let name = column.name.clone();
				Some(Row { chosen: chosen.contains(&name), name, changes })
			})
			.collect();
	}

	/// The dialog: what to do with capitals, then the text variables to tick, each
	/// with the number of records that would change.
	pub fn ui(&mut self, ui: &mut egui::Ui, session: Option<&Session>) {
		let Some((session, data)) = session.and_then(|s| Some((s, s.data.as_ref()?)))
		else {
			ui.label(tr("Run the program first, so the records can be shown."));
			return;
		};
		ui.set_min_width(420.0);
		ui.weak(tr("Spaces before and after are taken away, and repeated spaces inside become one."));
		ui.add_space(8.0);
		for (capitals, label) in Capitals::CHOICES {
			ui.radio_value(&mut self.capitals, capitals, tr(label));
		}
		if self.capitals == Capitals::EachWord {
			ui.weak(tr("Look at names and codes afterwards: McDonald becomes Mcdonald, and DC becomes Dc."));
		}
		self.look(data, &session.selection());
		ui.add_space(8.0);
		if self.rows.is_empty() {
			ui.label(tr("There is no text variable."));
			return;
		}
		egui::ScrollArea::vertical().id_salt("trim-variables").max_height(240.0).show(
			ui,
			|ui| {
				egui::Grid::new("trim-grid")
					.num_columns(2)
					.spacing([24.0, 6.0])
					.show(ui, |ui| {
						ui.strong(tr("Variable"));
						ui.strong(tr("Records that change"));
						ui.end_row();
						for row in &mut self.rows {
							ui.checkbox(&mut row.chosen, &row.name);
							ui.label(row.changes.to_string());
							ui.end_row();
						}
					});
			},
		);
		ui.weak(tr("The values are changed in the program, not in your file."));
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use epi_analysis::program::parse;

	#[test]
	fn it_counts_what_changes_and_writes_assign() {
		let dir = tempfile::tempdir().unwrap();
		let rows = "ID,Home village,Sex\n1,  north  hill,F\n2,North Hill,f \n3,NG'OMBE-east,M\n";
		std::fs::write(dir.path().join("a.csv"), rows).unwrap();
		let mut s = Session::new(dir.path());
		s.run(&parse("READ {a.csv}").unwrap()).unwrap();
		let mut d = Trim::default();
		let ctx = egui::Context::default();
		let draw = |d: &mut Trim, s: Option<&Session>| {
			let mut out = ctx.run_ui(Default::default(), |ui| d.ui(ui, s));
			out.textures_delta.clear();
		};
		draw(&mut d, None);
		draw(&mut d, Some(&s));
		let counts = |d: &Trim| d.rows.iter().map(|r| r.changes).collect::<Vec<_>>();
		assert_eq!(d.rows[0].name, "Home village", "only text");
		// READ took the space after f away already
		assert_eq!(counts(&d), [1, 0]);
		assert!(d.command().is_err(), "nothing is ticked at first");
		d.rows[0].chosen = true;
		assert_eq!(d.command().unwrap(), "ASSIGN [Home village] = TRIM([Home village])");
		for (capitals, village) in [
			(Capitals::All, ["NORTH HILL", "NORTH HILL", "NG'OMBE-EAST"]),
			(Capitals::None, ["north hill", "north hill", "ng'ombe-east"]),
			(Capitals::EachWord, ["North Hill", "North Hill", "Ng'ombe-East"]),
		] {
			d.capitals = capitals;
			draw(&mut d, Some(&s));
			d.rows[1].chosen = true;
			let said = counts(&d);
			let column = |s: &Session, name: &str| -> Vec<String> {
				let c = s.data.as_ref().unwrap().column(name).unwrap();
				(0..3).map(|i| c.data.display(i).unwrap()).collect()
			};
			let before = [column(&s, "Home village"), column(&s, "Sex")];
			s.run(&parse(&d.command().unwrap()).unwrap()).unwrap();
			let after = [column(&s, "Home village"), column(&s, "Sex")];
			assert_eq!(after[0], village);
			let changed: Vec<usize> = (0..2)
				.map(|v| (0..3).filter(|&i| before[v][i] != after[v][i]).count())
				.collect();
			assert_eq!(said, changed, "the window counts what the command does");
			s.run(&parse("READ {a.csv}").unwrap()).unwrap();
		}
	}
}
