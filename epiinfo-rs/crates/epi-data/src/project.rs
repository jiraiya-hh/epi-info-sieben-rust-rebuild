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

mod cascade;
mod fields;
mod forms;
mod kinds;
mod records;
mod rules;
mod upgrade;

pub use kinds::*;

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

#[cfg(test)]
mod time_tests;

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

/// A field's lists as stored: (List, SourceTableName, column).
type StoredLists = (Option<String>, Option<String>, Option<String>);

pub mod base;
mod keep;
pub mod offline;
mod package;
mod receive;
pub use keep::{FormMerge, ImportRules, MergeReport};
pub use package::PackageChoice;
pub use receive::Received;

pub struct Project {
	/// The file, or the postgresql:// address.
	pub path: PathBuf,
	db: Db,
	/// For a clinic's copy: the port on this computer where the line to the
	/// base comes out, while it is open.
	way: std::cell::Cell<Option<u16>>,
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
	/// Whether the project is on a PostgreSQL server.
	pub fn is_shared(&self) -> bool {
		self.db.is_pg()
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
