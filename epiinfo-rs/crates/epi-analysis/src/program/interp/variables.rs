//! DEFINE, ASSIGN, RECODE, IF and the variables they make.

use super::*;

impl Session {
	/// DefineGroup command (one arm of `exec`).
	pub(super) fn cmd_define_group(
		&mut self,
		line: usize,
		name: &str,
		fields: &[String],
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		if self.data(line)?.column(name).is_some() {
			return Err(fail(format!("{name} already names a field or variable.")));
		}
		let members = self.group_members(fields);
		for member in &members {
			if !self.read_names.iter().any(|f| f.eq_ignore_ascii_case(member)) {
				return Err(fail(format!(
					"{member} must be a source field or an existing group."
				)));
			}
		}
		self.groups.insert(name.to_ascii_uppercase(), members);
		Ok(())
	}

	/// Define command (one arm of `exec`).
	pub(super) fn cmd_define(
		&mut self,
		line: usize,
		mask: &[bool],
		name: &str,
		kind: &Option<String>,
		scope: &DefineScope,
		expr: &Option<Expr>,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		// STANDARD works on the current data; GLOBAL / PERMANENT live in
		// the memory region and need no record.
		if *scope == DefineScope::Standard {
			self.data(line)?;
		}
		if self.groups.contains_key(&name.to_ascii_uppercase())
			|| self.data.as_ref().is_some_and(|d| d.column(name).is_some())
		{
			return Err(fail(format!("\"{name}\" already exists")));
		}
		match (scope, expr) {
			(DefineScope::Standard, Some(e)) => {
				self.defined.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
				self.defined.push((name.to_string(), kind.clone()));
				let mut e = e.clone();
				self.objects.bind(&mut e).map_err(fail)?;
				let (vals, notes) = {
					let d = self.data(line)?;
					let sel = self.selection();
					let rows = (0..d.rows()).map(|i| sel[i] && mask[i]);
					eval_rows(&e, d, rows).map_err(fail)?
				};
				self.store(name, vals).map_err(fail)?;
				for message in notes {
					self.say(format!("{name}: {message}\n"));
				}
			}
			(DefineScope::Standard, None) => {
				self.defined.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
				self.defined.push((name.to_string(), kind.clone()));
				// an empty column of the declared kind
				let n = self.rows();
				let data = empty_column(kind.as_deref(), n);
				self.data
					.as_mut()
					.expect("checked")
					.set_column(Column::new(name.to_string(), data));
			}
			(DefineScope::Global | DefineScope::Permanent, Some(e)) => {
				self.global_kinds.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
				self.global_kinds.push((name.to_string(), kind.clone()));
				self.globals.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
				self.globals.push((name.to_string(), Val::Missing));
				if *scope == DefineScope::Permanent {
					self.permanent.retain(|n| !n.eq_ignore_ascii_case(name));
					self.permanent.push(name.to_string());
				}
				self.assign_global(name, e, mask).map_err(fail)?;
			}
			(DefineScope::Global | DefineScope::Permanent, None) => {
				self.global_kinds.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
				self.global_kinds.push((name.to_string(), kind.clone()));
				self.globals.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
				self.globals.push((name.to_string(), Val::Missing));
				if *scope == DefineScope::Permanent {
					self.permanent.retain(|n| !n.eq_ignore_ascii_case(name));
					self.permanent.push(name.to_string());
					self.save_permanents().map_err(fail)?;
				}
				self.store_global(name).map_err(fail)?;
			}
		}
		Ok(())
	}

	/// Assign command (one arm of `exec`).
	pub(super) fn cmd_assign(
		&mut self,
		line: usize,
		mask: &[bool],
		name: &str,
		expr: &Expr,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		if self.groups.contains_key(&name.to_ascii_uppercase()) {
			return Err(fail(format!("{name} is a field group.")));
		}
		if self.globals.iter().any(|(n, _)| n.eq_ignore_ascii_case(name)) {
			self.assign_global(name, expr, mask).map_err(fail)?;
			return Ok(());
		}
		let mut expr = expr.clone();
		self.objects.bind(&mut expr).map_err(fail)?;
		let d = self.data(line)?;
		let sel = self.selection();
		// in SORT order when sorted, so "previous record" is the one listed before
		let order: Vec<usize> = match &self.order {
			Some(o) if o.len() == d.rows() => o.clone(),
			_ => (0..d.rows()).collect(),
		};
		let rows: Vec<usize> = order.into_iter().filter(|&i| sel[i] && mask[i]).collect();
		// LAGVALUE / GROUPROWINDEX look at the previous record ASSIGN
		// processes (CDC's PreceedingDataRow): worked out in one pass
		let with_previous = previous_row_columns(&mut expr, d, &rows).map_err(fail)?;
		let d = with_previous.as_ref().unwrap_or(d);
		let mut notes = std::collections::BTreeSet::new();
		let mut vals: Vec<Option<Val>> = vec![None; d.rows()];
		for &i in &rows {
			vals[i] = Some(eval_with_notes(&expr, d, i, &mut |s| {
				notes.insert(s.to_owned());
			})
			.map_err(&fail)?);
		}
		let copy = match &expr {
			Expr::Var(source) if d.column(name).is_none() => {
				d.column(source).and_then(|c| c.text_order.clone())
			}
			_ => None,
		};
		self.store(name, vals).map_err(fail)?;
		if copy.is_some() {
			self.set_text_order(name, copy);
		}
		let more = notes.len().saturating_sub(10);
		for message in notes.iter().take(10) {
			self.say(format!("{name}: {message}\n"));
		}
		if more > 0 {
			self.say(format!("{name}: {more} more notes like these.\n"));
		}
		Ok(())
	}

	/// If command (one arm of `exec`).
	pub(super) fn cmd_if(
		&mut self,
		line: usize,
		mask: &[bool],
		cond: &Expr,
		then: &[Located],
		otherwise: &[Located],
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		if self.uses_data_field(cond) {
			// The condition varies by record: split the current mask
			// and run each branch only on its own records.
			let d = self.data(line)?;
			let mut t_mask = vec![false; d.rows()];
			let mut f_mask = vec![false; d.rows()];
			for i in (0..d.rows()).filter(|&i| mask[i]) {
				if truthy(&eval(cond, d, i).map_err(&fail)?) {
					t_mask[i] = true;
				} else {
					f_mask[i] = true;
				}
			}
			let note = (!otherwise.is_empty())
				.then(|| missing_note(cond, d, &f_mask))
				.flatten();
			let doubt = doubts::condition_note(cond, d);
			if !doubt.is_empty() {
				self.say(doubt);
			}
			if let Some(note) = note {
				self.say(note);
			}
			for (block, m) in [(then, &t_mask), (otherwise, &f_mask)] {
				for st in block {
					per_record_command(st)?;
					self.exec(st, m)?;
				}
			}
		} else {
			// The condition has no data field, so it is the same for
			// every record: run the chosen branch once and allow any
			// command, as Epi Info does for a constant condition.
			if self.data.is_none() || mask.iter().any(|&m| m) {
				let v = self.eval_once(cond, line)?;
				let block = if truthy(&v) { then } else { otherwise };
				for st in block {
					self.exec(st, mask)?;
				}
			}
		}
		Ok(())
	}

	/// Recode command (one arm of `exec`).
	pub(super) fn cmd_recode(
		&mut self,
		line: usize,
		mask: &[bool],
		from: &str,
		to: &str,
		rules: &[(RecodeFrom, Expr)],
		ordered: bool,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let d = self.data(line)?;
		let col = d
			.column(from)
			.ok_or_else(|| fail(format!("there is no variable called \"{from}\"")))?;
		let sel = self.selection();
		let same = from.eq_ignore_ascii_case(to);
		let mut groups = ordered.then(|| vec![Vec::<String>::new(); rules.len() + 1]);
		let mut vals: Vec<Option<Val>> = vec![None; d.rows()];
		for i in 0..d.rows() {
			if !(sel[i] && mask[i]) {
				continue;
			}
			let v = value_of(&col.data, i);
			let mut out = None;
			for (index, (lhs, rhs)) in rules.iter().enumerate() {
				if !rule_matches(lhs, &v, d, i).map_err(fail)? {
					continue;
				}
				let value = eval(rhs, d, i).map_err(fail)?;
				if let Some(groups) = &mut groups {
					note_group(groups, rules, index, &value);
				}
				out = Some(value);
				break;
			}
			// Unmatched values stay as they were when recoding in place.
			vals[i] = Some(out.unwrap_or(if same { v } else { Val::Missing }));
		}
		self.store(to, vals).map_err(fail)?;
		self.set_text_order(to, groups.map(|g| rule_order(rules, g)));
		Ok(())
	}

	fn set_text_order(&mut self, name: &str, order: Option<Vec<String>>) {
		let data = self.data.as_mut().expect("store checked the dataset");
		if let Some(c) = data.columns.iter_mut().find(|c| c.name.eq_ignore_ascii_case(name))
		{
			if matches!(c.data, ColumnData::Text(_)) {
				c.text_order = order;
			}
		}
	}

	/// Hide command (one arm of `exec`).
	pub(super) fn cmd_hide(
		&mut self,
		line: usize,
		vars: &[String],
		except: &bool,
		hide: &bool,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let d = self.data(line)?;
		for v in vars {
			if d.column(v).is_none() {
				return Err(fail(format!("there is no variable called \"{v}\"")));
			}
		}
		let all: Vec<String> = d.names().iter().map(|s| s.to_string()).collect();
		let targets: Vec<String> = if *except {
			all.into_iter()
				.filter(|n| !vars.iter().any(|v| v.eq_ignore_ascii_case(n)))
				.collect()
		} else {
			vars.to_vec()
		};
		if *hide {
			for t in targets {
				if !self.hidden.iter().any(|h| h.eq_ignore_ascii_case(&t)) {
					self.hidden.push(t);
				}
			}
		} else {
			self.hidden.retain(|h| !targets.iter().any(|t| t.eq_ignore_ascii_case(h)));
		}
		self.say(format!(
			"\n  {} hidden from * lists\n",
			if self.hidden.is_empty() {
				"No variables".to_string()
			} else {
				self.hidden.join(", ")
			}
		));
		Ok(())
	}

	/// Undefine command (one arm of `exec`).
	pub(super) fn cmd_undefine(
		&mut self,
		line: usize,
		names: &[String],
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let targets = {
			let d = self
				.data
				.as_mut()
				.ok_or_else(|| fail("no data: use READ first".into()))?;
			let made: Vec<String> = d
				.names()
				.iter()
				.filter(|n| {
					!self.read_names.iter().any(|r| r.eq_ignore_ascii_case(n))
				})
				.map(|s| s.to_string())
				.collect();
			let targets: Vec<String> = if names.iter().any(|n| n == "*") {
				made.clone()
			} else {
				names.to_vec()
			};
			for t in &targets {
				if self.read_names.iter().any(|r| r.eq_ignore_ascii_case(t)) {
					return Err(fail(format!("{t} is a field of the data, not a variable made here; use HIDE {t} to keep it out of lists")));
				}
				let is_global =
					self.globals.iter().any(|(n, _)| n.eq_ignore_ascii_case(t));
				if d.column(t).is_none()
					&& !self.defined
						.iter()
						.any(|(n, _)| n.eq_ignore_ascii_case(t))
					&& !is_global
				{
					return Err(fail(format!(
						"there is no variable called \"{t}\""
					)));
				}
			}
			d.columns.retain(|c| {
				!targets.iter().any(|t| t.eq_ignore_ascii_case(&c.name))
			});
			targets
		};
		self.defined.retain(|(n, _)| !targets.iter().any(|t| t.eq_ignore_ascii_case(n)));
		let mut removed_permanent = false;
		for t in &targets {
			self.globals.retain(|(n, _)| !n.eq_ignore_ascii_case(t));
			self.global_kinds.retain(|(n, _)| !n.eq_ignore_ascii_case(t));
			if self.permanent.iter().any(|n| n.eq_ignore_ascii_case(t)) {
				removed_permanent = true;
			}
			self.permanent.retain(|n| !n.eq_ignore_ascii_case(t));
		}
		if removed_permanent {
			self.save_permanents().map_err(fail)?;
		}
		self.say(format!(
			"\n  UNDEFINE: {}\n",
			if targets.is_empty() {
				"nothing to remove".to_string()
			} else {
				targets.join(", ")
			}
		));
		Ok(())
	}

	/// Write values into variable `name` (creating it if needed). `None`
	/// entries keep the current value.
	pub(super) fn store(&mut self, name: &str, vals: Vec<Option<Val>>) -> Result<(), String> {
		let d = self.data.as_mut().expect("checked by caller");
		let existing = d.column(name).cloned();
		let declared = self
			.defined
			.iter()
			.find(|(n, _)| n.eq_ignore_ascii_case(name))
			.and_then(|(_, k)| k.clone());
		let n = d.rows();
		let current =
			|i: usize| existing.as_ref().map_or(Val::Missing, |c| value_of(&c.data, i));
		let merged: Vec<Val> = vals
			.into_iter()
			.enumerate()
			.map(|(i, v)| v.unwrap_or_else(|| current(i)))
			.collect();
		// The column's kind: as declared, else as it was, else from the values.
		let kind = match (&existing, declared.as_deref()) {
			(_, Some(k)) if kind_from_define(k).is_some() => {
				kind_from_define(k).unwrap()
			}
			(Some(c), _)
				if !matches!(c.data, ColumnData::Text(_))
					|| merged.iter().all(|v| {
						matches!(v, Val::Missing | Val::Text(_))
					}) =>
			{
				c.data.kind()
			}
			_ => merged
				.iter()
				.find(|v| !matches!(v, Val::Missing))
				.map_or(epi_data::Kind::Text, val_kind),
		};
		let data = build(kind, &merged).map_err(|e| format!("\"{name}\": {e}"))?;
		let (labels, prompt, text_order) =
			existing.map(|c| (c.labels, c.prompt, c.text_order)).unwrap_or_default();
		let text_order = text_order.filter(|_| matches!(data, ColumnData::Text(_)));
		d.set_column(Column {
			name: name.to_string(),
			data,
			labels,
			text_order,
			prompt,
			dates: None,
			repeats: None,
			letters_guessed: false,
		});
		debug_assert_eq!(d.column(name).unwrap().data.len(), n);
		Ok(())
	}

	/// ASSIGN to a GLOBAL / PERMANENT variable: one value for the run, taken
	/// from the first selected record and written into every row.
	pub(super) fn assign_global(
		&mut self,
		name: &str,
		expr: &Expr,
		mask: &[bool],
	) -> Result<(), String> {
		let mut expr = expr.clone();
		self.objects.bind(&mut expr)?;
		let (v, notes) = match self.data.as_ref() {
			Some(d) => {
				let sel = self.selection();
				let Some(i) = (0..d.rows()).find(|&i| sel[i] && mask[i]) else {
					return Ok(());
				};
				let mut notes = std::collections::BTreeSet::new();
				let v = eval_with_notes(&expr, d, i, &mut |s| {
					notes.insert(s.to_owned());
				})?;
				(v, notes)
			}
			None => {
				// No record to evaluate against: constants (and functions of
				// them) have a value; a field reference still needs READ.
				let d = Dataset { columns: Vec::new() };
				let mut notes = std::collections::BTreeSet::new();
				let v = eval_with_notes(&expr, &d, 0, &mut |s| {
					notes.insert(s.to_owned());
				})
				.map_err(|e| {
					if e.starts_with("there is no variable called") {
						"no data: use READ first".to_string()
					} else {
						e
					}
				})?;
				(v, notes)
			}
		};
		self.globals.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
		self.globals.push((name.to_string(), v));
		self.store_global(name)?;
		for message in notes {
			self.say(format!("{name}: {message}\n"));
		}
		if self.is_permanent(name) {
			self.save_permanents()?;
		}
		Ok(())
	}

	pub(super) fn is_permanent(&self, name: &str) -> bool {
		self.permanent.iter().any(|n| n.eq_ignore_ascii_case(name))
	}

	pub(super) fn global_kind(&self, name: &str) -> Option<String> {
		self.global_kinds
			.iter()
			.find(|(n, _)| n.eq_ignore_ascii_case(name))
			.and_then(|(_, k)| k.clone())
	}

	/// Put a global's single value into the current data as a constant column.
	pub(super) fn store_global(&mut self, name: &str) -> Result<(), String> {
		let v = self
			.globals
			.iter()
			.find(|(n, _)| n.eq_ignore_ascii_case(name))
			.map(|(_, v)| v.clone())
			.unwrap_or(Val::Missing);
		let kind = self
			.global_kind(name)
			.and_then(|k| kind_from_define(&k))
			.unwrap_or_else(|| val_kind(&v));
		let Some(d) = self.data.as_mut() else {
			return Ok(());
		};
		let n = d.rows();
		let data = build(kind, &vec![v; n]).map_err(|e| format!("\"{name}\": {e}"))?;
		d.set_column(Column::new(name, data));
		Ok(())
	}

	/// Write the PERMANENT variables to their file (atomically).
	pub(super) fn save_permanents(&self) -> Result<(), String> {
		let map: std::collections::BTreeMap<String, (Option<String>, Val)> = self
			.permanent
			.iter()
			.filter_map(|p| {
				let value = self
					.globals
					.iter()
					.find(|(n, _)| n.eq_ignore_ascii_case(p))?
					.1
					.clone();
				let kind = self
					.global_kinds
					.iter()
					.find(|(n, _)| n.eq_ignore_ascii_case(p))
					.and_then(|(_, k)| k.clone());
				Some((p.clone(), (kind, value)))
			})
			.collect();
		save_permanent_file(&map)
	}
}

pub(super) fn empty_column(kind: Option<&str>, n: usize) -> ColumnData {
	match kind.and_then(kind_from_define) {
		Some(epi_data::Kind::Number) => ColumnData::Number(vec![None; n]),
		Some(epi_data::Kind::YesNo) => ColumnData::YesNo(vec![None; n]),
		Some(epi_data::Kind::Date) => ColumnData::Date(vec![None; n]),
		Some(epi_data::Kind::DateTime) => ColumnData::DateTime(vec![None; n]),
		_ => ColumnData::Text(vec![None; n]),
	}
}

/// DEFINE types (Epi Info names).
pub(super) fn kind_from_define(k: &str) -> Option<epi_data::Kind> {
	use epi_data::Kind;
	match k.to_ascii_uppercase().as_str() {
		"NUMERIC" | "NUMBER" => Some(Kind::Number),
		"TEXTINPUT" | "TEXT" | "STRING" => Some(Kind::Text),
		"YN" | "BOOLEAN" | "YESNO" => Some(Kind::YesNo),
		"DATEFORMAT" | "DATE" => Some(Kind::Date),
		"DATETIMEFORMAT" | "DATETIME" | "TIMEFORMAT" => Some(Kind::DateTime),
		_ => None,
	}
}

/// A data column's kind as DISPLAY DBVARIABLES prints it.
pub(super) fn column_kind(data: &ColumnData) -> &'static str {
	match data {
		ColumnData::Number(_) => "Number",
		ColumnData::Text(_) => "Text",
		ColumnData::YesNo(_) => "Yes/No",
		ColumnData::Date(_) => "Date",
		ColumnData::DateTime(_) => "Date-time",
	}
}

/// A [`epi_data::Kind`] as DISPLAY DBVARIABLES prints it.
pub(super) fn kind_label(kind: epi_data::Kind) -> &'static str {
	match kind {
		epi_data::Kind::Number => "Number",
		epi_data::Kind::Text => "Text",
		epi_data::Kind::YesNo => "Yes/No",
		epi_data::Kind::Date => "Date",
		epi_data::Kind::DateTime => "Date-time",
	}
}

/// CDC's GetTableTypeName: the first four characters decide the table's type.
pub(super) fn table_type(name: &str) -> &'static str {
	match name.get(..4).map(|p| p.to_ascii_lowercase()).as_deref() {
		Some("view") => "View",
		Some("code") => "Code",
		Some("meta") => "Meta",
		_ => "Data",
	}
}

pub(super) fn val_kind(v: &Val) -> epi_data::Kind {
	use epi_data::Kind;
	match v {
		Val::Num(_) => Kind::Number,
		Val::Bool(_) => Kind::YesNo,
		Val::Date(_) => Kind::Date,
		Val::DateTime(_) => Kind::DateTime,
		Val::Text(_) | Val::Missing => Kind::Text,
	}
}

/// A column of this kind from calculated values; an error names a value that
/// does not fit.
pub(super) fn build(kind: epi_data::Kind, vals: &[Val]) -> Result<ColumnData, String> {
	use epi_data::Kind;
	let bad = |v: &Val| format!("cannot store {} in a {kind:?} variable", show(v));
	Ok(match kind {
		Kind::Number => ColumnData::Number(
			vals.iter()
				.map(|v| match v {
					Val::Missing => Ok(None),
					Val::Num(x) => Ok(Some(*x)),
					Val::Bool(b) => Ok(Some(if *b { 1.0 } else { 0.0 })),
					other => Err(bad(other)),
				})
				.collect::<Result<_, _>>()?,
		),
		Kind::YesNo => ColumnData::YesNo(
			vals.iter()
				.map(|v| match v {
					Val::Missing => Ok(None),
					Val::Bool(b) => Ok(Some(*b)),
					Val::Num(x) => Ok(Some(*x != 0.0)),
					other => Err(bad(other)),
				})
				.collect::<Result<_, _>>()?,
		),
		Kind::Date => ColumnData::Date(
			vals.iter()
				.map(|v| match v {
					Val::Missing => Ok(None),
					Val::Date(d) => Ok(Some(*d)),
					Val::DateTime(t) => Ok(Some(t.date())),
					other => Err(bad(other)),
				})
				.collect::<Result<_, _>>()?,
		),
		Kind::DateTime => ColumnData::DateTime(
			vals.iter()
				.map(|v| match v {
					Val::Missing => Ok(None),
					Val::DateTime(t) => Ok(Some(*t)),
					Val::Date(d) => Ok(DateTime::new(*d, 0, 0, 0)),
					other => Err(bad(other)),
				})
				.collect::<Result<_, _>>()?,
		),
		Kind::Text => ColumnData::Text(
			vals.iter()
				.map(|v| match v {
					Val::Missing => None,
					other => Some(show(other)),
				})
				.collect(),
		),
	})
}

fn rule_matches(lhs: &RecodeFrom, v: &Val, d: &Dataset, i: usize) -> Result<bool, String> {
	Ok(match lhs {
		RecodeFrom::Else => !matches!(v, Val::Missing),
		RecodeFrom::Value(e) => equal(v, &eval(e, d, i)?).unwrap_or(false),
		RecodeFrom::Range(lo, hi) => {
			let ge = match lo {
				Some(e) => compare(v, &eval(e, d, i)?).is_some_and(|o| o.is_ge()),
				None => !matches!(v, Val::Missing),
			};
			let le = match hi {
				Some(e) => compare(v, &eval(e, d, i)?).is_some_and(|o| o.is_le()),
				None => !matches!(v, Val::Missing),
			};
			ge && le
		}
	})
}

/// The place of a rule's new value in the order: as written, ELSE last.
fn rule_place(rules: &[(RecodeFrom, Expr)], index: usize) -> usize {
	if matches!(rules[index].0, RecodeFrom::Else) {
		rules.len()
	} else {
		index
	}
}

/// Remember a text value that rule `index` made.
fn note_group(groups: &mut [Vec<String>], rules: &[(RecodeFrom, Expr)], index: usize, value: &Val) {
	let Val::Text(name) = value else { return };
	let group = &mut groups[rule_place(rules, index)];
	if !group.contains(name) {
		group.push(name.clone());
	}
}

// A literal keeps its place even if no record matched it on this run.
fn rule_order(rules: &[(RecodeFrom, Expr)], mut groups: Vec<Vec<String>>) -> Vec<String> {
	for (i, (_, rhs)) in rules.iter().enumerate() {
		if let Expr::Str(name) = rhs {
			groups[rule_place(rules, i)].push(name.clone());
		}
	}
	let mut seen = std::collections::HashSet::new();
	groups.into_iter().flatten().filter(|name| seen.insert(name.clone())).collect()
}
