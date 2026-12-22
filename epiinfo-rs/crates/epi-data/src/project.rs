//! Epi Info 7 projects in SQLite (a file) or PostgreSQL (a server shared
//! by several people entering at once), for data entry: create a project, forms,
//! pages and fields; add, load, save and delete records.
//!
//! The layout is Epi Info 7's own (as in its Access projects): `metaDbInfo`,
//! `metaViews` (forms), `metaPages`, `metaFields`; each form's data in a
//! base table named after the form (`UniqueKey`, `RECSTATUS`,
//! `GlobalRecordId`, `FKEY`, save times) and one table per page,
//! `<form><PageId>`, keyed by `GlobalRecordId`. So [`crate::sqlite::read_form`]
//! — and Analysis READ — read what is entered here, and converted Epi Info
//! projects can be entered into.
//!
//! Deleting a record marks it (`RECSTATUS = 0`), as Epi Info does; it stays
//! in the file and can be restored.

use crate::db::{Db, Val};
use crate::vals;
use crate::{DataError, Date, DateTime};
use std::path::{Path, PathBuf};

/// Epi Info's field types (metaFields.FieldTypeId) that this rebuild enters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldType {
	Text = 1,
	/// A heading or note on the form; holds no data.
	Label = 2,
	Uppercase = 3,
	Multiline = 4,
	Number = 5,
	Date = 7,
	DateTime = 9,
	Checkbox = 10,
	YesNo = 11,
	/// One of a fixed list, stored as its position (0, 1, ...).
	Option = 12,
	/// One of a list of values, stored as the value.
	LegalValues = 17,
	/// One of a list of "code- meaning" entries, stored as the entry.
	CommentLegal = 19,
	/// A photo or other picture, stored in the record (BLOB).
	Image = 14,
	/// A button opening another form's records linked to this one (FKEY).
	Related = 20,
	/// A button that runs its check code's Click block (Epi Info 7's
	/// Command Button): no value of its own.
	CommandButton = 13,
	/// A time of day, stored as "HH:MM".
	Time = 8,
	/// A phone number: digits, spaces, + - ( ).
	Phone = 6,
	/// An identifier made for each new record (Epi Info's GUID field).
	AutoId = 25,
	/// A small table in the form (one row per medicine, contact, visit…);
	/// its rows live in a table of their own (Epi Info's Grid).
	Grid = 16,
	/// Shows another field's answer again (e.g. the name at the top of
	/// every page); holds no data (Epi Info's Mirror, SourceFieldId).
	Mirror = 15,
	/// One row of a code table chosen; its other columns fill other fields
	/// (Epi Info's Codes: choose a township, its district and code follow).
	Codes = 18,
	/// A box with a title around some questions (Epi Info's Group); its
	/// choices are the names of the fields inside. Holds no data.
	Group = 21,
}

impl FieldType {
	pub fn from_id(id: i64) -> Option<FieldType> {
		use FieldType::*;
		Some(match id {
			1 => Text,
			2 => Label,
			3 => Uppercase,
			4 => Multiline,
			5 => Number,
			7 => Date,
			9 => DateTime,
			10 => Checkbox,
			11 => YesNo,
			12 => Option,
			17 => LegalValues,
			19 => CommentLegal,
			14 => Image,
			20 => Related,
			13 => CommandButton,
			8 => Time,
			6 => Phone,
			25 => AutoId,
			21 => Group,
			18 => Codes,
			15 => Mirror,
			16 => Grid,
			_ => return None,
		})
	}

	/// Whether the field stores a value.
	pub fn has_data(self) -> bool {
		!matches!(
			self,
			FieldType::Label
				| FieldType::Related | FieldType::Group
				| FieldType::Mirror | FieldType::Grid
				| FieldType::CommandButton
		)
	}

	fn sql_type(self) -> &'static str {
		match self {
			FieldType::Number => "REAL",
			FieldType::Checkbox | FieldType::YesNo | FieldType::Option => "INTEGER",
			FieldType::Image => "BLOB",
			_ => "TEXT",
		}
	}

	pub fn label(self) -> &'static str {
		use FieldType::*;
		match self {
			Text => "Text",
			Label => "Label / title",
			Uppercase => "Text (uppercase)",
			Multiline => "Multiline text",
			Number => "Number",
			Date => "Date",
			DateTime => "Date and time",
			Checkbox => "Checkbox",
			YesNo => "Yes/No",
			Option => "Option (pick one)",
			LegalValues => "Legal values",
			CommentLegal => "Comment legal (code- meaning)",
			Image => "Photo / image",
			Related => "Related form (button)",
			CommandButton => "Command button (runs check code)",
			Time => "Time (HH:MM)",
			Phone => "Phone number",
			AutoId => "Automatic ID (made for each record)",
			Group => "Group (a box around questions)",
			Codes => "Codes (choosing fills other fields)",
			Mirror => "Mirror (shows another field's answer)",
			Grid => "Grid (a small table: one row per item)",
		}
	}

	pub const ALL: [FieldType; 22] = [
		FieldType::Text,
		FieldType::Label,
		FieldType::Group,
		FieldType::Uppercase,
		FieldType::Multiline,
		FieldType::Number,
		FieldType::Date,
		FieldType::DateTime,
		FieldType::Time,
		FieldType::Checkbox,
		FieldType::YesNo,
		FieldType::Option,
		FieldType::LegalValues,
		FieldType::CommentLegal,
		FieldType::Codes,
		FieldType::Mirror,
		FieldType::Grid,
		FieldType::Phone,
		FieldType::AutoId,
		FieldType::Image,
		FieldType::Related,
		FieldType::CommandButton,
	];
}

/// A field as designed.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldDef {
	/// Prompt coordinates on a manually arranged page (left, top).
	pub prompt_position: Option<(f64, f64)>,
	pub name: String,
	pub prompt: String,
	pub kind: FieldType,
	pub required: bool,
	pub unique: bool,
	pub read_only: bool,
	/// Range for numbers and dates (as text, Epi Info's Lower/Upper).
	pub lower: Option<String>,
	pub upper: Option<String>,
	pub max_length: Option<u32>,
	/// Option / legal values / comment legal choices, in order.
	pub group_columns: Option<usize>,
	pub choices: Vec<String>,
	/// A new record starts with the last record's value (Epi Info's
	/// "Repeat last value"): the same village, interviewer, date…
	pub repeat_last: bool,
	/// Position on the page, as fractions of its width and height (0..1).
	pub top: f64,
	pub left: f64,
	pub width: f64,
	pub height: f64,
	/// Related form fields: the form the button opens.
	pub related: Option<String>,
	/// Codes fields: the code table. The first row names the columns: this
	/// field, then the fields each other column fills; then one row per
	/// choice (its first cell is what is stored).
	pub code_table: Vec<Vec<String>>,
	/// Mirror fields: the field whose answer is shown.
	pub mirror_of: Option<String>,
	/// Grid fields: the table's columns, in order.
	pub grid: Vec<GridColumn>,
	/// The question's font (Epi Info 7's PromptFont…); `None` = not stored.
	pub prompt_font: Option<FontSpec>,
	/// A group box's fill (metaFields.BackgroundColor, .NET ARGB); `None` = none.
	pub background: Option<u32>,
	/// The font of what is typed, and of a label's text or a group's title
	/// (Epi Info 7's ControlFont…).
	pub control_font: Option<FontSpec>,
}

/// A font as Epi Info 7 stores it: family, style ("Regular", "Bold",
/// "Italic", "Bold, Italic") and size in points.
#[derive(Debug, Clone, PartialEq)]
pub struct FontSpec {
	pub family: String,
	pub style: String,
	pub size: f64,
}

impl FieldDef {
	/// The fonts to store: the field's own, or Sieben's standard one.
	fn fonts_or_standard(&self) -> (FontSpec, FontSpec) {
		let or = |f: &Option<FontSpec>| f.clone().unwrap_or_else(FontSpec::standard);
		(or(&self.prompt_font), or(&self.control_font))
	}
}

impl FontSpec {
	pub fn new(family: &str, style: &str, size: f64) -> FontSpec {
		FontSpec { family: family.into(), style: style.into(), size }
	}
	pub fn bold(&self) -> bool {
		self.style.to_ascii_lowercase().contains("bold")
	}
	pub fn italic(&self) -> bool {
		self.style.to_ascii_lowercase().contains("italic")
	}
	/// What Sieben stores for a new field when nothing else is chosen.
	pub fn standard() -> FontSpec {
		FontSpec::new("Noto Sans", "Regular", 10.0)
	}
	fn read(family: &Val, style: &Val, size: &Val) -> Option<FontSpec> {
		let size = size.real().filter(|s| s.is_finite() && *s > 0.0)?;
		Some(FontSpec {
			family: family.text().unwrap_or_else(|| "Noto Sans".into()),
			style: style.text().unwrap_or_else(|| "Regular".into()),
			size,
		})
	}
}

/// A page's background (Epi Info 7's metaBackgrounds and metaImages):
/// a colour, an image, or both.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Background {
	/// 0xAARRGGBB as .NET's Color.ToArgb() keeps it; `None` = the window's colour.
	pub color: Option<u32>,
	/// The image file's bytes (PNG, JPEG…).
	pub image: Option<Vec<u8>>,
	/// "None" (top left), "Tile", "Stretch" or "Center".
	pub layout: String,
}

/// A column of a Grid field.
#[derive(Debug, Clone, PartialEq)]
pub struct GridColumn {
	/// The column's name in the grid's data table.
	pub name: String,
	/// Its heading.
	pub text: String,
	/// Text, Number, Date, YesNo or LegalValues.
	pub kind: FieldType,
	/// LegalValues columns: the choices.
	pub choices: Vec<String>,
}

impl FieldDef {
	pub fn new(name: &str, prompt: &str, kind: FieldType) -> FieldDef {
		FieldDef {
			prompt_position: None,
			name: name.into(),
			prompt: prompt.into(),
			kind,
			required: false,
			unique: false,
			read_only: false,
			lower: None,
			upper: None,
			max_length: None,
			group_columns: None,
			choices: Vec::new(),
			repeat_last: false,
			top: 0.0,
			left: 0.0,
			width: 0.3,
			height: 0.04,
			related: None,
			code_table: Vec::new(),
			mirror_of: None,
			grid: Vec::new(),
			prompt_font: None,
			control_font: None,
			background: None,
		}
	}
}

/// A Codes field stores its columns as field ids ("#12"): put the field
/// names in their place.
fn name_code_columns(fields: &mut [StoredField]) {
	let names: Vec<(i64, String)> =
		fields.iter().map(|f| (f.field_id, f.def.name.clone())).collect();
	for f in fields.iter_mut().filter(|f| f.def.kind == FieldType::Codes) {
		let Some(head) = f.def.code_table.first_mut() else { continue };
		for h in head.iter_mut().skip(1) {
			let id = h.strip_prefix('#').and_then(|x| x.parse::<i64>().ok());
			if let Some((_, n)) = names.iter().find(|(fid, _)| Some(*fid) == id) {
				*h = n.clone();
			}
		}
	}
}

#[cfg(test)]
mod time_tests {
	#[test]
	fn times() {
		use super::parse_time as t;
		assert_eq!(t("9:5").as_deref(), Some("09:05"));
		assert_eq!(t("0905").as_deref(), Some("09:05"));
		assert_eq!(t("21.30").as_deref(), Some("21:30"));
		assert_eq!(t("9:05 pm").as_deref(), Some("21:05"));
		assert_eq!(t("12:10am").as_deref(), Some("00:10"));
		assert_eq!(t("12 pm").as_deref(), Some("12:00"));
		assert_eq!(t("14").as_deref(), Some("14:00"));
		assert_eq!(t("25:00"), None);
		assert_eq!(t("13 pm"), None);
		assert_eq!(t("noon"), None);
	}
}

/// A grid's data table, as Epi Info names it: form, page, grid.
fn grid_table(form: &Form, page_id: i64, grid: &str) -> String {
	format!("{}{page_id}{grid}", form.name)
}

/// Option, legal-values and comment-legal fields need their choices.
fn check_choices(def: &FieldDef) -> Result<(), DataError> {
	if matches!(def.kind, FieldType::Option | FieldType::LegalValues | FieldType::CommentLegal)
		&& def.choices.is_empty()
	{
		return Err(DataError::Format(format!("{} needs its list of choices", def.name)));
	}
	Ok(())
}

/// Before anything is saved: a Mirror's field and a Codes table's fields
/// must be on the form.
fn check_links(form: &Form, def: &FieldDef) -> Result<(), DataError> {
	match def.kind {
		FieldType::Mirror => {
			let src = def
				.mirror_of
				.as_deref()
				.filter(|s| !s.trim().is_empty())
				.ok_or_else(|| {
					DataError::Format(format!(
						"{}: choose the field it shows",
						def.name
					))
				})?;
			if form.field(src).is_none() {
				return Err(DataError::Format(format!(
					"{}: there is no field {src} to show",
					def.name
				)));
			}
		}
		FieldType::Codes => {
			let head = def.code_table.first().ok_or_else(|| {
				DataError::Format(format!("{} needs its code table", def.name))
			})?;
			if let Some(m) = head.iter().skip(1).find(|h| form.field(h).is_none()) {
				return Err(DataError::Format(format!(
					"{}: there is no field {m} to fill (add it first)",
					def.name
				)));
			}
		}
		_ => {}
	}
	Ok(())
}

/// Whether field `i` sits beside the field before it on its page (the
/// same height, further right), as Epi Info lays forms out.
pub fn beside_previous(form: &Form, i: usize) -> bool {
	let f = &form.fields[i];
	let Some(prev) = form.fields[..i].iter().rev().find(|p| p.page_id == f.page_id) else {
		return false;
	};
	(f.def.top - prev.def.top).abs() < 0.015 && f.def.left > prev.def.left + 0.15
}

/// A field in a project, with where it lives.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredField {
	pub field_id: i64,
	pub page_id: i64,
	pub tab_index: i64,
	/// Original row on the designer canvas when a custom tab sequence is assigned.
	pub layout_index: Option<i64>,
	pub def: FieldDef,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Page {
	pub page_id: i64,
	pub name: String,
	pub position: i64,
	/// Set in Format > Background; `None` = plain page.
	pub background: Option<Background>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Form {
	pub paper: (i64, i64),
	pub landscape: bool,
	/// Page Setup's default prompt alignment: Horizontal puts a new field's
	/// box to the right of its question, Vertical (the default) below it.
	pub label_beside: bool,
	pub view_id: i64,
	pub name: String,
	/// Pages in order.
	pub pages: Vec<Page>,
	/// Fields in page order, then tab order.
	pub fields: Vec<StoredField>,
}

impl Form {
	pub fn field(&self, name: &str) -> Option<&StoredField> {
		self.fields.iter().find(|f| f.def.name.eq_ignore_ascii_case(name))
	}
	fn page_table(&self, page_id: i64) -> String {
		format!("{}{page_id}", self.name)
	}
}

/// An entered value.
#[derive(Debug, Clone, PartialEq)]
pub enum FieldValue {
	Missing,
	Text(String),
	Number(f64),
	Date(Date),
	DateTime(DateTime),
	Bool(bool),
	/// Option fields: the chosen position.
	Choice(i64),
	/// Image fields: the picture file's bytes.
	Image(Vec<u8>),
}

/// The largest picture an image field takes (bytes).
pub const MAX_IMAGE: usize = 10_000_000;

/// A record in the list of a form's records.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordId {
	pub unique_key: i64,
	pub global_id: String,
	pub deleted: bool,
	/// The parent record's GlobalRecordId (records of a related form).
	pub fkey: Option<String>,
}

/// Which column a permanent cascade delete matches on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteKey {
	GlobalRecordId,
	FKey,
}

/// One table's rows about to be removed: the stored table name, the key
/// column, and the key values.
#[derive(Debug, Clone, PartialEq)]
pub struct DeleteSet {
	pub table: String,
	pub key: DeleteKey,
	pub ids: Vec<String>,
}

/// The plan of a permanent cascade delete: the top form's records, the
/// related records (child forms) and grid rows it pulls in, and every
/// table and key to delete. Nothing is changed by planning.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CascadePlan {
	/// Records of the top form.
	pub records: usize,
	/// Related child-form records and grid rows it pulls in.
	pub related: usize,
	/// Every table and its keys to delete.
	pub sets: Vec<DeleteSet>,
}

/// The rows a permanent delete removes, table by table, for the PostgreSQL
/// backup CSVs (SQLite backs up the whole file instead).
#[derive(Debug, Clone, PartialEq)]
pub struct DeletedRows {
	pub table: String,
	pub columns: Vec<String>,
	pub rows: Vec<Vec<Val>>,
}

/// Check code cut into its top-level blocks (Field … End-Field, Record …
/// End-Record), each trimmed, sorted: two codes with the same blocks in
/// another order compare equal.
fn same_blocks(a: &str, b: &str) -> bool {
	fn blocks(code: &str) -> Vec<String> {
		let mut out = Vec::new();
		let mut cur = String::new();
		for line in code.lines().map(str::trim).filter(|l| !l.is_empty()) {
			cur.push_str(line);
			cur.push('\n');
			let up = line.to_ascii_uppercase();
			if up == "END-FIELD" || up == "END-RECORD" || up == "END-PAGE" {
				out.push(std::mem::take(&mut cur));
			}
		}
		if !cur.trim().is_empty() {
			out.push(cur);
		}
		out.sort();
		out
	}
	let (x, y) = (blocks(a), blocks(b));
	!y.is_empty() && x == y
}

/// The line above our designer's rules in a form's check code; what is
/// above it is Epi Info's own code, kept as it was.
pub const RULES_MARK: &str =
	"// Rules from the Epi Info Sieben designer (below this line; edit them there)";

/// A stored cell as the field's value (shared by load and load_all).
fn stored_value(kind: FieldType, v: Val) -> FieldValue {
	match (kind, v) {
		(_, Val::Null) => FieldValue::Missing,
		(FieldType::Number, Val::Real(x)) => FieldValue::Number(x),
		(FieldType::Number, Val::Int(i)) => FieldValue::Number(i as f64),
		(FieldType::Checkbox | FieldType::YesNo, Val::Int(i)) => FieldValue::Bool(i != 0),
		(FieldType::Option, Val::Int(i)) => FieldValue::Choice(i),
		(FieldType::Date, Val::Text(t)) => {
			match Date::parse(&t).or_else(|| DateTime::parse(&t).map(|d| d.date())) {
				Some(d) => FieldValue::Date(d),
				None => FieldValue::Text(t),
			}
		}
		(FieldType::DateTime, Val::Text(t)) => {
			DateTime::parse(&t).map_or(FieldValue::Text(t), FieldValue::DateTime)
		}
		(_, Val::Text(t)) => FieldValue::Text(t),
		(_, Val::Real(x)) => FieldValue::Number(x),
		(_, Val::Int(i)) => FieldValue::Number(i as f64),
		(FieldType::Image, Val::Blob(b)) => FieldValue::Image(b),
		(_, Val::Blob(_)) => FieldValue::Missing,
	}
}

fn q(name: &str) -> String {
	format!("\"{}\"", name.replace('"', "\"\""))
}

/// A random identifier in Epi Info's GUID form.
pub fn new_guid() -> String {
	use std::hash::{BuildHasher, Hasher};
	let mut words = [0u64; 2];
	for (k, w) in words.iter_mut().enumerate() {
		let mut h = std::collections::hash_map::RandomState::new().build_hasher();
		h.write_u128(
			std::time::SystemTime::now()
				.duration_since(std::time::UNIX_EPOCH)
				.map_or(0, |d| d.as_nanos()),
		);
		h.write_usize(k);
		*w = h.finish();
	}
	let b: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
	let hex = |r: std::ops::Range<usize>| {
		b[r].iter().map(|x| format!("{x:02x}")).collect::<String>()
	};
	format!("{}-{}-4{}-{}-{}", hex(0..4), hex(4..6), &hex(6..8)[1..], hex(8..10), hex(10..16))
}

fn now_text() -> String {
	let secs = std::time::SystemTime::now()
		.duration_since(std::time::UNIX_EPOCH)
		.map_or(0, |d| d.as_secs() as i64);
	DateTime { seconds: secs }.to_string()
}

fn logon() -> String {
	std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_default()
}

/// Names Epi Info keeps for itself.
const RESERVED: [&str; 9] = [
	"UniqueKey",
	"RecStatus",
	"GlobalRecordId",
	"FKEY",
	"FirstSaveLogonName",
	"FirstSaveTime",
	"LastSaveLogonName",
	"LastSaveTime",
	"Rec",
];

/// A field or form name Epi Info accepts: a letter, then letters, digits or _.
pub fn check_name(name: &str) -> Result<(), String> {
	let ok = name.chars().next().is_some_and(|c| c.is_alphabetic())
		&& name.chars().all(|c| c.is_alphanumeric() || c == '_')
		&& name.len() <= 64;
	if !ok {
		return Err(format!("\"{name}\" is not a valid name: start with a letter, then letters, digits or _ (no spaces)"));
	}
	if RESERVED.iter().any(|r| r.eq_ignore_ascii_case(name)) {
		return Err(format!("\"{name}\" is a name Epi Info keeps for itself"));
	}
	Ok(())
}

/// What a check-code rule does to its field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RuleKind {
	/// Show the field only while the expression holds.
	ShowIf = 0,
	/// The field's value is the expression (worked out, not typed).
	Calculate = 1,
	/// The expression must hold when the record is saved, else the message.
	Check = 2,
	/// A new record starts with the expression's value.
	Default = 3,
}

impl RuleKind {
	pub fn name(self) -> &'static str {
		match self {
			RuleKind::ShowIf => "show_if",
			RuleKind::Calculate => "calculate",
			RuleKind::Check => "check",
			RuleKind::Default => "default",
		}
	}
	pub fn from_name(s: &str) -> Option<RuleKind> {
		Some(match s {
			"show_if" => RuleKind::ShowIf,
			"calculate" => RuleKind::Calculate,
			"check" => RuleKind::Check,
			"default" => RuleKind::Default,
			_ => return None,
		})
	}
}

/// A check-code rule on a field.
#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
	pub field: String,
	pub kind: RuleKind,
	/// In Epi Info's expression language: `Ill = (+)`, `YEARS(DOB, Interview)`.
	pub expression: String,
	/// For checks: what to tell the person entering.
	pub message: String,
}

/// Whether `condition` mentions the field `name` (a whole word).
pub fn mentions(condition: &str, name: &str) -> bool {
	let mut word = String::new();
	for ch in condition.chars().chain(std::iter::once(' ')) {
		if ch.is_alphanumeric() || ch == '_' {
			word.push(ch);
		} else {
			if word.eq_ignore_ascii_case(name) {
				return true;
			}
			word.clear();
		}
	}
	false
}

/// `condition` with the whole word `from` replaced by `to` (outside quotes).
pub fn rename_in(condition: &str, from: &str, to: &str) -> String {
	let (mut out, mut word, mut quoted) = (String::new(), String::new(), false);
	for ch in condition.chars().chain(std::iter::once('\0')) {
		if !quoted && (ch.is_alphanumeric() || ch == '_') {
			word.push(ch);
			continue;
		}
		out.push_str(if word.eq_ignore_ascii_case(from) { to } else { &word });
		word.clear();
		if ch == '"' {
			quoted = !quoted;
		}
		if ch != '\0' {
			out.push(ch);
		}
	}
	out
}

/// The code of a comment-legal entry: "1- Male" → "1" (what Epi Info stores).
pub fn comment_code(entry: &str) -> &str {
	entry.split_once('-').map_or(entry, |(c, _)| c).trim()
}

/// Check an entered value against the field's rules: required, range,
/// length, choices. `Ok` for a valid (or allowed missing) value.
pub fn validate(def: &FieldDef, v: &FieldValue) -> Result<(), String> {
	let label = if def.prompt.is_empty() { def.name.clone() } else { def.prompt.clone() };
	if matches!(v, FieldValue::Missing)
		|| matches!(v, FieldValue::Text(t) if t.trim().is_empty())
	{
		return if def.required { Err(format!("{label} is required")) } else { Ok(()) };
	}
	match (def.kind, v) {
		(FieldType::Number, FieldValue::Number(x)) => {
			let lo = def.lower.as_deref().and_then(|s| s.trim().parse::<f64>().ok());
			let hi = def.upper.as_deref().and_then(|s| s.trim().parse::<f64>().ok());
			if lo.is_some_and(|l| *x < l) || hi.is_some_and(|h| *x > h) {
				return Err(format!(
					"{label} must be between {} and {}",
					def.lower.as_deref().unwrap_or("…"),
					def.upper.as_deref().unwrap_or("…")
				));
			}
		}
		(FieldType::Date, FieldValue::Date(d)) => {
			let lo = def.lower.as_deref().and_then(Date::parse_limit);
			let hi = def.upper.as_deref().and_then(Date::parse_limit);
			if lo.is_some_and(|l| *d < l) || hi.is_some_and(|h| *d > h) {
				return Err(format!(
					"{label} must be between {} and {}",
					def.lower.as_deref().unwrap_or("…"),
					def.upper.as_deref().unwrap_or("…")
				));
			}
		}
		(
			FieldType::Text | FieldType::Uppercase | FieldType::Multiline,
			FieldValue::Text(t),
		) => {
			if def.max_length.is_some_and(|m| t.chars().count() > m as usize) {
				return Err(format!(
					"{label} can be at most {} characters",
					def.max_length.unwrap_or(0)
				));
			}
		}
		(FieldType::CommentLegal, FieldValue::Text(t)) => {
			if !def.choices.iter().any(|c| c == t || comment_code(c) == t.trim()) {
				return Err(format!(
					"{label}: \"{t}\" is not one of the allowed values"
				));
			}
		}
		(FieldType::LegalValues, FieldValue::Text(t)) => {
			if !def.choices.iter().any(|c| c == t) {
				return Err(format!(
					"{label}: \"{t}\" is not one of the allowed values"
				));
			}
		}
		(FieldType::Option, FieldValue::Choice(i)) => {
			if *i < 0 || *i as usize >= def.choices.len() {
				return Err(format!("{label}: choose one of the options"));
			}
		}
		(FieldType::DateTime, FieldValue::DateTime(_))
		| (FieldType::Checkbox | FieldType::YesNo, FieldValue::Bool(_)) => {}
		(FieldType::Time | FieldType::Phone | FieldType::AutoId, FieldValue::Text(_)) => {}
		(FieldType::Codes, FieldValue::Text(t)) => {
			if def.code_table.len() > 1
				&& !def.code_table
					.iter()
					.skip(1)
					.any(|r| r.first().is_some_and(|c| c.trim() == t.trim()))
			{
				return Err(format!("{label}: \"{t}\" is not in its code table"));
			}
		}
		(FieldType::Image, FieldValue::Image(b)) => {
			if b.len() > MAX_IMAGE {
				return Err(format!(
					"{}: the picture is {} MB; at most {} MB",
					def.name,
					b.len() / 1_000_000,
					MAX_IMAGE / 1_000_000
				));
			}
		}
		(k, other) => {
			return Err(format!("{label}: a {} field cannot hold {other:?}", k.label()))
		}
	}
	Ok(())
}

/// Turn typed text into a field's value (for entry boxes): numbers, dates
/// in YYYY-MM-DD (or the other forms Date::parse knows), Yes/No.
/// "9:5", "0905", "09.05", "9:05 pm" → "09:05" / "21:05".
pub fn parse_time(t: &str) -> Option<String> {
	let l = t.trim().to_ascii_lowercase();
	let (body, pm, am) = if let Some(b) = l.strip_suffix("pm") {
		(b.trim(), true, false)
	} else if let Some(b) = l.strip_suffix("am") {
		(b.trim(), false, true)
	} else {
		(l.as_str(), false, false)
	};
	let (h, m) = match body.split_once([':', '.']) {
		Some((h, m)) => (h.trim().parse::<u32>().ok()?, m.trim().parse::<u32>().ok()?),
		None if body.len() == 4 && body.chars().all(|c| c.is_ascii_digit()) => {
			(body[..2].parse().ok()?, body[2..].parse().ok()?)
		}
		None => (body.parse().ok()?, 0),
	};
	let h = match (pm, am, h) {
		(true, _, 1..=11) => h + 12,
		(_, true, 12) => 0,
		(true | false, _, h) if (pm || am) && !(1..=12).contains(&h) => return None,
		_ => h,
	};
	(h < 24 && m < 60).then(|| format!("{h:02}:{m:02}"))
}

pub fn parse_entry(kind: FieldType, text: &str) -> Result<FieldValue, String> {
	let t = text.trim();
	if t.is_empty() {
		// a checkbox not ticked is No, as Epi Info 7 stores it (0, never
		// empty); every other kind left empty is missing
		if kind == FieldType::Checkbox {
			return Ok(FieldValue::Bool(false));
		}
		return Ok(FieldValue::Missing);
	}
	match kind {
		FieldType::Number => t
			.parse::<f64>()
			.map(FieldValue::Number)
			.map_err(|_| format!("\"{t}\" is not a number")),
		FieldType::Date => Date::parse(t).map(FieldValue::Date).ok_or_else(|| {
			format!("\"{t}\" is not a real date: check the day and month")
		}),
		FieldType::DateTime => {
			DateTime::parse(t).map(FieldValue::DateTime).ok_or_else(|| {
				format!("\"{t}\" is not a real date and time: check the day, month and HH:MM")
			})
		}
		FieldType::Time => parse_time(t)
			.map(FieldValue::Text)
			.ok_or_else(|| format!("\"{t}\" is not a time (e.g. 14:30)")),
		FieldType::Phone => {
			let digits = t.chars().filter(|c| c.is_ascii_digit()).count();
			if t.chars().all(|c| c.is_ascii_digit() || " +-()".contains(c))
				&& (3..=20).contains(&digits)
			{
				Ok(FieldValue::Text(
					t.split_whitespace().collect::<Vec<_>>().join(" "),
				))
			} else {
				Err(format!("\"{t}\" is not a phone number (digits, spaces, + - ( ) only)"))
			}
		}
		FieldType::Checkbox | FieldType::YesNo => match t.to_ascii_lowercase().as_str() {
			"yes" | "y" | "1" | "true" | "(+)" => Ok(FieldValue::Bool(true)),
			"no" | "n" | "0" | "false" | "(-)" => Ok(FieldValue::Bool(false)),
			_ => Err(format!("\"{t}\": answer Yes or No")),
		},
		FieldType::Uppercase => Ok(FieldValue::Text(t.to_uppercase())),
		FieldType::Option => t
			.parse::<i64>()
			.map(FieldValue::Choice)
			.map_err(|_| "choose one of the options".into()),
		FieldType::Label => Ok(FieldValue::Missing),
		_ => Ok(FieldValue::Text(text.to_string())),
	}
}

/// A field's lists as stored: (List, SourceTableName, column).
type StoredLists = (Option<String>, Option<String>, Option<String>);

pub mod base;
mod keep;
pub mod offline;
mod package;
pub use keep::{FormMerge, ImportRules, MergeReport};
pub use package::PackageChoice;

pub struct Project {
	/// The file, or the postgresql:// address.
	pub path: PathBuf,
	db: Db,
}

const META: &str = "CREATE TABLE metaDbInfo (ProjectId TEXT NOT NULL, ProjectLocation TEXT NOT NULL, ProjectName TEXT NOT NULL, EpiVersion TEXT NOT NULL, Purpose INTEGER NOT NULL);
     CREATE TABLE metaViews (ViewId INTEGER PRIMARY KEY, Name TEXT NOT NULL UNIQUE COLLATE NOCASE, IsRelatedView INTEGER NOT NULL DEFAULT 0,
        CheckCode TEXT, CheckCodeBefore TEXT, CheckCodeAfter TEXT, RecordCheckCodeBefore TEXT, RecordCheckCodeAfter TEXT, CheckCodeVariableDefinitions TEXT,
        Width INTEGER, Height INTEGER, Orientation TEXT NOT NULL DEFAULT 'Portrait', LabelAlign TEXT NOT NULL DEFAULT 'Vertical',
        EIWSOrganizationKey TEXT, EIWSFormId TEXT, EWEOrganizationKey TEXT, EWEFormId TEXT);
     CREATE TABLE metaPages (PageId INTEGER PRIMARY KEY, Name TEXT NOT NULL, Position INTEGER NOT NULL, CheckCodeBefore TEXT, CheckCodeAfter TEXT,
        BackgroundId INTEGER NOT NULL DEFAULT 0, ViewId INTEGER NOT NULL);
     CREATE TABLE metaFields (FieldId INTEGER PRIMARY KEY, UniqueId TEXT, Name TEXT NOT NULL, PromptText TEXT,
        ControlFontFamily TEXT, ControlFontStyle TEXT, ControlFontSize REAL,
        ControlTopPositionPercentage REAL, ControlLeftPositionPercentage REAL, ControlHeightPercentage REAL, ControlWidthPercentage REAL,
        TabIndex INTEGER, HasTabStop INTEGER NOT NULL DEFAULT 1, PromptFontFamily TEXT, PromptFontStyle TEXT, PromptFontSize REAL, PromptScriptName TEXT,
        PromptTopPositionPercentage REAL, PromptLeftPositionPercentage REAL, ControlScriptName TEXT,
        ShouldRepeatLast INTEGER NOT NULL DEFAULT 0, IsRequired INTEGER NOT NULL DEFAULT 0, IsReadOnly INTEGER NOT NULL DEFAULT 0,
        ShouldRetainImageSize INTEGER NOT NULL DEFAULT 0, MaxLength INTEGER, Lower TEXT, Upper TEXT, Pattern TEXT,
        ShowTextOnRight INTEGER NOT NULL DEFAULT 0, CheckCodeBefore TEXT, CheckCodeAfter TEXT, RelateCondition TEXT,
        ShouldReturnToParent INTEGER NOT NULL DEFAULT 0, SourceTableName TEXT, CodeColumnName TEXT, TextColumnName TEXT,
        Sort INTEGER NOT NULL DEFAULT 0, IsExclusiveTable INTEGER NOT NULL DEFAULT 0, DataTableName TEXT, SourceFieldId INTEGER,
        FieldTypeId INTEGER NOT NULL, RelatedViewId INTEGER, List TEXT, BackgroundColor INTEGER, ViewId INTEGER NOT NULL, PageId INTEGER,
        IsEncrypted INTEGER NOT NULL DEFAULT 0, ManualPlacement INTEGER, LayoutIndex INTEGER);";

const RULES: &str = "CREATE TABLE IF NOT EXISTS metaRules (ViewId INTEGER NOT NULL, FieldName TEXT NOT NULL COLLATE NOCASE, Kind TEXT NOT NULL,
       Expression TEXT NOT NULL, Message TEXT, PRIMARY KEY (ViewId, FieldName, Kind));";

fn txt(v: &Val) -> String {
	v.text().unwrap_or_default()
}

impl Project {
	/// Create a new project: a file (it must not exist yet), or in a
	/// PostgreSQL database (postgresql://…; it must not hold one yet).
	pub fn create(path: &Path, name: &str) -> Result<Project, DataError> {
		Self::create_with(path, name, |_| Ok(()))
	}

	/// Create the schema and all starter forms together.
	pub fn create_with(
		path: &Path,
		name: &str,
		init: impl FnOnce(&mut Project) -> Result<(), DataError>,
	) -> Result<Project, DataError> {
		let loc = path.to_string_lossy().to_string();
		let db = if crate::db::is_url(&loc) {
			let db = Db::postgres(&loc)?;
			if db.has_table("metaViews")? {
				return Err(DataError::Format(
					"this database already holds an Epi Info project: open it instead".into(),
				));
			}
			db
		} else {
			if path.exists() {
				return Err(DataError::Format(format!(
					"\"{}\" already exists",
					path.display()
				)));
			}
			if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
				std::fs::create_dir_all(dir)
					.map_err(|e| DataError::Format(e.to_string()))?;
			}
			std::fs::File::create_new(path)?;
			Db::sqlite(path)?
		};
		let local = !db.is_pg();
		let make = || -> Result<Project, DataError> {
			let mut project = Project { path: path.to_path_buf(), db };
			project.db.batch("BEGIN")?;
			project.db.in_transaction.set(true);
			project.db.batch(META)?;
			if !local {
				project.db.batch(offline::SETTINGS)?;
				project.db.batch(offline::CONFLICTS)?;
			}
			let location = if local {
				path.parent().map(|p| p.display().to_string()).unwrap_or_default()
			} else {
				"PostgreSQL".into()
			};
			project.db.exec(
				"INSERT INTO metaDbInfo VALUES (?1, ?2, ?3, '7.2 (Epi Info Rust rebuild)', 0)",
				&vals![format!("{{{}}}", new_guid().to_uppercase()), location, name],
			)?;
			init(&mut project)?;
			project.db.batch("COMMIT")?;
			project.db.in_transaction.set(false);
			Ok(project)
		};
		let result = make();
		if local && result.is_err() {
			let _ = std::fs::remove_file(path);
		}
		result
	}

	/// Import an Epi Info 7 Access project (.mdb) as a new SQLite project at
	/// `dest`, with its forms, fields and records, ready for entry.
	pub fn import_mdb(mdb: &Path, dest: &Path) -> Result<Project, DataError> {
		if crate::db::is_url(&dest.to_string_lossy()) {
			return Err(DataError::Format(
				"import into a project file (.db) first; copying into PostgreSQL comes later"
					.into(),
			));
		}
		if dest.exists() {
			return Err(DataError::Format(format!(
				"\"{}\" already exists",
				dest.display()
			)));
		}
		// A .prj project keeps its data beside it (EI7's default layout).
		let data = if mdb
			.extension()
			.and_then(|e| e.to_str())
			.is_some_and(|e| e.eq_ignore_ascii_case("prj"))
		{
			crate::open::prj_data(mdb)?
		} else {
			mdb.to_path_buf()
		};
		let m = crate::mdb::MdbProject::open(&data)?;
		if let Some(dir) = dest.parent().filter(|d| !d.as_os_str().is_empty()) {
			std::fs::create_dir_all(dir)
				.map_err(|e| DataError::Format(e.to_string()))?;
		}
		std::fs::copy(m.sqlite_file(), dest)
			.map_err(|e| DataError::Format(e.to_string()))?;
		let p = Project::open(dest).inspect_err(|_| {
			let _ = std::fs::remove_file(dest);
		})?;
		p.upgrade()?;
		// Access projects already carry explicit canvas positions.
		p.mark_positioned_fields()?;
		p.plain_dates()?;
		Ok(p)
	}

	/// Access keeps a date as a date and time ("1995-07-04 00:00:00"); a
	/// Date field keeps only the day, as Sieben saves it, so one column
	/// never holds the same kind of value two ways.
	fn plain_dates(&self) -> Result<(), DataError> {
		for name in self.form_names()? {
			let form = self.form(&name)?;
			for f in form.fields.iter().filter(|f| f.def.kind == FieldType::Date) {
				let table = form.page_table(f.page_id);
				if !self.db
					.columns(&table)
					.unwrap_or_default()
					.iter()
					.any(|c| c.eq_ignore_ascii_case(&f.def.name))
				{
					continue;
				}
				let col = format!("\"{}\"", f.def.name.replace('"', "\"\""));
				self.db.exec(
					&format!("UPDATE \"{table}\" SET {col} = substr({col}, 1, 10) WHERE {col} LIKE '____-__-__ 00:00:00'"),
					&[],
				)?;
			}
		}
		Ok(())
	}

	fn mark_positioned_fields(&self) -> Result<(), DataError> {
		self.db.exec("UPDATE metaFields SET ManualPlacement = 1 WHERE ControlLeftPositionPercentage IS NOT NULL AND ControlTopPositionPercentage IS NOT NULL", &[])?;
		Ok(())
	}

	/// Bring an older project's layout and save-time columns up to date.
	fn upgrade(&self) -> Result<(), DataError> {
		match self.number_ids() {
			// a project on read-only storage can still be looked at
			Err(e) if !e.to_string().contains("readonly") => return Err(e),
			_ => {}
		}
		let columns = self.db.columns("metaFields")?;
		let has = |name| columns.iter().any(|c| c.eq_ignore_ascii_case(name));
		let add_layout = !has("LayoutIndex");
		let add_placement = !has("ManualPlacement");
		if add_layout || add_placement {
			let tx = self.db.begin()?;
			if add_layout {
				self.db.batch(
					"ALTER TABLE metaFields ADD COLUMN LayoutIndex INTEGER",
				)?;
			}
			if add_placement {
				self.db.batch(
					"ALTER TABLE metaFields ADD COLUMN ManualPlacement INTEGER",
				)?;
				self.mark_positioned_fields()?;
			}
			tx.commit()?;
		}
		for f in self.form_names()? {
			let cols = self.db.columns(&f)?;
			let has = |c: &str| cols.iter().any(|x| x.eq_ignore_ascii_case(c));
			if !has("GlobalRecordId") {
				continue; // a form nobody has entered into: no data table yet
			}
			for c in [
				"FKEY",
				"FirstSaveLogonName",
				"FirstSaveTime",
				"LastSaveLogonName",
				"LastSaveTime",
			] {
				if !has(c) {
					self.db.batch(&format!(
						"ALTER TABLE {} ADD COLUMN {} TEXT;",
						q(&f),
						c
					))?;
				}
			}
			if self.is_shared() {
				self.sync_shared_sequence(&f)?;
			}
		}
		Ok(())
	}

	/// Projects imported from Access have plain id columns, so a new form,
	/// page or field would get no id. Make those columns number themselves,
	/// and give a form left without an id (Sieben 0.2.1) its id and a page.
	fn number_ids(&self) -> Result<(), DataError> {
		if self.is_shared() {
			return Ok(());
		}
		let mut unnumbered = Vec::new();
		let tx = self.db.begin()?;
		for (table, id) in [
			("metaViews", "ViewId"),
			("metaPages", "PageId"),
			("metaFields", "FieldId"),
			("metaGridColumns", "GridColumnId"),
			("metaImages", "ImageId"),
			("metaBackgrounds", "BackgroundId"),
		] {
			if !self.lacks_key(table, id)? {
				continue;
			}
			if table == "metaViews" {
				unnumbered =
					self.db.rows(
						"SELECT Name FROM metaViews WHERE ViewId IS NULL",
						&[],
					)?
					.iter()
					.map(|r| txt(&r[0]))
					.collect();
			}
			self.rebuild_with_key(table, id)?;
		}
		for form in unnumbered {
			if self.db.has_table(&form)? {
				self.create_page(&form, "Page 1")?;
			}
		}
		tx.commit()
	}

	/// A table whose id column is no key, though its ids could be one.
	fn lacks_key(&self, table: &str, id: &str) -> Result<bool, DataError> {
		let columns =
			self.db.rows("SELECT name, pk FROM pragma_table_info(?1)", &vals![table])?;
		let keyed = columns.iter().any(|c| c[1].int().unwrap_or(0) > 0);
		if keyed || !columns.iter().any(|c| txt(&c[0]).eq_ignore_ascii_case(id)) {
			return Ok(false);
		}
		let unusable = self.db.value(
			&format!("SELECT COUNT({id}) - COUNT(DISTINCT {id}) \
				+ COUNT(CASE WHEN typeof({id}) NOT IN ('integer', 'null') THEN 1 END) FROM {table}"),
			&[],
		)?;
		Ok(unusable.int() == Some(0))
	}

	fn rebuild_with_key(&self, table: &str, id: &str) -> Result<(), DataError> {
		let columns: Vec<String> = self
			.db
			.rows(
				"SELECT name, type, \"notnull\", dflt_value FROM pragma_table_info(?1)",
				&vals![table],
			)?
			.iter()
			.map(|c| {
				let name = txt(&c[0]);
				if name.eq_ignore_ascii_case(id) {
					return format!("{} INTEGER PRIMARY KEY", q(&name));
				}
				let mut column = format!("{} {}", q(&name), txt(&c[1]));
				if c[2].int() == Some(1) {
					column += " NOT NULL";
				}
				if let Some(default) = c[3].text() {
					column += &format!(" DEFAULT {default}");
				}
				column
			})
			.collect();
		self.db.batch(&format!(
			"CREATE TABLE sieben_rebuild ({});
			 INSERT INTO sieben_rebuild SELECT * FROM {table} ORDER BY {id} IS NULL, {id};
			 DROP TABLE {table};
			 ALTER TABLE sieben_rebuild RENAME TO {table};",
			columns.join(", ")
		))
	}

	/// Older shared projects supplied UniqueKey explicitly. Move their
	/// sequence past the existing records before using it for new ones.
	fn sync_shared_sequence(&self, table: &str) -> Result<(), DataError> {
		let table = q(table);
		let seq = "pg_get_serial_sequence(?1, 'uniquekey')::regclass";
		let behind = format!("SELECT COALESCE(pg_sequence_last_value({seq}), 0) < \
			COALESCE((SELECT MAX(UniqueKey) FROM {table}), 0)");
		if self.db.value(&behind, &vals![&table])?.int() != Some(1) {
			return Ok(());
		}
		let tx = self.db.begin()?;
		// Concurrent opens that both find a legacy sequence must not reset it twice.
		self.db.rows(
			&format!("SELECT pg_advisory_xact_lock({seq}::oid::bigint)::text"),
			&vals![&table],
		)?;
		self.db.value(
			&format!("SELECT setval({seq}, last_key) FROM \
			(SELECT MAX(UniqueKey) AS last_key FROM {table}) AS keys \
			WHERE last_key > COALESCE(pg_sequence_last_value({seq}), 0)"),
			&vals![&table],
		)?;
		tx.commit()
	}

	/// Open an existing project: a file, or a postgresql:// address.
	pub fn open(path: &Path) -> Result<Project, DataError> {
		let loc = path.to_string_lossy().to_string();
		let db = if crate::db::is_url(&loc) {
			Db::postgres(&loc)?
		} else {
			if !path.exists() {
				return Err(DataError::Format(format!(
					"there is no file at \"{}\"",
					path.display()
				)));
			}
			Db::sqlite(path)?
		};
		if !db.has_table("metaViews")? {
			let what = if db.is_pg() {
				"this database holds no Epi Info project yet (make one with New project)"
					.to_string()
			} else {
				format!(
					"\"{}\" is not an Epi Info project (no forms)",
					path.display()
				)
			};
			return Err(DataError::Format(what));
		}
		let p = Project { path: path.to_path_buf(), db };
		p.upgrade()?;
		Ok(p)
	}

	/// Whether the project is on a PostgreSQL server.
	pub fn is_shared(&self) -> bool {
		self.db.is_pg()
	}

	pub fn form_names(&self) -> Result<Vec<String>, DataError> {
		Ok(self.db
			.rows("SELECT Name FROM metaViews ORDER BY ViewId", &[])?
			.iter()
			.map(|r| txt(&r[0]))
			.collect())
	}

	/// Apply a group of project changes in one transaction.
	pub fn edit<T>(
		&mut self,
		apply: impl FnOnce(&mut Self) -> Result<T, DataError>,
	) -> Result<T, DataError> {
		let nested = self.db.in_transaction.get();
		self.db.batch(if nested { "SAVEPOINT project_edit" } else { "BEGIN" })?;
		self.db.in_transaction.set(true);
		let result = apply(self).and_then(|value| {
			self.db.batch(if nested { "RELEASE project_edit" } else { "COMMIT" })?;
			Ok(value)
		});
		if result.is_err() {
			let _ = self.db.batch(if nested {
				"ROLLBACK TO project_edit; RELEASE project_edit"
			} else {
				"ROLLBACK"
			});
		}
		self.db.in_transaction.set(nested);
		result
	}

	/// Add a form with one page ("Page 1"); its data tables are made.
	pub fn add_form(&mut self, name: &str) -> Result<Form, DataError> {
		self.create_form(name)
	}

	fn create_form(&self, name: &str) -> Result<Form, DataError> {
		check_name(name).map_err(DataError::Format)?;
		if self.form_names()?.iter().any(|f| f.eq_ignore_ascii_case(name)) {
			return Err(DataError::Format(format!(
				"there is already a form called \"{name}\""
			)));
		}
		let tx = self.db.begin()?;
		self.db.exec(
			"INSERT INTO metaViews (Name, Width, Height) VALUES (?1, 780, 1016)",
			&vals![name],
		)?;
		self.db.batch(&format!(
			"CREATE TABLE {} (UniqueKey INTEGER PRIMARY KEY AUTOINCREMENT, RECSTATUS INTEGER NOT NULL DEFAULT 1, GlobalRecordId TEXT NOT NULL UNIQUE,
              FKEY TEXT, FirstSaveLogonName TEXT, FirstSaveTime TEXT, LastSaveLogonName TEXT, LastSaveTime TEXT);",
			q(name)
		))?;
		self.grant_clinic_record_access(name, true)?;
		tx.commit()?;
		self.create_page(name, "Page 1")?;
		self.form(name)
	}

	/// Add a page at the end of a form.
	pub fn add_page(&mut self, form: &str, page_name: &str) -> Result<Page, DataError> {
		self.create_page(form, page_name)
	}

	fn create_page(&self, form: &str, page_name: &str) -> Result<Page, DataError> {
		let view: i64 = self.view_id(form)?;
		let tx = self.db.begin()?;
		let position = self
			.db
			.value("SELECT COUNT(*) FROM metaPages WHERE ViewId = ?1", &vals![view])?
			.int()
			.unwrap_or(0);
		let page_id = self.db.insert(
			"INSERT INTO metaPages (Name, Position, ViewId) VALUES (?1, ?2, ?3)",
			&vals![page_name, position, view],
			"PageId",
		)?;
		let fname = txt(&self
			.db
			.value("SELECT Name FROM metaViews WHERE ViewId = ?1", &vals![view])?);
		let table = format!("{fname}{page_id}");
		self.db.batch(&format!(
			"CREATE TABLE {} (GlobalRecordId TEXT PRIMARY KEY);",
			q(&table)
		))?;
		self.grant_clinic_record_access(&table, false)?;
		// existing records get an (empty) row on the new page
		self.db.exec(
			&format!(
				"INSERT INTO {} (GlobalRecordId) SELECT GlobalRecordId FROM {}",
				q(&table),
				q(&fname)
			),
			&[],
		)?;
		tx.commit()?;
		Ok(Page { page_id, name: page_name.into(), position, background: None })
	}

	fn view_id(&self, form: &str) -> Result<i64, DataError> {
		self.db.value(
			"SELECT ViewId FROM metaViews WHERE lower(Name) = lower(?1)",
			&vals![form],
		)?
		.int()
		.ok_or_else(|| {
			DataError::Format(format!("no form called \"{form}\" in this project"))
		})
	}

	/// The data column after an edit: dropped and re-added when the type
	/// changed, renamed when only the name did.
	fn change_data_column(
		&self,
		table: &str,
		old: &FieldDef,
		def: &FieldDef,
		(renamed, retyped): (bool, bool),
	) -> Result<(), DataError> {
		if retyped {
			if old.kind.has_data() {
				self.db.batch(&format!(
					"ALTER TABLE {} DROP COLUMN {};",
					q(table),
					q(&old.name)
				))?;
			}
			if def.kind.has_data() {
				self.db.batch(&format!(
					"ALTER TABLE {} ADD COLUMN {} {};",
					q(table),
					q(&def.name),
					def.kind.sql_type()
				))?;
			}
		} else if renamed && def.kind.has_data() {
			self.db.batch(&format!(
				"ALTER TABLE {} RENAME COLUMN {} TO {};",
				q(table),
				q(&old.name),
				q(&def.name)
			))?;
		}
		Ok(())
	}

	/// Add a field to a page (at the end of the tab order).
	pub fn add_field(
		&mut self,
		form: &str,
		page_id: i64,
		def: &FieldDef,
	) -> Result<StoredField, DataError> {
		self.create_field(form, page_id, def, None)
	}

	/// Paste or restore a set of fields as one edit, including their data tables.
	pub fn add_fields<'a>(
		&self,
		form: &str,
		fields: impl IntoIterator<Item = (i64, &'a FieldDef)>,
	) -> Result<Vec<StoredField>, DataError> {
		let tx = self.db.begin()?;
		let mut made = Vec::new();
		for (page, def) in fields {
			made.push(self.create_field(form, page, def, None)?);
		}
		tx.commit()?;
		Ok(made)
	}

	/// Restore a canvas history step with its original field references and navigation order.
	pub fn restore_fields(&self, form: &str, fields: &[StoredField]) -> Result<(), DataError> {
		let tx = self.db.begin()?;
		for field in fields {
			self.create_field(form, field.page_id, &field.def, Some(field))?;
		}
		tx.commit()
	}

	fn validate_new_field(
		&self,
		form: &str,
		page_id: i64,
		def: &FieldDef,
	) -> Result<(Form, Option<i64>), DataError> {
		check_name(&def.name).map_err(DataError::Format)?;
		let f = self.form(form)?;
		if f.field(&def.name).is_some() {
			return Err(DataError::Format(format!(
				"there is already a field called \"{}\" in {}",
				def.name, f.name
			)));
		}
		if !f.pages.iter().any(|p| p.page_id == page_id) {
			return Err(DataError::Format(format!(
				"form {} has no page {page_id}",
				f.name
			)));
		}
		check_choices(def)?;
		let related_id = self.related_view(&f, def)?;
		check_links(&f, def)?;
		Ok((f, related_id))
	}

	fn create_field(
		&self,
		form: &str,
		page_id: i64,
		def: &FieldDef,
		restore: Option<&StoredField>,
	) -> Result<StoredField, DataError> {
		let (f, related_id) = self.validate_new_field(form, page_id, def)?;
		let page_fields = || f.fields.iter().filter(|x| x.page_id == page_id);
		let tab = restore.map_or_else(
			|| page_fields().map(|x| x.tab_index + 1).max().unwrap_or(1),
			|f| f.tab_index,
		);
		// no position given: below the page's last field
		let mut def = def.clone();
		if restore.is_none() && def.prompt_position.is_none() && def.top <= 0.0 {
			def.top = page_fields().map(|x| x.def.top).fold(0.0, f64::max) + 0.05;
		}
		let def = &def;
		let (px, py) = def.prompt_position.unwrap_or(((def.left - 0.25).max(0.0), def.top));
		let (prompt_font, control_font) = def.fonts_or_standard();
		let tx = self.db.begin()?;
		// lists: option fields keep theirs in List; legal values and comment
		// legal in a code table, as Epi Info does
		let (list, source, column) = self.store_choices(&f.name, def)?;
		let field_id = self.db.insert(
			"INSERT INTO metaFields (UniqueId, Name, PromptText, ControlFontFamily, ControlFontStyle, ControlFontSize,
                ControlTopPositionPercentage, ControlLeftPositionPercentage, ControlHeightPercentage, ControlWidthPercentage,
                TabIndex, PromptFontFamily, PromptFontStyle, PromptFontSize, PromptTopPositionPercentage, PromptLeftPositionPercentage,
                IsRequired, IsReadOnly, MaxLength, Lower, Upper, SourceTableName, CodeColumnName, TextColumnName,
                DataTableName, FieldTypeId, List, ViewId, PageId, ShouldRepeatLast, ManualPlacement)
             VALUES (?1, ?2, ?3, ?25, ?26, ?27, ?4, ?5, ?6, ?7, ?8, ?28, ?29, ?30, ?23, ?9,
                ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?24)",
			&vals![
				format!("{{{}}}", new_guid().to_uppercase()),
				&def.name,
				&def.prompt,
				def.top,
				def.left,
				def.height,
				def.width,
				tab,
				px,
				def.required,
				def.read_only,
				def.max_length,
				&def.lower,
				&def.upper,
				source,
				column,
				&f.name,
				def.kind as i64,
				list,
				f.view_id,
				page_id,
				def.repeat_last,
				py,
				def.prompt_position.is_some(),
				&control_font.family,
				&control_font.style,
				control_font.size,
				&prompt_font.family,
				&prompt_font.style,
				prompt_font.size
			],
			"FieldId",
		)?;
		// Reconnect older layout steps and mirror references before storing any
		// dependent metadata. A conflicting primary key rolls the whole restore back.
		let field_id = if let Some(old) = restore {
			self.db.exec("UPDATE metaFields SET FieldId = ?1, LayoutIndex = ?2 WHERE FieldId = ?3",
				&vals![old.field_id, old.layout_index, field_id])?;
			old.field_id
		} else {
			field_id
		};
		if def.background.is_some() {
			self.write_fonts(field_id, def)?;
		}
		if let Some(r) = related_id {
			self.db.exec(
				"UPDATE metaFields SET RelatedViewId = ?1 WHERE FieldId = ?2",
				&vals![r, field_id],
			)?;
			self.db.exec(
				"UPDATE metaViews SET IsRelatedView = 1 WHERE ViewId = ?1",
				&vals![r],
			)?;
		}
		if def.kind.has_data() {
			self.db.batch(&format!(
				"ALTER TABLE {} ADD COLUMN {} {};",
				q(&f.page_table(page_id)),
				q(&def.name),
				def.kind.sql_type()
			))?;
		}
		if def.unique {
			self.unique_index(&f.page_table(page_id), field_id, &def.name)?;
		}
		tx.commit()?;
		self.store_fills(&f.name, field_id, def)?;
		Ok(StoredField {
			field_id,
			page_id,
			tab_index: tab,
			layout_index: restore.and_then(|f| f.layout_index),
			def: def.clone(),
		})
	}

	/// One metaFields row (as `form` selects it) as a field; `None` for a
	/// field type this program does not know.
	fn stored_field(
		&self,
		r: &[Val],
		unique: &std::collections::HashSet<i64>,
	) -> Result<Option<StoredField>, DataError> {
		let Some(kind) = FieldType::from_id(r[5].int().unwrap_or(0)) else {
			return Ok(None);
		};
		let opt = |v: &Val| v.text();
		let (list, src, col) = (opt(&r[11]), opt(&r[12]), opt(&r[13]));
		let choices = match kind {
			FieldType::Option | FieldType::Group => list
				.as_deref()
				.map(|l| {
					l.split("||")
						.next()
						.unwrap_or("")
						.split(',')
						.map(|s| s.trim().to_string())
						.filter(|s| !s.is_empty())
						.collect()
				})
				.unwrap_or_default(),
			FieldType::LegalValues | FieldType::CommentLegal => {
				match (src, col.clone()) {
					(Some(t), Some(c)) => {
						self.db.rows(
							&format!("SELECT {} FROM {}", q(&c), q(&t)),
							&[],
						)?
						.iter()
						.filter_map(|x| x[0].text())
						.collect()
					}
					_ => Vec::new(),
				}
			}
			_ => Vec::new(),
		};
		Ok(Some(StoredField {
			field_id: r[0].int().unwrap_or(0),
			page_id: r[1].int().unwrap_or(0),
			tab_index: r[2].int().unwrap_or(0),
			layout_index: r[25].int(),
			def: FieldDef {
				// a check box from Epi Info 7 has no question of its own: its
				// text is drawn beside the box, so it stands where the box is
				prompt_position: placed(r, kind).then(|| {
					match (r[23].real(), r[24].real()) {
						(None, None) if kind == FieldType::Checkbox => (
							r[15].real().unwrap_or(0.0),
							r[14].real().unwrap_or(0.0),
						),
						(x, y) => (x.unwrap_or(0.0), y.unwrap_or(0.0)),
					}
				}),
				name: txt(&r[3]),
				prompt: txt(&r[4]),
				kind,
				unique: unique.contains(&r[0].int().unwrap_or(0)),
				required: r[6].int().unwrap_or(0) != 0,
				read_only: r[7].int().unwrap_or(0) != 0,
				lower: opt(&r[8]),
				upper: opt(&r[9]),
				max_length: r[10]
					.int()
					.filter(|x| *x > 0)
					.and_then(|x| u32::try_from(x).ok()),
				group_columns: list
					.as_deref()
					.and_then(|v| v.split_once("||columns="))
					.and_then(|(_, n)| n.parse().ok())
					.filter(|n| (1..=3).contains(n)),
				choices,
				repeat_last: r[19].int().unwrap_or(0) != 0,
				mirror_of: if kind == FieldType::Mirror {
					r[21].text()
				} else {
					None
				},
				grid: if kind == FieldType::Grid {
					self.grid_columns(r[0].int().unwrap_or(0))?
				} else {
					Vec::new()
				},
				code_table: match (kind, &r[12].text(), &r[20].text()) {
					(FieldType::Codes, Some(t), cond) => self.code_table(
						t,
						col.as_deref(),
						cond.as_deref().unwrap_or(""),
					)?,
					_ => Vec::new(),
				},
				top: r[14].real().unwrap_or(0.0),
				left: r[15].real().unwrap_or(0.0),
				width: r[16].real().unwrap_or(0.3),
				height: r[17].real().unwrap_or(0.04),
				related: opt(&r[18]),
				prompt_font: FontSpec::read(&r[26], &r[27], &r[28]),
				control_font: FontSpec::read(&r[29], &r[30], &r[31]),
				// .NET keeps ARGB signed; 0 or a transparent colour = none
				background: r[32]
					.int()
					.map(|c| c as i32 as u32)
					.filter(|c| c >> 24 != 0),
			},
		}))
	}

	/// A form's pages and fields.
	pub fn form(&self, name: &str) -> Result<Form, DataError> {
		let form = self.load_form(name)?;
		self.ensure_data_tables(&form)?;
		Ok(form)
	}

	fn load_form(&self, name: &str) -> Result<Form, DataError> {
		let view_id = self.view_id(name)?;
		let setup = self.db.rows(
			"SELECT Name, Width, Height, Orientation, LabelAlign FROM metaViews WHERE ViewId = ?1",
			&vals![view_id],
		)?;
		let row = setup
			.first()
			.ok_or_else(|| DataError::Format("Form no longer exists".into()))?;
		let fname = txt(&row[0]);
		let dimension =
			|n: usize, fallback| row[n].int().filter(|&v| v > 0).unwrap_or(fallback);
		let paper = (dimension(1, 780), dimension(2, 1016));
		let landscape = txt(&row[3]).eq_ignore_ascii_case("landscape");
		let label_beside = txt(&row[4]).eq_ignore_ascii_case("horizontal");
		let mut pages = Vec::new();
		for r in self.db.rows(
			"SELECT PageId, Name, Position, COALESCE(BackgroundId, 0) FROM metaPages WHERE ViewId = ?1 ORDER BY Position",
			&vals![view_id],
		)? {
			pages.push(Page {
				page_id: r[0].int().unwrap_or(0),
				name: txt(&r[1]),
				position: r[2].int().unwrap_or(0),
				background: self.background(r[3].int().unwrap_or(0))?,
			});
		}
		let rows = self.db.rows(
			"SELECT f.FieldId, f.PageId, COALESCE(f.TabIndex, 0), f.Name, COALESCE(f.PromptText, ''), f.FieldTypeId, f.IsRequired, f.IsReadOnly,
                    f.Lower, f.Upper, f.MaxLength, f.List, f.SourceTableName, f.TextColumnName,
                    COALESCE(f.ControlTopPositionPercentage, 0), COALESCE(f.ControlLeftPositionPercentage, 0),
                    COALESCE(f.ControlWidthPercentage, 0.3), COALESCE(f.ControlHeightPercentage, 0.04),
                    (SELECT v.Name FROM metaViews v WHERE v.ViewId = f.RelatedViewId), COALESCE(f.ShouldRepeatLast, 0), f.RelateCondition,
                    (SELECT s.Name FROM metaFields s WHERE s.FieldId = f.SourceFieldId), f.ManualPlacement, f.PromptLeftPositionPercentage, f.PromptTopPositionPercentage, f.LayoutIndex,
                    f.PromptFontFamily, f.PromptFontStyle, f.PromptFontSize, f.ControlFontFamily, f.ControlFontStyle, f.ControlFontSize,
                    f.BackgroundColor
             FROM metaFields f JOIN metaPages p ON p.PageId = f.PageId
             WHERE f.ViewId = ?1 ORDER BY p.Position, f.TabIndex, f.FieldId",
			&vals![view_id],
		)?;
		let index_sql = if self.db.is_pg() {
			"SELECT indexname::text FROM pg_indexes WHERE schemaname = current_schema() AND indexname LIKE 'epi_unique_%'"
		} else {
			"SELECT name FROM sqlite_master WHERE type = 'index' AND name LIKE 'epi_unique_%'"
		};
		let unique: std::collections::HashSet<i64> = self
			.db
			.rows(index_sql, &[])?
			.iter()
			.filter_map(|r| r[0].text()?.strip_prefix("epi_unique_")?.parse().ok())
			.collect();
		let mut fields = Vec::new();
		for r in rows {
			if let Some(f) = self.stored_field(&r, &unique)? {
				fields.push(f);
			}
		}
		name_code_columns(&mut fields);
		Ok(Form { view_id, name: fname, pages, fields, paper, landscape, label_beside })
	}

	/// Recreate a form's data tables, empty, when they are missing (DELETE
	/// TABLES drops a data table and keeps the form's design). Epi Info 7's
	/// Enter does the same on opening such a form (EnterMainForm.cs,
	/// CreateDataTableForView); it asks for a table name and starting ID, here
	/// the stored name is kept and numbering starts at 1.
	fn ensure_data_tables(&self, form: &Form) -> Result<(), DataError> {
		if !self.db.has_table(&form.name)? {
			self.db.batch(&format!(
				"CREATE TABLE {} (UniqueKey INTEGER PRIMARY KEY AUTOINCREMENT, RECSTATUS INTEGER NOT NULL DEFAULT 1, GlobalRecordId TEXT NOT NULL UNIQUE,
                  FKEY TEXT, FirstSaveLogonName TEXT, FirstSaveTime TEXT, LastSaveLogonName TEXT, LastSaveTime TEXT);",
				q(&form.name)
			))?;
			self.grant_clinic_record_access(&form.name, true)?;
		}
		for page in &form.pages {
			let table = form.page_table(page.page_id);
			if self.db.has_table(&table)? {
				continue;
			}
			let mut cols = vec!["GlobalRecordId TEXT PRIMARY KEY".to_string()];
			for f in form
				.fields
				.iter()
				.filter(|f| f.page_id == page.page_id && f.def.kind.has_data())
			{
				cols.push(format!("{} {}", q(&f.def.name), f.def.kind.sql_type()));
			}
			self.db.batch(&format!(
				"CREATE TABLE {} ({});",
				q(&table),
				cols.join(", ")
			))?;
			self.grant_clinic_record_access(&table, false)?;
			// a page table holds one row per record, as add_page makes it
			self.db.exec(
				&format!(
					"INSERT INTO {} (GlobalRecordId) SELECT GlobalRecordId FROM {}",
					q(&table),
					q(&form.name)
				),
				&[],
			)?;
			for f in form
				.fields
				.iter()
				.filter(|f| f.page_id == page.page_id && f.def.unique)
			{
				self.unique_index(&table, f.field_id, &f.def.name)?;
			}
		}
		Ok(())
	}

	/// A grid's columns from metaGridColumns (system columns left out).
	fn grid_columns(&self, field_id: i64) -> Result<Vec<GridColumn>, DataError> {
		if !self.db.has_table("metaGridColumns")? {
			return Ok(Vec::new());
		}
		let rows = self.db.rows(
			"SELECT Name, COALESCE(Text, Name), FieldTypeId, SourceTableName, TextColumnName FROM metaGridColumns WHERE FieldId = ?1 AND FieldTypeId NOT IN (22, 24, 26, 28) ORDER BY Position, GridColumnId",
			&vals![field_id],
		)?;
		let mut out = Vec::new();
		for r in rows {
			let id = r[2].int().unwrap_or(1);
			let kind = match FieldType::from_id(id) {
				Some(
					k @ (FieldType::Number
					| FieldType::Date
					| FieldType::YesNo
					| FieldType::LegalValues),
				) => k,
				Some(FieldType::Checkbox) => FieldType::YesNo,
				Some(FieldType::CommentLegal | FieldType::Codes) => {
					FieldType::LegalValues
				}
				_ => FieldType::Text,
			};
			let choices = match (kind, r[3].text(), r[4].text()) {
				(FieldType::LegalValues, Some(t), Some(c)) => match self
					.db
					.table(&t)?
				{
					Some(t) => {
						let cols = self.db.columns(&t)?;
						let c = cols
							.iter()
							.find(|x| x.eq_ignore_ascii_case(&c))
							.cloned()
							.unwrap_or(c);
						self.db.rows(
							&format!("SELECT {} FROM {}", q(&c), q(&t)),
							&[],
						)?
						.iter()
						.filter_map(|x| x[0].text())
						.collect()
					}
					None => Vec::new(),
				},
				_ => Vec::new(),
			};
			out.push(GridColumn { name: txt(&r[0]), text: txt(&r[1]), kind, choices });
		}
		Ok(out)
	}

	/// A grid's columns into metaGridColumns, its data table made (or
	/// given new columns), as Epi Info lays them out.
	fn store_grid(
		&self,
		form_name: &str,
		field_id: i64,
		def: &FieldDef,
	) -> Result<(), DataError> {
		if def.grid.is_empty() {
			return Err(DataError::Format(format!("{} needs its columns", def.name)));
		}
		self.db.batch(
			"CREATE TABLE IF NOT EXISTS metaGridColumns (GridColumnId INTEGER PRIMARY KEY, Name TEXT NOT NULL, Size INTEGER, Position INTEGER NOT NULL DEFAULT 0,
               Text TEXT, ShouldRepeatLast INTEGER NOT NULL DEFAULT 0, IsRequired INTEGER NOT NULL DEFAULT 0, IsReadOnly INTEGER NOT NULL DEFAULT 0,
               Pattern TEXT, Upper TEXT, Lower TEXT, Width INTEGER, SourceTableName TEXT, CodeColumnName TEXT, TextColumnName TEXT,
               Sort INTEGER NOT NULL DEFAULT 0, IsExclusiveTable INTEGER NOT NULL DEFAULT 0, DataTableName TEXT, FieldId INTEGER NOT NULL,
               FieldTypeId INTEGER NOT NULL, IsUniqueField INTEGER NOT NULL DEFAULT 0);",
		)?;
		let form = self.form(form_name)?;
		let f = form
			.fields
			.iter()
			.find(|x| x.field_id == field_id)
			.ok_or_else(|| DataError::Format("grid field not found".into()))?;
		let table = grid_table(&form, f.page_id, &def.name);
		let tx = self.db.begin()?;
		self.db.exec("DELETE FROM metaGridColumns WHERE FieldId = ?1", &vals![field_id])?;
		for (pos, (n, t)) in [
			("UniqueRowId", 28i64),
			("RECSTATUS", 22),
			("FKEY", 24),
			("GlobalRecordId", 26),
		]
		.iter()
		.enumerate()
		{
			self.db.exec("INSERT INTO metaGridColumns (Name, Position, IsReadOnly, FieldId, FieldTypeId, IsUniqueField) VALUES (?1, ?2, 1, ?3, ?4, ?5)", &vals![*n, if *n == "RECSTATUS" { 1i64 } else { 0 }, field_id, *t, *n == "GlobalRecordId"])?;
			let _ = pos;
		}
		for (k, c) in def.grid.iter().enumerate() {
			let (src, col) = if c.kind == FieldType::LegalValues {
				let t = format!("code{}{}{}", form.name, def.name, c.name)
					.to_lowercase();
				self.db.batch(&format!(
					"DROP TABLE IF EXISTS {0}; CREATE TABLE {0} ({1} TEXT);",
					q(&t),
					q(&c.name)
				))?;
				for ch in &c.choices {
					self.db.exec(
						&format!("INSERT INTO {} VALUES (?1)", q(&t)),
						&vals![ch],
					)?;
				}
				(Some(t), Some(c.name.clone()))
			} else {
				(None, None)
			};
			self.db.exec(
				"INSERT INTO metaGridColumns (Name, Position, Text, Width, SourceTableName, CodeColumnName, TextColumnName, FieldId, FieldTypeId) VALUES (?1, ?2, ?3, 100, ?4, ?5, ?5, ?6, ?7)",
				&vals![&c.name, k as i64 + 2, &c.text, src, col, field_id, c.kind as i64],
			)?;
		}
		// the rows' table, and any new columns
		if !self.db.has_table(&table)? {
			self.db.batch(&format!(
				"CREATE TABLE {} (UniqueKey INTEGER PRIMARY KEY AUTOINCREMENT, UniqueRowId TEXT, GlobalRecordId TEXT, RECSTATUS INTEGER NOT NULL DEFAULT 1, FKEY TEXT);",
				q(&table)
			))?;
		}
		let have = self.db.columns(&table)?;
		for c in &def.grid {
			if !have.iter().any(|h| h.eq_ignore_ascii_case(&c.name)) {
				self.db.batch(&format!(
					"ALTER TABLE {} ADD COLUMN {} {};",
					q(&table),
					q(&c.name),
					c.kind.sql_type()
				))?;
			}
		}
		tx.commit()
	}

	/// A grid's rows for one record, as the text Enter shows (one Vec per
	/// row, cells in column order).
	pub fn grid_rows(
		&self,
		form: &Form,
		field: &str,
		record: &str,
	) -> Result<Vec<Vec<String>>, DataError> {
		let f = form
			.field(field)
			.ok_or_else(|| DataError::Format(format!("no field {field}")))?;
		let table = grid_table(form, f.page_id, &f.def.name);
		let Some(actual) = self.db.table(&table)? else { return Ok(Vec::new()) };
		if f.def.grid.is_empty() {
			return Ok(Vec::new());
		}
		let stored = self.db.columns(&actual)?;
		let cols: Vec<String> =
			f.def.grid
				.iter()
				.map(|c| {
					q(stored.iter()
						.find(|s| s.eq_ignore_ascii_case(&c.name))
						.unwrap_or(&c.name))
				})
				.collect();
		let rows = self.db.rows(&format!("SELECT {} FROM {} WHERE FKEY = ?1 AND COALESCE(RECSTATUS, 1) <> 0 ORDER BY UniqueKey", cols.join(", "), q(&actual)), &vals![record])?;
		Ok(rows.into_iter()
			.map(|r| {
				r.iter().zip(&f.def.grid)
					.map(|(v, c)| match (c.kind, v) {
						(FieldType::YesNo, Val::Int(i)) => {
							if *i != 0 { "Yes" } else { "No" }
								.to_string()
						}
						(FieldType::Number, Val::Real(x))
							if x.fract() == 0.0 && x.abs() < 1e15 =>
						{
							format!("{}", *x as i64)
						}
						(_, v) => v.text().unwrap_or_default(),
					})
					.collect()
			})
			.collect())
	}

	/// Replace a record's grid rows (blank rows dropped). Each cell is
	/// checked: numbers, dates, yes/no, list values.
	pub fn save_grid(
		&mut self,
		form: &Form,
		field: &str,
		record: &str,
		rows: &[Vec<String>],
	) -> Result<(), DataError> {
		let tx = self.db.begin()?;
		self.write_grid(form, field, record, rows)?;
		tx.commit()
	}

	fn write_grid(
		&self,
		form: &Form,
		field: &str,
		record: &str,
		rows: &[Vec<String>],
	) -> Result<(), DataError> {
		let f = form
			.field(field)
			.ok_or_else(|| DataError::Format(format!("no field {field}")))?;
		let table = grid_table(form, f.page_id, &f.def.name);
		let actual = self
			.db
			.table(&table)?
			.ok_or_else(|| DataError::Format(format!("{field} has no table yet")))?;
		let stored = self.db.columns(&actual)?;
		let mut values: Vec<Vec<Val>> = Vec::new();
		for (r, row) in rows.iter().enumerate() {
			if row.iter().all(|c| c.trim().is_empty()) {
				continue;
			}
			let mut v = Vec::new();
			for (c, text) in f.def.grid.iter().zip(row) {
				let bad = |what: &str| {
					DataError::Format(format!(
						"{} row {}: {}: \"{}\" {what}",
						f.def.prompt,
						r + 1,
						c.text,
						text.trim()
					))
				};
				let t = text.trim();
				v.push(match c.kind {
					_ if t.is_empty() => Val::Null,
					FieldType::Number => Val::Real(
						t.parse().map_err(|_| bad("is not a number"))?,
					),
					FieldType::Date => Val::Text(
						crate::date::typing()
							.parse_one(t)
							.ok_or_else(|| {
								bad("is not a date (YYYY-MM-DD)")
							})?
							.to_string(),
					),
					FieldType::YesNo => {
						Val::Int(match t.to_lowercase().as_str() {
							"yes" | "y" | "1" | "(+)" => 1,
							"no" | "n" | "0" | "(-)" => 0,
							_ => return Err(bad("is not Yes or No")),
						})
					}
					FieldType::LegalValues
						if !c.choices.is_empty()
							&& !c.choices.iter().any(|x| x == t) =>
					{
						return Err(bad("is not one of its choices"))
					}
					_ => Val::Text(t.to_string()),
				});
			}
			values.push(v);
		}
		let cols: Vec<String> =
			f.def.grid
				.iter()
				.map(|c| {
					q(stored.iter()
						.find(|s| s.eq_ignore_ascii_case(&c.name))
						.unwrap_or(&c.name))
				})
				.collect();
		let marks: Vec<String> = (0..cols.len()).map(|k| format!("?{}", k + 4)).collect();
		self.db.exec(
			&format!("DELETE FROM {} WHERE FKEY = ?1", q(&actual)),
			&vals![record],
		)?;
		for v in values {
			let mut p = vals![new_guid(), new_guid(), record].to_vec();
			p.extend(v);
			self.db.exec(&format!("INSERT INTO {} (UniqueRowId, GlobalRecordId, FKEY, {}) VALUES (?1, ?2, ?3, {})", q(&actual), cols.join(", "), marks.join(", ")), &p)?;
		}
		Ok(())
	}

	/// A Codes field's table as [header, rows…]: its own column first, then
	/// the columns that fill fields (headers "#FieldId" until resolved).
	fn code_table(
		&self,
		table: &str,
		own: Option<&str>,
		cond: &str,
	) -> Result<Vec<Vec<String>>, DataError> {
		let Some(actual) = self.db.table(table)? else { return Ok(Vec::new()) };
		let pairs: Vec<(String, String)> = cond
			.split(',')
			.filter_map(|p| p.split_once(':'))
			.map(|(c, id)| (c.trim().to_string(), id.trim().to_string()))
			.collect();
		let cols_stored = self.db.columns(&actual)?;
		let find =
			|c: &str| cols_stored.iter().find(|x| x.eq_ignore_ascii_case(c)).cloned();
		let own = own
			.and_then(find)
			.or_else(|| cols_stored.first().cloned())
			.unwrap_or_default();
		let mut cols = vec![own.clone()];
		let mut head = vec![own];
		for (c, id) in &pairs {
			if let Some(c) = find(c) {
				cols.push(c);
				head.push(format!("#{id}"));
			}
		}
		let sel: Vec<String> = cols.iter().map(|c| q(c)).collect();
		let mut out = vec![head];
		for r in self
			.db
			.rows(&format!("SELECT {} FROM {}", sel.join(", "), q(&actual)), &[])?
		{
			out.push(r.iter().map(|v| v.text().unwrap_or_default()).collect());
		}
		Ok(out)
	}

	/// The form's records in entry order (deleted ones too, marked).
	pub fn records(&self, form: &Form) -> Result<Vec<RecordId>, DataError> {
		Ok(self
			.db
			.rows(&format!("SELECT UniqueKey, GlobalRecordId, COALESCE(RECSTATUS, 1), FKEY FROM {} ORDER BY UniqueKey", q(&form.name)), &[])?
			.iter()
			.map(|r| RecordId { unique_key: r[0].int().unwrap_or(0), global_id: txt(&r[1]), deleted: r[2].int() == Some(0), fkey: r[3].text() })
			.collect())
	}

	/// Save a record: a new one (`global_id` None) or changes to an
	/// existing one. Only the given fields change. Returns its GlobalRecordId.
	pub fn save(
		&mut self,
		form: &Form,
		global_id: Option<&str>,
		values: &[(String, FieldValue)],
	) -> Result<String, DataError> {
		let tx = self.db.begin()?;
		let gid = self.write_record(form, global_id, values)?;
		tx.commit()?;
		Ok(gid)
	}

	/// Save the form, its grids, and a new record's parent link together.
	pub fn save_with_details(
		&mut self,
		form: &Form,
		global_id: Option<&str>,
		values: &[(String, FieldValue)],
		grids: &[(String, Vec<Vec<String>>)],
		parent: Option<&str>,
	) -> Result<(String, Vec<RecordId>), DataError> {
		let tx = self.db.begin()?;
		let gid = self.write_record(form, global_id, values)?;
		for (field, rows) in grids {
			self.write_grid(form, field, &gid, rows)?;
		}
		if let (None, Some(parent)) = (global_id, parent) {
			self.set_parent(form, &gid, parent)?;
		}
		let mut records = self.records(form)?;
		if let Some(parent) = parent {
			records.retain(|r| r.fkey.as_deref() == Some(parent));
		}
		if !records.iter().any(|r| r.global_id == gid) {
			return Err(DataError::Format(format!(
				"record {gid} disappeared from {}",
				form.name
			)));
		}
		tx.commit()?;
		Ok((gid, records))
	}

	fn write_record(
		&self,
		form: &Form,
		global_id: Option<&str>,
		values: &[(String, FieldValue)],
	) -> Result<String, DataError> {
		for (name, v) in values {
			let f = form.field(name).ok_or_else(|| {
				DataError::Format(format!(
					"no field called \"{name}\" in {}",
					form.name
				))
			})?;
			if let FieldValue::Text(text) = v {
				if f.def.unique
					&& self.db
						.value(
							&format!(
								"SELECT COUNT(*) FROM {} WHERE {} = ?1 AND GlobalRecordId <> ?2",
								q(&form.page_table(f.page_id)),
								q(name)
							),
							&vals![text, global_id.unwrap_or("")],
						)?
						.int()
						.unwrap_or(0) > 0
				{
					return Err(DataError::Format(format!(
						"{name} already exists. Find the existing record or enter a different ID."
					)));
				}
			}
			validate(&f.def, v).map_err(DataError::Format)?;
		}
		let gid = match global_id {
			Some(g) => {
				self.db.exec(&format!("UPDATE {} SET LastSaveLogonName = ?1, LastSaveTime = ?2 WHERE GlobalRecordId = ?3", q(&form.name)), &vals![logon(), now_text(), g])?;
				g.to_string()
			}
			None => {
				let g = new_guid();
				let (who, when) = (logon(), now_text());
				self.insert_copy(
					form,
					&g,
					&keep::SaveInfo {
						status: 1,
						fkey: None,
						first_who: Some(who.clone()),
						first_time: Some(when.clone()),
						last_who: Some(who),
						last_time: Some(when),
					},
				)?;
				g
			}
		};
		self.write_values(form, &gid, values)?;
		Ok(gid)
	}

	/// Store `values` in an existing record's page rows (no checks: the
	/// caller has checked them, or copies them from another project).
	fn write_values(
		&self,
		form: &Form,
		gid: &str,
		values: &[(String, FieldValue)],
	) -> Result<(), DataError> {
		for (name, v) in values {
			let Some(f) = form.field(name) else { continue };
			if !f.def.kind.has_data() {
				continue;
			}
			let val = match v {
				FieldValue::Missing => Val::Null,
				FieldValue::Text(t) if t.trim().is_empty() => Val::Null,
				FieldValue::Text(t) if f.def.kind == FieldType::CommentLegal => {
					Val::Text(comment_code(t).to_string())
				}
				FieldValue::Text(t) => Val::Text(t.clone()),
				FieldValue::Number(x) => Val::Real(*x),
				FieldValue::Date(d) => Val::Text(d.to_string()),
				FieldValue::DateTime(d) => Val::Text(d.to_string()),
				FieldValue::Bool(b) => Val::Int(*b as i64),
				FieldValue::Choice(i) => Val::Int(*i),
				FieldValue::Image(b) => Val::Blob(b.clone()),
			};
			let n = self.db.exec(
				&format!(
					"UPDATE {} SET {} = ?1 WHERE GlobalRecordId = ?2",
					q(&form.page_table(f.page_id)),
					q(&f.def.name)
				),
				&[val, Val::Text(gid.to_string())],
			)?;
			if n == 0 {
				return Err(DataError::Format(format!(
					"no record {gid} in {}",
					form.name
				)));
			}
		}
		Ok(())
	}

	/// A record's values, field by field (fields with data only).
	pub fn load(
		&self,
		form: &Form,
		global_id: &str,
	) -> Result<Vec<(String, FieldValue)>, DataError> {
		let mut out = Vec::new();
		for f in form.fields.iter().filter(|f| f.def.kind.has_data()) {
			let v = self.db.value(
				&format!(
					"SELECT {} FROM {} WHERE GlobalRecordId = ?1",
					q(&f.def.name),
					q(&form.page_table(f.page_id))
				),
				&vals![global_id],
			)?;
			out.push((f.def.name.clone(), stored_value(f.def.kind, v)));
		}
		Ok(out)
	}

	/// Every record's values at once (for Find and lists): one query per
	/// page table, not one per field and record. Keyed by GlobalRecordId;
	/// values in the form's field order, data fields only.
	pub fn load_all(
		&self,
		form: &Form,
	) -> Result<std::collections::HashMap<String, Vec<(String, FieldValue)>>, DataError> {
		let mut out: std::collections::HashMap<String, Vec<(String, FieldValue)>> =
			std::collections::HashMap::new();
		for r in self.records(form)? {
			out.insert(r.global_id, Vec::new());
		}
		let data: Vec<&StoredField> =
			form.fields.iter().filter(|f| f.def.kind.has_data()).collect();
		let mut by_page: Vec<(i64, Vec<&StoredField>)> = Vec::new();
		for f in &data {
			match by_page.iter_mut().find(|(p, _)| *p == f.page_id) {
				Some((_, v)) => v.push(f),
				None => by_page.push((f.page_id, vec![f])),
			}
		}
		let mut cells: std::collections::HashMap<(String, String), FieldValue> =
			std::collections::HashMap::new();
		for (page, fields) in &by_page {
			let cols: Vec<String> = fields.iter().map(|f| q(&f.def.name)).collect();
			let sql = format!(
				"SELECT GlobalRecordId, {} FROM {}",
				cols.join(", "),
				q(&form.page_table(*page))
			);
			for row in self.db.rows(&sql, &[])? {
				let gid = txt(&row[0]);
				for (k, f) in fields.iter().enumerate() {
					cells.insert(
						(gid.clone(), f.def.name.clone()),
						stored_value(f.def.kind, row[k + 1].clone()),
					);
				}
			}
		}
		for (gid, vals) in out.iter_mut() {
			for f in &data {
				let v = cells
					.remove(&(gid.clone(), f.def.name.clone()))
					.unwrap_or(FieldValue::Missing);
				vals.push((f.def.name.clone(), v));
			}
		}
		Ok(out)
	}

	/// Mark a record deleted (or restore it). It stays in the file.
	pub fn set_deleted(
		&mut self,
		form: &Form,
		global_id: &str,
		deleted: bool,
	) -> Result<(), DataError> {
		self.check_record_removal()?;
		let n = self.db.exec(
			&format!(
				"UPDATE {} SET RECSTATUS = ?1 WHERE GlobalRecordId = ?2",
				q(&form.name)
			),
			&vals![if deleted { 0i64 } else { 1 }, global_id],
		)?;
		if n == 0 {
			return Err(DataError::Format(format!(
				"no record {global_id} in {}",
				form.name
			)));
		}
		Ok(())
	}

	/// Whether the form has any record (deleted ones count).
	pub fn has_records(&self, form: &Form) -> Result<bool, DataError> {
		Ok(self.db
			.value(&format!("SELECT COUNT(*) FROM {}", q(&form.name)), &[])?
			.int()
			.unwrap_or(0) > 0)
	}

	/// Lists of a field as stored: (List, SourceTableName, column), making
	/// the code table for legal values / comment legal.
	fn store_choices(&self, form: &str, def: &FieldDef) -> Result<StoredLists, DataError> {
		Ok(match def.kind {
			FieldType::Group if def.group_columns.is_some() => (
				Some(format!(
					"{}||columns={}",
					def.choices.join(","),
					def.group_columns.unwrap_or(1)
				)),
				None,
				None,
			),
			FieldType::Option | FieldType::Group => {
				(Some(def.choices.join(",")), None, None)
			}
			FieldType::LegalValues | FieldType::CommentLegal => {
				let table = format!("code{form}{}", def.name).to_lowercase();
				self.db.batch(&format!(
					"DROP TABLE IF EXISTS {0}; CREATE TABLE {0} ({1} TEXT);",
					q(&table),
					q(&def.name)
				))?;
				for c in &def.choices {
					self.db.exec(
						&format!("INSERT INTO {} VALUES (?1)", q(&table)),
						&vals![c],
					)?;
				}
				(None, Some(table), Some(def.name.clone()))
			}
			FieldType::Codes => {
				let head = def.code_table.first().ok_or_else(|| {
					DataError::Format(format!(
						"{} needs its code table",
						def.name
					))
				})?;
				let table = format!("code{form}{}", def.name).to_lowercase();
				let cols: Vec<String> =
					head.iter().map(|h| format!("{} TEXT", q(h))).collect();
				self.db.batch(&format!(
					"DROP TABLE IF EXISTS {0}; CREATE TABLE {0} ({1});",
					q(&table),
					cols.join(", ")
				))?;
				let marks: Vec<String> =
					(1..=head.len()).map(|k| format!("?{k}")).collect();
				for row in &def.code_table[1..] {
					let v: Vec<Val> = (0..head.len())
						.map(|k| {
							Val::Text(
								row.get(k)
									.cloned()
									.unwrap_or_default(),
							)
						})
						.collect();
					self.db.exec(
						&format!(
							"INSERT INTO {} VALUES ({})",
							q(&table),
							marks.join(", ")
						),
						&v,
					)?;
				}
				(None, Some(table), Some(head[0].clone()))
			}
			_ => (None, None, None),
		})
	}

	/// Codes fields: which field each code-table column fills, as Epi Info
	/// keeps it (RelateCondition "column:FieldId,…").
	fn store_fills(
		&self,
		form_name: &str,
		field_id: i64,
		def: &FieldDef,
	) -> Result<(), DataError> {
		if def.kind == FieldType::Grid {
			return self.store_grid(form_name, field_id, def);
		}
		if def.kind == FieldType::Mirror {
			let form = self.form(form_name)?;
			let src = def.mirror_of.as_deref().and_then(|n| form.field(n)).ok_or_else(
				|| {
					DataError::Format(format!(
						"{}: choose the field it shows",
						def.name
					))
				},
			)?;
			self.db.exec(
				"UPDATE metaFields SET SourceFieldId = ?1 WHERE FieldId = ?2",
				&vals![src.field_id, field_id],
			)?;
			return Ok(());
		}
		if def.kind != FieldType::Codes {
			return Ok(());
		}
		let form = self.form(form_name)?;
		let head = def.code_table.first().cloned().unwrap_or_default();
		let mut pairs = Vec::new();
		for col in head.iter().skip(1) {
			let f = form.field(col).ok_or_else(|| {
				DataError::Format(format!(
					"{}: there is no field {col} to fill",
					def.name
				))
			})?;
			pairs.push(format!("{col}:{}", f.field_id));
		}
		self.db.exec(
			"UPDATE metaFields SET RelateCondition = ?1 WHERE FieldId = ?2",
			&vals![pairs.join(","), field_id],
		)?;
		Ok(())
	}

	fn unique_index(&self, table: &str, id: i64, field: &str) -> Result<(), DataError> {
		self.db.batch(&format!(
			"CREATE UNIQUE INDEX epi_unique_{id} ON {} ({})",
			q(table),
			q(field)
		))
	}

	/// Change a field's design. Its prompt, rules and choices can change at
	/// any time; its name and type only while the form has no records (so
	/// entered data never changes meaning or disappears).
	pub fn update_field(
		&mut self,
		form: &Form,
		field_id: i64,
		def: &FieldDef,
	) -> Result<(), DataError> {
		let old = form
			.fields
			.iter()
			.find(|f| f.field_id == field_id)
			.ok_or_else(|| {
				DataError::Format(format!("no field {field_id} in {}", form.name))
			})?
			.clone();
		let renamed =
			!def.name.eq_ignore_ascii_case(&old.def.name) || def.name != old.def.name;
		if renamed {
			check_name(&def.name).map_err(DataError::Format)?;
			if form.fields.iter().any(|f| {
				f.field_id != field_id && f.def.name.eq_ignore_ascii_case(&def.name)
			}) {
				return Err(DataError::Format(format!(
					"there is already a field called \"{}\" in {}",
					def.name, form.name
				)));
			}
		}
		let retyped = def.kind != old.def.kind;
		if (renamed || retyped) && self.has_records(form)? {
			return Err(DataError::Format(format!(
				"{} already has records, so {}'s name and type stay as they are (the data would change meaning); add a new field instead",
				form.name, old.def.name
			)));
		}
		check_choices(def)?;
		let table = form.page_table(old.page_id);
		let related_id = self.related_view(form, def)?;
		check_links(form, def)?;
		let tx = self.db.begin()?;
		if old.def.unique && (!def.unique || retyped) {
			self.db.batch(&format!("DROP INDEX epi_unique_{field_id}"))?;
		}
		self.change_data_column(&table, &old.def, def, (renamed, retyped))?;
		if def.unique && (!old.def.unique || retyped) {
			self.unique_index(&table, field_id, &def.name)?;
		}
		if renamed || retyped {
			// an old code table goes with the old name
			let old_code = format!("code{}{}", form.name, old.def.name).to_lowercase();
			self.db.batch(&format!("DROP TABLE IF EXISTS {};", q(&old_code)))?;
		}
		let (list, source, column) = self.store_choices(&form.name, def)?;
		if def.kind == FieldType::Related {
			self.db.exec(
				"UPDATE metaFields SET RelatedViewId = ?1 WHERE FieldId = ?2",
				&vals![related_id, field_id],
			)?;
			if let Some(r) = related_id {
				self.db.exec(
					"UPDATE metaViews SET IsRelatedView = 1 WHERE ViewId = ?1",
					&vals![r],
				)?;
			}
		}
		self.db.exec(
			"UPDATE metaFields SET Name = ?1, PromptText = ?2, FieldTypeId = ?3, IsRequired = ?4, IsReadOnly = ?5, MaxLength = ?6,
                Lower = ?7, Upper = ?8, List = ?9, SourceTableName = ?10, CodeColumnName = ?11, TextColumnName = ?11, ShouldRepeatLast = ?13,
                ControlTopPositionPercentage = CASE WHEN ManualPlacement = 1 THEN ControlTopPositionPercentage ELSE ?14 END,
                ControlLeftPositionPercentage = CASE WHEN ManualPlacement = 1 THEN ControlLeftPositionPercentage ELSE ?15 END WHERE FieldId = ?12",
			&vals![&def.name, &def.prompt, def.kind as i64, def.required, def.read_only, def.max_length, &def.lower, &def.upper, list, source, column, field_id, def.repeat_last, def.top, def.left],
		)?;
		self.write_fonts(field_id, def)?;
		tx.commit()?;
		self.store_fills(&form.name, field_id, def)?;
		if renamed {
			let foreign = self.foreign_check_code(form)?;
			for r in self.rules(form)? {
				let f2 = if r.field.eq_ignore_ascii_case(&old.def.name) {
					def.name.clone()
				} else {
					r.field.clone()
				};
				let e2 = rename_in(&r.expression, &old.def.name, &def.name);
				if f2 != r.field || e2 != r.expression {
					self.db.exec(
						"DELETE FROM metaRules WHERE ViewId = ?1 AND FieldName = ?2 AND Kind = ?3",
						&vals![form.view_id, &r.field, r.kind.name()],
					)?;
					self.put_rule(form.view_id, &f2, r.kind, &e2, &r.message)?;
				}
			}
			let fresh = self.form(&form.name)?;
			self.write_check_code(&fresh, &foreign)?;
		}
		Ok(())
	}

	/// Remove a field. Refused if any record has a value in it.
	pub fn delete_field(&mut self, form: &Form, field_id: i64) -> Result<(), DataError> {
		let f = form
			.fields
			.iter()
			.find(|f| f.field_id == field_id)
			.ok_or_else(|| {
				DataError::Format(format!("no field {field_id} in {}", form.name))
			})?
			.clone();
		let table = form.page_table(f.page_id);
		if f.def.kind == FieldType::Grid && self.values_in(form, field_id)? > 0 {
			return Err(DataError::Format(format!(
				"{} has rows in some records, so it stays",
				f.def.name
			)));
		}
		if f.def.kind.has_data() {
			let used =
				self.db.value(
					&format!(
						"SELECT COUNT(*) FROM {} WHERE {} IS NOT NULL",
						q(&table),
						q(&f.def.name)
					),
					&[],
				)?
				.int()
				.unwrap_or(0);
			if used > 0 {
				return Err(DataError::Format(format!("{} has data in {used} record(s), so it stays; you can hide it later with check code", f.def.name)));
			}
		}
		let foreign = self.foreign_check_code(form)?;
		let tx = self.db.begin()?;
		if f.def.unique {
			self.db.batch(&format!("DROP INDEX epi_unique_{field_id}"))?;
		}
		if f.def.kind.has_data() {
			self.db.batch(&format!(
				"ALTER TABLE {} DROP COLUMN {};",
				q(&table),
				q(&f.def.name)
			))?;
		}
		let code = format!("code{}{}", form.name, f.def.name).to_lowercase();
		self.db.batch(&format!("DROP TABLE IF EXISTS {};", q(&code)))?;
		if f.def.kind == FieldType::Grid {
			self.db.batch(&format!(
				"DROP TABLE IF EXISTS {};",
				q(&grid_table(form, f.page_id, &f.def.name))
			))?;
			if self.db.has_table("metaGridColumns")? {
				self.db.exec(
					"DELETE FROM metaGridColumns WHERE FieldId = ?1",
					&vals![field_id],
				)?;
			}
		}
		self.db.exec("DELETE FROM metaFields WHERE FieldId = ?1", &vals![field_id])?;
		tx.commit()?;
		self.ensure_rules()?;
		self.db.exec(
			"DELETE FROM metaRules WHERE ViewId = ?1 AND FieldName = ?2",
			&vals![form.view_id, &f.def.name],
		)?;
		let fresh = self.form(&form.name)?;
		self.write_check_code(&fresh, &foreign)?;
		Ok(())
	}

	/// Epi Info keeps one paper size and orientation for all pages of a form.
	pub fn set_paper(
		&self,
		form: &mut Form,
		size: (i64, i64),
		landscape: bool,
	) -> Result<(), DataError> {
		let orientation = if landscape { "Landscape" } else { "Portrait" };
		let count = self.db.exec("UPDATE metaViews SET Width = ?1, Height = ?2, Orientation = ?3 WHERE ViewId = ?4",
			&vals![size.0, size.1, orientation, form.view_id])?;
		if count != 1 {
			return Err(DataError::Format("Form no longer exists".into()));
		}
		form.paper = size;
		form.landscape = landscape;
		Ok(())
	}

	/// Store the fonts a field has (those left `None` stay as they are).
	fn write_fonts(&self, field_id: i64, def: &FieldDef) -> Result<(), DataError> {
		if let Some(c) = def.background {
			self.db.exec(
				"UPDATE metaFields SET BackgroundColor = ?1 WHERE FieldId = ?2",
				&vals![c as i32 as i64, field_id],
			)?;
		}
		if let Some(f) = &def.prompt_font {
			self.db.exec(
				"UPDATE metaFields SET PromptFontFamily = ?1, PromptFontStyle = ?2, PromptFontSize = ?3 WHERE FieldId = ?4",
				&vals![&f.family, &f.style, f.size, field_id],
			)?;
		}
		if let Some(f) = &def.control_font {
			self.db.exec(
				"UPDATE metaFields SET ControlFontFamily = ?1, ControlFontStyle = ?2, ControlFontSize = ?3 WHERE FieldId = ?4",
				&vals![&f.family, &f.style, f.size, field_id],
			)?;
		}
		Ok(())
	}

	/// Page Setup's default prompt alignment (metaViews.LabelAlign).
	pub fn set_label_align(&self, form: &mut Form, beside: bool) -> Result<(), DataError> {
		let align = if beside { "Horizontal" } else { "Vertical" };
		self.db.exec(
			"UPDATE metaViews SET LabelAlign = ?1 WHERE ViewId = ?2",
			&vals![align, form.view_id],
		)?;
		form.label_beside = beside;
		Ok(())
	}

	/// The fields inside a group box (its List, as Epi Info 7 keeps it).
	pub fn set_group_members(
		&self,
		field: &mut StoredField,
		members: &[String],
	) -> Result<(), DataError> {
		if field.def.kind != FieldType::Group {
			return Err(DataError::Format(format!(
				"{} is not a group",
				field.def.name
			)));
		}
		let mut list = members.join(",");
		if let Some(n) = field.def.group_columns {
			list = format!("{list}||columns={n}");
		}
		self.db.exec(
			"UPDATE metaFields SET List = ?1 WHERE FieldId = ?2",
			&vals![list, field.field_id],
		)?;
		field.def.choices = members.to_vec();
		Ok(())
	}

	/// Background row `id` (0 = none), with its image.
	fn background(&self, id: i64) -> Result<Option<Background>, DataError> {
		if id <= 0 || !self.db.has_table("metaBackgrounds")? {
			return Ok(None);
		}
		let rows = self.db.rows(
			"SELECT COALESCE(ImageId, 0), ImageLayout, Color FROM metaBackgrounds WHERE BackgroundId = ?1",
			&vals![id],
		)?;
		let Some(r) = rows.first() else { return Ok(None) };
		let image_id = r[0].int().unwrap_or(0);
		let image = if image_id > 0 && self.db.has_table("metaImages")? {
			self.db.rows(
				"SELECT Image FROM metaImages WHERE ImageId = ?1",
				&vals![image_id],
			)?
			.first()
			.and_then(|r| match &r[0] {
				Val::Blob(b) if !b.is_empty() => Some(b.clone()),
				_ => None,
			})
		} else {
			None
		};
		// .NET keeps Color as a signed 32-bit ARGB; 0 means "no colour"
		let color = r[2].int().filter(|c| *c != 0).map(|c| c as i32 as u32);
		Ok(Some(Background {
			color,
			image,
			layout: r[1].text().unwrap_or_else(|| "None".into()),
		}))
	}

	/// Format > Background for one page: a colour and/or an image, or
	/// `None` for a plain page. Stored in metaBackgrounds / metaImages as
	/// Epi Info 7 does, so its Form Designer shows the same page.
	pub fn set_background(
		&self,
		page_id: i64,
		background: Option<&Background>,
	) -> Result<(), DataError> {
		self.db.batch(
			"CREATE TABLE IF NOT EXISTS metaImages (ImageId INTEGER PRIMARY KEY, Image BLOB, ImageUniqueValue INTEGER);
			 CREATE TABLE IF NOT EXISTS metaBackgrounds (BackgroundId INTEGER PRIMARY KEY, ImageId INTEGER, ImageLayout TEXT, Color INTEGER);",
		)?;
		let tx = self.db.begin()?;
		let old =
			self.db.value(
				"SELECT COALESCE(BackgroundId, 0) FROM metaPages WHERE PageId = ?1",
				&vals![page_id],
			)?
			.int()
			.unwrap_or(0);
		if old > 0 {
			let shared =
				self.db.value(
					"SELECT COUNT(*) FROM metaPages WHERE BackgroundId = ?1",
					&vals![old],
				)?
				.int()
				.unwrap_or(0);
			if shared <= 1 {
				self.db.exec(
					"DELETE FROM metaImages WHERE ImageId = (SELECT ImageId FROM metaBackgrounds WHERE BackgroundId = ?1)",
					&vals![old],
				)?;
				self.db.exec(
					"DELETE FROM metaBackgrounds WHERE BackgroundId = ?1",
					&vals![old],
				)?;
			}
		}
		let mut id = 0;
		if let Some(b) = background.filter(|b| b.color.is_some() || b.image.is_some()) {
			// the next id by hand, as Epi Info 7 does (GetMaxBackgroundId):
			// tables brought in from Access have no key that counts by itself
			let next = |table: &str, column: &str| -> Result<i64, DataError> {
				Ok(self
					.db
					.value(&format!("SELECT COALESCE(MAX({column}), 0) + 1 FROM {table}"), &[])?
					.int()
					.unwrap_or(1))
			};
			let image_id = match &b.image {
				Some(bytes) => {
					let n = next("metaImages", "ImageId")?;
					self.db.exec(
						"INSERT INTO metaImages (ImageId, Image) VALUES (?1, ?2)",
						&vals![n, bytes.clone()],
					)?;
					Some(n)
				}
				None => None,
			};
			let color = b.color.map(|c| c as i32 as i64);
			id = next("metaBackgrounds", "BackgroundId")?;
			self.db.exec(
				"INSERT INTO metaBackgrounds (BackgroundId, ImageId, ImageLayout, Color) VALUES (?1, ?2, ?3, ?4)",
				&vals![id, image_id, &b.layout, color],
			)?;
		}
		self.db.exec(
			"UPDATE metaPages SET BackgroundId = ?1 WHERE PageId = ?2",
			&vals![id, page_id],
		)?;
		tx.commit()
	}

	/// Save just the design coordinates. Tab order and record values are separate.
	pub fn position_field(
		&self,
		field: &mut StoredField,
		prompt: (f64, f64),
		control: (f64, f64),
	) -> Result<(), DataError> {
		self.position_and_size(field, prompt, control, (field.def.width, field.def.height))
	}

	pub fn position_and_size(
		&self,
		field: &mut StoredField,
		prompt: (f64, f64),
		control: (f64, f64),
		size: (f64, f64),
	) -> Result<(), DataError> {
		if ![size.0, size.1].iter().all(|x| x.is_finite() && *x > 0.0 && *x <= 1.0) {
			return Err(DataError::Format("Invalid field size".into()));
		}
		if ![prompt.0, prompt.1, control.0, control.1]
			.into_iter()
			.all(|n| (0.0..=1.0).contains(&n))
		{
			return Err(DataError::Format("Position is outside the page".into()));
		}
		let count = self.db.exec(
			"UPDATE metaFields SET ManualPlacement = 1, PromptLeftPositionPercentage = ?1,
			 PromptTopPositionPercentage = ?2, ControlLeftPositionPercentage = ?3,
			 ControlTopPositionPercentage = ?4, ControlWidthPercentage = ?7, ControlHeightPercentage = ?8 WHERE FieldId = ?5 AND PageId = ?6",
			&vals![prompt.0, prompt.1, control.0, control.1, field.field_id, field.page_id, size.0, size.1],
		)?;
		if count != 1 {
			return Err(DataError::Format(
				"The field no longer exists on this page".into(),
			));
		}
		(field.def.width, field.def.height) = size;
		field.def.prompt_position = Some(prompt);
		(field.def.left, field.def.top) = control;
		Ok(())
	}

	/// Restore just the canvas geometry, including a legacy field's automatic position.
	pub fn restore_layout(&self, target: &StoredField) -> Result<(), DataError> {
		let f = &target.def;
		let (px, py) = f.prompt_position.unwrap_or(((f.left - 0.25).max(0.0), f.top));
		let n = self.db.exec("UPDATE metaFields SET ManualPlacement = ?1, PromptLeftPositionPercentage = ?2,
			PromptTopPositionPercentage = ?3, ControlLeftPositionPercentage = ?4, ControlTopPositionPercentage = ?5,
			ControlWidthPercentage = ?6, ControlHeightPercentage = ?7 WHERE FieldId = ?8 AND PageId = ?9",
			&vals![i64::from(f.prompt_position.is_some()), px, py, f.left, f.top, f.width, f.height, target.field_id, target.page_id])?;
		if n != 1 {
			return Err(DataError::Format(
				"Field no longer exists on this page".into(),
			));
		}
		Ok(())
	}

	/// Move a field one place up or down within its page.
	pub fn move_field(
		&mut self,
		form: &Form,
		field_id: i64,
		up: bool,
	) -> Result<(), DataError> {
		let f = form
			.fields
			.iter()
			.find(|f| f.field_id == field_id)
			.ok_or_else(|| DataError::Format(format!("no field {field_id}")))?;
		let mut on_page: Vec<i64> = form
			.fields
			.iter()
			.filter(|x| x.page_id == f.page_id)
			.map(|x| x.field_id)
			.collect();
		let i = on_page.iter().position(|&x| x == field_id).expect("on its page");
		let j = if up {
			i.checked_sub(1)
		} else {
			(i + 1 < on_page.len()).then_some(i + 1)
		};
		let Some(j) = j else { return Ok(()) };
		on_page.swap(i, j);
		self.write_tab_order(f.page_id, &on_page, false)
	}

	/// Move one field to a numbered position, preserving the order of its neighbours.
	pub fn set_tab_position(
		&mut self,
		form: &Form,
		field: &StoredField,
		position: usize,
	) -> Result<(), DataError> {
		let mut ids: Vec<_> = form
			.fields
			.iter()
			.filter(|f| f.page_id == field.page_id)
			.map(|f| f.field_id)
			.collect();
		let old = ids
			.iter()
			.position(|id| *id == field.field_id)
			.ok_or_else(|| DataError::Format("Field no longer exists".into()))?;
		if position >= ids.len() {
			return Err(DataError::Format("Tab position is outside the page".into()));
		}
		ids.remove(old);
		ids.insert(position, field.field_id);
		self.write_tab_order(field.page_id, &ids, true)
	}

	fn write_tab_order(
		&mut self,
		page: i64,
		on_page: &[i64],
		preserve_layout: bool,
	) -> Result<(), DataError> {
		let tx = self.db.begin()?;
		if preserve_layout {
			self.db.exec(
				"UPDATE metaFields SET LayoutIndex = COALESCE(TabIndex, 0) WHERE PageId = ?1 AND LayoutIndex IS NULL",
				&vals![page],
			)?;
		}
		for (k, id) in on_page.iter().enumerate() {
			let count = self.db.exec(
				"UPDATE metaFields SET TabIndex = ?1 WHERE FieldId = ?2 AND PageId = ?3",
				&vals![k as i64 + 1, *id, page],
			)?;
			if count != 1 {
				return Err(DataError::Format(
					"Field no longer exists on this page".into(),
				));
			}
		}
		tx.commit()?;
		Ok(())
	}

	pub fn rename_page(&mut self, page_id: i64, name: &str) -> Result<(), DataError> {
		if name.trim().is_empty() {
			return Err(DataError::Format("a page needs a name".into()));
		}
		self.db.exec(
			"UPDATE metaPages SET Name = ?1 WHERE PageId = ?2",
			&vals![name.trim(), page_id],
		)?;
		Ok(())
	}

	/// Remove an empty page (not the form's only one).
	pub fn delete_page(&mut self, form: &Form, page_id: i64) -> Result<(), DataError> {
		if form.pages.len() <= 1 {
			return Err(DataError::Format("a form keeps at least one page".into()));
		}
		if form.fields.iter().any(|f| f.page_id == page_id) {
			return Err(DataError::Format(
				"move or delete the page's fields first".into(),
			));
		}
		let tx = self.db.begin()?;
		self.db.batch(&format!("DROP TABLE IF EXISTS {};", q(&form.page_table(page_id))))?;
		self.db.exec("DELETE FROM metaPages WHERE PageId = ?1", &vals![page_id])?;
		let rest: Vec<i64> = form
			.pages
			.iter()
			.filter(|p| p.page_id != page_id)
			.map(|p| p.page_id)
			.collect();
		for (k, id) in rest.iter().enumerate() {
			self.db.exec(
				"UPDATE metaPages SET Position = ?1 WHERE PageId = ?2",
				&vals![k as i64, *id],
			)?;
		}
		tx.commit()?;
		Ok(())
	}

	/// Remove a record for good (all its pages). Cannot be undone.
	pub fn purge_record(&mut self, form: &Form, global_id: &str) -> Result<(), DataError> {
		self.check_record_removal()?;
		let tx = self.db.begin()?;
		for p in &form.pages {
			self.db.exec(
				&format!(
					"DELETE FROM {} WHERE GlobalRecordId = ?1",
					q(&form.page_table(p.page_id))
				),
				&vals![global_id],
			)?;
		}
		for g in form.fields.iter().filter(|f| f.def.kind == FieldType::Grid) {
			if let Some(t) = self.db.table(&grid_table(form, g.page_id, &g.def.name))? {
				self.db.exec(
					&format!("DELETE FROM {} WHERE FKEY = ?1", q(&t)),
					&vals![global_id],
				)?;
			}
		}
		let n = self.db.exec(
			&format!("DELETE FROM {} WHERE GlobalRecordId = ?1", q(&form.name)),
			&vals![global_id],
		)?;
		if n == 0 {
			return Err(DataError::Format(format!(
				"no record {global_id} in {}",
				form.name
			)));
		}
		tx.commit()?;
		Ok(())
	}

	/// Remove every record marked deleted, for good. Returns how many.
	pub fn purge_deleted(&mut self, form: &Form) -> Result<usize, DataError> {
		self.check_record_removal()?;
		let gone: Vec<String> = self
			.records(form)?
			.into_iter()
			.filter(|r| r.deleted)
			.map(|r| r.global_id)
			.collect();
		for g in &gone {
			self.purge_record(form, g)?;
		}
		Ok(gone.len())
	}

	/// Plan a permanent, cascading delete of `form`'s records with these
	/// `UniqueKey`s: the records themselves, their related child records
	/// (through related-form buttons) and grid rows. Nothing is changed.
	pub fn cascade_plan(&self, form: &Form, keys: &[i64]) -> Result<CascadePlan, DataError> {
		let mut plan = CascadePlan::default();
		if keys.is_empty() {
			return Ok(plan);
		}
		let key_params: Vec<Val> = keys.iter().map(|k| Val::Int(*k)).collect();
		let mut top_ids = self.ids_by_column(&form.name, "UniqueKey", &key_params)?;
		let mut seen = std::collections::HashSet::new();
		top_ids.retain(|id| seen.insert(id.clone()));
		plan.records = top_ids.len();
		if top_ids.is_empty() {
			return Ok(plan);
		}
		let mut visited = std::collections::HashSet::new();
		self.cascade_collect(form, &top_ids, &mut plan, &mut visited)?;
		Ok(plan)
	}

	/// Delete every row a [`CascadePlan`] found, in one transaction.
	pub fn cascade_execute(&mut self, plan: &CascadePlan) -> Result<(), DataError> {
		self.check_record_removal()?;
		let tx = self.db.begin()?;
		for set in &plan.sets {
			self.delete_set(set)?;
		}
		tx.commit()
	}

	/// Every row a [`CascadePlan`] will remove, for the PostgreSQL backup
	/// CSVs (SQLite backs up the whole file instead).
	pub fn cascade_backup_rows(
		&self,
		plan: &CascadePlan,
	) -> Result<Vec<DeletedRows>, DataError> {
		let mut out = Vec::new();
		for set in &plan.sets {
			let columns = self.db.columns(&set.table)?;
			let rows = self.select_set(set)?;
			out.push(DeletedRows { table: set.table.clone(), columns, rows });
		}
		Ok(out)
	}

	/// Mark records deleted (`RECSTATUS = 0`) or restored (`RECSTATUS = 1`)
	/// by `UniqueKey`, as Analysis DELETE / UNDELETE do. Returns how many
	/// rows changed.
	pub fn set_deleted_keys(
		&mut self,
		form: &Form,
		keys: &[i64],
		deleted: bool,
	) -> Result<usize, DataError> {
		self.check_record_removal()?;
		if keys.is_empty() {
			return Ok(0);
		}
		let Some(actual) = self.db.table(&form.name)? else { return Ok(0) };
		let tx = self.db.begin()?;
		let mut n = 0usize;
		for chunk in keys.chunks(500) {
			let marks: Vec<String> =
				(2..=chunk.len() + 1).map(|k| format!("?{k}")).collect();
			let mut params: Vec<Val> = vec![Val::Int(if deleted { 0 } else { 1 })];
			params.extend(chunk.iter().map(|k| Val::Int(*k)));
			n += self.db.exec(
				&format!(
					"UPDATE {} SET RECSTATUS = ?1 WHERE UniqueKey IN ({})",
					q(&actual),
					marks.join(", ")
				),
				&params,
			)? as usize;
		}
		tx.commit()?;
		Ok(n)
	}

	/// Which of `keys` are marked deleted (`RECSTATUS = 0`).
	pub fn marked_deleted_keys(
		&self,
		form: &Form,
		keys: &[i64],
	) -> Result<Vec<i64>, DataError> {
		if keys.is_empty() {
			return Ok(Vec::new());
		}
		let Some(actual) = self.db.table(&form.name)? else { return Ok(Vec::new()) };
		let mut out = Vec::new();
		for chunk in keys.chunks(500) {
			let marks: Vec<String> =
				(1..=chunk.len()).map(|k| format!("?{k}")).collect();
			let params: Vec<Val> = chunk.iter().map(|k| Val::Int(*k)).collect();
			let sql = format!(
				"SELECT UniqueKey FROM {} WHERE RECSTATUS = 0 AND UniqueKey IN ({})",
				q(&actual),
				marks.join(", ")
			);
			for r in self.db.rows(&sql, &params)? {
				if let Some(k) = r[0].int() {
					out.push(k);
				}
			}
		}
		Ok(out)
	}

	/// `GlobalRecordId`s where `key_col` matches the given parameters, in
	/// key order; `None` when the table does not exist yet.
	fn ids_by_column(
		&self,
		table: &str,
		key_col: &str,
		params: &[Val],
	) -> Result<Vec<String>, DataError> {
		if params.is_empty() {
			return Ok(Vec::new());
		}
		let Some(actual) = self.db.table(table)? else { return Ok(Vec::new()) };
		let mut out = Vec::new();
		for chunk in params.chunks(500) {
			let marks: Vec<String> =
				(1..=chunk.len()).map(|k| format!("?{k}")).collect();
			let sql = format!(
				"SELECT GlobalRecordId FROM {} WHERE {} IN ({}) ORDER BY {}",
				q(&actual),
				q(key_col),
				marks.join(", "),
				q(key_col)
			);
			out.extend(self
				.db
				.rows(&sql, chunk)?
				.into_iter()
				.filter_map(|r| r[0].text()));
		}
		Ok(out)
	}

	/// How many rows of `table` have `key_col` among the parameters.
	fn count_matching(
		&self,
		table: &str,
		key_col: &str,
		params: &[Val],
	) -> Result<usize, DataError> {
		if params.is_empty() {
			return Ok(0);
		}
		let mut total = 0usize;
		for chunk in params.chunks(500) {
			let marks: Vec<String> =
				(1..=chunk.len()).map(|k| format!("?{k}")).collect();
			let sql = format!(
				"SELECT COUNT(*) FROM {} WHERE {} IN ({})",
				q(table),
				q(key_col),
				marks.join(", ")
			);
			total += self.db.value(&sql, chunk)?.int().unwrap_or(0) as usize;
		}
		Ok(total)
	}

	fn cascade_collect(
		&self,
		form: &Form,
		parent_ids: &[String],
		plan: &mut CascadePlan,
		visited: &mut std::collections::HashSet<String>,
	) -> Result<(), DataError> {
		if parent_ids.is_empty() {
			return Ok(());
		}
		if !visited.insert(form.name.to_ascii_lowercase()) {
			return Ok(());
		}
		let text: Vec<Val> = parent_ids.iter().map(|s| Val::Text(s.clone())).collect();

		// grid rows belong to this form (FKEY), and go with its records
		for g in form.fields.iter().filter(|f| f.def.kind == FieldType::Grid) {
			let table = grid_table(form, g.page_id, &g.def.name);
			if let Some(actual) = self.db.table(&table)? {
				plan.related += self.count_matching(&actual, "FKEY", &text)?;
				self.push_delete(
					plan,
					&actual,
					DeleteKey::FKey,
					parent_ids.to_vec(),
				);
			}
		}

		// related forms, children first, as Epi Info's cascade does
		for f in form.fields.iter().filter(|f| f.def.kind == FieldType::Related) {
			let Some(child_name) =
				f.def.related.as_deref().filter(|n| !n.trim().is_empty())
			else {
				continue;
			};
			let Ok(child) = self.form(child_name) else { continue };
			let mut child_ids = self.ids_by_column(&child.name, "FKEY", &text)?;
			let mut seen = std::collections::HashSet::new();
			child_ids.retain(|id| seen.insert(id.clone()));
			if child_ids.is_empty() {
				continue;
			}
			plan.related += child_ids.len();
			self.cascade_collect(&child, &child_ids, plan, visited)?;
		}

		// this form's page tables and base table (GlobalRecordId)
		for page in &form.pages {
			let table = form.page_table(page.page_id);
			if let Some(actual) = self.db.table(&table)? {
				self.push_delete(
					plan,
					&actual,
					DeleteKey::GlobalRecordId,
					parent_ids.to_vec(),
				);
			}
		}
		if let Some(actual) = self.db.table(&form.name)? {
			self.push_delete(
				plan,
				&actual,
				DeleteKey::GlobalRecordId,
				parent_ids.to_vec(),
			);
		}
		Ok(())
	}

	fn push_delete(
		&self,
		plan: &mut CascadePlan,
		table: &str,
		key: DeleteKey,
		ids: Vec<String>,
	) {
		if ids.is_empty() {
			return;
		}
		if let Some(existing) = plan
			.sets
			.iter_mut()
			.find(|s| s.table.eq_ignore_ascii_case(table) && s.key == key)
		{
			for id in ids {
				if !existing.ids.iter().any(|e| e == &id) {
					existing.ids.push(id);
				}
			}
		} else {
			plan.sets.push(DeleteSet { table: table.to_string(), key, ids });
		}
	}

	fn delete_set(&self, set: &DeleteSet) -> Result<(), DataError> {
		let col = match set.key {
			DeleteKey::GlobalRecordId => "GlobalRecordId",
			DeleteKey::FKey => "FKEY",
		};
		for chunk in set.ids.chunks(500) {
			let marks: Vec<String> =
				(1..=chunk.len()).map(|k| format!("?{k}")).collect();
			let params: Vec<Val> = chunk.iter().map(|s| Val::Text(s.clone())).collect();
			self.db.exec(
				&format!(
					"DELETE FROM {} WHERE {} IN ({})",
					q(&set.table),
					q(col),
					marks.join(", ")
				),
				&params,
			)?;
		}
		Ok(())
	}

	fn select_set(&self, set: &DeleteSet) -> Result<Vec<Vec<Val>>, DataError> {
		let col = match set.key {
			DeleteKey::GlobalRecordId => "GlobalRecordId",
			DeleteKey::FKey => "FKEY",
		};
		let mut out = Vec::new();
		for chunk in set.ids.chunks(500) {
			let marks: Vec<String> =
				(1..=chunk.len()).map(|k| format!("?{k}")).collect();
			let params: Vec<Val> = chunk.iter().map(|s| Val::Text(s.clone())).collect();
			let sql = format!(
				"SELECT * FROM {} WHERE {} IN ({})",
				q(&set.table),
				q(col),
				marks.join(", ")
			);
			out.extend(self.db.rows(&sql, &params)?);
		}
		Ok(out)
	}

	/// How many records have a value in a field.
	pub fn values_in(&self, form: &Form, field_id: i64) -> Result<usize, DataError> {
		let f = form
			.fields
			.iter()
			.find(|f| f.field_id == field_id)
			.ok_or_else(|| DataError::Format(format!("no field {field_id}")))?;
		if f.def.kind == FieldType::Grid {
			return Ok(match self.db.table(&grid_table(form, f.page_id, &f.def.name))? {
				Some(t) => self
					.db
					.value(&format!("SELECT COUNT(DISTINCT FKEY) FROM {}", q(&t)), &[])?
					.int()
					.unwrap_or(0) as usize,
				None => 0,
			});
		}
		if !f.def.kind.has_data() {
			return Ok(0);
		}
		let n =
			self.db.value(
				&format!(
					"SELECT COUNT(*) FROM {} WHERE {} IS NOT NULL",
					q(&form.page_table(f.page_id)),
					q(&f.def.name)
				),
				&[],
			)?
			.int()
			.unwrap_or(0);
		Ok(n as usize)
	}

	/// Remove a field together with whatever was entered in it. Cannot be
	/// undone (ask first).
	pub fn delete_field_and_data(
		&mut self,
		form: &Form,
		field_id: i64,
	) -> Result<(), DataError> {
		let f = form
			.fields
			.iter()
			.find(|f| f.field_id == field_id)
			.ok_or_else(|| DataError::Format(format!("no field {field_id}")))?
			.clone();
		if f.def.kind.has_data() {
			self.db.exec(
				&format!(
					"UPDATE {} SET {} = NULL",
					q(&form.page_table(f.page_id)),
					q(&f.def.name)
				),
				&[],
			)?;
		}
		if f.def.kind == FieldType::Grid {
			if let Some(t) = self.db.table(&grid_table(form, f.page_id, &f.def.name))? {
				self.db.exec(&format!("DELETE FROM {}", q(&t)), &[])?;
			}
		}
		self.delete_field(form, field_id)
	}

	/// Remove a form: its fields, pages, records and data tables. Cannot be
	/// undone (ask first).
	pub fn delete_form(&mut self, form: &Form) -> Result<(), DataError> {
		self.ensure_rules()?;
		let tx = self.db.begin()?;
		for f in &form.fields {
			let code = format!("code{}{}", form.name, f.def.name).to_lowercase();
			self.db.batch(&format!("DROP TABLE IF EXISTS {};", q(&code)))?;
			if f.def.kind == FieldType::Grid {
				self.db.batch(&format!(
					"DROP TABLE IF EXISTS {};",
					q(&grid_table(form, f.page_id, &f.def.name))
				))?;
			}
		}
		for p in &form.pages {
			self.db.batch(&format!(
				"DROP TABLE IF EXISTS {};",
				q(&form.page_table(p.page_id))
			))?;
		}
		self.db.batch(&format!("DROP TABLE IF EXISTS {};", q(&form.name)))?;
		self.db.exec("DELETE FROM metaFields WHERE ViewId = ?1", &vals![form.view_id])?;
		self.db.exec("DELETE FROM metaPages WHERE ViewId = ?1", &vals![form.view_id])?;
		self.db.exec("DELETE FROM metaViews WHERE ViewId = ?1", &vals![form.view_id])?;
		self.db.exec("DELETE FROM metaRules WHERE ViewId = ?1", &vals![form.view_id])?;
		tx.commit()?;
		Ok(())
	}

	fn ensure_rules(&self) -> Result<(), DataError> {
		self.db.batch(RULES)
	}

	/// Store one rule, replacing the field's rule of that kind.
	fn put_rule(
		&self,
		view: i64,
		field: &str,
		kind: RuleKind,
		expression: &str,
		message: &str,
	) -> Result<(), DataError> {
		self.db.exec("DELETE FROM metaRules WHERE ViewId = ?1 AND lower(FieldName) = lower(?2) AND Kind = ?3", &vals![view, field, kind.name()])?;
		self.db.exec("INSERT INTO metaRules (ViewId, FieldName, Kind, Expression, Message) VALUES (?1, ?2, ?3, ?4, ?5)", &vals![view, field, kind.name(), expression, message])?;
		Ok(())
	}

	/// The form's check-code rules, in field order.
	pub fn rules(&self, form: &Form) -> Result<Vec<Rule>, DataError> {
		self.ensure_rules()?;
		let mut v: Vec<Rule> = self
			.db
			.rows("SELECT FieldName, Kind, Expression, COALESCE(Message, '') FROM metaRules WHERE ViewId = ?1", &vals![form.view_id])?
			.iter()
			.filter_map(|r| RuleKind::from_name(&txt(&r[1])).map(|kind| Rule { field: txt(&r[0]), kind, expression: txt(&r[2]), message: txt(&r[3]) }))
			.collect();
		v.sort_by_key(|r| {
			(
				form.fields
					.iter()
					.position(|x| x.def.name.eq_ignore_ascii_case(&r.field))
					.unwrap_or(usize::MAX),
				r.kind as u8,
			)
		});
		Ok(v)
	}

	/// Set (or, with None, remove) one rule of a field, and rewrite the
	/// form's Epi Info check code to match.
	pub fn set_rule(
		&mut self,
		form: &Form,
		field: &str,
		kind: RuleKind,
		rule: Option<(&str, &str)>,
	) -> Result<(), DataError> {
		self.ensure_rules()?;
		if form.field(field).is_none() {
			return Err(DataError::Format(format!(
				"no field called \"{field}\" in {}",
				form.name
			)));
		}
		let foreign = self.foreign_check_code(form)?;
		match rule.filter(|(e, _)| !e.trim().is_empty()) {
			Some((e, m)) => {
				self.put_rule(form.view_id, field, kind, e.trim(), m.trim())?
			}
			None => {
				self.db.exec("DELETE FROM metaRules WHERE ViewId = ?1 AND lower(FieldName) = lower(?2) AND Kind = ?3", &vals![form.view_id, field, kind.name()])?;
			}
		}
		self.write_check_code(form, &foreign)
	}

	/// The form's "show only if" rules: (field, condition), in field order.
	pub fn show_if_rules(&self, form: &Form) -> Result<Vec<(String, String)>, DataError> {
		Ok(self.rules(form)?
			.into_iter()
			.filter(|r| r.kind == RuleKind::ShowIf)
			.map(|r| (r.field, r.expression))
			.collect())
	}

	/// Set (or remove) a field's "show only if" condition.
	pub fn set_show_if(
		&mut self,
		form: &Form,
		field: &str,
		condition: Option<&str>,
	) -> Result<(), DataError> {
		self.set_rule(form, field, RuleKind::ShowIf, condition.map(|c| (c, "")))
	}

	/// The form's check code as stored (Epi Info's, ours, or both).
	pub fn check_code(&self, form: &Form) -> Result<String, DataError> {
		Ok(self.db
			.value(
				"SELECT CheckCode FROM metaViews WHERE ViewId = ?1",
				&vals![form.view_id],
			)?
			.text()
			.unwrap_or_default())
	}

	/// The part of the form's check code that our designer did not write:
	/// a form made in Epi Info 7 keeps its own code, and our rules go below
	/// [`RULES_MARK`]. Code with no mark is ours if it is exactly what our
	/// rules make (projects made here before the mark existed). Call it
	/// before changing rules or fields.
	pub fn foreign_check_code(&self, form: &Form) -> Result<String, DataError> {
		let stored = self.check_code(form)?;
		if let Some(at) = stored.find(RULES_MARK) {
			return Ok(stored[..at].trim_end().to_string());
		}
		// no mark (made here before the mark, or by Epi Info): ours if it
		// has exactly the blocks our rules make, in any order (moving a
		// field reorders them)
		if stored.trim().is_empty()
			|| same_blocks(&stored, &self.generated_check_code(form)?)
		{
			return Ok(String::new());
		}
		Ok(stored)
	}

	/// Epi Info check code for the rules: defaults before a new record;
	/// after each field others depend on, show/hide and calculate them;
	/// checks after their own field. `foreign`: Epi Info's own code, kept
	/// first.
	/// Save hand-written Check Code and regenerate the Rules below their mark.
	pub fn write_foreign_check_code(
		&self,
		form: &Form,
		foreign: &str,
	) -> Result<(), DataError> {
		self.write_check_code(form, foreign)
	}

	fn write_check_code(&self, form: &Form, foreign: &str) -> Result<(), DataError> {
		let ours = self.generated_check_code(form)?;
		// our part always under the mark, so it is never taken for Epi
		// Info's own code (and never run twice)
		let code = match (foreign.trim().is_empty(), ours.is_empty()) {
			(_, true) => foreign.to_string(),
			(true, false) => format!("{RULES_MARK}\n{ours}"),
			(false, false) => format!("{}\n\n{RULES_MARK}\n{ours}", foreign.trim_end()),
		};
		self.db.exec(
			"UPDATE metaViews SET CheckCode = ?1 WHERE ViewId = ?2",
			&vals![code, form.view_id],
		)?;
		Ok(())
	}

	fn generated_check_code(&self, form: &Form) -> Result<String, DataError> {
		let rules = self.rules(form)?;
		let mut code = String::new();
		let defaults: Vec<&Rule> =
			rules.iter().filter(|r| r.kind == RuleKind::Default).collect();
		if !defaults.is_empty() {
			code.push_str("Record\n    Before\n");
			for r in defaults {
				code.push_str(&format!(
					"        ASSIGN {} = {}\n",
					r.field, r.expression
				));
			}
			code.push_str("    End-Before\nEnd-Record\n");
		}
		for trigger in &form.fields {
			let name = &trigger.def.name;
			let mut body = String::new();
			for r in rules.iter().filter(|r| {
				matches!(r.kind, RuleKind::ShowIf | RuleKind::Calculate)
					&& mentions(&r.expression, name)
			}) {
				match r.kind {
					RuleKind::ShowIf => body.push_str(&format!(
						"        IF {} THEN\n            UNHIDE {}\n        ELSE\n            HIDE {}\n        END-IF\n",
						r.expression, r.field, r.field
					)),
					_ => body.push_str(&format!("        ASSIGN {} = {}\n", r.field, r.expression)),
				}
			}
			for r in rules.iter().filter(|r| {
				r.kind == RuleKind::Check && r.field.eq_ignore_ascii_case(name)
			}) {
				body.push_str(&format!(
					"        IF NOT ({}) THEN\n            DIALOG \"{}\"\n            GOTO {}\n        END-IF\n",
					r.expression,
					r.message.replace('"', "'"),
					r.field
				));
			}
			if !body.is_empty() {
				code.push_str(&format!(
					"Field {name}\n    After\n{body}    End-After\nEnd-Field\n"
				));
			}
		}
		Ok(code)
	}

	/// The ViewId a related-form field opens (checked: another form of
	/// this project).
	fn related_view(&self, form: &Form, def: &FieldDef) -> Result<Option<i64>, DataError> {
		if def.kind != FieldType::Related {
			return Ok(None);
		}
		let target = def.related.as_deref().filter(|t| !t.trim().is_empty()).ok_or_else(
			|| DataError::Format(format!("{}: choose the form it opens", def.name)),
		)?;
		if target.eq_ignore_ascii_case(&form.name) {
			return Err(DataError::Format(format!(
				"{}: a form cannot open itself",
				def.name
			)));
		}
		self.view_id(target).map(Some)
	}

	/// Link a record of a related form to its parent record (FKEY).
	pub fn set_parent(
		&self,
		form: &Form,
		global_id: &str,
		parent: &str,
	) -> Result<(), DataError> {
		self.db.exec(
			&format!(
				"UPDATE {} SET FKEY = ?1 WHERE GlobalRecordId = ?2",
				q(&form.name)
			),
			&vals![parent, global_id],
		)?;
		Ok(())
	}

	/// How many (not deleted) records of `child` belong to `parent`.
	pub fn children(&self, child: &str, parent: &str) -> Result<usize, DataError> {
		let f = self.form(child)?;
		Ok(self.records(&f)?
			.iter()
			.filter(|r| !r.deleted && r.fkey.as_deref() == Some(parent))
			.count())
	}
}

/// A field placed by hand. Sieben marks each field 0 or 1; no mark at all is
/// a field straight from Epi Info 7, placed where its positions say.
fn placed(r: &[Val], kind: FieldType) -> bool {
	match r[22].int() {
		Some(mark) => mark == 1,
		None => {
			kind == FieldType::Checkbox
				|| (r[23].real().is_some() && r[24].real().is_some())
		}
	}
}
