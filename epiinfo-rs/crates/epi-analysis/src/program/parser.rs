//! Parse Analysis programs (.pgm / .pgm7 text) into statements.
//!
//! Follows `Epi.Core.Interpreter/grammar/EpiInfo.Analysis.Grammar.grm` for the
//! commands supported so far; any other command becomes
//! [`Stmt::Unsupported`] so the rest of a program still runs.

mod data;
mod expr;
mod maps;
mod output;
mod stats;

use super::lexer::{lex, lex_with_joins, LexError, Tok, Token};

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
	Num(f64),
	Str(String),
	Missing,
	Yes,
	No,
	Var(String),
	Neg(Box<Expr>),
	Not(Box<Expr>),
	Bin(BinOp, Box<Expr>, Box<Expr>),
	Call(String, Vec<Expr>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
	Add,
	Sub,
	Mul,
	Div,
	Pow,
	Mod,
	Concat,
	Eq,
	Ne,
	Lt,
	Le,
	Gt,
	Ge,
	/// Text matching a pattern: `*` any letters, `?` one (Epi Info's LIKE).
	Like,
	And,
	Or,
	Xor,
}

/// One RECODE rule: a value or a range (LOVALUE / HIVALUE allowed), or ELSE.
#[derive(Debug, Clone, PartialEq)]
pub enum RecodeFrom {
	Value(Expr),
	/// lo - hi; `None` = LOVALUE / HIVALUE
	Range(Option<Expr>, Option<Expr>),
	Else,
}

/// What a DIALOG asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum DialogKind {
	/// Just a message (no variable).
	Message,
	Number,
	Text,
	YesNo,
	Date,
	DateTime,
	Time,
	/// One of these.
	Choice(Vec<String>),
	/// One of a variable's values in a table or form (DBVALUES table variable).
	Values {
		table: String,
		variable: String,
	},
	/// A variable's name (DBVARIABLES).
	Variables,
	/// A form of the project read (DBVIEWS).
	Forms,
	/// A file to read (READ, DATABASES) or write (WRITE), with the file
	/// picker's extensions (DATABASES defaults to data/project files).
	File {
		write: bool,
		extensions: Vec<String>,
	},
}

/// A statement with the source line it starts on.
#[derive(Debug, Clone, PartialEq)]
pub struct Located {
	pub line: usize,
	/// Last line of the command, including END for a block.
	pub end_line: usize,
	pub stmt: Stmt,
	/// The dates written in it as 12/01/2026, whose order must be known.
	pub dates: Vec<WrittenDate>,
}

/// 12/01/2026 in a program.
#[derive(Debug, Clone, PartialEq)]
pub struct WrittenDate {
	pub text: String,
	/// In quotes it is a date only when this variable holds dates.
	pub compared_with: Option<String>,
}

impl WrittenDate {
	/// The dates among the tokens of one statement.
	fn all(toks: &[Token]) -> Vec<WrittenDate> {
		(0..toks.len()).filter_map(|i| WrittenDate::at(toks, i)).collect()
	}

	fn at(toks: &[Token], i: usize) -> Option<WrittenDate> {
		let Tok::Str(text) = &toks[i].tok else { return None };
		if text.split('/').count() != 3 {
			return None;
		}
		let written =
			|compared_with| Some(WrittenDate { text: text.clone(), compared_with });
		// "12/01/2026" <= Onset, or Onset >= "12/01/2026"
		let name_beside = |op: Option<usize>, name: Option<usize>| {
			let (op, name) = (toks.get(op?)?, toks.get(name?)?);
			match (&op.tok, &name.tok) {
				(Tok::Op("=" | "<>" | "<" | ">" | "<=" | ">="), Tok::Ident(n)) => {
					Some(n.clone())
				}
				_ => None,
			}
		};
		let before = (i.checked_sub(1), i.checked_sub(2));
		// the lexer writes a date without quotes as TXTTODATE("…")
		if let (Some(op), Some(name)) = before {
			let function = matches!(&toks[name].tok, Tok::Ident(n) if n.eq_ignore_ascii_case("TXTTODATE"));
			if function && toks[op].tok == Tok::Op("(") {
				return written(None);
			}
		}
		let name = name_beside(before.0, before.1)
			.or_else(|| name_beside(Some(i + 1), Some(i + 2)))?;
		written(Some(name))
	}
}

/// DEFINE's lifetime: a working variable of the current data, one value for
/// the whole run, or one stored on disk between runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefineScope {
	Standard,
	Global,
	Permanent,
}

/// TYPEOUT's formatting: the effect words and an optional TEXTFONT colour/size.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TypeoutStyle {
	/// Recognised effects in the order written: BOLD, ITALIC, UNDERLINE.
	pub effects: Vec<String>,
	/// The colour as written (a name such as RED, or #RRGGBB).
	pub color: Option<String>,
	/// The size as written (12, +2, -2), only when it is a whole number.
	pub size: Option<String>,
	/// Options EI7 does not style; shown as a note, not an error.
	pub notes: Vec<String>,
}

/// Which variables `DISPLAY DBVARIABLES` lists.
#[derive(Debug, Clone, PartialEq)]
pub enum DisplayFilter {
	/// Everything the current data has: fields plus variables made here.
	All,
	/// DEFINEd, GLOBAL and PERMANENT variables only.
	Define,
	/// The source's data fields only.
	FieldVar,
	/// The named variables (`LIST ids` or bare ids).
	List(Vec<String>),
}

/// How CLEANNAMES writes a name of several words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NameStyle {
	/// patient_last_name, as R and REDCap users write it. What CLEANNAMES
	/// alone has meant since it was added, so saved programs keep working.
	#[default]
	Snake,
	/// PatientLastName, as the Epi Info 7 User Guide advises.
	Pascal,
}

/// CLEANDATE BEFORE=later DAYS=n SWAP: what the date must agree with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DateLimit {
	/// The date that comes on the same day or later.
	pub before: String,
	/// The most days between them.
	pub days: Option<u32>,
	/// Swap day and month where only that agrees.
	pub swap: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
	Command {
		name: String,
		body: Vec<Located>,
	},
	Call(String),
	/// READ {file}:form   (`what` = form, table or sheet)
	Read {
		path: String,
		what: Option<String>,
		/// HEADER=n: the row with the headings (CSV and Excel)
		heading: Option<usize>,
		line: usize,
	},
	ReadStack(crate::stack::StackSpec),
	/// SELECT expr; SELECT alone cancels the selection
	Select(Option<Expr>),
	Execute(crate::desktop::Launch),
	DeleteFile(String, bool),
	DeleteTable {
		path: Option<String>,
		name: String,
		silent: bool,
		keep: bool,
	},
	PrintOut(Option<String>),
	Beep,
	DefineGroup {
		name: String,
		fields: Vec<String>,
	},
	DefineObject {
		name: String,
		class: String,
	},
	Define {
		name: String,
		kind: Option<String>,
		scope: DefineScope,
		expr: Option<Expr>,
	},
	Assign {
		name: String,
		expr: Expr,
	},
	If {
		cond: Expr,
		then: Vec<Located>,
		otherwise: Vec<Located>,
	},
	Recode {
		from: String,
		to: String,
		rules: Vec<(RecodeFrom, Expr)>,
		ordered: bool,
	},
	/// `weight`: WEIGHTVAR without PSUVAR (frequency weights)
	Freq {
		vars: Vec<String>,
		except: Vec<String>,
		strata: Option<String>,
		weight: Option<String>,
	},
	/// `more`: further exposures (TABLES A B C OUTCOME gives one table each).
	Tables(TablesSpec),
	/// `strata`: MEANS … STRATAVAR=, one report per stratum.
	Means {
		var: String,
		by: Option<String>,
		weight: Option<String>,
		strata: Option<String>,
		out: Option<String>,
		/// CHECKS=ON: test and plot what the ANOVA assumes.
		checks: bool,
	},
	Table1 {
		/// True for a name in brackets: count each value.
		vars: Vec<(String, bool)>,
		by: Option<String>,
		median: bool,
		pvalue: bool,
	},
	/// DESCRIBE [var1 var2 … | *] [BY group]
	Describe {
		vars: Vec<String>,
		by: Option<String>,
	},
	/// CORRELATE var1 var2 …: Pearson and Spearman for every pair.
	Correlate(Vec<String>),
	/// Paired t-test and effect size for two measurements on the same records.
	TTest {
		first: String,
		second: String,
		/// CHECKS=ON: test and plot what the t-test assumes.
		checks: bool,
	},
	/// FREQ with PSUVAR=: complex sample frequencies
	CsFreq {
		vars: Vec<String>,
		except: Vec<String>,
		design: crate::complex::SurveySpec,
	},
	/// TABLES with PSUVAR=
	CsTables {
		exposure: String,
		outcome: String,
		design: crate::complex::SurveySpec,
	},
	/// MEANS with PSUVAR=
	CsMeans {
		var: String,
		by: Option<String>,
		design: crate::complex::SurveySpec,
	},
	/// LOGISTIC outcome = terms [PVALUE=95%] [MATCHVAR=set]
	/// `intercept: false` with NOINTERCEPT.
	Logistic(LogisticSpec),
	/// KMSURVIVAL time = group * status (failure value)
	KmSurvival(KmSurvivalSpec),
	/// GRAPH var [* by] GRAPHTYPE="Epi Curve" [STRATAVAR=x] [INTERVAL="6 Hours"] ...
	Graph(GraphSpec),
	/// DISPLAY DBVARIABLES [DEFINE | FIELDVAR | LIST ids | ids]
	/// | DISPLAY DBVIEWS [file] | DISPLAY TABLES [file]   [OUTTABLE=name]
	Display {
		what: String,
		filter: DisplayFilter,
		file: Option<String>,
		out_table: Option<String>,
	},
	/// UNDEFINE name | UNDEFINE *
	Undefine(Vec<String>),
	/// HIDE / UNHIDE vars, or * EXCEPT vars
	Hide {
		vars: Vec<String>,
		except: bool,
		hide: bool,
	},
	/// MAP COUNT(var) KEY :: {areas} : FEATUREKEY [DENOMINATOR = var] [TITLETEXT = ""]
	/// `points`: the records on top, a second layer (lat, lon, colour by).
	MapAreas(MapAreasSpec),
	/// MAP POINTS LAT LON [* GROUP] [:: {areas}] [TITLETEXT = ""]
	/// `cluster`: nearby records as one circle with their number.
	MapPoints(MapPointsSpec),
	Nearest(NearestSpec),
	Clusters(ClustersSpec),
	/// MATCH exposure outcome MATCHVAR = set variable(s)
	Match {
		exposure: String,
		outcome: String,
		match_vars: Vec<String>,
	},
	/// SET option = value [, value...] ...; none: show the settings.
	Set(Vec<(String, Vec<String>)>),
	/// DIALOG "prompt" [variable kind] [TITLETEXT="..."]: a message, or a
	/// question whose answer goes into the variable.
	Dialog {
		prompt: String,
		var: Option<String>,
		kind: DialogKind,
		title: Option<String>,
	},
	/// ROUTEOUT {file} [REPLACE|APPEND]
	RouteOut {
		path: String,
		append: bool,
	},
	CloseOut,
	/// HEADER n "text"
	Header {
		level: u32,
		text: String,
	},
	/// TYPEOUT {file} [(BOLD, ITALIC, UNDERLINE)] [TEXTFONT colour size]
	TypeoutFile {
		path: String,
		style: TypeoutStyle,
	},
	/// RUNPGM {file}; RUNPGM "name" (a program saved in the open project);
	/// RUNPGM {project}:name (a program saved in another project).
	RunPgm(RunPgm),
	Quit,
	CancelSort,
	/// DELETE * | DELETE condition [PERMANENT] [RUNSILENT] [SAVEDATA]
	Delete {
		cond: Option<Expr>,
		permanent: bool,
		silent: bool,
		savedata: bool,
	},
	/// UNDELETE * | UNDELETE condition
	Undelete(Option<Expr>),
	SelectColumns {
		patterns: Vec<String>,
		keep: bool,
	},
	/// CLEANNAMES [STYLE=PASCAL|SNAKE]
	CleanNames(NameStyle),
	/// CLEANAGE source TO target [MONTHS]: ages written as text, as years.
	CleanAge {
		from: String,
		to: String,
		months: bool,
	},
	/// CLEANDATE source TO target [FIRSTYEAR=1927] [BEFORE=later [DAYS=n]
	/// [SWAP]]: typed dates
	/// and Excel day numbers as dates, checked beside a later date.
	CleanDate {
		from: String,
		to: String,
		/// The first of the hundred years a two-digit year can mean.
		first_year: Option<i32>,
		limit: Option<DateLimit>,
	},
	/// CLEANTEXT source TO target, then "old" = "new" lines and END.
	CleanText {
		from: String,
		to: String,
		fixes: Vec<super::tidy::Fix>,
	},
	RemoveEmpty,
	Duplicates(Vec<String>),
	RenameColumn {
		from: String,
		to: String,
	},
	ReshapeLong {
		vars: Vec<String>,
		names: String,
		values: String,
		id: String,
	},
	ReshapeWide {
		value: String,
		by: String,
		id: String,
	},
	/// READ TableName: a table made in this session (SUMMARIZE ... TO)
	ReadTable(String),
	/// SUMMARIZE name::FUNC(var), ... TO table [STRATAVAR=...] [WEIGHTVAR=w]
	Summarize {
		aggs: Vec<crate::combine::Aggregate>,
		to: String,
		strata: Vec<String>,
		weight: Option<String>,
	},
	/// MERGE source [HEADER=n] KEY::KEY [AND ...] [APPEND|UPDATE]
	Merge {
		source: Source,
		keys: Vec<(String, String)>,
		mode: crate::combine::MergeMode,
	},
	/// RELATE source [HEADER=n] KEY::KEY [AND ...] [ALL|MATCHING] [UNIQUE|ONCE] [FOUND=x]
	Relate {
		source: Source,
		keys: Vec<(String, String)>,
		how: crate::combine::RelateHow,
	},
	/// WRITE [REPLACE|APPEND] "Text"|"Epi7" {file}[:table] * [EXCEPT vars] | vars
	Write(WriteSpec),
	/// COXPH time = terms * status (failure value) [STRATAVAR=...]
	CoxPh(CoxPhSpec),
	/// REGRESS outcome = terms [PVALUE=95%]
	/// `intercept: false` with NOINTERCEPT.
	Regress {
		outcome: String,
		terms: Vec<crate::TermSpec>,
		confidence: f64,
		weight: Option<String>,
		intercept: bool,
		residuals: bool,
		/// CHECKS=ON: test and plot what the model assumes.
		checks: bool,
	},
	List {
		vars: Vec<String>,
		except: Vec<String>,
	},
	Sort {
		keys: Vec<(String, bool)>,
	},
	/// TYPEOUT "text" [(BOLD, ITALIC, UNDERLINE)] [TEXTFONT colour size]
	Typeout {
		text: String,
		style: TypeoutStyle,
	},
	/// A command this rebuild does not run yet (kept so the rest runs).
	Unsupported {
		command: String,
		line: usize,
	},
}

/// Where a RUNPGM takes its program from.
#[derive(Debug, Clone, PartialEq)]
pub enum RunPgm {
	/// RUNPGM {file}: a program file on disk (also "file" with the
	/// file's name; Analysis tries the file first, then the open project).
	File(String),
	/// RUNPGM {project}:name: the program `name` saved in another project.
	Project { project: String, name: String },
}

/// Where MERGE / RELATE take records from: a file ({path}[:table]) or a
/// table made in this session (a bare name).
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
	pub path: String,
	pub what: Option<String>,
	/// HEADER=n: the row with the headings (CSV and Excel)
	pub heading: Option<usize>,
	/// false: `path` names a session table
	pub file: bool,
}

/// TABLES settings: the fields of [`Stmt::Tables`].
#[derive(Debug, Clone, PartialEq)]
pub struct TablesSpec {
	pub force_exact: bool,
	pub exposure: String,
	pub outcome: String,
	pub strata: Option<String>,
	pub weight: Option<String>,
	pub more: Vec<String>,
}

/// WRITE settings: the fields of [`Stmt::Write`].
#[derive(Debug, Clone, PartialEq)]
pub struct WriteSpec {
	pub mode: Option<String>,
	pub format: String,
	pub path: String,
	pub table: Option<String>,
	pub vars: Vec<String>,
	pub except: Vec<String>,
}

/// LOGISTIC settings: the fields of [`Stmt::Logistic`].
#[derive(Debug, Clone, PartialEq)]
pub struct LogisticSpec {
	pub checks: bool,
	pub outcome: String,
	pub terms: Vec<crate::TermSpec>,
	pub confidence: f64,
	pub match_var: Option<String>,
	pub weight: Option<String>,
	pub intercept: bool,
}

/// KMSURVIVAL settings: the fields of [`Stmt::KmSurvival`].
#[derive(Debug, Clone, PartialEq)]
pub struct KmSurvivalSpec {
	pub time: String,
	pub group: String,
	pub status: String,
	pub failure: String,
	pub weight: Option<String>,
	pub out: Option<String>,
}

/// COXPH settings: the fields of [`Stmt::CoxPh`].
#[derive(Debug, Clone, PartialEq)]
pub struct CoxPhSpec {
	pub checks: bool,
	pub time: String,
	pub terms: Vec<crate::TermSpec>,
	pub time_fns: Vec<Option<crate::TimeFunction>>,
	pub status: String,
	pub failure: String,
	pub strata: Vec<String>,
	pub confidence: f64,
	pub weight: Option<String>,
}

/// MAP (areas) settings: the fields of [`Stmt::MapAreas`].
#[derive(Debug, Clone, PartialEq)]
pub struct MapAreasSpec {
	pub agg: String,
	pub var: String,
	pub key: String,
	pub shapes: String,
	pub feature_key: String,
	pub denominator: Option<String>,
	pub population: Option<String>,
	pub per: u32,
	pub smooth: bool,
	pub hotspots: bool,
	pub dot_value: Option<usize>,
	pub title: Option<String>,
	pub background: bool,
	pub facilities: Option<String>,
	pub facility_name: Option<String>,
	pub points: Option<(String, String, Option<String>)>,
}

/// MAP POINTS settings: the fields of [`Stmt::MapPoints`].
#[derive(Debug, Clone, PartialEq)]
pub struct MapPointsSpec {
	pub lat: String,
	pub lon: String,
	pub group: Option<String>,
	pub shapes: Option<String>,
	pub title: Option<String>,
	pub background: bool,
	pub cluster: bool,
	pub radius: Option<f64>,
	pub radius_group: Option<String>,
	pub group_rings: bool,
	pub facilities: Option<String>,
	pub facility_name: Option<String>,
}

/// Fields of the CLUSTERS command.
#[derive(Debug, Clone, PartialEq)]
pub struct ClustersSpec {
	pub output: String,
	pub lat: String,
	pub lon: String,
	pub date: String,
	pub km: f64,
	pub days: i64,
	pub min_cases: usize,
}

/// NEAREST distance [name] = latitude longitude :: {facilities}.
#[derive(Debug, Clone, PartialEq)]
pub struct NearestSpec {
	pub distance: String,
	pub name: Option<String>,
	pub lat: String,
	pub lon: String,
	pub file: String,
	pub name_field: Option<String>,
}

/// A GRAPH command's settings.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GraphSpec {
	pub growth: GrowthSettings,
	pub var: String,
	/// Further main variables (a scatter's y).
	pub more: Vec<String>,
	/// `* VAR`: split each bar (stacked parts / side-by-side columns).
	pub by: Option<String>,
	/// As written: "Epi Curve", "Column", "Bar", "Pie", ...
	pub kind: String,
	/// One graph per value.
	pub strata: Option<String>,
	pub title: Option<String>,
	pub x_title: Option<String>,
	pub y_title: Option<String>,
	pub interval: Option<String>,
	pub start: Option<String>,
	/// WEIGHTVAR=: each record counts as many times as its weight.
	pub weight: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GrowthSettings {
	pub reference: String,
	pub indicator: String,
	pub sex: String,
	pub child: String,
	pub id_field: String,
	/// The child's name for headings (CHILDNAME); the ID when empty.
	pub name: String,
}

impl GrowthSettings {
	/// The child as headings show it: the name, else the ID.
	pub fn shown(&self) -> &str {
		if self.name.is_empty() {
			&self.child
		} else {
			&self.name
		}
	}
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
	pub line: usize,
	pub message: String,
}

impl std::fmt::Display for ParseError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		write!(f, "line {}: {}", self.line, self.message)
	}
}

/// MAP options after the main part of the command.
#[derive(Default)]
struct MapOptions {
	denominator: Option<String>,
	population: Option<String>,
	per: Option<u32>,
	smooth: bool,
	hotspots: bool,
	dot_value: Option<usize>,
	title: Option<String>,
	background: bool,
	cluster: bool,
	radius: Option<f64>,
	radius_group: Option<String>,
	group_rings: bool,
	facilities: Option<String>,
	facility_name: Option<String>,
}

impl From<LexError> for ParseError {
	fn from(e: LexError) -> Self {
		ParseError { line: e.line, message: e.message }
	}
}

pub fn parse(src: &str) -> Result<Vec<Located>, ParseError> {
	let mut joins = Vec::new();
	let toks = lex_with_joins(src, &mut joins)?;
	let mut p = Parser { toks, joins, ..Parser::default() };
	let stmts = p.statements(&[])?;
	if let Some(t) = p.peek() {
		return Err(p.err_at(t.line, format!("unexpected {}", describe(&t.tok))));
	}
	Ok(stmts)
}

/// One predictor, including any interaction and comparison group.
pub(crate) fn parse_term(src: &str) -> Result<crate::TermSpec, ParseError> {
	let mut p = Parser { toks: lex(src)?, ..Parser::default() };
	let term = p.model_term()?;
	p.skip_newlines();
	if p.peek().is_some() {
		return Err(p.err("Expected one model term."));
	}
	Ok(term)
}

/// Parse a single condition or value, e.g. `Ill = (+) AND Age >= 12`
/// (check code's show-if rules use this).
pub fn parse_expr(src: &str) -> Result<Expr, ParseError> {
	let toks = lex(src)?;
	let mut p = Parser { toks, ..Parser::default() };
	let e = p.expr()?;
	p.skip_newlines();
	if let Some(t) = p.peek() {
		return Err(p.err_at(
			t.line,
			format!("unexpected {} after the condition", describe(&t.tok)),
		));
	}
	Ok(e)
}

fn describe(t: &Tok) -> String {
	match t {
		Tok::Ident(s) => format!("\"{s}\""),
		Tok::Num(n) => n.to_string(),
		Tok::Str(s) => format!("\"{s}\""),
		Tok::Url(s) => s.clone(),
		Tok::Brace(s) => format!("{{{s}}}"),
		Tok::Hex(s) => s.clone(),
		Tok::Missing => "(.)".into(),
		Tok::Yes => "(+)".into(),
		Tok::No => "(-)".into(),
		Tok::Op(o) => format!("'{o}'"),
		Tok::Newline => "end of line".into(),
	}
}

/// The extensions a DIALOG READ / WRITE filter names: `*.csv`, `*.csv;*.txt`
/// or a Windows filter such as `CSV files (*.csv)|*.csv`. The result is
/// lower-cased and deduplicated.
fn file_extensions(filter: &str) -> Vec<String> {
	let mut exts: Vec<String> = Vec::new();
	let mut add = |e: &str| {
		let e = e.trim().trim_start_matches('.').to_ascii_lowercase();
		if !e.is_empty()
			&& !e.contains(|c: char| !(c.is_ascii_alphanumeric()))
			&& !exts.iter().any(|x| x == &e)
		{
			exts.push(e);
		}
	};
	for part in filter.split([';', '|', ',']) {
		for word in part.split_whitespace() {
			let word = word.trim_matches(|c: char| c == '(' || c == ')' || c == '"');
			if let Some(rest) = word.strip_prefix("*.") {
				add(rest);
			} else if let Some(dot) = word.rfind('.') {
				let (head, tail) = word.split_at(dot);
				if head.is_empty() || head == "*" {
					add(&tail[1..]);
				}
			}
		}
	}
	exts
}

/// How deep brackets or IF blocks may go inside each other. The program reads
/// and runs them by recursion: without a limit a wild program would overflow
/// the stack and end Sieben with no message.
const MAX_LEVELS: usize = 250;

#[derive(Default)]
struct Parser {
	toks: Vec<Token>,
	joins: Vec<bool>,
	pos: usize,
	/// Blocks (IF, CMD) open now.
	blocks: usize,
	/// Brackets, NOT, - and ^ open now.
	levels: usize,
	/// Values joined with & + - * / in the whole expression so far.
	links: usize,
}

/// NAME=value options after a command's variables.
type Options = Vec<(String, String)>;

impl Parser {
	fn peek(&self) -> Option<&Token> {
		self.toks.get(self.pos)
	}
	fn line(&self) -> usize {
		self.peek().map_or_else(|| self.toks.last().map_or(1, |t| t.line), |t| t.line)
	}
	fn err_at(&self, line: usize, message: String) -> ParseError {
		ParseError { line, message }
	}
	fn err(&self, message: impl Into<String>) -> ParseError {
		self.err_at(self.line(), message.into())
	}
	fn next(&mut self) -> Option<Tok> {
		let t = self.toks.get(self.pos).map(|t| t.tok.clone());
		self.pos += 1;
		t
	}
	fn is_kw(&self, kw: &str) -> bool {
		matches!(self.peek(), Some(Token { tok: Tok::Ident(s), .. }) if s.eq_ignore_ascii_case(kw))
	}
	fn is_op(&self, op: &str) -> bool {
		matches!(self.peek(), Some(Token { tok: Tok::Op(o), .. }) if *o == op)
	}
	fn at_eol(&self) -> bool {
		matches!(self.peek(), None | Some(Token { tok: Tok::Newline, .. }))
	}
	fn skip_newlines(&mut self) {
		while matches!(self.peek(), Some(Token { tok: Tok::Newline, .. })) {
			self.pos += 1;
		}
	}
	fn expect_op(&mut self, op: &str) -> Result<(), ParseError> {
		if self.is_op(op) {
			self.pos += 1;
			Ok(())
		} else {
			Err(self.err(format!("expected '{op}'")))
		}
	}
	fn check_placeholder(&self) -> Result<(), ParseError> {
		if self.is_op("<") {
			let mut rest = self.toks[self.pos + 1..].iter().map(|t| &t.tok);
			if let (Some(Tok::Ident(name)), Some(Tok::Op(">"))) =
				(rest.next(), rest.next())
			{
				return Err(self.err(format!(
					"remove the < > around {name}: they mark where to type a name"
				)));
			}
		}
		Ok(())
	}
	fn ident(&mut self, what: &str) -> Result<String, ParseError> {
		self.check_placeholder()?;
		match self.next() {
			Some(Tok::Ident(s)) => Ok(s),
			_ => {
				self.pos -= 1;
				Err(self.err(format!("expected {what}")))
			}
		}
	}
	fn end_line(&mut self) -> Result<(), ParseError> {
		if self.at_eol() {
			self.skip_newlines();
			Ok(())
		} else {
			if self.is_kw("ELSE") || self.is_kw("END") {
				return Err(self.err("put ELSE and END on separate lines"));
			}
			let t = self.peek().expect("not eol");
			Err(self.err_at(
				t.line,
				format!("unexpected {} at end of command", describe(&t.tok)),
			))
		}
	}

	/// Statements until one of `stop` (e.g. ELSE, END) or the end.
	fn statements(&mut self, stop: &[&str]) -> Result<Vec<Located>, ParseError> {
		// the program itself is the first block
		if self.blocks > MAX_LEVELS {
			return Err(self.err(format!(
				"more than {MAX_LEVELS} IF blocks inside each other. End some of them first, or use RECODE."
			)));
		}
		self.blocks += 1;
		let body = self.block_body(stop);
		self.blocks -= 1;
		body
	}

	/// The statements of one block.
	fn block_body(&mut self, stop: &[&str]) -> Result<Vec<Located>, ParseError> {
		let mut out = Vec::new();
		self.skip_newlines();
		while self.peek().is_some() && !stop.iter().any(|s| self.is_kw(s)) {
			let line = self.line();
			let start = self.pos;
			let stmt = self.statement()?;
			let end = self.pos.min(self.toks.len());
			let dates = match stmt {
				Stmt::Command { .. } => Vec::new(),
				_ => WrittenDate::all(&self.toks[start..end]),
			};
			let end_line = self.toks[start..end]
				.iter()
				.rev()
				.find(|t| t.tok != Tok::Newline)
				.map_or(line, |t| t.line);
			out.push(Located { line, end_line, stmt, dates });
			self.skip_newlines();
		}
		Ok(out)
	}

	/// CMD or SUB name, its commands, then END, END-CMD or END-SUB.
	fn command_block(&mut self, line: usize) -> Result<Stmt, ParseError> {
		let name = self.ident("a command name")?;
		self.end_line()?;
		let body = self.statements(&["END"])?;
		if !self.is_kw("END") {
			return Err(self.err_at(line, format!("missing END for command {name}")));
		}
		self.pos += 1;
		if self.is_op("-") && self.joins[self.pos] {
			self.pos += 1;
			if !(self.is_kw("CMD") || self.is_kw("SUB")) {
				return Err(self.err("expected END, END-CMD or END-SUB"));
			}
			self.pos += 1;
		}
		self.end_line()?;
		Ok(Stmt::Command { name, body })
	}

	/// SELECT with a condition, or alone to bring all records back.
	fn parse_select(&mut self) -> Result<Stmt, ParseError> {
		let e = if self.at_eol() { None } else { Some(self.expr()?) };
		if matches!(e, Some(Expr::Var(_)))
			&& matches!(self.peek().map(|t| &t.tok), Some(Tok::Ident(_)))
			&& !self.is_kw("ELSE")
			&& !self.is_kw("END")
		{
			return Err(self.err(
				r#"SELECT needs a condition, such as SELECT SEX = "Female". To show variables, use LIST."#,
			));
		}
		self.end_line()?;
		Ok(Stmt::Select(e))
	}

	/// One command, by its first word. Commands this program does not run are read
	/// to the end of the line and reported when they are reached.
	fn statement(&mut self) -> Result<Stmt, ParseError> {
		let line = self.line();
		let cmd = self.ident("a command")?;
		match cmd.to_ascii_uppercase().as_str() {
			"CMD" | "SUB" => self.command_block(line),
			"CALL" => {
				let name = self.ident("a command name")?;
				self.end_line()?;
				Ok(Stmt::Call(name))
			}
			"EXECUTE" => self.parse_execute(),
			"PRINTOUT" => self.parse_printout(),
			"BEEP" => {
				self.end_line()?;
				Ok(Stmt::Beep)
			}
			"SUMMARIZE" => self.summarize(line),
			"RESHAPE" | "KEEP" | "DROP" | "CLEANNAMES" | "REMOVE" | "DUPLICATES"
			| "RENAME" | "CLEANAGE" | "CLEANDATE" | "CLEANTEXT" => self.columns(&cmd),
			"DISPLAY" => self.parse_display(line),
			"UNDEFINE" => self.parse_undefine(),
			"HIDE" | "UNHIDE" => self.parse_hide(&cmd),
			"MAP" => self.parse_map(line),
			"NEAREST" => self.parse_nearest(line),
			"CLUSTERS" => self.parse_clusters(line),
			"MATCH" => self.parse_match(line),
			"DIALOG" => self.parse_dialog(line),
			"SET" => self.parse_set(line),
			"ROUTEOUT" => self.parse_routeout(line),
			"CLOSEOUT" => {
				self.rest_of_line();
				Ok(Stmt::CloseOut)
			}
			"HEADER" => self.parse_header(line),
			"RUNPGM" | "RUN" => self.parse_runpgm(line),
			"QUIT" => {
				self.rest_of_line();
				Ok(Stmt::Quit)
			}
			"CANCEL" if self.is_kw("SORT") => {
				self.pos += 1;
				self.end_line()?;
				Ok(Stmt::CancelSort)
			}
			"DELETE" if self.is_kw("TABLES") => self.parse_delete_tables(),
			"DELETE" if self.at_delete_file() => self.parse_delete_file(),
			"DELETE" | "UNDELETE" => self.parse_delete(&cmd),
			"MERGE" | "RELATE" => {
				self.merge_relate(line, cmd.eq_ignore_ascii_case("MERGE"))
			}
			"READ" => self.parse_read(line),
			"SELECT" => self.parse_select(),
			"CANCEL" if self.is_kw("SELECT") => {
				self.pos += 1;
				self.end_line()?;
				Ok(Stmt::Select(None))
			}
			"DEFINE" => self.parse_define(),
			"ASSIGN" | "LET" => {
				let name = self.ident("a variable name")?;
				self.expect_op("=")?;
				let expr = self.expr()?;
				self.end_line()?;
				Ok(Stmt::Assign { name, expr })
			}
			"IF" => self.parse_if(line),
			"RECODE" => self.parse_recode(line),
			"FREQ" => self.analysis(line, "FREQ"),
			"TABLES" => self.analysis(line, "TABLES"),
			"MEANS" => self.analysis(line, "MEANS"),
			"DESCRIBE" => self.parse_describe(),
			"TABLE1" => self.parse_table1(),
			"CORRELATE" => self.correlate(),
			"TTEST" => self.ttest(),
			"LOGISTIC" => self.model(line, "LOGISTIC"),
			"REGRESS" => self.model(line, "REGRESS"),
			"KMSURVIVAL" => self.kmsurvival(line),
			"COXPH" => self.coxph(line),
			"WRITE" => self.write(line),
			"GRAPH" => self.graph(line),
			"LIST" => self.parse_list(line),
			"SORT" => self.parse_sort(),
			"TYPEOUT" => self.parse_typeout(line),
			// Mo = MONTH(Onset), as Epi Info 7 (Simple_Assign_Statement)
			_ if self.expect_op("=").is_ok() => {
				let expr = self.expr()?;
				self.end_line()?;
				Ok(Stmt::Assign { name: cmd, expr })
			}
			_ => {
				self.rest_of_line();
				// block commands of unsupported kinds would need their END; none in the first set
				Ok(Stmt::Unsupported { command: cmd.to_ascii_uppercase(), line })
			}
		}
	}
}

/// Source text of a token run, for output labels: `LN(STIME)`, `STIME - 10`.
fn tokens_text(toks: &[Token]) -> String {
	let mut out = String::new();
	for t in toks {
		match &t.tok {
			Tok::Op(o @ ("(" | ")")) => out.push_str(o),
			Tok::Op(",") => out.push_str(", "),
			Tok::Op(o) => out.push_str(&format!(" {o} ")),
			Tok::Ident(v) => out.push_str(v),
			Tok::Num(v) => out.push_str(&v.to_string()),
			other => out.push_str(&describe(other)),
		}
	}
	out.trim().to_string()
}

#[cfg(test)]
mod tests;
