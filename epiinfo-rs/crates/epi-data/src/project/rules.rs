//! A form's rules and check code, and its related records.

use super::*;

impl Project {
	/// PostgreSQL refuses even CREATE TABLE IF NOT EXISTS to a login that may
	/// only enter records, so ask first.
	pub(super) fn ensure_rules(&self) -> Result<(), DataError> {
		if self.db.has_table("metaRules")? {
			return Ok(());
		}
		self.db.batch(RULES)
	}

	/// Store one rule, replacing the field's rule of that kind.
	pub(super) fn put_rule(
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
		if !self.db.has_table("metaRules")? {
			return Ok(Vec::new());
		}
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

	/// Save hand-written Check Code and regenerate the Rules below their mark.
	pub fn write_foreign_check_code(
		&self,
		form: &Form,
		foreign: &str,
	) -> Result<(), DataError> {
		self.write_check_code(form, foreign)
	}

	/// Save the form's check code: `foreign` (Epi Info's own code) first, then
	/// the code for our rules, always under the mark, so that it is never taken
	/// for Epi Info's own and never run twice.
	pub(super) fn write_check_code(&self, form: &Form, foreign: &str) -> Result<(), DataError> {
		let ours = self.generated_check_code(form)?;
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

	/// Epi Info check code for the rules: defaults before a new record; after each
	/// field others depend on, show/hide and calculate them; checks after their own
	/// field.
	pub(super) fn generated_check_code(&self, form: &Form) -> Result<String, DataError> {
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
	pub(super) fn related_view(
		&self,
		form: &Form,
		def: &FieldDef,
	) -> Result<Option<i64>, DataError> {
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
