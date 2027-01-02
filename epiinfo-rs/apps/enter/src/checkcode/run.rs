//! Running a program against a record.

use super::*;

/// What running a block changed, for Enter to show.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Effects {
	/// Field name → enabled (true) or disabled (false), as last set.
	pub enabled: Vec<(String, bool)>,
	pub hidden: Vec<(String, bool)>,
	pub highlighted: Vec<(String, bool)>,
	pub required: Vec<(String, bool)>,
	/// Field or page to go to.
	pub goto: Option<String>,
	/// Messages to show (title, text).
	pub dialogs: Vec<(String, String)>,
	/// NEWRECORD, SAVE-RECORD, GOTOFORM: for Enter to do after the block.
	pub launches: Vec<epi_analysis::desktop::Launch>,
	pub beep: bool,
	pub auto_search: Option<Vec<String>>,
	pub new_record: bool,
	pub save_record: bool,
	pub goto_form: Option<String>,
	/// A calculated missing value can carry a reference-range explanation.
	pub notes: Vec<String>,
	/// Statements that could not run (why).
	pub problems: Vec<String>,
	/// A DIALOG question: Enter asks, then calls [`resume`] with the answer.
	pub pending: Option<Pending>,
	/// QUIT: close the form as closing the window does (saving first).
	pub quit: bool,
}

/// ISUNIQUE's question: is no other saved record holding these (field, value)s?
pub type UniqueCheck<'a> = dyn Fn(&[(usize, String)]) -> Result<bool, String> + 'a;

/// The record being entered, as the runner sees it.
pub struct Record<'a> {
	pub form: &'a epi_data::project::Form,
	pub buf: &'a mut Vec<String>,
	/// DEFINE'd variables and their values (text).
	pub vars: &'a mut Vec<(String, String)>,
	/// Records saved in the form, for RECORDCOUNT (CDC asks Enter the same).
	pub record_count: usize,
	/// ISUNIQUE: whether no other saved record has these (field, value)s.
	pub is_unique: Option<&'a UniqueCheck<'a>>,
}

impl Record<'_> {
	fn field(&self, name: &str) -> Option<usize> {
		self.form.fields.iter().position(|f| f.def.name.eq_ignore_ascii_case(name))
	}

	/// Direct members of a group, as listed in the project.
	fn group_members(&self, name: &str) -> &[String] {
		self.field(name)
			.map(|i| &self.form.fields[i].def)
			.filter(|def| def.kind == epi_data::project::FieldType::Group)
			.map_or(&[], |def| def.choices.as_slice())
	}

	/// The names with each group's members added: a command on a group
	/// reaches the questions in it.
	fn group_targets(&self, names: &[String]) -> Vec<String> {
		names.iter()
			.flat_map(|name| std::iter::once(name).chain(self.group_members(name)))
			.cloned()
			.collect()
	}

	/// CLEAR: empty the named questions, and those in the named groups.
	fn clear(&mut self, names: &[String]) {
		for name in names {
			if let Some(i) = self.field(name) {
				self.buf[i].clear();
			}
			let members = self
				.group_members(name)
				.iter()
				.filter_map(|member| self.field(member))
				.filter(|&i| self.form.fields[i].def.kind.has_data())
				.collect::<Vec<_>>();
			for i in members {
				self.buf[i].clear();
			}
		}
	}

	/// Replace each ISUNIQUE(field, ...) with Yes or No for the values on
	/// screen (CDC's GuiMediator.IsUnique searches the form's records).
	fn resolve_unique(&self, e: &Expr) -> Result<Expr, String> {
		Ok(match e {
			Expr::Call(f, args) if f.eq_ignore_ascii_case("ISUNIQUE") => {
				let mut keys = Vec::new();
				for a in args {
					let Expr::Var(name) = a else {
						return Err("ISUNIQUE takes field names".into());
					};
					let k = self.field(name).ok_or_else(|| {
						format!("ISUNIQUE: no field called {name} on this form")
					})?;
					keys.push((k, self.buf[k].clone()));
				}
				let check = self
					.is_unique
					.ok_or("ISUNIQUE needs the form's saved records")?;
				if check(&keys)? {
					Expr::Yes
				} else {
					Expr::No
				}
			}
			Expr::Call(f, args) => Expr::Call(
				f.clone(),
				args.iter()
					.map(|a| self.resolve_unique(a))
					.collect::<Result<_, _>>()?,
			),
			Expr::Neg(x) => Expr::Neg(Box::new(self.resolve_unique(x)?)),
			Expr::Not(x) => Expr::Not(Box::new(self.resolve_unique(x)?)),
			Expr::Bin(op, a, b) => Expr::Bin(
				*op,
				Box::new(self.resolve_unique(a)?),
				Box::new(self.resolve_unique(b)?),
			),
			other => other.clone(),
		})
	}

	pub(super) fn dataset(&self) -> Dataset {
		let mut d = crate::model::record_dataset(self.form, self.buf);
		for (n, v) in self.vars.iter() {
			let col = match v.parse::<f64>() {
				Ok(x) => ColumnData::Number(vec![Some(x)]),
				Err(_) if v.is_empty() => ColumnData::Text(vec![None]),
				Err(_) => ColumnData::Text(vec![Some(v.clone())]),
			};
			d.columns.push(Column::new(n.clone(), col));
		}
		if d.column("RECORDCOUNT").is_none() {
			d.columns.push(Column::new(
				"RECORDCOUNT",
				ColumnData::Number(vec![Some(self.record_count as f64)]),
			));
		}
		d
	}
}

/// Run the block for `scope` and `when`, if the form has one.
pub fn run(p: &Program, scope: &Scope, when: When, rec: &mut Record) -> Effects {
	let mut fx = Effects::default();
	if let Some(b) = p.block(scope, when) {
		if let Some(rest) = exec(p, &b.body, rec, &mut fx, 0) {
			if let Some(pending) = &mut fx.pending {
				pending.rest = rest;
			}
		}
	}
	fx
}

/// Put a DIALOG answer in its field or variable (None = Cancel: left as it
/// was) and run the statements after the question.
pub fn resume(p: &Program, pending: Pending, answer: Option<String>, rec: &mut Record) -> Effects {
	if let Some(a) = answer {
		match rec.field(&pending.ask.var) {
			Some(i) => rec.buf[i] = a,
			None => set_cc_var(rec, &pending.ask.var, a),
		}
	}
	let mut fx = Effects::default();
	if let Some(rest) = exec(p, &pending.rest, rec, &mut fx, 0) {
		if let Some(next) = &mut fx.pending {
			next.rest = rest;
		}
	}
	fx
}

pub(super) fn set_cc_var(rec: &mut Record, name: &str, value: String) {
	if let Some(slot) = rec.vars.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
		slot.1 = value;
	} else {
		rec.vars.push((name.to_string(), value));
	}
}

pub(super) fn define_scope_of(p: &Program, name: &str) -> Option<DefineScope> {
	p.defines.iter().find(|d| d.name.eq_ignore_ascii_case(name)).map(|d| d.scope)
}

pub(super) fn define_kind_of(p: &Program, name: &str) -> Option<String> {
	p.defines.iter().find(|d| d.name.eq_ignore_ascii_case(name)).and_then(|d| d.kind.clone())
}

/// Put one PERMANENT value into the shared file (the other permanents stay).
pub(super) fn save_permanent_value(p: &Program, name: &str, value: &Val) -> Result<(), String> {
	let mut map = epi_analysis::program::load_permanents();
	map.retain(|n, _| !n.eq_ignore_ascii_case(name));
	map.insert(name.to_string(), (define_kind_of(p, name), value.clone()));
	epi_analysis::program::save_permanent_file(&map)
}

/// Declare a missing PERMANENT variable, unless it is already on disk.
pub(super) fn ensure_permanent_value(name: &str, kind: Option<&str>) -> Result<(), String> {
	let mut map = epi_analysis::program::load_permanents();
	if map.keys().any(|n| n.eq_ignore_ascii_case(name)) {
		return Ok(());
	}
	map.insert(name.to_string(), (kind.map(str::to_string), Val::Missing));
	epi_analysis::program::save_permanent_file(&map)
}

pub(super) fn set(list: &mut Vec<(String, bool)>, names: &[String], on: bool) {
	for n in names {
		list.retain(|(x, _)| !x.eq_ignore_ascii_case(n));
		list.push((n.clone(), on));
	}
}

/// ASSIGN while running: a field, or a defined variable (saving permanent ones).
pub(super) fn run_assign(
	p: &Program,
	rec: &mut Record,
	fx: &mut Effects,
	field: &str,
	expr: &Expr,
) {
	let d = rec.dataset();
	let mut expr = match rec.resolve_unique(expr) {
		Ok(e) => e,
		Err(e) => {
			fx.problems.push(format!("ASSIGN {field}: {e}"));
			return;
		}
	};
	match p.objects.bind(&mut expr).and_then(|()| {
		epi_analysis::program::eval_with_notes(&expr, &d, 0, &mut |s| {
			fx.notes.push(format!("{field}: {s}"))
		})
	}) {
		Ok(v) => {
			if let Some(i) = rec.field(field) {
				let kind = rec.form.fields[i].def.kind;
				rec.buf[i] = crate::model::val_text(kind, &v);
			} else if rec.vars.iter().any(|(n, _)| n.eq_ignore_ascii_case(field)) {
				if let Some(slot) =
					rec.vars.iter_mut()
						.find(|(n, _)| n.eq_ignore_ascii_case(field))
				{
					slot.1 = crate::model::val_text(
						epi_data::project::FieldType::Text,
						&v,
					);
				}
				if define_scope_of(p, field) == Some(DefineScope::Permanent) {
					if let Err(e) = save_permanent_value(p, field, &v) {
						fx.problems.push(format!("ASSIGN {field}: {e}"));
					}
				}
			} else {
				fx.problems.push(format!(
					"ASSIGN {field}: no such field on this form"
				));
			}
		}
		Err(e) => fx.problems.push(format!("ASSIGN {field}: {e}")),
	}
}

/// DEFINE while running: set the variable, saving permanent ones.
pub(super) fn run_define(p: &Program, rec: &mut Record, fx: &mut Effects, d: &Define) {
	match &d.expr {
		Some(e) => {
			let mut expr = match rec.resolve_unique(e) {
				Ok(e) => e,
				Err(e) => {
					fx.problems.push(format!("DEFINE {}: {e}", d.name));
					return;
				}
			};
			match p.objects.bind(&mut expr).and_then(|()| {
				epi_analysis::program::eval_with_notes(
					&expr,
					&rec.dataset(),
					0,
					&mut |s| fx.notes.push(format!("{}: {s}", d.name)),
				)
			}) {
				Ok(v) => {
					set_cc_var(
						rec,
						&d.name,
						crate::model::val_text(
							epi_data::project::FieldType::Text,
							&v,
						),
					);
					if d.scope == DefineScope::Permanent {
						if let Err(e) = save_permanent_value(p, &d.name, &v)
						{
							fx.problems.push(format!(
								"DEFINE {}: {e}",
								d.name
							));
						}
					}
				}
				Err(e) => fx.problems.push(format!("DEFINE {}: {e}", d.name)),
			}
		}
		None => match d.scope {
			DefineScope::Standard => set_cc_var(rec, &d.name, String::new()),
			DefineScope::Global => {
				if !rec.vars.iter().any(|(n, _)| n.eq_ignore_ascii_case(&d.name)) {
					rec.vars.push((d.name.clone(), String::new()));
				}
			}
			DefineScope::Permanent => {
				set_cc_var(rec, &d.name, String::new());
				if let Err(e) = ensure_permanent_value(&d.name, d.kind.as_deref()) {
					fx.problems.push(format!("DEFINE {}: {e}", d.name));
				}
			}
		},
	}
}

/// How deep check code may go: an IF inside another counts 1, a CALL 8, as a
/// Sub that calls itself must stop sooner.
const MAX_DEPTH: usize = 256;
const CALL_DEPTH: usize = 8;

/// Run statements. A DIALOG question stops here: the result is what is left
/// to run after the answer (this body's remaining statements after those of
/// the IF or Sub it is inside).
pub(super) fn exec(
	p: &Program,
	body: &[Stmt],
	rec: &mut Record,
	fx: &mut Effects,
	depth: usize,
) -> Option<Vec<Stmt>> {
	if depth > MAX_DEPTH {
		let problem = "check code goes too deep: more than 256 IFs inside each other, or a Sub that calls itself. The innermost part did not run.";
		if !fx.problems.iter().any(|p| p == problem) {
			fx.problems.push(problem.into());
		}
		return None;
	}
	for (k, s) in body.iter().enumerate() {
		if fx.quit {
			return None;
		}
		let after = || body[k + 1..].to_vec();
		match s {
			Stmt::If { cond, then, otherwise } => {
				let d = rec.dataset();
				let yes = match rec
					.resolve_unique(cond)
					.and_then(|c| eval(&c, &d, 0))
				{
					Ok(Val::Bool(b)) => b,
					Ok(Val::Num(x)) => x != 0.0,
					Ok(_) => false,
					Err(e) => {
						fx.problems.push(e);
						false
					}
				};
				if let Some(mut rest) = exec(
					p,
					if yes { then } else { otherwise },
					rec,
					fx,
					depth + 1,
				) {
					rest.extend(after());
					return Some(rest);
				}
			}
			Stmt::Assign { field, expr } => run_assign(p, rec, fx, field, expr),
			Stmt::Define(d) => run_define(p, rec, fx, d),
			Stmt::Clear(ns) => rec.clear(ns),
			Stmt::Enable(ns, on) => set(&mut fx.enabled, &rec.group_targets(ns), *on),
			Stmt::Hide(ns, on) => set(&mut fx.hidden, &rec.group_targets(ns), *on),
			Stmt::Highlight(ns, on) => set(&mut fx.highlighted, ns, *on),
			Stmt::SetRequired(ns, on) => set(&mut fx.required, ns, *on),
			Stmt::Goto(t) => fx.goto = Some(t.clone()),
			Stmt::Dialog { text, title } => {
				fx.dialogs.push((title.clone(), text.clone()))
			}
			Stmt::Call(name) => {
				match p.block(&Scope::Sub(name.clone()), When::Before) {
					Some(b) => {
						if let Some(mut rest) = exec(
							p,
							&b.body,
							rec,
							fx,
							depth + CALL_DEPTH,
						) {
							rest.extend(after());
							return Some(rest);
						}
					}
					None => fx
						.problems
						.push(format!("CALL {name}: no Sub {name}")),
				}
			}
			Stmt::Ask(ask) => {
				fx.pending = Some(Pending { ask: ask.clone(), rest: Vec::new() });
				return Some(after());
			}
			Stmt::Quit => {
				fx.quit = true;
				return None;
			}
			Stmt::Execute(launch) => fx.launches.push(launch.clone()),
			Stmt::Beep => fx.beep = true,
			Stmt::AutoSearch(fields) => fx.auto_search = Some(fields.clone()),
			Stmt::NewRecord => fx.new_record = true,
			Stmt::SaveRecord => fx.save_record = true,
			Stmt::GotoForm(f) => fx.goto_form = Some(f.clone()),
			Stmt::Skipped(_) => {}
		}
	}
	None
}
