//! One record sent by a phone, saved into the project.
//!
//! Nothing a phone sent is dropped quietly. An answer this form cannot hold
//! is refused, so the phone keeps the record; one it can hold but should
//! not (out of range, an ID used twice) is saved and named as a problem.

use super::expr::node;
use super::xform::{self, phone_form, place_node, PhoneForm};
use crate::model::{
	self, blank, fill_codes, filled_by, gps_pairs, record_dataset, to_text, val_text, Entry,
	Position,
};
use epi_analysis::program::{eval, parse_expr};
use epi_data::project::{
	new_guid, parse_entry, FieldDef, FieldType, FieldValue, Form, Project, Rule, RuleKind,
	MAX_IMAGE,
};
use std::path::Path;

/// Who saved a record that came from this phone, kept with the record.
fn who(phone: &str) -> String {
	format!("phone {phone}").trim_end().to_string()
}

/// A file sent with a record: its name and bytes.
pub type Attachment = (String, Vec<u8>);

/// What one post did.
#[derive(Debug, Clone, PartialEq)]
pub struct Arrival {
	pub id: String,
	/// Which phone sent it; empty when it did not say.
	pub phone: String,
	/// False: this record was here already.
	pub new: bool,
	/// The record's first answer, to recognise it by.
	pub title: String,
	/// What to look at in it.
	pub problems: Vec<String>,
}

/// The project and form phones send to.
#[derive(Debug, Clone)]
pub struct Target {
	/// The file, or the full address of a shared project.
	pub project: std::path::PathBuf,
	pub form: String,
}

impl Target {
	/// The form as phones get it now.
	pub fn phone_form(&self) -> Result<PhoneForm, String> {
		let project = open(&self.project)?;
		let form = project.form(&self.form).map_err(|e| e.to_string())?;
		let rules = project.rules(&form).map_err(|e| e.to_string())?;
		let code = project.foreign_check_code(&form).map_err(|e| e.to_string())?;
		let (id, _) = project.identity().map_err(|e| e.to_string())?;
		Ok(phone_form(&plain(&id), &form, &rules, !code.trim().is_empty()))
	}

	/// Save one post. `incomplete`: more of the same record follows (a post
	/// with many photos comes in pieces). `phone`: the ID of the phone.
	pub fn receive(
		&self,
		xml: &str,
		files: &[Attachment],
		incomplete: bool,
		phone: &str,
	) -> Result<Arrival, String> {
		let project = open(&self.project)?;
		let form = project.form(&self.form).map_err(|e| e.to_string())?;
		let rules = project.rules(&form).map_err(|e| e.to_string())?;
		let (project_id, _) = project.identity().map_err(|e| e.to_string())?;
		let sent = Sent::read(xml)?;
		if sent.form != format!("sieben_{}_{}", plain(&project_id), form.view_id) {
			return Err(format!(
				"This record belongs to another form, not to {} as it is open now",
				form.name
			));
		}
		let mut record = Record::new(&form, sent.answers, files)?;
		record.work_out(&rules);
		let mut entry = Entry::open(project, &form.name).map_err(|e| e.to_string())?;
		record.look_over(&mut entry);
		let arrival = save(&mut entry.project, record, &sent.id, &who(phone), incomplete)?;
		Ok(Arrival { phone: phone.to_string(), ..arrival })
	}
}

fn open(path: &Path) -> Result<Project, String> {
	Project::open(path).map_err(|e| e.to_string())
}

/// An ID with only the characters every phone and file accepts.
pub(super) fn plain(id: &str) -> String {
	id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect()
}

/// A phone's record as sent: the form it answers, its ID, its answers.
struct Sent {
	form: String,
	id: String,
	answers: Vec<(String, String)>,
}

impl Sent {
	fn read(xml: &str) -> Result<Sent, String> {
		let document = roxmltree::Document::parse(xml)
			.map_err(|e| format!("The record cannot be read: {e}"))?;
		let root = document.root_element();
		let id = root
			.descendants()
			.find(|n| n.tag_name().name() == "instanceID")
			.and_then(|n| n.text())
			.map(|t| t.trim().trim_start_matches("uuid:").to_string())
			.filter(|t| (8..=80).contains(&t.len()) && *t == plain(t))
			.ok_or("The record has no ID")?;
		let answers = root
			.children()
			.filter(|n| n.is_element() && n.tag_name().name() != "meta")
			.map(|n| {
				let text = n.text().unwrap_or_default().trim();
				(n.tag_name().name().to_string(), text.to_string())
			})
			.collect();
		let form = root.attribute("id").unwrap_or_default().to_string();
		Ok(Sent { form, id, answers })
	}
}

/// The record on its way into the form.
struct Record {
	form: Form,
	/// As Enter would show it, one text per field.
	buf: Vec<String>,
	/// Which fields the phone answered.
	answered: Vec<bool>,
	/// Fields the form hides for these answers, and the phone left empty.
	hidden: Vec<bool>,
	pictures: Vec<(usize, Vec<u8>)>,
	/// Pictures the record names that are not in this post.
	awaited: Vec<usize>,
	problems: Vec<String>,
}

impl Record {
	/// Put each answer in its field. An answer that has no place is refused.
	fn new(
		form: &Form,
		answers: Vec<(String, String)>,
		files: &[Attachment],
	) -> Result<Record, String> {
		let n = form.fields.len();
		let mut record = Record {
			form: form.clone(),
			buf: blank(form),
			answered: vec![false; n],
			hidden: vec![false; n],
			pictures: Vec::new(),
			awaited: Vec::new(),
			problems: Vec::new(),
		};
		let places = gps_pairs(form);
		for (name, text) in answers.iter().filter(|(_, t)| !t.is_empty()) {
			if let Some(pair) =
				places.iter().find(|(a, _)| place_node(form, *a) == *name)
			{
				record.place(*pair, text)?;
				continue;
			}
			let Some(i) = (0..n).find(|&i| node(form, i) == *name) else {
				return Err(format!(
					"The question {name} is no longer in the form {}: put it back to receive this record",
					form.name
				));
			};
			record.answer(i, text, files)?;
		}
		Ok(record)
	}

	/// A GPS answer, "latitude longitude altitude accuracy".
	fn place(&mut self, (a, b): (usize, usize), text: &str) -> Result<(), String> {
		let numbers: Vec<&str> = text.split_whitespace().collect();
		let (Some(lat), Some(long)) = (numbers.first(), numbers.get(1)) else {
			return Err(format!("\"{text}\" is not a place"));
		};
		for (i, number) in [(a, lat), (b, long)] {
			let value = parse_entry(FieldType::Number, number)?;
			self.set(i, &value);
		}
		Ok(())
	}

	fn set(&mut self, i: usize, value: &FieldValue) {
		self.buf[i] = to_text(&self.form.fields[i].def, value);
		self.answered[i] = true;
	}

	fn answer(&mut self, i: usize, text: &str, files: &[Attachment]) -> Result<(), String> {
		let def = &self.form.fields[i].def;
		if !def.kind.has_data() {
			return Ok(());
		}
		if def.kind == FieldType::Image {
			self.answered[i] = true;
			match files.iter().find(|(name, _)| name == text) {
				Some((_, bytes)) => {
					check_picture(def, bytes)?;
					self.buf[i] = model::stored_photo(bytes.len());
					self.pictures.push((i, bytes.clone()));
				}
				None => self.awaited.push(i),
			}
			return Ok(());
		}
		let value = parsed(def, text).map_err(|e| format!("{}: {e}", def.name))?;
		self.set(i, &value);
		Ok(())
	}

	/// What Sieben works out itself: IDs, fields a choice fills, calculated
	/// fields. A calculation that used today's date keeps the phone's
	/// answer: that was the day of the visit.
	fn work_out(&mut self, rules: &[Rule]) {
		for (i, f) in self.form.fields.iter().enumerate() {
			if f.def.kind == FieldType::AutoId {
				self.buf[i] = new_guid();
			}
		}
		let mut filled = self.buf.clone();
		fill_codes(&self.form, &mut filled, &blank(&self.form));
		for (i, by) in filled_by(&self.form).iter().enumerate() {
			let was = &self.buf[i];
			if by.is_some() && !self.answered[i] {
				self.buf[i] = filled[i].clone();
			} else if by.is_none() && filled[i] != *was {
				let name = &self.form.fields[i].def.name;
				self.problems.push(format!(
					"{name}: \"{was}\" does not belong to the choice before it"
				));
			}
		}
		for r in rules.iter().filter(|r| r.kind == RuleKind::Calculate) {
			let field = |f: &epi_data::project::StoredField| {
				f.def.name.eq_ignore_ascii_case(&r.field)
			};
			let Some(i) = self.form.fields.iter().position(field) else { continue };
			if self.answered[i] && xform::uses_today(rules, &r.field) {
				continue;
			}
			let kind = self.form.fields[i].def.kind;
			let data = record_dataset(&self.form, &self.buf);
			let worked = parse_expr(&r.expression)
				.map_err(|e| e.message)
				.and_then(|e| eval(&e, &data, 0));
			match worked {
				Ok(v) => {
					let text = val_text(kind, &v);
					match parse_entry(kind, &text) {
						Ok(_) => self.buf[i] = text,
						Err(e) => self
							.problems
							.push(format!("{}: {e}", r.field)),
					}
				}
				Err(e) => self.problems.push(format!("{}: {e}", r.field)),
			}
		}
	}

	/// The checks Enter makes when a record is saved, on this one.
	fn look_over(&mut self, entry: &mut Entry) {
		entry.at = Position::New;
		entry.buf = self.buf.clone();
		entry.codes_seen = self.buf.clone();
		for (i, hidden) in entry.shown().iter().map(|s| !s).enumerate() {
			if hidden && self.answered[i] {
				self.problems.push(format!(
					"{}: answered, but the form hides this question",
					self.form.fields[i].def.name
				));
			}
			self.hidden[i] = hidden && !self.answered[i];
		}
		// a photo that is still on its way is not a missing answer
		for &i in &self.awaited {
			entry.buf[i] = model::stored_photo(0);
		}
		if let Err(errors) = entry.checked_values() {
			self.problems.extend(errors.into_iter().map(|(_, message)| message));
		}
	}

	/// The first answer in words, to know the record by in the list.
	fn title(&self) -> String {
		self.form
			.fields
			.iter()
			.zip(&self.buf)
			.filter(|(f, t)| {
				!t.is_empty()
					&& matches!(
						f.def.kind,
						FieldType::Text
							| FieldType::Uppercase | FieldType::Codes
							| FieldType::LegalValues | FieldType::Number
					)
			})
			.map(|(_, t)| t.chars().take(40).collect())
			.next()
			.unwrap_or_default()
	}

	fn values(&self) -> Result<Vec<(String, FieldValue)>, String> {
		let mut out = Vec::new();
		for (i, f) in self.form.fields.iter().enumerate() {
			if !f.def.kind.has_data() {
				continue;
			}
			let value = if self.hidden[i] {
				FieldValue::Missing
			} else if f.def.kind == FieldType::Image {
				let picture = self.pictures.iter().find(|(k, _)| *k == i);
				picture.map_or(FieldValue::Missing, |(_, b)| {
					FieldValue::Image(b.clone())
				})
			} else {
				parse_entry(f.def.kind, &self.buf[i])
					.map_err(|e| format!("{}: {e}", f.def.name))?
			};
			out.push((f.def.name.clone(), value));
		}
		Ok(out)
	}
}

/// An answer in the phone's writing as this field's value.
fn parsed(def: &FieldDef, text: &str) -> Result<FieldValue, String> {
	match def.kind {
		FieldType::Option => def
			.choices
			.iter()
			.position(|c| c.trim() == text)
			.map(|k| FieldValue::Choice(k as i64))
			.ok_or_else(|| format!("\"{text}\" is no longer one of its options")),
		// 2026-12-25T14:30:00.000+06:30: the time on the person's clock
		FieldType::DateTime => {
			let clock: String = text.chars().take(19).collect();
			parse_entry(def.kind, &clock.replace('T', " "))
		}
		FieldType::Time => parse_entry(def.kind, &text.chars().take(5).collect::<String>()),
		FieldType::LegalValues | FieldType::Codes => {
			// as written in the form, with any spaces round it
			let stored = def
				.choices
				.iter()
				.chain(def.code_table.iter().skip(1).filter_map(|r| r.first()))
				.find(|c| c.trim() == text);
			Ok(FieldValue::Text(stored.map_or(text, String::as_str).to_string()))
		}
		kind => parse_entry(kind, text),
	}
}

fn check_picture(def: &FieldDef, bytes: &[u8]) -> Result<(), String> {
	if bytes.len() > MAX_IMAGE {
		return Err(format!("{}: the photo is larger than 10 MB", def.name));
	}
	match image::guess_format(bytes) {
		Ok(
			image::ImageFormat::Jpeg
			| image::ImageFormat::Png
			| image::ImageFormat::WebP,
		) => Ok(()),
		_ => Err(format!("{}: this is not a photo (JPEG, PNG or WebP)", def.name)),
	}
}

fn save(
	project: &mut Project,
	mut record: Record,
	id: &str,
	who: &str,
	incomplete: bool,
) -> Result<Arrival, String> {
	let values = record.values()?;
	let form = &record.form;
	let done = project.receive_record(form, id, who, &values).map_err(|e| {
		let said = e.to_string();
		if said.to_lowercase().contains("unique") {
			return format!("Another record has the same number in a field where each must differ. Change it there, then send this record again ({said})");
		}
		said
	})?;
	for (name, sent, saved) in done.renamed {
		record.problems.push(format!(
			"{name}: another record has \"{sent}\" already, so this one is saved as \"{saved}\""
		));
	}
	if !incomplete && !record.awaited.is_empty() {
		let stored = project.load(form, id).map_err(|e| e.to_string())?;
		for &i in &record.awaited {
			let name = &form.fields[i].def.name;
			let there = stored
				.iter()
				.any(|(n, v)| n == name && matches!(v, FieldValue::Image(_)));
			if !there {
				record.problems.push(format!("{name}: the photo did not arrive"));
			}
		}
	}
	Ok(Arrival {
		id: id.to_string(),
		phone: String::new(),
		new: done.new,
		title: record.title(),
		problems: record.problems,
	})
}
