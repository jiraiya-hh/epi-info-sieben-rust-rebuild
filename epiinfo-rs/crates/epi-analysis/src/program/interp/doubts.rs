//! Conditions that run without an error but seldom mean what they say, such as
//! `Age = 10 OR 40`. Sieben keeps CDC's result and adds a note.

use super::super::{name_ref, parser::BinOp, parser::Expr};
use epi_data::{Column, ColumnData, Dataset};

/// What to say below a SELECT or an IF; empty when nothing looks odd.
pub(super) fn condition_note(cond: &Expr, data: &Dataset) -> String {
	let mut notes = Vec::new();
	look(cond, data, &mut notes);
	let mut text = String::new();
	for (i, note) in notes.iter().enumerate() {
		if !notes[..i].contains(note) {
			text.push_str(&format!("  Note: {note}\n"));
		}
	}
	text
}

fn look(e: &Expr, data: &Dataset, notes: &mut Vec<String>) {
	match e {
		Expr::Not(x) => look(x, data, notes),
		Expr::Bin(BinOp::And | BinOp::Or | BinOp::Xor, l, r) => {
			for (side, other) in [(l, r), (r, l)] {
				look(side, data, notes);
				notes.extend(stands_alone(side, other));
			}
		}
		Expr::Bin(op @ (BinOp::Eq | BinOp::Ne), l, r) => {
			let ((Expr::Var(name), value) | (value, Expr::Var(name))) = (&**l, &**r)
			else {
				return;
			};
			if let Some(column) = data.column(name) {
				notes.extend(other_kind(column, *op, value));
			}
		}
		_ => {}
	}
}

/// The 40 of `Age = 10 OR 40`.
fn stands_alone(side: &Expr, other: &Expr) -> Option<String> {
	let value = literal(side)?;
	let counts = match side {
		Expr::Num(x) if *x != 0. => "yes",
		Expr::Yes | Expr::Neg(_) => "yes",
		_ => "no",
	};
	let meant = last_comparison(other)
		.map(|(name, sign)| format!(" Did you mean {name} {sign} {value}?"))
		.unwrap_or_default();
	Some(format!("{value} stands alone, so it counts as {counts} for every record.{meant}"))
}

/// The variable and sign that a value standing alone most likely belongs to.
fn last_comparison(e: &Expr) -> Option<(String, &'static str)> {
	let Expr::Bin(op, l, r) = e else { return None };
	let sign = match op {
		BinOp::And | BinOp::Or | BinOp::Xor => {
			return last_comparison(r).or_else(|| last_comparison(l));
		}
		BinOp::Eq => "=",
		BinOp::Ne => "<>",
		BinOp::Lt => "<",
		BinOp::Le => "<=",
		BinOp::Gt => ">",
		BinOp::Ge => ">=",
		BinOp::Like => "LIKE",
		_ => return None,
	};
	let Expr::Var(name) = &**l else { return None };
	Some((name_ref(name), sign))
}

/// A value of another kind is never equal: `Ill = "Yes"` when Ill is Yes/No.
fn other_kind(column: &Column, op: BinOp, value: &Expr) -> Option<String> {
	let written = literal(value)?;
	let (kind, right) = match (&column.data, value) {
		(ColumnData::YesNo(_), Expr::Str(s)) => ("a Yes/No variable", as_yes_no(s)),
		(ColumnData::Number(_), Expr::Str(s)) => ("a number", as_number(s)),
		(ColumnData::Text(v), Expr::Yes | Expr::No) => {
			("text", same_answer(v, *value == Expr::Yes))
		}
		(ColumnData::Text(_), Expr::Num(_) | Expr::Neg(_)) => {
			("text", Some(format!("\"{written}\"")))
		}
		_ => return None,
	};
	let name = name_ref(&column.name);
	let sign = if op == BinOp::Eq { "=" } else { "<>" };
	let write = right.map(|r| format!(" Write {name} {sign} {r}.")).unwrap_or_default();
	Some(format!("{name} is {kind}, so {written} never matches it.{write}"))
}

fn is_answer(text: &str, yes: bool) -> bool {
	let words = if yes { ["yes", "y", "true"] } else { ["no", "n", "false"] };
	words.contains(&text.trim().to_lowercase().as_str())
}

fn as_yes_no(text: &str) -> Option<String> {
	let sign = match text {
		"" => "(.)",
		_ if is_answer(text, true) => "(+)",
		_ if is_answer(text, false) => "(-)",
		_ => return None,
	};
	Some(sign.into())
}

fn as_number(text: &str) -> Option<String> {
	let text = text.trim();
	if text.is_empty() {
		return Some("(.)".into());
	}
	text.parse::<f64>().ok().filter(|x| x.is_finite()).map(|_| text.into())
}

/// The way this column spells yes or no.
fn same_answer(values: &[Option<String>], yes: bool) -> Option<String> {
	let found = values.iter().flatten().find(|v| is_answer(v, yes))?;
	Some(format!("\"{found}\""))
}

/// A value as a program writes it; `None` for anything worked out.
fn literal(e: &Expr) -> Option<String> {
	Some(match e {
		Expr::Num(x) => x.to_string(),
		Expr::Neg(x) if matches!(**x, Expr::Num(n) if n != 0.) => {
			format!("-{}", literal(x)?)
		}
		Expr::Str(s) => format!("\"{s}\""),
		Expr::Yes => "(+)".into(),
		Expr::No => "(-)".into(),
		Expr::Missing => "(.)".into(),
		_ => return None,
	})
}
