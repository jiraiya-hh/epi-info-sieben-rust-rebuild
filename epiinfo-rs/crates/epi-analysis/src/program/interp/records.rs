//! Removing and bringing back records, files and tables.

use super::*;

impl Session {
	pub(super) fn confirm_delete(
		&mut self,
		target: String,
		silent: bool,
	) -> Result<(), String> {
		if silent {
			return Ok(());
		}
		let ask = Ask {
			title: "Confirm deletion".into(),
			prompt: target,
			kind: AskKind::YesNo,
		};
		match self.asker.as_mut().and_then(|a| (a.0)(&ask)) {
			Some(v) if matches!(
				v.to_ascii_lowercase().as_str(),
				"yes" | "y" | "1" | "(+)" | "true"
			) =>
			{
				Ok(())
			}
			_ => Err("Deletion cancelled.".into()),
		}
	}

	/// Where DELETE / UNDELETE may write: a SQLite or PostgreSQL Epi Info
	/// project form, or a plain SQLite table. `None` keeps the session-only
	/// behaviour (read-only sources).
	pub(super) fn write_target(&self) -> Option<WriteTarget> {
		let file = self.source_file.clone()?;
		let loc = file.to_string_lossy().to_string();
		let ext = file
			.extension()
			.and_then(|e| e.to_str())
			.unwrap_or("")
			.to_ascii_lowercase();
		let is_sqlite = matches!(ext.as_str(), "db" | "sqlite" | "sqlite3");
		if !is_sqlite && !epi_data::db::is_url(&loc) {
			return None;
		}
		let what = self.last_read.as_ref().and_then(|(_, w, _)| w.clone());
		let forms = epi_data::sqlite::list_forms(&file).ok()?;
		let is_form = what
			.as_ref()
			.is_some_and(|w| forms.iter().any(|f| f.eq_ignore_ascii_case(w)))
			|| (what.is_none() && forms.len() == 1);
		if is_form {
			let form = what.or_else(|| forms.first().cloned())?;
			return Some(WriteTarget::Project { file, form });
		}
		// Plain tables are written only for SQLite files; a PostgreSQL
		// database without an Epi Info project stays read-only here.
		if !is_sqlite {
			return None;
		}
		let tables = epi_data::sqlite::list_tables(&file).ok()?;
		let is_table = what
			.as_ref()
			.is_some_and(|w| tables.iter().any(|t| t.eq_ignore_ascii_case(w)))
			|| (what.is_none() && tables.len() == 1);
		if is_table {
			let table = what.or_else(|| tables.first().cloned())?;
			return Some(WriteTarget::Table { file, table });
		}
		None
	}

	/// The `UniqueKey` of each record `hit` selects (project forms only).
	pub(super) fn project_keys(&self, d: &Dataset, hit: &[bool]) -> Result<Vec<i64>, String> {
		let Some(col) = d.column("UniqueKey") else {
			return Err(
				"the open data has no UniqueKey column to match records by".into()
			);
		};
		let ColumnData::Number(v) = &col.data else {
			return Err("the UniqueKey column is not numeric".into());
		};
		let mut out = Vec::new();
		for (i, keep) in hit.iter().enumerate() {
			if *keep {
				out.push(v[i].map(|x| x as i64).ok_or_else(|| {
					"a record is missing its UniqueKey".to_string()
				})?);
			}
		}
		Ok(out)
	}

	/// `(row, UniqueKey)` for every record `cond` matches (UNDELETE).
	pub(super) fn row_keys_matching(
		&self,
		d: &Dataset,
		cond: &Option<Expr>,
	) -> Result<Vec<(usize, i64)>, String> {
		let Some(col) = d.column("UniqueKey") else {
			return Err(
				"the open data has no UniqueKey column to match records by".into()
			);
		};
		let ColumnData::Number(v) = &col.data else {
			return Err("the UniqueKey column is not numeric".into());
		};
		let mut out = Vec::new();
		for i in 0..d.rows() {
			let ok = match cond {
				None => true,
				Some(e) => truthy(&eval(e, d, i)?),
			};
			if ok {
				out.push((
					i,
					v[i].map(|x| x as i64).ok_or_else(|| {
						"a record is missing its UniqueKey".to_string()
					})?,
				));
			}
		}
		Ok(out)
	}

	/// The SQLite `rowid` of each record `hit` selects, in the same full-table
	/// scan order `epi_data::sqlite::read_table` used.
	pub(super) fn table_rowids(
		&self,
		file: &Path,
		table: &str,
		d: &Dataset,
		hit: &[bool],
	) -> Result<Vec<i64>, String> {
		let db = Db::sqlite(file).map_err(|e| e.to_string())?;
		let actual = db.table(table).map_err(|e| e.to_string())?.ok_or("Unknown table.")?;
		let rows = db
			.rows(
				&format!(
					"SELECT rowid FROM {}",
					super::super::delete::quote(&actual)
				),
				&[],
			)
			.map_err(|e| e.to_string())?;
		if rows.len() != d.rows() {
			return Err(
				"the table changed since READ; READ it again before DELETE".into()
			);
		}
		let mut out = Vec::new();
		for (i, keep) in hit.iter().enumerate() {
			if *keep {
				out.push(rows[i][0]
					.int()
					.ok_or_else(|| "a row is missing its rowid".to_string())?);
			}
		}
		Ok(out)
	}

	pub(super) fn mark_session(&mut self, hit: &[bool]) {
		let n = self.data.as_ref().map_or(0, |d| d.rows());
		let mut del = self.deleted.clone().unwrap_or_else(|| vec![false; n]);
		for (x, keep) in del.iter_mut().zip(hit) {
			*x |= *keep;
		}
		self.deleted = Some(del);
	}

	/// Keep every record `hit` did not remove, as the current data.
	pub(super) fn apply_permanent(&mut self, d: &Dataset, hit: &[bool]) {
		let keep: Vec<usize> = (0..d.rows()).filter(|&i| !hit[i]).collect();
		let kept = d.take_rows(&keep);
		let names = self.read_names.clone();
		self.new_data(kept);
		self.read_names = names;
	}

	/// Back up before a permanent project delete: the whole SQLite file, or
	/// the rows about to go as CSVs under the settings folder for PostgreSQL.
	pub(super) fn backup_before_delete(
		&self,
		file: &Path,
		proj: &epi_data::project::Project,
		plan: &epi_data::project::CascadePlan,
	) -> Result<String, String> {
		if proj.is_shared() {
			let dir = super::super::permanent::settings_dir()
				.map(|d| d.join("backups"))
				.ok_or_else(|| {
					"no settings folder to write the backup into".to_string()
				})?;
			let rows = proj.cascade_backup_rows(plan).map_err(|e| e.to_string())?;
			let files = super::super::delete::backup_csvs(&dir, &rows)?;
			Ok(files.iter()
				.map(|p| p.display().to_string())
				.collect::<Vec<_>>()
				.join(", "))
		} else {
			Ok(super::super::delete::backup_sqlite(file)?.display().to_string())
		}
	}

	/// DeleteFile command (one arm of `exec`).
	pub(super) fn cmd_delete_file(
		&mut self,
		line: usize,
		pattern: &str,
		silent: &bool,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let paths = super::super::delete::files(
			&self.base_dir,
			pattern,
			self.source_file.as_deref(),
		)
		.map_err(fail)?;
		self.confirm_delete(
			paths.iter()
				.map(|p| p.display().to_string())
				.collect::<Vec<_>>()
				.join("\n"),
			*silent,
		)
		.map_err(fail)?;
		for path in paths {
			std::fs::remove_file(&path)
				.map_err(|err| fail(format!("{}: {err}", path.display())))?;
			self.say(format!("Deleted {}\n", path.display()));
		}
		Ok(())
	}

	/// DeleteTable command (one arm of `exec`).
	pub(super) fn cmd_delete_table(
		&mut self,
		line: usize,
		path: &Option<String>,
		name: &str,
		silent: &bool,
		keep: &bool,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		if path.is_none() && self.tables.iter().any(|(t, _)| t.eq_ignore_ascii_case(name)) {
			if self.data_name.as_ref().is_some_and(|n| n.eq_ignore_ascii_case(name)) {
				return Err(fail("Table is in use.".into()));
			}
			if *keep {
				return Err(fail("SAVEDATA needs a stored table.".into()));
			}
			self.confirm_delete(name.to_string(), *silent).map_err(fail)?;
			self.tables.retain(|(t, _)| !t.eq_ignore_ascii_case(name));
			self.say(format!("DELETE TABLES {name} completed.\n"));
		} else {
			let db = path
				.as_ref()
				.map(|p| epi_data::resolve(&self.base_dir, p))
				.or_else(|| self.source_file.clone())
				.ok_or_else(|| fail("Choose a database file.".into()))?;
			// CDC's DELETE TABLES drops the named table with no guard
			// against it being the source currently open in Analysis
			// (Rule_Delete_Table_Long), so follow it here.
			if *keep {
				self.confirm_delete(
					format!(
						"{}: {name} (keep rows, remove RECSTATUS)",
						db.display()
					),
					*silent,
				)
				.map_err(fail)?;
				let out = super::super::delete::table(&db, name, *keep)
					.map_err(fail)?;
				self.say(format!("DELETE TABLES {} completed.\n", out.name));
			} else {
				let info = super::super::delete::table_info(&db, name)
					.map_err(fail)?;
				self.confirm_delete(format!("DELETE TABLES will permanently remove {} ({} records) from {}. A backup is saved first. Delete?", info.name, info.records, db.display()), *silent).map_err(fail)?;
				let out = super::super::delete::table(&db, name, *keep)
					.map_err(fail)?;
				self.say(format!(
					"DELETE TABLES removed {} ({} records) from {}. Backup: {}\n",
					out.name,
					out.records,
					db.display(),
					out.backup
				));
			}
		}
		Ok(())
	}

	/// Delete command (one arm of `exec`).
	pub(super) fn cmd_delete(
		&mut self,
		line: usize,
		cond: &Option<Expr>,
		permanent: &bool,
		silent: &bool,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let d = self.data(line)?.clone();
		let n = d.rows();
		let sel = self.selection();
		let hit: Vec<bool> = match cond {
			None => sel.clone(),
			Some(e) => (0..n)
				.map(|i| Ok(sel[i] && truthy(&eval(e, &d, i)?)))
				.collect::<Result<_, String>>()
				.map_err(&fail)?,
		};
		let count = hit.iter().filter(|x| **x).count();
		match self.write_target() {
			Some(WriteTarget::Project { file, form }) => {
				let keys = self.project_keys(&d, &hit).map_err(fail)?;
				let mut proj = epi_data::project::Project::open(&file)
					.map_err(|e| fail(e.to_string()))?;
				let f = proj.form(&form).map_err(|e| fail(e.to_string()))?;
				let display =
					self.data_name.clone().unwrap_or_else(|| form.clone());
				if *permanent {
					let plan = proj
						.cascade_plan(&f, &keys)
						.map_err(|e| fail(e.to_string()))?;
					let (nrec, nrel) = (plan.records, plan.related);
					if nrec > 0 {
						self.confirm_delete(format!("DELETE will permanently remove {nrec} record(s) from {display} (and {nrel} related record(s)). A backup is saved first. Delete?"), *silent).map_err(fail)?;
						let backup = self
							.backup_before_delete(&file, &proj, &plan)
							.map_err(fail)?;
						proj.cascade_execute(&plan)
							.map_err(|e| fail(e.to_string()))?;
						self.apply_permanent(&d, &hit);
						self.say(format!("\n  DELETE PERMANENT: removed {nrec} record(s) from {display} (and {nrel} related record(s)). Backup: {backup}\n"));
					} else {
						self.say(format!(
							"\n  DELETE PERMANENT: 0 record(s) removed from {display}\n"
						));
					}
				} else {
					if keys.is_empty() {
						self.say(format!("\n  DELETE: 0 record(s) marked deleted in {form} (UNDELETE restores them)\n"));
					} else {
						self.confirm_delete(format!("mark {count} record(s) as deleted in {form}? UNDELETE restores them"), *silent).map_err(fail)?;
						proj.set_deleted_keys(&f, &keys, true)
							.map_err(|e| fail(e.to_string()))?;
						self.mark_session(&hit);
						self.say(format!("\n  DELETE: {count} record(s) marked deleted in {form} (UNDELETE restores them)\n"));
					}
				}
			}
			Some(WriteTarget::Table { file, table }) => {
				let display = self
					.data_name
					.clone()
					.unwrap_or_else(|| format!("{}:{table}", file.display()));
				if *permanent {
					let rowids = self
						.table_rowids(&file, &table, &d, &hit)
						.map_err(fail)?;
					if rowids.is_empty() {
						self.say(format!(
							"\n  DELETE PERMANENT: 0 record(s) removed from {display}\n"
						));
					} else {
						self.confirm_delete(format!("DELETE will permanently remove {} record(s) from {display}. A backup is saved first. Delete?", rowids.len()), *silent).map_err(fail)?;
						let backup =
							super::super::delete::backup_sqlite(&file)
								.map_err(fail)?;
						delete_rowids(&file, &table, &rowids)
							.map_err(fail)?;
						self.apply_permanent(&d, &hit);
						self.say(format!("\n  DELETE PERMANENT: removed {} record(s) from {display}. Backup: {}\n", rowids.len(), backup.display()));
					}
				} else {
					self.mark_session(&hit);
					self.say(format!("\n  DELETE: {count} record(s) marked deleted in this session (the table has no RECSTATUS column); use PERMANENT to remove them from the file\n"));
				}
			}
			None => {
				if *permanent {
					let keep: Vec<usize> =
						(0..n).filter(|&i| !hit[i]).collect();
					let kept = d.take_rows(&keep);
					let names = self.read_names.clone();
					self.new_data(kept);
					self.read_names = names;
					self.say(format!("\n  DELETE PERMANENT: {count} record(s) removed from this session's data ({} left)\n  Your file is not changed. To keep the result: Data > Write (Export).\n", n - count));
				} else {
					self.mark_session(&hit);
					self.say(format!("\n  DELETE: {count} record(s) marked deleted in this session\n  Your file is not changed. To keep the result: Data > Write (Export).\n"));
				}
			}
		}
		Ok(())
	}

	/// Undelete command (one arm of `exec`).
	pub(super) fn cmd_undelete(
		&mut self,
		line: usize,
		cond: &Option<Expr>,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let d = self.data(line)?.clone();
		let n = d.rows();
		match self.write_target() {
			Some(WriteTarget::Project { file, form }) => {
				let pairs = self.row_keys_matching(&d, cond).map_err(fail)?;
				let mut proj = epi_data::project::Project::open(&file)
					.map_err(|e| fail(e.to_string()))?;
				let f = proj.form(&form).map_err(|e| fail(e.to_string()))?;
				let keys: Vec<i64> = pairs.iter().map(|(_, k)| *k).collect();
				let marked = proj
					.marked_deleted_keys(&f, &keys)
					.map_err(|e| fail(e.to_string()))?;
				if !marked.is_empty() {
					proj.set_deleted_keys(&f, &marked, false)
						.map_err(|e| fail(e.to_string()))?;
				}
				let marked: std::collections::HashSet<i64> =
					marked.into_iter().collect();
				let mut del =
					self.deleted.clone().unwrap_or_else(|| vec![false; n]);
				for (i, k) in &pairs {
					if marked.contains(k) {
						del[*i] = false;
					}
				}
				self.deleted = Some(del);
				self.say(format!(
					"\n  UNDELETE: {} record(s) back\n",
					marked.len()
				));
			}
			target => {
				let mut del =
					self.deleted.clone().unwrap_or_else(|| vec![false; n]);
				let mut count = 0;
				for i in 0..n {
					if del[i]
						&& cond.as_ref()
							.map_or(Ok(true), |e| {
								eval(e, &d, i).map(|v| truthy(&v))
							})
							.map_err(&fail)?
					{
						del[i] = false;
						count += 1;
					}
				}
				self.deleted = Some(del);
				self.say(format!("\n  UNDELETE: {count} record(s) back\n"));
				if target.is_none() {
					self.say(
						"\n  Your file is not changed. To keep the result: Data > Write (Export).\n",
					);
				}
			}
		}
		Ok(())
	}
}

/// DELETE PERMANENT on a plain SQLite table: removes these rowids in one
/// transaction, 500 at a time.
pub(super) fn delete_rowids(
	file: &std::path::Path,
	table: &str,
	rowids: &[i64],
) -> Result<(), String> {
	let db = Db::sqlite(file).map_err(|e| e.to_string())?;
	let actual = db
		.table(table)
		.map_err(|e| e.to_string())?
		.ok_or_else(|| "Unknown table.".to_string())?;
	let tx = db.begin().map_err(|e| e.to_string())?;
	for chunk in rowids.chunks(500) {
		let marks: Vec<String> = (1..=chunk.len()).map(|k| format!("?{k}")).collect();
		let params: Vec<DbVal> = chunk.iter().map(|r| DbVal::Int(*r)).collect();
		db.exec(
			&format!(
				"DELETE FROM {} WHERE rowid IN ({})",
				super::super::delete::quote(&actual),
				marks.join(", ")
			),
			&params,
		)
		.map_err(|e| e.to_string())?;
	}
	tx.commit().map_err(|e| e.to_string())?;
	Ok(())
}
