//! A rule in Epi Info's language, written in the phone's (XPath, as ODK
//! Collect reads it). The two treat blank answers differently, so every
//! value carries its own "is there an answer" test. What cannot be said in
//! the phone's language is refused with a reason, never approximated.

use epi_analysis::program::{BinOp, Expr};
use epi_data::project::{FieldType, Form};
use epi_data::DateTime;

/// What a piece of an expression gives on the phone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
	Number,
	Text,
	/// An XPath condition: true for Yes.
	YesNo,
	Date,
	DateTime,
	/// `(.)`
	Missing,
}

/// A piece of an expression in the phone's language.
#[derive(Debug, Clone)]
struct Piece {
	kind: Kind,
	code: String,
	/// The condition under which it has a value; empty: always.
	there: String,
}

type Written = Result<Piece, String>;

/// The questions a rule may ask about.
pub struct Questions<'a> {
	pub form: &'a Form,
	/// Which fields are questions on the phone.
	pub asked: &'a [bool],
	/// The field whose own check this is: its new answer is `.`
	pub own: Option<usize>,
}

/// The name of a field's answer in the phone's record.
pub fn node(form: &Form, i: usize) -> String {
	let f = &form.fields[i];
	if f.def.name.is_ascii() && !f.def.name.eq_ignore_ascii_case("meta") {
		f.def.name.clone()
	} else {
		format!("field_{}", f.field_id)
	}
}

pub fn path(form: &Form, i: usize) -> String {
	format!("/data/{}", node(form, i))
}

/// `text` as an XPath string.
pub fn quoted(text: &str) -> Result<String, String> {
	match (text.contains('\''), text.contains('"')) {
		(false, _) => Ok(format!("'{text}'")),
		(true, false) => Ok(format!("\"{text}\"")),
		_ => Err("it has both kinds of quotes in one text".into()),
	}
}

/// The condition `e`, true on the phone exactly when it is true here.
pub fn condition(e: &Expr, q: &Questions) -> Result<String, String> {
	Ok(truthy(&q.write(e)?))
}

/// Whether the check `e` lets an answer pass: only a clear No stops it.
pub fn passes(e: &Expr, q: &Questions) -> Result<String, String> {
	let p = q.write(e)?;
	let yes = truthy(&Piece { there: String::new(), ..p.clone() });
	Ok(if p.there.is_empty() { yes } else { format!("(not({}) or {yes})", p.there) })
}

/// The value of `e` for a field of this kind; blank when it has none.
pub fn value(e: &Expr, kind: FieldType, q: &Questions) -> Result<String, String> {
	let piece = q.write(e)?;
	if piece.kind == Kind::Missing {
		return Ok("''".into());
	}
	let code = match (kind, piece.kind) {
		(FieldType::Number, Kind::Number) => format!("round({}, 6)", piece.code),
		(FieldType::YesNo | FieldType::Checkbox, Kind::Number | Kind::YesNo) => {
			let yes = truthy(&Piece { there: String::new(), ..piece.clone() });
			format!("if({yes}, 'Yes', 'No')")
		}
		(FieldType::Date, Kind::Date) | (FieldType::DateTime, Kind::DateTime) => {
			piece.code.clone()
		}
		(FieldType::Date, Kind::DateTime) => {
			format!("date(format-date({}, '%Y-%m-%d'))", piece.code)
		}
		(k, Kind::Text) if is_text(k) => piece.code.clone(),
		_ => return Err("its result does not fit the field on a phone".into()),
	};
	Ok(guarded(&piece.there, &code, "''"))
}

fn is_text(kind: FieldType) -> bool {
	matches!(
		kind,
		FieldType::Text
			| FieldType::Uppercase
			| FieldType::Multiline
			| FieldType::LegalValues
			| FieldType::Codes
	)
}

/// `a and b`, where an empty side is always true.
fn both(a: &str, b: &str) -> String {
	match (a.is_empty(), b.is_empty()) {
		(true, _) => b.into(),
		(_, true) => a.into(),
		_ if a == b => a.into(),
		_ => format!("{a} and {b}"),
	}
}

fn guarded(there: &str, code: &str, other: &str) -> String {
	if there.is_empty() {
		code.into()
	} else {
		format!("if({there}, {code}, {other})")
	}
}

/// As a condition: Yes, or a number other than 0. A blank is not true.
fn truthy(p: &Piece) -> String {
	let yes = match p.kind {
		Kind::YesNo => p.code.clone(),
		Kind::Number => format!("({} != 0)", p.code),
		_ => return "false()".into(),
	};
	if p.there.is_empty() {
		yes
	} else {
		format!("({} and {yes})", p.there)
	}
}

/// As a number (Yes is 1, No is 0).
fn number(p: &Piece) -> Result<String, String> {
	match p.kind {
		Kind::Number => Ok(p.code.clone()),
		Kind::YesNo => Ok(format!("if({}, 1, 0)", p.code)),
		_ => Err("it uses text or a date as a number".into()),
	}
}

/// As days since 1970, to compare and subtract; `None` when it is not a date.
fn days(p: &Piece, with_time: bool) -> Option<String> {
	match p.kind {
		Kind::Date | Kind::DateTime if with_time => {
			Some(format!("decimal-date-time({})", p.code))
		}
		Kind::Date => Some(format!("number({})", p.code)),
		_ => None,
	}
}

fn is_date(p: &Piece) -> bool {
	matches!(p.kind, Kind::Date | Kind::DateTime)
}

fn piece(kind: Kind, code: impl Into<String>) -> Piece {
	Piece { kind, code: code.into(), there: String::new() }
}

/// A date written in a rule, "05/02/2026" (month first, as Epi Info).
fn written_date(text: &str) -> Written {
	let t = DateTime::parse(text).ok_or_else(|| format!("\"{text}\" is not a date"))?;
	if t.time() == (0, 0, 0) {
		return Ok(piece(Kind::Date, format!("date('{}')", t.date())));
	}
	Err("it compares with a date and a time".into())
}

impl Questions<'_> {
	fn write(&self, e: &Expr) -> Written {
		Ok(match e {
			Expr::Num(x) if x.is_finite() && x.abs() < 1e15 => {
				piece(Kind::Number, format!("{x}"))
			}
			Expr::Num(_) => return Err("a number is too large".into()),
			Expr::Str(s) => piece(Kind::Text, quoted(s)?),
			Expr::Missing => Piece {
				kind: Kind::Missing,
				code: "''".into(),
				there: "false()".into(),
			},
			Expr::Yes => piece(Kind::YesNo, "true()"),
			Expr::No => piece(Kind::YesNo, "false()"),
			Expr::Var(name) => self.answer(name)?,
			Expr::Neg(x) => {
				let p = self.write(x)?;
				Piece {
					kind: Kind::Number,
					code: format!("(0 - {})", number(&p)?),
					there: p.there,
				}
			}
			Expr::Not(x) => {
				let p = self.write(x)?;
				let yes = truthy(&Piece { there: String::new(), ..p.clone() });
				Piece {
					kind: Kind::YesNo,
					code: format!("not({yes})"),
					there: p.there,
				}
			}
			Expr::Bin(op, l, r) => self.operator(*op, l, r)?,
			Expr::Call(f, args) => self.function(&f.to_ascii_uppercase(), args)?,
		})
	}

	/// The answer to a question.
	fn answer(&self, name: &str) -> Written {
		let form = self.form;
		let found = form.fields.iter().position(|f| f.def.name.eq_ignore_ascii_case(name));
		let Some(i) = found else {
			return match name.to_ascii_uppercase().as_str() {
				"SYSTEMDATE" => Ok(piece(Kind::Date, "today()")),
				"SYSTEMTIME" => Ok(piece(Kind::DateTime, "now()")),
				_ => Err(format!("there is no question {name}")),
			};
		};
		if !self.asked.get(i).copied().unwrap_or(false) {
			return Err(format!("it uses {name}, which is not on the phone"));
		}
		let at = if self.own == Some(i) { ".".into() } else { path(form, i) };
		let there = format!("{at} != ''");
		let def = &form.fields[i].def;
		let (kind, code, there) = match def.kind {
			FieldType::Number => (Kind::Number, at, there),
			FieldType::YesNo => (Kind::YesNo, format!("({at} = 'Yes')"), there),
			// an empty checkbox is No
			FieldType::Checkbox => {
				(Kind::YesNo, format!("({at} = 'Yes')"), String::new())
			}
			FieldType::Date => (Kind::Date, at, there),
			FieldType::DateTime => (Kind::DateTime, at, there),
			// here an option counts as its place in the list
			FieldType::Option => {
				(Kind::Number, option_place(&at, &def.choices)?, there)
			}
			k if is_text(k) || k == FieldType::CommentLegal => (Kind::Text, at, there),
			_ => return Err(format!("it uses {name}")),
		};
		Ok(Piece { kind, code, there })
	}

	fn operator(&self, op: BinOp, l: &Expr, r: &Expr) -> Written {
		use BinOp::*;
		let (a, b) = (self.write(l)?, self.write(r)?);
		let yes_no = |code: String| Ok(piece(Kind::YesNo, code));
		match op {
			And => yes_no(format!("({} and {})", truthy(&a), truthy(&b))),
			Or => yes_no(format!("({} or {})", truthy(&a), truthy(&b))),
			Xor => yes_no(format!(
				"(({x} or {y}) and not({x} and {y}))",
				x = truthy(&a),
				y = truthy(&b)
			)),
			Eq => yes_no(equal(&a, &b)?),
			Ne => yes_no(format!("not({})", equal(&a, &b)?)),
			Lt | Le | Gt | Ge => {
				if a.kind == Kind::Missing || b.kind == Kind::Missing {
					return yes_no("false()".into());
				}
				let sign = match op {
					Lt => "<",
					Le => "<=",
					Gt => ">",
					_ => ">=",
				};
				let there = both(&a.there, &b.there);
				let code = compared(&a, sign, &b)?;
				yes_no(format!("({})", both(&there, &code)))
			}
			Add | Sub | Mul | Div | Mod => arithmetic(op, &a, &b),
			Concat | Like | Pow => {
				Err("it joins text, matches a pattern or uses a power".into())
			}
		}
	}

	fn function(&self, f: &str, args: &[Expr]) -> Written {
		if let ("IIF", [test, yes, no]) = (f, args) {
			return either(
				&truthy(&self.write(test)?),
				self.write(yes)?,
				self.write(no)?,
			);
		}
		if args.is_empty() && matches!(f, "SYSTEMDATE" | "SYSTEMTIME") {
			return self.answer(f);
		}
		let a: Vec<Piece> = args.iter().map(|x| self.write(x)).collect::<Result<_, _>>()?;
		let there = a.iter().fold(String::new(), |t, p| both(&t, &p.there));
		let code = match (f, a.as_slice()) {
			("ABS", [x]) => format!("abs({})", number(x)?),
			("TRUNC", [x]) => format!("int({})", number(x)?),
			("ROUND", [x]) => rounded(&number(x)?),
			("YEAR", [x]) => part(x, "%Y")?,
			("MONTH", [x]) => part(x, "%n")?,
			("DAY", [x]) => part(x, "%e")?,
			("DAYS", [x, y]) => {
				let time = [x, y].iter().any(|p| p.kind == Kind::DateTime);
				let (x, y) = (as_date(x)?, as_date(y)?);
				match (days(&x, time), days(&y, time)) {
					(Some(x), Some(y)) if time => whole(&format!("{y} - {x}")),
					(Some(x), Some(y)) => format!("({y} - {x})"),
					_ => return Err("DAYS needs two dates".into()),
				}
			}
			("YEARS", [x, y]) => completed(x, y, "%m%d", "%Y")?,
			("MONTHS", [x, y]) => {
				let (x, y) = (as_date(x)?, as_date(y)?);
				let year = |p| part(p, "%Y");
				let month = |p| part(p, "%n");
				format!(
					"(({} - {}) * 12 + {} - {} - if({} < {}, 1, 0))",
					year(&y)?,
					year(&x)?,
					month(&y)?,
					month(&x)?,
					part(&y, "%e")?,
					part(&x, "%e")?
				)
			}
			_ => return Err(format!("phones do not have {f}")),
		};
		Ok(Piece { kind: Kind::Number, code, there })
	}
}

/// An option's place in its list: 0, 1, 2…
fn option_place(at: &str, choices: &[String]) -> Result<String, String> {
	if choices.len() > 25 {
		return Err("it uses a long list of options".into());
	}
	let mut code = "-1".to_string();
	for (k, c) in choices.iter().enumerate().rev() {
		code = format!("if({at} = {}, {k}, {code})", quoted(c.trim())?);
	}
	Ok(code)
}

/// A text next to a date is a date written out; anything else stays.
fn as_date(p: &Piece) -> Written {
	if p.kind != Kind::Text {
		return Ok(p.clone());
	}
	let written = p.code.trim_matches(['\'', '"']);
	if p.there.is_empty() && written.len() + 2 == p.code.len() {
		return written_date(written);
	}
	Err("it uses a text as a date".into())
}

/// The nearest whole number; a half goes away from zero, as here.
fn rounded(n: &str) -> String {
	format!("if({n} < 0, 0 - int(0.5 - {n}), int({n} + 0.5))")
}

/// The whole number at or below `code` (phones have no floor function).
fn whole(code: &str) -> String {
	format!("(int({code}) - if({code} < int({code}), 1, 0))")
}

/// One part of a date, as a number.
fn part(p: &Piece, format: &str) -> Result<String, String> {
	let p = as_date(p)?;
	if !is_date(&p) {
		return Err("it needs a date".into());
	}
	Ok(format!("number(format-date({}, '{format}'))", p.code))
}

/// Whole units from `x` to `y`: one less before the anniversary.
fn completed(x: &Piece, y: &Piece, within: &str, unit: &str) -> Result<String, String> {
	let one = |p, f| part(p, f);
	Ok(format!(
		"({} - {} - if({} < {}, 1, 0))",
		one(y, unit)?,
		one(x, unit)?,
		one(y, within)?,
		one(x, within)?
	))
}

/// `if(test, yes, no)` of two pieces of one kind.
fn either(test: &str, yes: Piece, no: Piece) -> Written {
	let kind = match (yes.kind, no.kind) {
		(Kind::Missing, k) | (k, Kind::Missing) => k,
		(a, b) if a == b => a,
		_ => return Err("IIF gives two different kinds of value".into()),
	};
	let or_true = |t: &str| if t.is_empty() { "true()".to_string() } else { t.into() };
	let there = if yes.there.is_empty() && no.there.is_empty() {
		String::new()
	} else {
		format!("if({test}, {}, {})", or_true(&yes.there), or_true(&no.there))
	};
	let code = |p: &Piece| {
		if p.kind == Kind::Missing && kind == Kind::YesNo {
			"false()".to_string()
		} else {
			p.code.clone()
		}
	};
	Ok(Piece { kind, code: format!("if({test}, {}, {})", code(&yes), code(&no)), there })
}

/// Two values compared, both known to be there.
fn compared(a: &Piece, sign: &str, b: &Piece) -> Result<String, String> {
	if is_date(a) || is_date(b) {
		let (a, b) = (as_date(a)?, as_date(b)?);
		let time = a.kind == Kind::DateTime || b.kind == Kind::DateTime;
		return match (days(&a, time), days(&b, time)) {
			(Some(x), Some(y)) => Ok(format!("{x} {sign} {y}")),
			_ => Err("it compares a date with something else".into()),
		};
	}
	match (a.kind, b.kind) {
		(Kind::Text, Kind::Text) if sign == "=" => {
			let (from, to) = capitals(&[&a.code, &b.code]);
			let low = |p: &Piece| format!("translate({}, '{from}', '{to}')", p.code);
			Ok(format!("{} = {}", low(a), low(b)))
		}
		(Kind::Text, Kind::Text) => Err("it puts texts in order".into()),
		(Kind::Text, _) | (_, Kind::Text) => {
			Err("it compares text with a number or Yes/No".into())
		}
		_ => Ok(format!("{} {sign} {}", number(a)?, number(b)?)),
	}
}

/// Capitals and their small letters: A to Z, and any others written in the
/// rule itself (É). Case does not count when texts are compared.
fn capitals(codes: &[&str]) -> (String, String) {
	let mut from: String = ('A'..='Z').collect();
	let mut to: String = ('a'..='z').collect();
	for c in codes.iter().flat_map(|c| c.chars()).filter(|c| !c.is_ascii()) {
		let (mut up, mut low) = (c.to_uppercase(), c.to_lowercase());
		if let (Some(u), None, Some(l), None) =
			(up.next(), up.next(), low.next(), low.next())
		{
			if u != l && !from.contains(u) {
				from.push(u);
				to.push(l);
			}
		}
	}
	(from, to)
}

/// Equality; two blanks are equal, a blank and an answer are not.
fn equal(a: &Piece, b: &Piece) -> Result<String, String> {
	let blank = |p: &Piece| {
		if p.there.is_empty() {
			"false()".to_string()
		} else {
			format!("not({})", p.there)
		}
	};
	match (a.kind, b.kind) {
		(Kind::Missing, Kind::Missing) => return Ok("true()".into()),
		(Kind::Missing, _) => return Ok(blank(b)),
		(_, Kind::Missing) => return Ok(blank(a)),
		_ => {}
	}
	let same = both(&both(&a.there, &b.there), &compared(a, "=", b)?);
	if a.there.is_empty() || b.there.is_empty() {
		return Ok(format!("({same})"));
	}
	Ok(format!("(({same}) or ({} and {}))", blank(a), blank(b)))
}

/// + - * / and the remainder. Dates subtract to days, and move by days.
fn arithmetic(op: BinOp, a: &Piece, b: &Piece) -> Written {
	let there = both(&a.there, &b.there);
	if is_date(a) || is_date(b) {
		let time = a.kind == Kind::DateTime || b.kind == Kind::DateTime;
		if let (BinOp::Sub, Some(x), Some(y)) = (op, days(a, time), days(b, time)) {
			return Ok(Piece {
				kind: Kind::Number,
				code: format!("({x} - {y})"),
				there,
			});
		}
		let sign = if op == BinOp::Add { "+" } else { "-" };
		return match (op, a.kind) {
			(BinOp::Add | BinOp::Sub, Kind::Date) => Ok(Piece {
				kind: Kind::Date,
				code: format!(
					"date(number({}) {sign} {})",
					a.code,
					rounded(&number(b)?)
				),
				there,
			}),
			_ => Err("it calculates with a date and time".into()),
		};
	}
	let (x, y) = (number(a)?, number(b)?);
	let sign = match op {
		BinOp::Add => "+",
		BinOp::Sub => "-",
		BinOp::Mul => "*",
		BinOp::Div => "div",
		_ => "mod",
	};
	// dividing by zero gives no value
	let there = if matches!(op, BinOp::Div | BinOp::Mod) {
		both(&there, &format!("{y} != 0"))
	} else {
		there
	};
	Ok(Piece { kind: Kind::Number, code: format!("({x} {sign} {y})"), there })
}
