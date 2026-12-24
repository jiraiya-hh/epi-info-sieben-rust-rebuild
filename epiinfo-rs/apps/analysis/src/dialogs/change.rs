//! "Change a value": which record, which column, the new value. It shows the
//! record it found and the old value, then writes an ordinary IF, so the
//! correction stays in the program and can be read, checked and run again.

use super::{combo, egui, q, tr};
use epi_analysis::program::{holds, parse_expr, Session};
use epi_data::{ColumnData, Dataset, DateOrder, Kind};

/// The one record found, and the value it has now.
#[derive(Debug, Clone, PartialEq)]
struct Found {
	/// Its first values, to see that it is the right record.
	record: String,
	old: String,
}

#[derive(Debug, Clone, Default)]
pub struct Change {
	/// The column that tells records apart, and its value.
	key: String,
	id: String,
	column: String,
	new: String,
	missing: bool,
	/// Columns to choose from; the key can be a number or text.
	columns: Vec<String>,
	keys: Vec<String>,
	key_is_text: bool,
	/// No column has a different value for every record.
	unnumbered: bool,
	/// The key, id and column `found` is about.
	asked: Option<(String, String, String)>,
	found: Option<Result<Found, String>>,
	/// The new value as the command language writes it.
	new_value: Option<Result<String, String>>,
	/// "Number the records" was pressed.
	number: bool,
}

impl Change {
	#[cfg(test)]
	pub(crate) fn press_number(&mut self) {
		self.number = true;
	}

	/// The commands that number the records, if that was asked for.
	pub fn take_number(&mut self) -> Option<String> {
		if !std::mem::take(&mut self.number) {
			return None;
		}
		let taken = |name: &str| self.columns.iter().any(|c| c.eq_ignore_ascii_case(name));
		let name = std::iter::once("RecordNo".to_string())
			.chain((2..).map(|n| format!("RecordNo_{n}")))
			.find(|name| !taken(name))?;
		// the new column does not exist until the program has run
		*self = Self::default();
		Some(format!("DEFINE {name} NUMERIC\nASSIGN {name} = GROUPROWINDEX()"))
	}

	pub(super) fn command(&self) -> Result<String, String> {
		let found = match &self.found {
			Some(found) => found.as_ref().map_err(Clone::clone)?,
			None => return Err(tr("say which record").into()),
		};
		let value = match &self.new_value {
			Some(value) => value.as_ref().map_err(Clone::clone)?,
			None => return Err(tr("type the new value").into()),
		};
		let shown = if self.missing { tr("missing") } else { self.new.trim() };
		let note = format!(
			"* {} {}: {} was {}, now {shown}",
			self.key,
			self.id.trim(),
			self.column,
			one_line(&found.old)
		);
		Ok(format!(
			"{note}\nIF {} THEN\n  {} = {value}\nEND",
			self.condition()?,
			q(&self.column)
		))
	}

	/// `ID = 3`, as the program will ask it.
	fn condition(&self) -> Result<String, String> {
		let id = self.id.trim();
		let number = id.parse::<f64>().ok().filter(|x| x.is_finite());
		let id = match (self.key_is_text, number) {
			(true, _) => text(id)?,
			(false, Some(x)) => epi_data::number_text(x),
			(false, None) => return Err(tr("this column holds numbers").into()),
		};
		Ok(format!("{} = {id}", q(&self.key)))
	}

	fn look(&mut self, session: &Session, data: &Dataset) {
		if self.columns.is_empty() {
			self.columns = data.names().iter().map(|n| n.to_string()).collect();
			let can_be_key = |c: &&epi_data::Column| {
				matches!(c.data.kind(), Kind::Number | Kind::Text)
			};
			let keys: Vec<_> = data.columns.iter().filter(can_be_key).collect();
			let best = keys.iter().find(|c| all_different(&c.data));
			self.unnumbered = best.is_none();
			self.key =
				best.or(keys.first()).map_or_else(String::new, |c| c.name.clone());
			self.keys = keys.iter().map(|c| c.name.clone()).collect();
		}
		self.key_is_text =
			data.column(&self.key).is_some_and(|c| c.data.kind() == Kind::Text);
		let asked = (self.key.clone(), self.id.clone(), self.column.clone());
		if self.asked.as_ref() != Some(&asked) {
			self.asked = Some(asked);
			self.found = (!self.id.trim().is_empty()).then(|| self.find(session, data));
		}
	}

	/// The one record meant. The program's own rules decide, so what is found
	/// here is what the IF will change ("Ann" and "ann" are the same to it).
	fn find(&self, session: &Session, data: &Dataset) -> Result<Found, String> {
		let condition = parse_expr(&self.condition()?).map_err(|e| e.to_string())?;
		let mut rows = Vec::new();
		for i in 0..data.rows() {
			if holds(&condition, data, i)? {
				rows.push(i);
			}
		}
		let row = match rows.as_slice() {
			[] => return Err(tr("no record has this value").into()),
			[row] => *row,
			_ => {
				return Err(tr("{n} records have this value; use a column that is different for every record")
					.replace("{n}", &rows.len().to_string()))
			}
		};
		if session.selected.as_ref().is_some_and(|s| !s[row]) {
			return Err(tr(
				"SELECT leaves this record out; cancel the selection first",
			)
			.into());
		}
		let order = session.display_date_order;
		let shown = |c: &epi_data::Column| {
			c.data.display_in(row, order).unwrap_or_else(|| tr("missing").into())
		};
		let record =
			data.columns.iter().take(8).map(|c| format!("{} {}", c.name, shown(c)));
		Ok(Found {
			record: record.collect::<Vec<_>>().join(" · "),
			old: data.column(&self.column).map_or_else(String::new, shown),
		})
	}

	/// The dialog: name one record by its ID, choose a column, see the value now
	/// and type the new one.
	pub fn ui(&mut self, ui: &mut egui::Ui, session: Option<&Session>) {
		let Some((session, data)) = session.and_then(|s| Some((s, s.data.as_ref()?)))
		else {
			// after "Number the records" the program is running
			ui.label(tr("Run the program first, so the records can be shown."));
			*self = Self::default();
			return;
		};
		self.look(session, data);
		ui.set_min_width(480.0); // room for the ID beside its column
		egui::Grid::new("change-grid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
			ui.label(tr("Record"));
			ui.horizontal(|ui| {
				combo(ui, "change-key", &mut self.key, &self.keys, false);
				ui.label("=");
				ui.add(egui::TextEdit::singleline(&mut self.id)
					.desired_width(120.0));
			});
			ui.end_row();
			if self.unnumbered {
				ui.label("");
				ui.horizontal(|ui| {
					ui.weak(tr("No column is different for every record."));
					self.number |= ui
						.button(tr("Number the records"))
						.on_hover_text(tr("Adds RecordNo: 1, 2, 3… in the order of the file"))
						.clicked();
				});
				ui.end_row();
			}
			if let Some(Ok(found)) = &self.found {
				ui.label("");
				let record = egui::RichText::new(&found.record).weak();
				ui.add(egui::Label::new(record).truncate());
				ui.end_row();
			}
			ui.label(tr("Column"));
			combo(ui, "change-column", &mut self.column, &self.columns, false);
			ui.end_row();
			if let (Some(Ok(found)), Some(column)) =
				(&self.found, data.column(&self.column))
			{
				ui.label(tr("Value now"));
				ui.label(&found.old);
				ui.end_row();
				self.new_row(ui, &column.data, session.display_date_order);
			} else {
				self.new_value = None;
			}
		});
	}

	fn yes_no(&mut self, ui: &mut egui::Ui) {
		for (answer, label) in [("Yes", tr("Yes")), ("No", tr("No"))] {
			let chosen = !self.missing && self.new == answer;
			if ui.radio(chosen, label).clicked() {
				(self.new, self.missing) = (answer.into(), false);
			}
		}
	}

	fn new_row(&mut self, ui: &mut egui::Ui, data: &ColumnData, order: DateOrder) {
		ui.label(tr("New value"));
		ui.horizontal(|ui| {
			if data.kind() == Kind::YesNo {
				self.yes_no(ui);
			} else {
				let hint = match data.kind() {
					Kind::Date | Kind::DateTime => order.label(),
					_ => "",
				};
				ui.add_enabled(
					!self.missing,
					egui::TextEdit::singleline(&mut self.new)
						.hint_text(hint)
						.desired_width(160.0),
				);
			}
			ui.checkbox(&mut self.missing, tr("Missing"));
		});
		ui.end_row();
		self.new_value = if self.missing {
			Some(Ok("(.)".into()))
		} else {
			let new = self.new.trim();
			(!new.is_empty()).then(|| literal(new, data.kind(), order))
		};
	}
}

/// The new value as the command language writes it.
fn literal(new: &str, kind: Kind, order: DateOrder) -> Result<String, String> {
	let date = |d: Option<String>| {
		d.map(|d| format!("TXTTODATE(\"{d}\")"))
			.ok_or_else(|| format!("{} ({})", tr("this is not a date"), order.label()))
	};
	match kind {
		Kind::Number => match new.parse::<f64>() {
			Ok(x) if x.is_finite() => Ok(epi_data::number_text(x)),
			_ => Err(tr("this column holds numbers").into()),
		},
		Kind::Text => text(new),
		Kind::YesNo => Ok(if new == "Yes" { "(+)" } else { "(-)" }.into()),
		Kind::Date => date(order.parse(new).map(|d| d.to_string())),
		Kind::DateTime => date(order.parse_time(new).map(|d| d.to_string())),
	}
}

fn text(value: &str) -> Result<String, String> {
	if value.contains('"') {
		return Err(tr("a value cannot hold the sign \" here").into());
	}
	Ok(format!("\"{value}\""))
}

/// A value for the note above the command: one line, not too long.
fn one_line(value: &str) -> String {
	let line = value.split_whitespace().collect::<Vec<_>>().join(" ");
	let mut short: String = line.chars().take(60).collect();
	if short.len() < line.len() {
		short.push('…');
	}
	short
}

/// No value is missing or there twice (capitals do not count, as in IF).
fn all_different(data: &ColumnData) -> bool {
	let mut seen = std::collections::HashSet::new();
	(0..data.len()).all(|i| data.display(i).is_some_and(|v| seen.insert(v.to_lowercase())))
}

#[cfg(test)]
mod tests;
