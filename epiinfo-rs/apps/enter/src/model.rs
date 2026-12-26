//! The entry logic without the window: the record being edited as text
//! boxes, turned into values and checked on save; moving between records;
//! a demo project. Tested on its own.

mod check_code;
mod saving;
mod values;

pub use values::*;

use epi_analysis::program::{eval, parse_expr, DefineScope, Expr, Val};
use epi_data::project::{
	comment_code, parse_entry, validate, FieldDef, FieldType, FieldValue, Form, Project,
	RecordId, RuleKind,
};
use epi_data::DataError;
use epi_data::{Column, ColumnData, Dataset};
use std::path::Path;

/// What is typed in each field of the form (same order as `form.fields`):
/// text as typed; "Yes"/"No"/"" for yes/no and checkboxes; the option's
/// position for options; the full entry for comment legal.
pub type Buffer = Vec<String>;

pub const STORED: &str = "(photo in record, ";

/// Errors per field: index into `form.fields`, message.
pub type FieldErrors = Vec<(usize, String)>;

/// Where the editor is: a saved record (its position in `records`) or a
/// new one not saved yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
	Record(usize),
	New,
}

/// The state of entry into one form.
pub struct Entry {
	pub project: Project,
	pub form: Form,
	pub records: Vec<RecordId>,
	pub at: Position,
	pub buf: Buffer,
	/// What the buffer held when loaded (to know whether it changed).
	pub saved: Buffer,
	/// The record on screen as the file last had it, with its ID: to notice
	/// what others changed in it meanwhile.
	stored: Option<(String, Buffer)>,
	pub errors: Vec<(usize, String)>,
	/// The values when `errors` were found: a field's error goes once it changes.
	errors_at: Buffer,
	pub page: usize,
	/// The form's rules, ready to evaluate: (field index, kind, expression, message).
	pub rules: Vec<(usize, RuleKind, Expr, String)>,
	/// Rules that could not be read (field, problem), to show in Design.
	pub rule_problems: Vec<(String, String)>,
	/// The rules' expressions as written (field index, kind, text).
	rule_texts: Vec<(usize, RuleKind, String)>,
	/// A related form opened from a parent record: that record's
	/// GlobalRecordId. Only its records are shown; new ones link to it.
	pub parent: Option<String>,
	/// Per field: how many linked records a related-form button has.
	pub child_counts: Vec<usize>,
	/// Pictures in the record shown (field index → bytes).
	pub photos: std::collections::HashMap<usize, Vec<u8>>,
	/// The form's own Epi Info check code (not our rules), and its state.
	pub cc: crate::checkcode::Program,
	pub cc_vars: Vec<(String, String)>,
	/// Per field: disabled, hidden, highlighted or required by check code.
	pub cc_disabled: Vec<bool>,
	pub cc_hidden: Vec<bool>,
	pub cc_high: Vec<bool>,
	pub cc_required: Vec<bool>,
	/// What runs left for the window to do: messages, GOTO, NEWRECORD…
	pub cc_out: crate::checkcode::Effects,
	/// Where the waiting DIALOG question's block runs (for its GOTO rule).
	pub cc_pending_scope: Option<crate::checkcode::Scope>,
	/// Which record is on screen: a new number each time another record
	/// (or a fresh new one) is shown, unique across forms and projects.
	/// Saving in place keeps it, so check code's record blocks run once
	/// per record shown.
	pub shown: u64,
	/// When this form was opened (a `shown` number), for Form Before.
	pub opened: u64,
	/// The values when Codes fields were last looked at: their targets
	/// change only when a choice changes, not when a record is opened.
	pub codes_seen: Vec<String>,
	/// What could not be read or worked out, for the window to show.
	pub problems: Vec<String>,
}

/// The next `Entry::shown` number.
fn next_shown() -> u64 {
	static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
	NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// A field chosen from a list (Codes, legal values, coded list).
fn is_list(k: FieldType) -> bool {
	matches!(k, FieldType::Codes | FieldType::LegalValues | FieldType::CommentLegal)
}

impl Entry {
	pub fn open(project: Project, form_name: &str) -> Result<Entry, DataError> {
		Entry::open_with(project, form_name, None)
	}

	/// Open a form; with `parent`, only the records linked to that record.
	pub fn open_with(
		project: Project,
		form_name: &str,
		parent: Option<String>,
	) -> Result<Entry, DataError> {
		let form = project.form(form_name)?;
		let records = fetch(&project, &form, parent.as_deref())?;
		let mut e = Entry {
			buf: blank(&form),
			saved: blank(&form),
			stored: None,
			project,
			form,
			records,
			at: Position::New,
			errors: Vec::new(),
			errors_at: Vec::new(),
			page: 0,
			rules: Vec::new(),
			rule_problems: Vec::new(),
			rule_texts: Vec::new(),
			parent,
			child_counts: Vec::new(),
			photos: Default::default(),
			cc: Default::default(),
			cc_vars: Vec::new(),
			cc_disabled: Vec::new(),
			cc_hidden: Vec::new(),
			cc_high: Vec::new(),
			cc_required: Vec::new(),
			cc_out: Default::default(),
			cc_pending_scope: None,
			shown: next_shown(),
			opened: next_shown(),
			codes_seen: Vec::new(),
			problems: Vec::new(),
		};
		e.load_rules()?;
		if e.records.is_empty() {
			e.apply_defaults();
		} else {
			e.go(Position::Record(0))?;
		}
		e.count_children();
		Ok(e)
	}

	pub fn parent_values(&self) -> Vec<(String, String)> {
		self.form
			.fields
			.iter()
			.zip(&self.buf)
			.filter(|(f, _)| f.def.kind.has_data())
			.map(|(f, v)| {
				let value = if f.def.kind == FieldType::CommentLegal {
					comment_code(v).to_string()
				} else {
					v.clone()
				};
				(f.def.name.clone(), value)
			})
			.collect()
	}

	pub fn inherit_parent(&mut self, values: Vec<(String, String)>) {
		for (name, value) in values {
			if !self.form.fields.iter().any(|f| f.def.name.eq_ignore_ascii_case(&name))
				&& !self.cc_vars.iter().any(|(n, _)| n.eq_ignore_ascii_case(&name))
			{
				self.cc_vars.push((name, value));
			}
		}
	}

	/// The GlobalRecordId of the record shown (None for an unsaved one).
	pub fn current_id(&self) -> Option<String> {
		match self.at {
			Position::Record(i) => self.records.get(i).map(|r| r.global_id.clone()),
			Position::New => None,
		}
	}

	/// Show the record with this GlobalRecordId (if it is here).
	pub fn go_to_id(&mut self, gid: &str) -> Result<bool, DataError> {
		match self.records.iter().position(|r| r.global_id == gid) {
			Some(i) => self.go(Position::Record(i)),
			None => Ok(true),
		}
	}

	/// Save the record shown, even a blank new one, so records of a related
	/// form can link to it. None (errors shown) if it cannot be saved.
	pub fn save_for_link(&mut self) -> Result<Option<String>, DataError> {
		if !self.save()? {
			return Ok(None);
		}
		if self.at == Position::New {
			let vals = match self.checked_values() {
				Ok(v) => v,
				Err(errs) => {
					self.errors = errs;
					self.errors_at = self.buf.clone();
					return Ok(None);
				}
			};
			let grids = self.grid_values();
			let (gid, records) = self.project.save_with_details(
				&self.form,
				None,
				&vals,
				&grids,
				self.parent.as_deref(),
			)?;
			self.records = records;
			self.at = Position::Record(
				self.records
					.iter()
					.position(|r| r.global_id == gid)
					.expect("record returned by save"),
			);
			self.refresh_grids(&gid)?;
			self.saved = self.buf.clone();
			self.note_stored()?;
		}
		Ok(self.current_id())
	}

	pub fn can_place_pin(&self, pair: (usize, usize)) -> bool {
		let calculated = super::calculated(&self.form, &self.rules);
		let visible = self.visible();
		gps_pairs(&self.form).contains(&pair)
			&& [pair.0, pair.1].into_iter().all(|i| {
				visible[i]
					&& !self.form.fields[i].def.read_only
					&& !calculated[i] && !self
					.cc_disabled
					.get(i)
					.copied()
					.unwrap_or(false)
			})
	}

	pub fn place_pin(&mut self, pair: (usize, usize), (lat, lon): (f64, f64)) {
		if self.can_place_pin(pair)
			&& (-90.0..=90.0).contains(&lat)
			&& (-180.0..=180.0).contains(&lon)
		{
			(self.buf[pair.0], self.buf[pair.1]) =
				(format!("{lat:.6}"), format!("{lon:.6}"));
		}
	}

	/// A whole location typed or pasted into a latitude box goes into both
	/// boxes of its pair. True if something was split.
	pub fn split_locations(&mut self) -> bool {
		let mut done = false;
		for (lat, long) in gps_pairs(&self.form) {
			let Some(t) = self.buf.get(lat) else { continue };
			// one number alone is just a latitude
			if t.trim().parse::<f64>().is_ok() {
				continue;
			}
			if let Some((a, b)) = parse_location(t) {
				self.buf[lat] = format!("{a}");
				if let Some(x) = self.buf.get_mut(long) {
					*x = format!("{b}");
				}
				done = true;
			}
		}
		done
	}

	/// The grids' rows and hidden IDs for this record.
	fn grid_values(&self) -> Vec<(String, Vec<Vec<String>>)> {
		self.form
			.fields
			.iter()
			.enumerate()
			.filter(|(_, f)| f.def.kind == FieldType::Grid)
			.map(|(i, f)| {
				(
					f.def.name.clone(),
					grid_buffer_rows(&self.buf[i], f.def.grid.len()),
				)
			})
			.collect()
	}

	/// Pick up the IDs assigned to new grid rows and drop unsaved blank rows.
	fn refresh_grids(&mut self, gid: &str) -> Result<(), DataError> {
		for (i, f) in self.form.fields.iter().enumerate() {
			if f.def.kind == FieldType::Grid {
				let rows = self.project.grid_rows_with_ids(
					&self.form,
					&f.def.name,
					gid,
				)?;
				self.buf[i] = grid_text(&rows);
			}
		}
		Ok(())
	}

	/// The record `g`'s pictures, by field position.
	fn load_photos(&mut self, g: &str) {
		if !self.form.fields.iter().any(|f| f.def.kind == FieldType::Image) {
			return;
		}
		let vals = match self.project.load(&self.form, g) {
			Ok(vals) => vals,
			Err(err) => {
				self.problems
					.push(format!("The pictures could not be read: {err}"));
				return;
			}
		};
		for (i, f) in self.form.fields.iter().enumerate() {
			if let Some((_, FieldValue::Image(b))) =
				vals.iter().find(|(n, _)| *n == f.def.name)
			{
				self.photos.insert(i, b.clone());
			}
		}
	}

	/// Refresh the record counts shown on related-form buttons, and the
	/// record's pictures.
	pub fn count_children(&mut self) {
		let gid = self.current_id();
		self.photos.clear();
		if let Some(g) = &gid {
			self.load_photos(g);
		}
		self.child_counts = vec![0; self.form.fields.len()];
		let Some(g) = gid else { return };
		for (i, f) in self.form.fields.iter().enumerate() {
			let related =
				f.def.related.as_ref().filter(|_| f.def.kind == FieldType::Related);
			match related.map(|form| self.project.children(form, &g)) {
				Some(Ok(n)) => self.child_counts[i] = n,
				Some(Err(err)) => self.problems.push(format!(
					"The records linked by {} could not be counted: {err}",
					f.def.name
				)),
				None => {}
			}
		}
	}
}

/// Which fields of a record show, given the rules.
pub fn shown_for(
	form: &Form,
	rules: &[(usize, RuleKind, Expr, String)],
	buf: &Buffer,
) -> Vec<bool> {
	let mut shown = vec![true; form.fields.len()];
	if rules.iter().any(|r| r.1 == RuleKind::ShowIf) {
		let d = record_dataset(form, buf);
		for (i, k, e, _) in rules {
			if *k == RuleKind::ShowIf {
				shown[*i] = matches!(eval(e, &d, 0), Ok(Val::Bool(true)))
					|| matches!(eval(e, &d, 0), Ok(Val::Num(x)) if x != 0.0);
			}
		}
	}
	shown
}

/// A small outbreak form to try entry with (two pages, every field kind).
pub fn create_demo(path: &Path) -> Result<(), DataError> {
	let mut p = Project::create(path, "Demo")?;
	let f = p.add_form("Outbreak")?;
	let p1 = f.pages[0].page_id;
	let mut add = |page: i64, mut d: FieldDef, f: &dyn Fn(&mut FieldDef)| {
		f(&mut d);
		p.add_field("Outbreak", page, &d).map(|_| ())
	};
	add(p1, FieldDef::new("Heading1", "Case information", FieldType::Label), &|_| {})?;
	add(p1, FieldDef::new("CaseID", "Case ID", FieldType::Uppercase), &|d| {
		d.required = true;
		d.max_length = Some(12)
	})?;
	add(p1, FieldDef::new("Name", "Name", FieldType::Text), &|_| {})?;
	add(p1, FieldDef::new("Age", "Age (years)", FieldType::Number), &|d| {
		d.lower = Some("0".into());
		d.upper = Some("120".into())
	})?;
	add(p1, FieldDef::new("Sex", "Sex", FieldType::CommentLegal), &|d| {
		d.choices = vec!["1- Male".into(), "2- Female".into()]
	})?;
	add(p1, FieldDef::new("Village", "Village", FieldType::LegalValues), &|d| {
		d.choices = vec!["Loikaw".into(), "Demoso".into(), "Hpruso".into(), "Shadaw".into()]
	})?;
	let p2 = p.add_page("Outbreak", "Illness")?.page_id;
	let mut add = |page: i64, mut d: FieldDef, f: &dyn Fn(&mut FieldDef)| {
		f(&mut d);
		p.add_field("Outbreak", page, &d).map(|_| ())
	};
	add(p2, FieldDef::new("Ill", "Ill?", FieldType::YesNo), &|_| {})?;
	add(p2, FieldDef::new("Onset", "Date of onset", FieldType::Date), &|d| {
		d.lower = Some("2026-01-01".into());
		d.upper = Some("2026-12-31".into())
	})?;
	add(p2, FieldDef::new("Fever", "Fever", FieldType::Checkbox), &|_| {})?;
	add(p2, FieldDef::new("Outcome", "Outcome", FieldType::Option), &|d| {
		d.choices = vec!["Recovered".into(), "Still ill".into(), "Died".into()]
	})?;
	add(p2, FieldDef::new("Notes", "Notes", FieldType::Multiline), &|_| {})?;
	Ok(())
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod rule_tests;
