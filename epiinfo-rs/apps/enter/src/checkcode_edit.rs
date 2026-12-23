//! Source-level Check Code editing. The runner parses statements; this module
//! changes only whole event blocks so unfamiliar code remains untouched.

use super::checkcode::{same_scope, Scope, When};
use epi_ui::lang::tr;
use std::ops::Range;

#[derive(Debug, Clone)]
pub struct SourceBlock {
	pub scope: Scope,
	pub when: When,
	/// The text between the event line and its End line, exactly as stored.
	pub text: String,
	span: Range<usize>,
	body: Range<usize>,
}

#[derive(Debug, Clone)]
struct ScopeRegion {
	scope: Scope,
	end: usize,
}

#[derive(Debug)]
struct OpenBlock {
	scope: Scope,
	when: When,
	start: usize,
	body: usize,
}

#[derive(Debug, Clone, Copy)]
struct Line {
	start: usize,
	end: usize,
}

fn source_lines(code: &str) -> Vec<Line> {
	let mut start = 0;
	code.split_inclusive('\n')
		.map(|text| {
			let line = Line { start, end: start + text.len() };
			start = line.end;
			line
		})
		.collect()
}

fn directive(line: &str) -> (String, &str) {
	let line = super::checkcode::strip_comment(line).trim();
	let at = line.find(char::is_whitespace).unwrap_or(line.len());
	(line[..at].to_ascii_uppercase(), line[at..].trim())
}

fn scope(word: &str, rest: &str) -> Option<Scope> {
	let name = || rest.trim().trim_start_matches('[').trim_end_matches(']').trim().to_string();
	match word {
		"FORM" | "VIEW" => Some(Scope::Form),
		"RECORD" => Some(Scope::Record),
		"PAGE" => Some(Scope::Page(name())),
		"FIELD" => Some(Scope::Field(name())),
		"SUB" => Some(Scope::Sub(rest.trim().to_string())),
		_ => None,
	}
}

fn event(word: &str) -> Option<When> {
	match word {
		"BEFORE" => Some(When::Before),
		"AFTER" => Some(When::After),
		"CLICK" => Some(When::Click),
		_ => None,
	}
}

fn closes_scope(word: &str, scope: &Scope) -> bool {
	matches!(
		(scope, word),
		(Scope::Form, "END-FORM" | "END-VIEW")
			| (Scope::Record, "END-RECORD")
			| (Scope::Page(_), "END-PAGE")
			| (Scope::Field(_), "END-FIELD")
			| (Scope::Sub(_), "END-SUB")
	)
}

fn end_event(when: When) -> &'static str {
	match when {
		When::Before => "END-BEFORE",
		When::After => "END-AFTER",
		When::Click => "END-CLICK",
	}
}

#[derive(Default)]
struct Scan {
	blocks: Vec<SourceBlock>,
	scopes: Vec<ScopeRegion>,
	region: Option<ScopeRegion>,
	open: Option<OpenBlock>,
}

fn scan_line(code: &str, line: Line, clean: &str, scan: &mut Scan) {
	let (word, rest) = directive(clean);
	let event_closed = scan.open.as_ref().is_some_and(|block| word == end_event(block.when));
	if event_closed {
		let block = scan.open.take().expect("checked open block");
		scan.blocks.push(SourceBlock {
			scope: block.scope,
			when: block.when,
			text: code[block.body..line.start].to_string(),
			span: block.start..line.end,
			body: block.body..line.start,
		});
	}
	if event_closed || scan.open.is_some() {
		return;
	}
	if let Some(current) = &scan.region {
		if let Some(when) = event(&word) {
			scan.open = Some(OpenBlock {
				scope: current.scope.clone(),
				when,
				start: line.start,
				body: line.end,
			});
		} else if closes_scope(&word, &current.scope) {
			let mut current = scan.region.take().expect("checked scope");
			current.end = line.start;
			scan.scopes.push(current);
		}
		return;
	}
	if let Some(scope) = scope(&word, rest) {
		scan.region = Some(ScopeRegion { scope, end: code.len() });
	}
}

fn scan(code: &str) -> (Vec<SourceBlock>, Vec<ScopeRegion>) {
	let clean = super::checkcode::drop_block_comments(code);
	let clean: Vec<&str> = clean.split('\n').collect();
	let mut scan = Scan::default();
	for (k, line) in source_lines(code).iter().enumerate() {
		scan_line(code, *line, clean.get(k).copied().unwrap_or_default(), &mut scan);
	}
	(scan.blocks, scan.scopes)
}

/// Every event block in `code`, in source order, with its unmodified text.
pub fn blocks(code: &str) -> Vec<SourceBlock> {
	scan(code).0
}

fn line_ending(code: &str) -> &'static str {
	if code.contains("\r\n") {
		"\r\n"
	} else {
		"\n"
	}
}

fn event_name(when: When) -> &'static str {
	match when {
		When::Before => "Before",
		When::After => "After",
		When::Click => "Click",
	}
}

fn scope_name(scope: &Scope) -> String {
	match scope {
		Scope::Form => "Form".into(),
		Scope::Record => "Record".into(),
		Scope::Page(name) => format!("Page [{name}]"),
		Scope::Field(name) if name.contains(char::is_whitespace) => {
			format!("Field [{name}]")
		}
		Scope::Field(name) => format!("Field {name}"),
		Scope::Sub(name) => format!("Sub {name}"),
	}
}

fn scope_end(scope: &Scope) -> &'static str {
	match scope {
		Scope::Form => "End-Form",
		Scope::Record => "End-Record",
		Scope::Page(_) => "End-Page",
		Scope::Field(_) => "End-Field",
		Scope::Sub(_) => "End-Sub",
	}
}

fn format_body(body: &str, newline: &str) -> String {
	let mut out = String::new();
	for line in body.split_inclusive('\n') {
		if !line.trim().is_empty() && !line.starts_with(char::is_whitespace) {
			out.push_str("\t\t");
		}
		out.push_str(line);
	}
	if !out.is_empty() && !out.ends_with('\n') {
		out.push_str(newline);
	}
	out
}

fn event_text(scope: &Scope, when: When, body: &str, newline: &str, whole: bool) -> String {
	let mut out = String::new();
	if whole {
		out.push_str(&scope_name(scope));
		out.push_str(newline);
	}
	out.push_str(&format!("\t{}{newline}", event_name(when)));
	out.push_str(&format_body(body, newline));
	out.push_str(&format!("\tEnd-{}{newline}", event_name(when)));
	if whole {
		out.push_str(scope_end(scope));
		out.push_str(newline);
	}
	out
}

fn replace(source: &str, range: Range<usize>, text: String) -> String {
	let mut out = String::with_capacity(source.len() + text.len());
	out.push_str(&source[..range.start]);
	out.push_str(&text);
	out.push_str(&source[range.end..]);
	out
}

/// Replace one event body, add its block, or remove the event when `body` is
/// empty. If a scope occurs twice, the last event is the one Epi Info runs.
pub fn set_block(code: &str, scope: &Scope, when: When, body: &str) -> String {
	let (blocks, scopes) = scan(code);
	if let Some(block) =
		blocks.iter().rev().find(|b| b.when == when && same_scope(&b.scope, scope))
	{
		if body.trim().is_empty() {
			return replace(code, block.span.clone(), String::new());
		}
		if body == block.text {
			return code.to_string();
		}
		let text = format_body(body, line_ending(code));
		return replace(code, block.body.clone(), text);
	}
	if body.trim().is_empty() {
		return code.to_string();
	}
	let newline = line_ending(code);
	if let Some(region) = scopes.iter().rev().find(|r| same_scope(&r.scope, scope)) {
		let text = event_text(scope, when, body, newline, false);
		return replace(code, region.end..region.end, text);
	}
	let mut out = code.to_string();
	if !out.is_empty() {
		if !out.ends_with('\n') {
			out.push_str(newline);
		}
		out.push_str(newline);
	}
	out.push_str(&event_text(scope, when, body, newline, true));
	out
}

/// The Check Code window's text: changes are kept here until Save.
pub struct Editor {
	pub view_id: i64,
	pub ask_close: bool,
	pub notice: String,
	pub command: Option<crate::checkcode_commands::CommandDraft>,
	original: String,
	code: String,
	scope: Scope,
	when: When,
	body: String,
	loaded_body: String,
}

fn body_of(code: &str, scope: &Scope, when: When) -> String {
	blocks(code)
		.iter()
		.rev()
		.find(|b| b.when == when && same_scope(&b.scope, scope))
		.map_or_else(String::new, |b| b.text.clone())
}

impl Editor {
	pub fn new(view_id: i64, code: String, scope: Scope, when: When) -> Self {
		let body = body_of(&code, &scope, when);
		Self {
			view_id,
			ask_close: false,
			notice: String::new(),
			command: None,
			original: code.clone(),
			code,
			scope,
			when,
			loaded_body: body.clone(),
			body,
		}
	}

	pub fn selected(&self) -> (&Scope, When) {
		(&self.scope, self.when)
	}

	pub fn is_selected(&self, scope: &Scope, when: When) -> bool {
		self.when == when && same_scope(&self.scope, scope)
	}

	pub fn body(&mut self) -> &mut String {
		&mut self.body
	}

	/// Append generated code, keeping the block's two-tab event indentation.
	pub fn insert(&mut self, text: &str) {
		let newline = line_ending(&self.body);
		if !self.body.is_empty() && !self.body.ends_with('\n') {
			self.body.push_str(newline);
		}
		for line in text.lines() {
			if !line.trim().is_empty() {
				self.body.push_str("\t\t");
			}
			self.body.push_str(line);
			self.body.push_str(newline);
		}
		self.notice.clear();
	}

	pub fn current_code(&self) -> String {
		if self.body == self.loaded_body {
			return self.code.clone();
		}
		set_block(&self.code, &self.scope, self.when, &self.body)
	}

	pub fn changed(&self) -> bool {
		self.current_code() != self.original
	}

	pub fn select(&mut self, scope: Scope, when: When) {
		if self.is_selected(&scope, when) {
			return;
		}
		self.code = self.current_code();
		self.scope = scope;
		self.when = when;
		self.body = body_of(&self.code, &self.scope, when);
		self.loaded_body = self.body.clone();
		self.notice.clear();
	}

	pub fn mark_saved(&mut self) {
		self.code = self.current_code();
		self.original = self.code.clone();
		self.body = body_of(&self.code, &self.scope, self.when);
		self.loaded_body = self.body.clone();
		self.ask_close = false;
	}
}

/// Dates such as 01/05/1998 in conditions, which could be read both ways:
/// the line and what to write instead. Not a fault in a CDC form.
pub fn date_warnings(code: &str) -> Vec<(usize, String)> {
	let mut found = Vec::new();
	for (k, line) in super::checkcode::clean_lines(code).iter().enumerate() {
		let upper = line.to_ascii_uppercase();
		// messages, and functions that say or choose the order themselves
		if ["DIALOG", "TXTTODATE", "DMY(", "MDY("].iter().any(|w| upper.contains(w)) {
			continue;
		}
		let mut at = 0;
		for text in line.split(|c: char| !c.is_ascii_digit() && c != '/') {
			let start = at;
			at += text.len();
			at += line[at..].chars().next().map_or(0, char::len_utf8);
			let before = &line[..start];
			// quoted text is a date only where something is compared with it
			let compared = before.strip_suffix('"').is_none_or(|b| {
				!upper.starts_with("ASSIGN")
					&& b.trim_end().ends_with(['<', '>', '='])
			});
			let month_first = epi_data::DateOrder::MonthDayYear.parse(text);
			let day_first = epi_data::DateOrder::DayMonthYear.parse(text);
			let (true, Some(read), Some(other)) = (compared, month_first, day_first)
			else {
				continue;
			};
			if read != other {
				let note = tr("{date} is read month first ({read}), as in CDC's forms. If you mean {other}, write \"{iso}\".")
					.replace("{date}", text)
					.replace("{read}", &read.words())
					.replace("{other}", &other.words())
					.replace("{iso}", &other.to_string());
				found.push((k + 1, note));
			}
		}
	}
	found
}

/// Parser problems with the source line that names the offending statement.
pub fn problems(code: &str, form: &str) -> Vec<(usize, String)> {
	super::checkcode::parse(code, form)
		.problems
		.into_iter()
		.map(|problem| {
			let line = code
				.lines()
				.enumerate()
				.filter(|(_, line)| {
					let text = super::checkcode::strip_comment(line).trim();
					!text.is_empty() && problem.contains(text)
				})
				.max_by_key(|(_, line)| line.len())
				.map_or(1, |(k, _)| k + 1);
			(line, problem)
		})
		.collect()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn dates_that_read_both_ways_are_pointed_out() {
		let code = "/* 01/05/1998\n*/\nIF DOB < 01/05/1998 THEN\n\tDIALOG \"Before 01/05/1998\"\nEND-IF\n\
			IF DOB > \"01/05/1998\" OR DOB = 25/12/1998 OR DOB = 05/05/1998 THEN\n\tCLEAR DOB\nEND-IF\n\
			ASSIGN Note = \"01/05/1998\"\nIF DOB < \"1998-05-01\" THEN\n\tCLEAR DOB\nEND-IF\n";
		let found = date_warnings(code);
		assert_eq!(found.iter().map(|(line, _)| *line).collect::<Vec<_>>(), [3, 6]);
		assert!(found[0].1.contains("(5 Jan 1998)"), "{}", found[0].1);
		assert!(found[0].1.contains("1 May 1998, write \"1998-05-01\""), "{}", found[0].1);
	}

	#[test]
	fn the_date_it_suggests_works_in_a_condition() {
		use epi_analysis::program::{interp::eval, parser::parse_expr};
		let day = epi_data::Date::from_ymd(1998, 3, 1);
		let column = epi_data::Column::new("DOB", epi_data::ColumnData::Date(vec![day]));
		let data = epi_data::Dataset { columns: vec![column] };
		let holds = |text: &str| {
			let v = eval(&parse_expr(text).unwrap(), &data, 0).unwrap();
			epi_analysis::program::interp::show(&v)
		};
		assert_eq!(holds("DOB < \"1998-05-01\""), "Yes");
		assert_eq!(holds("DOB < \"01/05/1998\""), "No");
	}
}
