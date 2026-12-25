//! Deleting records with those of their related forms.

use super::*;

impl Project {
	/// Remove a record for good (all its pages). Cannot be undone.
	pub fn purge_record(&mut self, form: &Form, global_id: &str) -> Result<(), DataError> {
		self.check_record_removal()?;
		let tx = self.db.begin()?;
		for p in &form.pages {
			self.db.exec(
				&format!(
					"DELETE FROM {} WHERE GlobalRecordId = ?1",
					q(&form.page_table(p.page_id))
				),
				&vals![global_id],
			)?;
		}
		for g in form.fields.iter().filter(|f| f.def.kind == FieldType::Grid) {
			if let Some(t) = self.db.table(&grid_table(form, g.page_id, &g.def.name))? {
				self.db.exec(
					&format!("DELETE FROM {} WHERE FKEY = ?1", q(&t)),
					&vals![global_id],
				)?;
			}
		}
		let n = self.db.exec(
			&format!("DELETE FROM {} WHERE GlobalRecordId = ?1", q(&form.name)),
			&vals![global_id],
		)?;
		if n == 0 {
			return Err(DataError::Format(format!(
				"no record {global_id} in {}",
				form.name
			)));
		}
		tx.commit()?;
		Ok(())
	}

	/// Remove every record marked deleted, for good. Returns how many.
	pub fn purge_deleted(&mut self, form: &Form) -> Result<usize, DataError> {
		self.check_record_removal()?;
		let gone: Vec<String> = self
			.records(form)?
			.into_iter()
			.filter(|r| r.deleted)
			.map(|r| r.global_id)
			.collect();
		for g in &gone {
			self.purge_record(form, g)?;
		}
		Ok(gone.len())
	}

	/// Plan a permanent, cascading delete of `form`'s records with these
	/// `UniqueKey`s: the records themselves, their related child records
	/// (through related-form buttons) and grid rows. Nothing is changed.
	pub fn cascade_plan(&self, form: &Form, keys: &[i64]) -> Result<CascadePlan, DataError> {
		let mut plan = CascadePlan::default();
		if keys.is_empty() {
			return Ok(plan);
		}
		let key_params: Vec<Val> = keys.iter().map(|k| Val::Int(*k)).collect();
		let mut top_ids = self.ids_by_column(&form.name, "UniqueKey", &key_params)?;
		let mut seen = std::collections::HashSet::new();
		top_ids.retain(|id| seen.insert(id.clone()));
		plan.records = top_ids.len();
		if top_ids.is_empty() {
			return Ok(plan);
		}
		let mut visited = std::collections::HashSet::new();
		self.cascade_collect(form, &top_ids, &mut plan, &mut visited)?;
		Ok(plan)
	}

	/// Delete every row a [`CascadePlan`] found, in one transaction.
	pub fn cascade_execute(&mut self, plan: &CascadePlan) -> Result<(), DataError> {
		self.check_record_removal()?;
		let tx = self.db.begin()?;
		for set in &plan.sets {
			self.delete_set(set)?;
		}
		tx.commit()
	}

	/// Every row a [`CascadePlan`] will remove, for the PostgreSQL backup
	/// CSVs (SQLite backs up the whole file instead).
	pub fn cascade_backup_rows(
		&self,
		plan: &CascadePlan,
	) -> Result<Vec<DeletedRows>, DataError> {
		let mut out = Vec::new();
		for set in &plan.sets {
			let columns = self.db.columns(&set.table)?;
			let rows = self.select_set(set)?;
			out.push(DeletedRows { table: set.table.clone(), columns, rows });
		}
		Ok(out)
	}

	/// Mark records deleted (`RECSTATUS = 0`) or restored (`RECSTATUS = 1`)
	/// by `UniqueKey`, as Analysis DELETE / UNDELETE do. Returns how many
	/// rows changed.
	pub fn set_deleted_keys(
		&mut self,
		form: &Form,
		keys: &[i64],
		deleted: bool,
	) -> Result<usize, DataError> {
		self.check_record_removal()?;
		if keys.is_empty() {
			return Ok(0);
		}
		let Some(actual) = self.db.table(&form.name)? else { return Ok(0) };
		let tx = self.db.begin()?;
		let mut n = 0usize;
		for chunk in keys.chunks(500) {
			let marks: Vec<String> =
				(2..=chunk.len() + 1).map(|k| format!("?{k}")).collect();
			let mut params: Vec<Val> = vec![Val::Int(if deleted { 0 } else { 1 })];
			params.extend(chunk.iter().map(|k| Val::Int(*k)));
			n += self.db.exec(
				&format!(
					"UPDATE {} SET RECSTATUS = ?1 WHERE UniqueKey IN ({})",
					q(&actual),
					marks.join(", ")
				),
				&params,
			)? as usize;
		}
		tx.commit()?;
		Ok(n)
	}

	/// Which of `keys` are marked deleted (`RECSTATUS = 0`).
	pub fn marked_deleted_keys(
		&self,
		form: &Form,
		keys: &[i64],
	) -> Result<Vec<i64>, DataError> {
		if keys.is_empty() {
			return Ok(Vec::new());
		}
		let Some(actual) = self.db.table(&form.name)? else { return Ok(Vec::new()) };
		let mut out = Vec::new();
		for chunk in keys.chunks(500) {
			let marks: Vec<String> =
				(1..=chunk.len()).map(|k| format!("?{k}")).collect();
			let params: Vec<Val> = chunk.iter().map(|k| Val::Int(*k)).collect();
			let sql = format!(
				"SELECT UniqueKey FROM {} WHERE RECSTATUS = 0 AND UniqueKey IN ({})",
				q(&actual),
				marks.join(", ")
			);
			for r in self.db.rows(&sql, &params)? {
				if let Some(k) = r[0].int() {
					out.push(k);
				}
			}
		}
		Ok(out)
	}

	/// `GlobalRecordId`s where `key_col` matches the given parameters, in
	/// key order; `None` when the table does not exist yet. Epi Info's own
	/// columns stay unquoted here: PostgreSQL keeps them in small letters.
	pub(super) fn ids_by_column(
		&self,
		table: &str,
		key_col: &str,
		params: &[Val],
	) -> Result<Vec<String>, DataError> {
		if params.is_empty() {
			return Ok(Vec::new());
		}
		let Some(actual) = self.db.table(table)? else { return Ok(Vec::new()) };
		let mut out = Vec::new();
		for chunk in params.chunks(500) {
			let marks: Vec<String> =
				(1..=chunk.len()).map(|k| format!("?{k}")).collect();
			let sql = format!(
				"SELECT GlobalRecordId FROM {} WHERE {} IN ({}) ORDER BY {}",
				q(&actual),
				key_col,
				marks.join(", "),
				key_col
			);
			out.extend(self
				.db
				.rows(&sql, chunk)?
				.into_iter()
				.filter_map(|r| r[0].text()));
		}
		Ok(out)
	}

	/// How many rows of `table` have `key_col` among the parameters.
	pub(super) fn count_matching(
		&self,
		table: &str,
		key_col: &str,
		params: &[Val],
	) -> Result<usize, DataError> {
		if params.is_empty() {
			return Ok(0);
		}
		let mut total = 0usize;
		for chunk in params.chunks(500) {
			let marks: Vec<String> =
				(1..=chunk.len()).map(|k| format!("?{k}")).collect();
			let sql = format!(
				"SELECT COUNT(*) FROM {} WHERE {} IN ({})",
				q(table),
				key_col,
				marks.join(", ")
			);
			total += self.db.value(&sql, chunk)?.int().unwrap_or(0) as usize;
		}
		Ok(total)
	}

	/// Add to the plan everything that goes with these records: their grid rows, the
	/// records of related forms, children first as Epi Info does, then their own
	/// rows. `visited` holds the (form, record) pairs done, so forms that link in a
	/// circle end, and a form linked from two others is followed from both.
	pub(super) fn cascade_collect(
		&self,
		form: &Form,
		parent_ids: &[String],
		plan: &mut CascadePlan,
		visited: &mut std::collections::HashSet<(String, String)>,
	) -> Result<(), DataError> {
		let name = form.name.to_ascii_lowercase();
		let parent_ids: Vec<String> = parent_ids
			.iter()
			.filter(|id| visited.insert((name.clone(), id.to_string())))
			.cloned()
			.collect();
		if parent_ids.is_empty() {
			return Ok(());
		}
		let text: Vec<Val> = parent_ids.iter().map(|s| Val::Text(s.clone())).collect();

		for g in form.fields.iter().filter(|f| f.def.kind == FieldType::Grid) {
			let table = grid_table(form, g.page_id, &g.def.name);
			if let Some(actual) = self.db.table(&table)? {
				plan.related += self.count_matching(&actual, "FKEY", &text)?;
				self.push_delete(
					plan,
					&actual,
					DeleteKey::FKey,
					parent_ids.to_vec(),
				);
			}
		}

		for f in form.fields.iter().filter(|f| f.def.kind == FieldType::Related) {
			let Some(child_name) =
				f.def.related.as_deref().filter(|n| !n.trim().is_empty())
			else {
				continue;
			};
			let Ok(child) = self.form(child_name) else { continue };
			let mut child_ids = self.ids_by_column(&child.name, "FKEY", &text)?;
			let mut seen = std::collections::HashSet::new();
			child_ids.retain(|id| seen.insert(id.clone()));
			if child_ids.is_empty() {
				continue;
			}
			plan.related += child_ids.len();
			self.cascade_collect(&child, &child_ids, plan, visited)?;
		}

		for page in &form.pages {
			let table = form.page_table(page.page_id);
			if let Some(actual) = self.db.table(&table)? {
				self.push_delete(
					plan,
					&actual,
					DeleteKey::GlobalRecordId,
					parent_ids.to_vec(),
				);
			}
		}
		if let Some(actual) = self.db.table(&form.name)? {
			self.push_delete(
				plan,
				&actual,
				DeleteKey::GlobalRecordId,
				parent_ids.to_vec(),
			);
		}
		Ok(())
	}

	pub(super) fn push_delete(
		&self,
		plan: &mut CascadePlan,
		table: &str,
		key: DeleteKey,
		ids: Vec<String>,
	) {
		if ids.is_empty() {
			return;
		}
		if let Some(existing) = plan
			.sets
			.iter_mut()
			.find(|s| s.table.eq_ignore_ascii_case(table) && s.key == key)
		{
			for id in ids {
				if !existing.ids.iter().any(|e| e == &id) {
					existing.ids.push(id);
				}
			}
		} else {
			plan.sets.push(DeleteSet { table: table.to_string(), key, ids });
		}
	}

	pub(super) fn delete_set(&self, set: &DeleteSet) -> Result<(), DataError> {
		let col = match set.key {
			DeleteKey::GlobalRecordId => "GlobalRecordId",
			DeleteKey::FKey => "FKEY",
		};
		for chunk in set.ids.chunks(500) {
			let marks: Vec<String> =
				(1..=chunk.len()).map(|k| format!("?{k}")).collect();
			let params: Vec<Val> = chunk.iter().map(|s| Val::Text(s.clone())).collect();
			self.db.exec(
				&format!(
					"DELETE FROM {} WHERE {} IN ({})",
					q(&set.table),
					col,
					marks.join(", ")
				),
				&params,
			)?;
		}
		Ok(())
	}

	pub(super) fn select_set(&self, set: &DeleteSet) -> Result<Vec<Vec<Val>>, DataError> {
		let col = match set.key {
			DeleteKey::GlobalRecordId => "GlobalRecordId",
			DeleteKey::FKey => "FKEY",
		};
		let mut out = Vec::new();
		for chunk in set.ids.chunks(500) {
			let marks: Vec<String> =
				(1..=chunk.len()).map(|k| format!("?{k}")).collect();
			let params: Vec<Val> = chunk.iter().map(|s| Val::Text(s.clone())).collect();
			let sql = format!(
				"SELECT * FROM {} WHERE {} IN ({})",
				q(&set.table),
				col,
				marks.join(", ")
			);
			out.extend(self.db.rows(&sql, &params)?);
		}
		Ok(out)
	}
}
