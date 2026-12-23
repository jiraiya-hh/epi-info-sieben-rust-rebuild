//! Reading check code into a program.

use super::*;

pub(crate) fn same_scope(a: &Scope, b: &Scope) -> bool {
	match (a, b) {
		(Scope::Record, Scope::Record) | (Scope::Form, Scope::Form) => true,
		(Scope::Page(x), Scope::Page(y))
		| (Scope::Field(x), Scope::Field(y))
		| (Scope::Sub(x), Scope::Sub(y)) => x.eq_ignore_ascii_case(y),
		_ => false,
	}
}

/// Drop a `//` comment (not inside quotes).
pub(crate) fn strip_comment(line: &str) -> &str {
	let mut quoted = false;
	let b = line.as_bytes();
	for k in 0..b.len() {
		match b[k] {
			b'"' => quoted = !quoted,
			// `//` starts a comment, except in an unquoted web address (http://…)
			b'/' if !quoted
				&& b.get(k + 1) == Some(&b'/')
				&& !(k > 0 && b[k - 1] == b':') =>
			{
				return &line[..k]
			}
			_ => {}
		}
	}
	line
}

/// `[Page name]` or `Name` → the name.
pub(super) fn unbracket(s: &str) -> String {
	s.trim().trim_start_matches('[').trim_end_matches(']').trim().to_string()
}

/// Field names after a command: spaces or commas, brackets allowed.
pub(super) fn names(rest: &str) -> Vec<String> {
	let mut out = Vec::new();
	let mut cur = String::new();
	let mut in_br = false;
	for ch in rest.chars() {
		match ch {
			'[' => in_br = true,
			']' => in_br = false,
			' ' | '\t' | ',' if !in_br => {
				if !cur.trim().is_empty() {
					out.push(cur.trim().to_string());
				}
				cur.clear();
			}
			c => cur.push(c),
		}
	}
	if !cur.trim().is_empty() {
		out.push(cur.trim().to_string());
	}
	out
}

/// Epi Info writes dates bare (`DOB < 01/01/1898`) and names in brackets;
/// make them the Analysis language's (quoted date, plain name).
pub(super) fn tidy_expr(src: &str) -> String {
	let mut out = String::new();
	let chars: Vec<char> = src.chars().collect();
	let mut k = 0;
	let mut quoted = false;
	while k < chars.len() {
		let c = chars[k];
		if c == '"' {
			quoted = !quoted;
			out.push(c);
			k += 1;
			continue;
		}
		if !quoted
			&& c.is_ascii_digit() && (k == 0
			|| !(chars[k - 1].is_alphanumeric()
				|| chars[k - 1] == '_' || chars[k - 1] == '.'))
		{
			// d{1,2}/d{1,2}/d{4}
			let rest: String = chars[k..].iter().take(10).collect();
			let parts: Vec<&str> = rest.splitn(3, '/').collect();
			if parts.len() == 3 {
				let y: String = parts[2]
					.chars()
					.take_while(|c| c.is_ascii_digit())
					.collect();
				if (1..=2).contains(&parts[0].len())
					&& (1..=2).contains(&parts[1].len())
					&& parts[0].chars().all(|c| c.is_ascii_digit())
					&& parts[1].chars().all(|c| c.is_ascii_digit())
					&& y.len() == 4
				{
					let lit = format!("{}/{}/{}", parts[0], parts[1], y);
					out.push_str(&format!("\"{lit}\""));
					k += lit.chars().count();
					continue;
				}
			}
		}
		if !quoted && c == '[' {
			if let Some(end) = chars[k..].iter().position(|&x| x == ']') {
				let inner: String = chars[k + 1..k + end].iter().collect();
				out.push_str(&inner.replace(' ', "_"));
				k += end + 1;
				continue;
			}
		}
		out.push(c);
		k += 1;
	}
	out
}

/// `Form.Field` → `Field` when Form is this form; other forms' fields are
/// left as they are (and so are not found, which skips the statement).
pub(super) fn own(name: &str, form: &str) -> String {
	match name.split_once('.') {
		Some((f, n)) if f.eq_ignore_ascii_case(form) => n.to_string(),
		_ => name.to_string(),
	}
}

/// The check code's lines with comments removed and spaces trimmed.
pub fn clean_lines(code: &str) -> Vec<String> {
	drop_block_comments(code).lines().map(|l| strip_comment(l).trim().to_string()).collect()
}

/// An IF being read: condition, THEN part, ELSE part, inside ELSE yet.
pub(super) type IfFrame = (Expr, Vec<Stmt>, Vec<Stmt>, bool);

/// Add a statement to the innermost open IF, or else to the block.
pub(super) fn push(stack: &mut [IfFrame], body: &mut Vec<Stmt>, s: Stmt) {
	match stack.last_mut() {
		Some((_, t, e, in_else)) => {
			if *in_else {
				e.push(s)
			} else {
				t.push(s)
			}
		}
		None => body.push(s),
	}
}

/// End of a block: close any IF left open, as Epi Info's reader forgives;
/// if the block had a problem, keep only a note of it.
pub(super) fn finish_body(
	p: &mut Program,
	stack: &mut Vec<IfFrame>,
	body: &mut Vec<Stmt>,
	scope: &Option<Scope>,
	problem_start: usize,
) {
	while let Some((c, t, e, _)) = stack.pop() {
		p.problems.push(format!("an IF in {} has no END", describe(scope)));
		push(stack, body, Stmt::If { cond: c, then: t, otherwise: e });
	}
	if let Some(problem) = p.problems.get(problem_start) {
		*body = vec![Stmt::Skipped(format!("{} block: {problem}", describe(scope)))];
	}
}

/// The condition of an IF line; one that can't be read is never true.
pub(super) fn if_condition(p: &mut Program, up: &str, line: &str, rest: &str, form: &str) -> Expr {
	let cond_src = match then_at(up) {
		Some(at) => line[2..at].trim(),
		None => rest,
	};
	match parse_expr(&tidy_expr(&own_all(cond_src, form))) {
		Ok(c) => c,
		Err(err) => {
			p.problems.push(format!("IF {cond_src}: {}", err.message));
			// keep the shape: an IF that is never true
			Expr::No
		}
	}
}

/// DEFINE: record the variable (or DLL object); inside a block it is also
/// a statement, returned to add.
pub(super) fn define(
	p: &mut Program,
	rest: &str,
	line: &str,
	form: &str,
	in_block: bool,
) -> Option<Stmt> {
	let declaration = names(rest);
	if declaration.get(1).is_some_and(|kind| kind.eq_ignore_ascii_case("DLLOBJECT")) {
		let class = rest.split_once('"').and_then(|(_, tail)| tail.strip_suffix('"'));
		if let Err(err) = class
			.ok_or_else(|| "Expected a quoted object name".to_string())
			.and_then(|class| p.objects.define(&declaration[0], class))
		{
			p.problems.push(err);
		}
		return None;
	}
	match parse_define(rest, form) {
		Ok(d) => {
			if !p.defines.iter().any(|x| x.name.eq_ignore_ascii_case(&d.name)) {
				p.defines.push(d.clone());
			}
			if in_block {
				return Some(Stmt::Define(d));
			}
		}
		Err(err) => p.problems.push(format!("{line}: {err}")),
	}
	None
}

/// One plain statement (not a block keyword): the statement to add, nothing,
/// or a problem to report.
pub(super) fn statement(
	word: &str,
	rest: &str,
	line: &str,
	form: &str,
) -> Result<Option<Stmt>, String> {
	let fields = || names(rest).iter().map(|n| own(n, form)).collect();
	let s = match word {
		"ASSIGN" | "LET" => match rest.split_once('=') {
			Some((f, e)) => match parse_expr(&tidy_expr(&own_all(e.trim(), form))) {
				Ok(x) => Stmt::Assign { field: own(&unbracket(f), form), expr: x },
				Err(err) => return Err(format!("{line}: {}", err.message)),
			},
			None => return Err(format!("{line}: no '='")),
		},
		"EXECUTE" => match epi_analysis::program::parse(line) {
			Ok(v) => {
				let [epi_analysis::program::parser::Located {
					stmt: epi_analysis::program::Stmt::Execute(launch),
					..
				}] = v.as_slice()
				else {
					return Ok(None);
				};
				Stmt::Execute(launch.clone())
			}
			Err(err) => return Err(err.to_string()),
		},
		"BEEP" => Stmt::Beep,
		"AUTOSEARCH" => Stmt::AutoSearch(names(rest)),
		"CLEAR" => Stmt::Clear(fields()),
		"ENABLE" | "DISABLE" => Stmt::Enable(fields(), word == "ENABLE"),
		"HIDE" | "UNHIDE" => Stmt::Hide(fields(), word == "HIDE"),
		"HIGHLIGHT" | "UNHIGHLIGHT" => Stmt::Highlight(fields(), word == "HIGHLIGHT"),
		"SET-REQUIRED" | "SET-NOT-REQUIRED" => {
			Stmt::SetRequired(fields(), word == "SET-REQUIRED")
		}
		"GOTO" => Stmt::Goto(own(&unbracket(rest), form)),
		"DIALOG" => match dialog(rest) {
			Some((text, title)) => Stmt::Dialog { text, title },
			None => match dialog_ask(rest) {
				Some(ask) => Stmt::Ask(ask),
				None => Stmt::Skipped("DIALOG (this form of it)".into()),
			},
		},
		"CALL" => Stmt::Call(rest.trim().to_string()),
		"QUIT" => Stmt::Quit,
		"NEWRECORD" => Stmt::NewRecord,
		"SAVE-RECORD" | "SAVERECORD" => Stmt::SaveRecord,
		"GOTOFORM" => Stmt::GotoForm(unbracket(rest)),
		// Epi Info also takes "Field = value" without ASSIGN
		_ if implicit_assign(line) => {
			let (f, e) = line.split_once('=').expect("checked");
			match parse_expr(&tidy_expr(&own_all(e.trim(), form))) {
				Ok(x) => Stmt::Assign { field: own(&unbracket(f), form), expr: x },
				Err(err) => return Err(format!("{line}: {}", err.message)),
			}
		}
		_ => Stmt::Skipped(word.to_string()),
	};
	Ok(Some(s))
}

/// Read a form's check code. `form`: its name, for `Form.Field`.
pub fn parse(code: &str, form: &str) -> Program {
	let mut p = Program::default();
	// (scope, when, statements so far); IF nesting: stack of (cond, then, else, in_else)
	let mut scope: Option<Scope> = None;
	let mut when: Option<When> = None;
	let mut stack: Vec<IfFrame> = Vec::new();
	let mut problem_start = 0;
	let mut body: Vec<Stmt> = Vec::new();

	let lines = one_per_line(&clean_lines(code));

	for line in lines.iter().filter(|l| !l.is_empty()) {
		let up = line.to_ascii_uppercase();
		let word = up.split_whitespace().next().unwrap_or("").to_string();
		let rest = line[word.len().min(line.len())..].trim();
		match word.as_str() {
			"FIELD" if when.is_none() => {
				scope = Some(Scope::Field(own(&unbracket(rest), form)))
			}
			"PAGE" if when.is_none() => scope = Some(Scope::Page(unbracket(rest))),
			"RECORD" if when.is_none() => scope = Some(Scope::Record),
			"FORM" | "VIEW" if when.is_none() => scope = Some(Scope::Form),
			// a subroutine: its body runs when CALLed
			"SUB" if when.is_none() => {
				scope = Some(Scope::Sub(rest.trim().to_string()));
				problem_start = p.problems.len();
				when = Some(When::Before);
			}
			"END-SUB" => {
				finish_body(&mut p, &mut stack, &mut body, &scope, problem_start);
				if let Some(s) = scope.take() {
					p.blocks.push(Block {
						scope: s,
						when: When::Before,
						body: std::mem::take(&mut body),
					});
				}
				when = None;
			}
			"DEFINEVARIABLES"
			| "END-DEFINEVARIABLES"
			| "END-DEFINITIONS"
			| "DEFINITIONS"
			| "END-VIEW"
			| "END-FORM"
				if when.is_none() => {}
			"END-FIELD" | "END-PAGE" | "END-RECORD" => scope = None,
			"BEFORE" | "AFTER" | "CLICK" if scope.is_some() && when.is_none() => {
				problem_start = p.problems.len();
				when = Some(match word.as_str() {
					"BEFORE" => When::Before,
					"AFTER" => When::After,
					_ => When::Click,
				});
			}
			"END-BEFORE" | "END-AFTER" | "END-CLICK" => {
				finish_body(&mut p, &mut stack, &mut body, &scope, problem_start);
				if let (Some(s), Some(w)) = (scope.clone(), when) {
					p.blocks.push(Block {
						scope: s,
						when: w,
						body: std::mem::take(&mut body),
					});
				}
				body.clear();
				when = None;
			}
			"IF" => {
				let c = if_condition(&mut p, &up, line, rest, form);
				stack.push((c, Vec::new(), Vec::new(), false));
			}
			"ELSE" => {
				if let Some(top) = stack.last_mut() {
					top.3 = true;
				}
			}
			"END" | "END-IF" | "ENDIF" => {
				if let Some((c, t, e, _)) = stack.pop() {
					push(
						&mut stack,
						&mut body,
						Stmt::If { cond: c, then: t, otherwise: e },
					);
				}
			}
			"DEFINE" => {
				if let Some(d) = define(&mut p, rest, line, form, when.is_some()) {
					push(&mut stack, &mut body, d);
				}
			}
			_ if when.is_none() => {
				if !line.is_empty() {
					p.problems.push(format!("outside a block: {line}"));
				}
			}
			_ => match statement(&word, rest, line, form) {
				Ok(Some(s)) => push(&mut stack, &mut body, s),
				Ok(None) => {}
				Err(e) => p.problems.push(e),
			},
		}
	}
	p
}

/// Epi Info does not need line breaks between IF, THEN, ELSE and END:
/// `IF a THEN ASSIGN b = 1 END`, `ELSE ASSIGN c = 2`, and THEN alone on
/// the next line are all valid. Split (and join) so each line holds one
/// part: `IF … THEN`, a statement, `ELSE`, or `END`.
pub(super) fn one_per_line(raw: &[String]) -> Vec<String> {
	let mut out: Vec<String> = Vec::new();
	for line in raw {
		let mut rest = line.trim().to_string();
		// THEN alone (or starting a line) belongs to the IF above
		if word_at(&rest, 0, "THEN") {
			let after = rest[4..].trim().to_string();
			if let Some(last) =
				out.last_mut().filter(|l| l.to_ascii_uppercase().starts_with("IF "))
			{
				last.push_str(" THEN");
				rest = after;
			}
		}
		while !rest.is_empty() {
			let up = rest.to_ascii_uppercase();
			// ELSE first on the line, with a statement after it
			if word_at(&rest, 0, "ELSE") && rest.len() > 4 {
				out.push("ELSE".into());
				rest = rest[4..].trim().to_string();
				continue;
			}
			// IF … THEN statement…: split after THEN
			if up.starts_with("IF ") {
				if let Some(at) = find_word(&rest, "THEN", 3) {
					let after = rest[at + 4..].trim().to_string();
					out.push(rest[..at + 4].trim().to_string());
					rest = after;
					continue;
				}
			}
			// a statement followed by ELSE / END / END-IF on the same line
			let cut = ["END-IF", "ENDIF", "ELSE", "END"]
				.iter()
				.filter_map(|w| find_word(&rest, w, 1).map(|at| (at, *w)))
				.min();
			let is_block_end = [
				"END-FIELD",
				"END-PAGE",
				"END-RECORD",
				"END-BEFORE",
				"END-AFTER",
				"END-CLICK",
				"END-SUB",
				"END-VIEW",
				"END-FORM",
				"END-DEFINEVARIABLES",
			]
			.iter()
			.any(|w| up.starts_with(w));
			match cut {
				Some((at, _)) if !is_block_end => {
					out.push(rest[..at].trim().to_string());
					rest = rest[at..].trim().to_string();
				}
				_ => {
					out.push(rest);
					rest = String::new();
				}
			}
		}
	}
	out.into_iter().filter(|l| !l.is_empty()).collect()
}

/// `word` (any case) as a whole word at byte `at`, outside nothing else.
pub(super) fn word_at(s: &str, at: usize, word: &str) -> bool {
	let end = at + word.len();
	s.get(at..end).is_some_and(|w| w.eq_ignore_ascii_case(word))
		&& (at == 0
			|| !s[..at]
				.ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '-'))
		&& !s[end..].starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '-')
}

/// The first whole-word `word` at or after byte `from`, outside quotes.
pub(super) fn find_word(s: &str, word: &str, from: usize) -> Option<usize> {
	let mut closing = None;
	for (at, c) in s.char_indices() {
		if let Some(end) = closing {
			if c == end {
				closing = None;
			}
			continue;
		}
		if matches!(c, '"' | '[') {
			closing = Some(if c == '[' { ']' } else { '"' });
			continue;
		}
		if at >= from && word_at(s, at, word) {
			return Some(at);
		}
	}
	None
}

/// Where THEN ends an IF line ("…= (+)THEN" has no space before it).
pub(super) fn then_at(up: &str) -> Option<usize> {
	let t = up.trim_end();
	if !t.ends_with("THEN") || t.len() < 4 {
		return None;
	}
	let at = t.len() - 4;
	match t[..at].chars().last() {
		Some(c) if c.is_alphanumeric() || c == '_' => None,
		_ => Some(at),
	}
}

/// `Name = expr`: a field name, then '=' (not '==' or a comparison).
pub(super) fn implicit_assign(line: &str) -> bool {
	let Some((f, _)) = line.split_once('=') else { return false };
	let f = f.trim();
	!f.is_empty()
		&& !f.ends_with(['<', '>', '!'])
		&& f.chars().all(|c| {
			c.is_alphanumeric()
				|| c == '_' || c == '.' || c == '['
				|| c == ']' || c == ' '
		}) && !f.contains(' ')
		|| (f.starts_with('[') && f.ends_with(']'))
}

/// Drop `/* … */` comments (not inside quotes), keeping line breaks.
pub(crate) fn drop_block_comments(code: &str) -> String {
	let mut out = String::with_capacity(code.len());
	let mut chars = code.chars().peekable();
	let (mut quoted, mut inside) = (false, false);
	while let Some(c) = chars.next() {
		if inside {
			if c == '*' && chars.peek() == Some(&'/') {
				chars.next();
				inside = false;
			} else if c == '\n' {
				out.push('\n');
			}
			continue;
		}
		if c == '"' {
			quoted = !quoted;
		} else if c == '\n' {
			quoted = false;
		} else if !quoted && c == '/' && chars.peek() == Some(&'*') {
			chars.next();
			inside = true;
			continue;
		}
		out.push(c);
	}
	out
}

pub(super) fn describe(s: &Option<Scope>) -> String {
	match s {
		Some(Scope::Field(f)) => format!("field {f}"),
		Some(Scope::Page(pg)) => format!("page {pg}"),
		Some(Scope::Record) => "the record".into(),
		Some(Scope::Form) => "the form".into(),
		Some(Scope::Sub(n)) => format!("Sub {n}"),
		None => "the code".into(),
	}
}

/// Strip this form's `Form.` prefixes inside an expression.
pub(super) fn own_all(src: &str, form: &str) -> String {
	let pre = format!("{form}.");
	let mut out = String::new();
	let mut k = 0;
	while k < src.len() {
		let rest = &src[k..];
		if rest.get(..pre.len()).is_some_and(|prefix| prefix.eq_ignore_ascii_case(&pre))
			&& !src[..k].ends_with(|c: char| c.is_alphanumeric() || c == '_')
		{
			k += pre.len();
			continue;
		}
		let c = rest.chars().next().unwrap();
		out.push(c);
		k += c.len_utf8();
	}
	out
}

/// `DIALOG "text" TITLETEXT="title"`: a message. Other forms (asking for
/// a value) → None.
pub(super) fn dialog(rest: &str) -> Option<(String, String)> {
	let rest = rest.trim();
	let r = rest.strip_prefix('"')?;
	let end = r.find('"')?;
	let text = r[..end].to_string();
	let after = r[end + 1..].trim();
	if after.is_empty() {
		return Some((text, String::new()));
	}
	let up = after.to_ascii_uppercase();
	let t = up.strip_prefix("TITLETEXT")?;
	let t = t.trim_start().strip_prefix('=')?.trim();
	let title = after[after.len() - t.len()..].trim().trim_matches('"').to_string();
	Some((text, title))
}

/// `DIALOG "prompt" Var [TEXTINPUT|NUMERIC|YN|DATEFORMAT|"a","b",...]
/// [TITLETEXT="title"]` (the Enter grammar's Dialog with a variable). A bare
/// variable is a number, as in CDC.
pub(super) fn dialog_ask(rest: &str) -> Option<Ask> {
	let r = rest.trim().strip_prefix('"')?;
	let end = r.find('"')?;
	let prompt = r[..end].to_string();
	let mut after = r[end + 1..].trim().to_string();
	let mut title = String::new();
	if let Some(i) = after.to_ascii_uppercase().find("TITLETEXT") {
		let t = after[i + 9..]
			.trim_start()
			.strip_prefix('=')?
			.trim()
			.trim_matches('"')
			.to_string();
		title = t;
		after.truncate(i);
	}
	let (var, kind_text) = match define_name(&after) {
		Some((v, k)) => (v, k.trim().to_string()),
		None => return None,
	};
	let up = kind_text.to_ascii_uppercase();
	let first = up.split_whitespace().next().unwrap_or("");
	let kind = match first {
		"" | "NUMERIC" => AskKind::Number,
		"TEXTINPUT" => AskKind::Text,
		"YN" => AskKind::YesNo,
		"DATEFORMAT" | "DATETIMEFORMAT" => AskKind::Date,
		_ if kind_text.starts_with('"') => AskKind::Choice(
			kind_text
				.split(',')
				.map(|c| c.trim().trim_matches('"').to_string())
				.filter(|c| !c.is_empty())
				.collect(),
		),
		_ => return None,
	};
	Some(Ask { var, prompt, title, kind })
}

/// A DEFINE's name: a plain identifier or `[Name With Spaces]`.
pub(super) fn define_name(s: &str) -> Option<(String, &str)> {
	let s = s.trim_start();
	if let Some(rest) = s.strip_prefix('[') {
		let end = rest.find(']')?;
		return Some((rest[..end].trim().to_string(), rest[end + 1..].trim_start()));
	}
	let end = s.find(|c: char| c.is_whitespace() || c == '=').unwrap_or(s.len());
	if end == 0 {
		return None;
	}
	let name = &s[..end];
	if !name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.') {
		return None;
	}
	Some((name.to_string(), s[end..].trim_start()))
}

/// The optional STANDARD / GLOBAL / PERMANENT word, and the text after it.
pub(super) fn take_scope(s: &str) -> (Option<DefineScope>, &str) {
	for (kw, sc) in [
		("STANDARD", DefineScope::Standard),
		("GLOBAL", DefineScope::Global),
		("PERMANENT", DefineScope::Permanent),
	] {
		if word_at(s, 0, kw) {
			return (Some(sc), s[kw.len()..].trim_start());
		}
	}
	(None, s)
}

/// A plain type word (NUMERIC, TEXTINPUT, …), and the text after it.
pub(super) fn take_plain_word(s: &str) -> (String, &str) {
	let s = s.trim_start();
	let end =
		s.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.')).unwrap_or(s.len());
	(s[..end].to_string(), s[end..].trim_start())
}

pub(super) fn skip_quoted_prompt(s: &str) -> &str {
	let s = s.trim_start();
	if let Some(rest) = s.strip_prefix('"') {
		if let Some(end) = rest.find('"') {
			return rest[end + 1..].trim_start();
		}
	}
	s
}

pub(super) fn skip_paren_prompt(s: &str) -> &str {
	let s = s.trim_start();
	if let Some(rest) = s.strip_prefix('(') {
		if let Some(end) = rest.find(')') {
			return rest[end + 1..].trim_start();
		}
	}
	s
}

/// `DEFINE name [SCOPE] [TYPE] [prompt] [= expression]` (Epi Info 7's two
/// DEFINE forms put together: the declaration form, or the value form with
/// an expression where the type may be left out).
pub(super) fn parse_define(rest: &str, form: &str) -> Result<Define, String> {
	let s = rest.trim();
	let (name, mut tail) =
		define_name(s).ok_or_else(|| "DEFINE needs a variable name".to_string())?;
	let (scope, after_scope) = take_scope(tail);
	tail = after_scope;
	let scope = scope.unwrap_or(DefineScope::Standard);
	let kind = if tail.is_empty()
		|| tail.starts_with('=')
		|| tail.starts_with('"')
		|| tail.starts_with('(')
	{
		None
	} else {
		let (word, after_type) = take_plain_word(tail);
		tail = after_type;
		Some(word.to_ascii_uppercase())
	};
	if tail.starts_with('"') {
		tail = skip_quoted_prompt(tail);
	} else if tail.starts_with('(') {
		tail = skip_paren_prompt(tail);
	}
	let expr = if let Some(rest) = tail.strip_prefix('=') {
		let e = rest.trim();
		if e.is_empty() {
			return Err(format!("DEFINE {name}: expected an expression after '='"));
		}
		Some(parse_expr(&tidy_expr(&own_all(e, form))).map_err(|err| err.message)?)
	} else if tail.is_empty() {
		None
	} else {
		return Err(format!("DEFINE {name}: expected '=' or end of line after {tail}"));
	};
	Ok(Define { name, scope, kind, expr })
}
