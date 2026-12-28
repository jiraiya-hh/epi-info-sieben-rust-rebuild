//! Working out an expression for one record.

use super::*;

pub(super) fn value_of(c: &ColumnData, i: usize) -> Val {
	match c {
		ColumnData::Number(v) => v[i].map_or(Val::Missing, Val::Num),
		ColumnData::Text(v) => v[i].clone().map_or(Val::Missing, Val::Text),
		ColumnData::YesNo(v) => v[i].map_or(Val::Missing, Val::Bool),
		ColumnData::Date(v) => v[i].map_or(Val::Missing, Val::Date),
		ColumnData::DateTime(v) => v[i].map_or(Val::Missing, Val::DateTime),
	}
}

pub(super) fn order_key(c: &Column, a: usize, b: usize) -> std::cmp::Ordering {
	use std::cmp::Ordering::*;
	match (value_of(&c.data, a), value_of(&c.data, b)) {
		(Val::Text(x), Val::Text(y)) if c.text_order.is_some() => c.compare_text(&x, &y),
		(Val::Missing, Val::Missing) => Equal,
		(Val::Missing, _) => Less,
		(_, Val::Missing) => Greater,
		(x, y) => compare(&x, &y).unwrap_or(Equal),
	}
}

/// Whether a condition holds for record `i` (a missing result counts as no).
pub fn holds(e: &Expr, d: &Dataset, i: usize) -> Result<bool, String> {
	eval(e, d, i).map(|v| truthy(&v))
}

pub(super) fn truthy(v: &Val) -> bool {
	match v {
		Val::Bool(b) => *b,
		Val::Num(x) => *x != 0.0,
		_ => false,
	}
}

pub(super) fn num(v: &Val) -> Option<f64> {
	match v {
		Val::Num(x) => Some(*x),
		Val::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
		_ => None,
	}
}

pub(super) fn as_datetime(v: &Val) -> Option<DateTime> {
	match v {
		Val::DateTime(t) => Some(*t),
		Val::Date(d) => DateTime::new(*d, 0, 0, 0),
		// Onset >= "05/02/2026": the way the person writes dates. Check code
		// in Enter runs no program, and its dates are CDC's month first.
		Val::Text(s) => match DATE_ORDER.with(std::cell::Cell::get) {
			Some(order) => order.parse_one_time(s),
			None => DateTime::parse(s),
		},
		_ => None,
	}
}

/// Order of two non-missing values (numbers, text ignoring case, dates).
pub(super) fn compare(a: &Val, b: &Val) -> Option<std::cmp::Ordering> {
	match (a, b) {
		(Val::Text(x), Val::Text(y)) => Some(x.to_lowercase().cmp(&y.to_lowercase())),
		(Val::Date(_) | Val::DateTime(_), _) | (_, Val::Date(_) | Val::DateTime(_)) => {
			Some(as_datetime(a)?.cmp(&as_datetime(b)?))
		}
		_ => num(a)?.partial_cmp(&num(b)?),
	}
}

/// The variables of a condition, and whether it asks about missing values.
pub(super) fn condition_parts<'a>(e: &'a Expr, vars: &mut Vec<&'a str>) -> bool {
	match e {
		Expr::Var(name) => {
			if !vars.iter().any(|v| v.eq_ignore_ascii_case(name)) {
				vars.push(name);
			}
			false
		}
		Expr::Neg(x) | Expr::Not(x) => condition_parts(x, vars),
		Expr::Bin(_, l, r) => condition_parts(l, vars) | condition_parts(r, vars),
		Expr::Call(_, args) => {
			args.iter().fold(false, |asks, a| condition_parts(a, vars) | asks)
		}
		Expr::Missing => true,
		Expr::Num(_) | Expr::Str(_) | Expr::Yes | Expr::No => false,
	}
}

/// As in Epi Info 7, a comparison with a missing value is not true, so the
/// record goes to ELSE. Say so unless the condition asks about (.) itself.
pub(super) fn missing_note(cond: &Expr, d: &Dataset, to_else: &[bool]) -> Option<String> {
	let mut vars = Vec::new();
	if condition_parts(cond, &mut vars) {
		return None;
	}
	let columns: Vec<_> = vars.iter().filter_map(|v| d.column(v)).collect();
	let mut named = vec![false; columns.len()];
	let mut records = 0;
	for i in (0..d.rows()).filter(|&i| to_else[i]) {
		let mut any = false;
		for (column, named) in columns.iter().zip(&mut named) {
			if column.data.is_missing(i) {
				(any, *named) = (true, true);
			}
		}
		records += usize::from(any);
	}
	let names: Vec<_> = columns
		.iter()
		.zip(named)
		.filter(|(_, n)| *n)
		.map(|(c, _)| c.name.as_str())
		.collect();
	let first = names.first()?;
	Some(format!(
		"  IF: {records} record(s) with missing {} went to ELSE. To leave them out, start with IF {first} = (.) THEN ...\n",
		names.join(", ")
	))
}

/// Equality; `x = (.)` asks whether x is missing.
pub(super) fn equal(a: &Val, b: &Val) -> Option<bool> {
	match (a, b) {
		(Val::Missing, Val::Missing) => Some(true),
		(Val::Missing, _) | (_, Val::Missing) => Some(false),
		(Val::Bool(x), Val::Bool(y)) => Some(x == y),
		_ => compare(a, b).map(|o| o.is_eq()),
	}
}

/// A value as text, for LIKE.
pub(super) fn show_text(v: &Val) -> String {
	match v {
		Val::Text(t) => t.clone(),
		Val::Num(x) if x.fract() == 0.0 && x.abs() < 1e15 => format!("{}", *x as i64),
		Val::Num(x) => format!("{x}"),
		Val::Bool(b) => if *b { "Yes" } else { "No" }.into(),
		Val::Date(d) => d.to_string(),
		Val::DateTime(d) => d.to_string(),
		Val::Missing => String::new(),
	}
}

/// `*` any letters (none too), `?` exactly one.
pub(crate) fn like(text: &str, pat: &str) -> bool {
	let (t, p): (Vec<char>, Vec<char>) = (text.chars().collect(), pat.chars().collect());
	// classic two-pointer match with backtracking on the last '*'
	let (mut i, mut j, mut star, mut mark) = (0, 0, None, 0);
	while i < t.len() {
		if j < p.len() && (p[j] == '?' || p[j] == t[i]) {
			i += 1;
			j += 1;
		} else if j < p.len() && p[j] == '*' {
			star = Some(j);
			mark = i;
			j += 1;
		} else if let Some(s) = star {
			j = s + 1;
			mark += 1;
			i = mark;
		} else {
			return false;
		}
	}
	while j < p.len() && p[j] == '*' {
		j += 1;
	}
	j == p.len()
}

/// Evaluate an expression for record `i`.
pub fn eval(e: &Expr, d: &Dataset, i: usize) -> Result<Val, String> {
	eval_with_notes(e, d, i, &mut |_| {})
}

/// The first of `tries` that exists, looked for from `proj`'s folder up to
/// the top.
pub(super) fn find_upwards(proj: &Path, tries: &[&str]) -> Option<PathBuf> {
	let mut dir = proj.parent();
	while let Some(d) = dir {
		let found = tries.iter().map(|t| epi_data::resolve(d, t)).find(|c| c.exists());
		if found.is_some() {
			return found;
		}
		dir = d.parent();
	}
	None
}

/// Commands that can run record by record inside an IF on a data field.
pub(super) fn per_record_command(st: &Located) -> Result<(), RunError> {
	if matches!(
		st.stmt,
		Stmt::Assign { .. } | Stmt::If { .. } | Stmt::Recode { .. } | Stmt::Define { .. }
	) {
		return Ok(());
	}
	Err(RunError { line: st.line, message: format!("{} cannot run inside IF when the condition uses a data field; to work on some records, use SELECT before it (e.g. SELECT AGE > 50)", command_name(&st.stmt)) })
}

/// `e` on each row where `rows` says true (None elsewhere), with the notes
/// the evaluation made (each once).
pub(super) fn eval_rows(
	e: &Expr,
	d: &Dataset,
	rows: impl Iterator<Item = bool>,
) -> Result<(Vec<Option<Val>>, std::collections::BTreeSet<String>), String> {
	let mut notes = std::collections::BTreeSet::new();
	let mut vals: Vec<Option<Val>> = vec![None; d.rows()];
	for (i, _) in rows.enumerate().filter(|(_, on)| *on) {
		let v = eval_with_notes(e, d, i, &mut |s| {
			notes.insert(s.to_owned());
		})?;
		vals[i] = Some(v);
	}
	Ok((vals, notes))
}

/// Retain missing-value explanations when a caller can show them to the user.
pub fn eval_with_notes(
	e: &Expr,
	d: &Dataset,
	i: usize,
	note: &mut dyn FnMut(&str),
) -> Result<Val, String> {
	Ok(match e {
		Expr::Num(x) => Val::Num(*x),
		Expr::Str(s) => Val::Text(s.clone()),
		Expr::Missing => Val::Missing,
		Expr::Yes => Val::Bool(true),
		Expr::No => Val::Bool(false),
		Expr::Var(name) => match d.column(name) {
			Some(c) => value_of(&c.data, i),
			// Epi Info writes these without brackets
			None if name.eq_ignore_ascii_case("SYSTEMDATE") => {
				call("SYSTEMDATE", &[], note)?
			}
			None if name.eq_ignore_ascii_case("SYSTEMTIME") => {
				call("SYSTEMTIME", &[], note)?
			}
			// the number of records in the current data (CDC Rule_RecordCount)
			None if name.eq_ignore_ascii_case("RECORDCOUNT") => {
				Val::Num(d.rows() as f64)
			}
			None => return Err(format!("there is no variable called \"{name}\"")),
		},
		Expr::Neg(x) => match eval_with_notes(x, d, i, note)? {
			Val::Missing => Val::Missing,
			v => Val::Num(
				-num(&v).ok_or_else(|| format!("cannot negate {}", show(&v)))?,
			),
		},
		Expr::Not(x) => match eval_with_notes(x, d, i, note)? {
			Val::Missing => Val::Missing,
			v => Val::Bool(!truthy(&v)),
		},
		Expr::Bin(op, l, r) => {
			let (a, b) =
				(eval_with_notes(l, d, i, note)?, eval_with_notes(r, d, i, note)?);
			binary(*op, a, b)?
		}
		Expr::Call(f, args) if f.eq_ignore_ascii_case("IIF") => {
			let [condition, yes, no] = args.as_slice() else {
				return Err("IIF takes a condition and two values".into());
			};
			let branch = if truthy(&eval_with_notes(condition, d, i, note)?) {
				yes
			} else {
				no
			};
			eval_with_notes(branch, d, i, note)?
		}
		// outside ASSIGN (which works these out in one pass): the record before
		Expr::Call(f, args) if f.eq_ignore_ascii_case("LAGVALUE") && args.len() == 1 => {
			if i == 0 {
				Val::Missing
			} else {
				eval_with_notes(&args[0], d, i - 1, note)?
			}
		}
		Expr::Call(f, args)
			if f.eq_ignore_ascii_case("GROUPROWINDEX") && args.len() == 1 =>
		{
			let here = eval_with_notes(&args[0], d, i, note)?;
			let mut k = 1.0;
			let mut j = i;
			while j > 0
				&& equal(&eval_with_notes(&args[0], d, j - 1, note)?, &here)
					== Some(true)
			{
				k += 1.0;
				j -= 1;
			}
			Val::Num(k)
		}
		// no variable: one count over all the records
		Expr::Call(f, args)
			if f.eq_ignore_ascii_case("GROUPROWINDEX") && args.is_empty() =>
		{
			Val::Num(i as f64 + 1.0)
		}
		Expr::Call(f, args) => {
			let vals: Vec<Val> = args
				.iter()
				.map(|a| eval_with_notes(a, d, i, note))
				.collect::<Result<_, _>>()?;
			call(f, &vals, note)?
		}
	})
}

/// One operator on two values. A comparison with a missing value is false;
/// arithmetic with one is missing. Dates subtract to days.
pub(super) fn binary(op: BinOp, a: Val, b: Val) -> Result<Val, String> {
	use BinOp::*;
	Ok(match op {
		Eq => Val::Bool(equal(&a, &b).unwrap_or(false)),
		Ne => Val::Bool(!equal(&a, &b).unwrap_or(false)),
		Like => match (&a, &b) {
			(Val::Missing, _) | (_, Val::Missing) => Val::Bool(false),
			_ => Val::Bool(like(
				&show_text(&a).to_lowercase(),
				&show_text(&b).to_lowercase(),
			)),
		},
		Lt | Le | Gt | Ge => {
			if matches!(a, Val::Missing) || matches!(b, Val::Missing) {
				return Ok(Val::Bool(false));
			}
			let o = compare(&a, &b).ok_or_else(|| {
				format!("cannot compare {} with {}", show(&a), show(&b))
			})?;
			Val::Bool(match op {
				Lt => o.is_lt(),
				Le => o.is_le(),
				Gt => o.is_gt(),
				_ => o.is_ge(),
			})
		}
		And => Val::Bool(truthy(&a) && truthy(&b)),
		Or => Val::Bool(truthy(&a) || truthy(&b)),
		Xor => Val::Bool(truthy(&a) != truthy(&b)),
		Concat => {
			if matches!(a, Val::Missing) && matches!(b, Val::Missing) {
				Val::Missing
			} else {
				let s = |v: &Val| {
					if matches!(v, Val::Missing) {
						String::new()
					} else {
						show(v)
					}
				};
				Val::Text(s(&a) + &s(&b))
			}
		}
		_ if matches!(a, Val::Missing) || matches!(b, Val::Missing) => Val::Missing,
		// date arithmetic: date - date = days; date ± days
		Sub if matches!(
			(&a, &b),
			(Val::Date(_) | Val::DateTime(_), Val::Date(_) | Val::DateTime(_))
		) =>
		{
			let (x, y) = (as_datetime(&a).unwrap(), as_datetime(&b).unwrap());
			Val::Num((x.seconds - y.seconds) as f64 / 86_400.0)
		}
		Add | Sub if matches!(a, Val::Date(_) | Val::DateTime(_)) && num(&b).is_some() => {
			let n = num(&b).unwrap_or_default();
			shift_days(&a, if op == Add { n } else { -n })
		}
		_ => {
			let x = num(&a).ok_or_else(|| format!("{} is not a number", show(&a)))?;
			let y = num(&b).ok_or_else(|| format!("{} is not a number", show(&b)))?;
			let v = match op {
				Add => x + y,
				Sub => x - y,
				Mul => x * y,
				Div => x / y,
				Pow => x.powf(y),
				Mod => x % y,
				_ => unreachable!(),
			};
			if v.is_finite() {
				Val::Num(v)
			} else {
				Val::Missing
			}
		}
	})
}

/// A date (or date-time) `days` later. Missing outside the years 1 to 9999,
/// the dates Epi Info 7 can hold: a phone number added by mistake must not
/// become a date.
pub(super) fn shift_days(from: &Val, days: f64) -> Val {
	let moved = match from {
		Val::Date(d) => Val::Date(Date { days: (f64::from(d.days) + days.round()) as i32 }),
		Val::DateTime(t) => Val::DateTime(DateTime {
			seconds: (t.seconds as f64 + (days * 86_400.0).round()) as i64,
		}),
		_ => return Val::Missing,
	};
	let year = as_datetime(&moved).map(|t| t.date().ymd().0);
	if year.is_some_and(|y| (1..=9999).contains(&y)) {
		moved
	} else {
		Val::Missing
	}
}

/// LAGVALUE(var) and GROUPROWINDEX(var) inside an ASSIGN: CDC evaluates them
/// against the previous record ASSIGN processed (PreceedingDataRow). Each call
/// with a variable argument becomes a column worked out in one pass over
/// `rows`; the expression is rewritten to read it. `None` when the expression
/// has neither function.
pub(super) fn previous_row_columns(
	expr: &mut Expr,
	d: &Dataset,
	rows: &[usize],
) -> Result<Option<Dataset>, String> {
	fn walk(e: &mut Expr, found: &mut Vec<(String, String)>) {
		match e {
			Expr::Call(f, args)
				if f.eq_ignore_ascii_case("GROUPROWINDEX") && args.is_empty() =>
			{
				found.push(("GROUPROWINDEX".into(), String::new()));
				*e = Expr::Var("\u{1}GROUPROWINDEX\u{1}".into());
			}
			Expr::Call(f, args)
				if (f.eq_ignore_ascii_case("LAGVALUE")
					|| f.eq_ignore_ascii_case("GROUPROWINDEX"))
					&& args.len() == 1 =>
			{
				if let Expr::Var(v) = &args[0] {
					let col = format!(
						"\u{1}{}\u{1}{}",
						f.to_ascii_uppercase(),
						v.to_ascii_uppercase()
					);
					found.push((f.to_ascii_uppercase(), v.clone()));
					*e = Expr::Var(col);
				}
			}
			Expr::Call(_, args) => args.iter_mut().for_each(|a| walk(a, found)),
			Expr::Neg(x) | Expr::Not(x) => walk(x, found),
			Expr::Bin(_, a, b) => {
				walk(a, found);
				walk(b, found);
			}
			_ => {}
		}
	}
	let mut found = Vec::new();
	walk(expr, &mut found);
	if found.is_empty() {
		return Ok(None);
	}
	let mut out = d.clone();
	for (f, v) in found {
		let name = format!("\u{1}{f}\u{1}{}", v.to_ascii_uppercase());
		if out.column(&name).is_some() {
			continue;
		}
		if v.is_empty() {
			// GROUPROWINDEX(): the records are one group
			let mut numbers = vec![None; d.rows()];
			rows.iter().zip(1..).for_each(|(&i, n)| numbers[i] = Some(f64::from(n)));
			out.columns.push(Column::new(name, epi_data::ColumnData::Number(numbers)));
			continue;
		}
		let col = d
			.column(&v)
			.ok_or_else(|| format!("there is no variable called \"{v}\""))?;
		let mut values: Vec<Option<Val>> = vec![None; d.rows()];
		let mut prev: Option<usize> = None;
		for &i in rows {
			let here = value_of(&col.data, i);
			values[i] = Some(match (f.as_str(), prev) {
				("LAGVALUE", Some(p)) => value_of(&col.data, p),
				("LAGVALUE", None) => Val::Missing,
				// same value as the previous record: one more in the run; else 1
				(_, Some(p))
					if equal(&value_of(&col.data, p), &here) == Some(true) =>
				{
					match &values[p] {
						Some(Val::Num(k)) => Val::Num(k + 1.0),
						_ => Val::Num(1.0),
					}
				}
				_ => Val::Num(1.0),
			});
			prev = Some(i);
		}
		let data = build(
			val_kind_of(&values),
			&values.into_iter().map(|v| v.unwrap_or(Val::Missing)).collect::<Vec<_>>(),
		)?;
		out.columns.push(Column::new(name, data));
	}
	Ok(Some(out))
}

/// The column kind for a set of computed values (the first non-missing one).
pub(super) fn val_kind_of(values: &[Option<Val>]) -> epi_data::Kind {
	values.iter()
		.flatten()
		.find(|v| !matches!(v, Val::Missing))
		.map_or(epi_data::Kind::Number, val_kind)
}
