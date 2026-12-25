//! Making and opening a project, and bringing an older one up to date.

use super::*;

impl Project {
	/// Create a new project: a file (it must not exist yet), or in a
	/// PostgreSQL database (postgresql://…; it must not hold one yet).
	pub fn create(path: &Path, name: &str) -> Result<Project, DataError> {
		Self::create_with(path, name, |_| Ok(()))
	}

	/// Create the schema and all starter forms together.
	pub fn create_with(
		path: &Path,
		name: &str,
		init: impl FnOnce(&mut Project) -> Result<(), DataError>,
	) -> Result<Project, DataError> {
		let loc = path.to_string_lossy().to_string();
		let db = if crate::db::is_url(&loc) {
			let db = Db::postgres(&loc)?;
			if db.has_table("metaViews")? {
				return Err(DataError::Format(
					"this database already holds an Epi Info project: open it instead".into(),
				));
			}
			db
		} else {
			if path.exists() {
				return Err(DataError::Format(format!(
					"\"{}\" already exists",
					path.display()
				)));
			}
			if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
				std::fs::create_dir_all(dir)
					.map_err(|e| DataError::Format(e.to_string()))?;
			}
			std::fs::File::create_new(path)?;
			Db::sqlite(path)?
		};
		let local = !db.is_pg();
		let make = || -> Result<Project, DataError> {
			let mut project =
				Project { path: path.to_path_buf(), db, way: None.into() };
			project.db.batch("BEGIN")?;
			project.db.in_transaction.set(true);
			project.db.batch(META)?;
			if !local {
				project.db.batch(offline::SETTINGS)?;
				project.db.batch(offline::CONFLICTS)?;
			}
			let location = if local {
				path.parent().map(|p| p.display().to_string()).unwrap_or_default()
			} else {
				"PostgreSQL".into()
			};
			project.db.exec(
				"INSERT INTO metaDbInfo VALUES (?1, ?2, ?3, '7.2 (Epi Info Rust rebuild)', 0)",
				&vals![format!("{{{}}}", new_guid().to_uppercase()), location, name],
			)?;
			init(&mut project)?;
			project.db.batch("COMMIT")?;
			project.db.in_transaction.set(false);
			Ok(project)
		};
		let result = make();
		if local && result.is_err() {
			let _ = std::fs::remove_file(path);
		}
		result
	}

	/// Import an Epi Info 7 Access project (.mdb) as a new SQLite project at
	/// `dest`, with its forms, fields and records, ready for entry.
	pub fn import_mdb(mdb: &Path, dest: &Path) -> Result<Project, DataError> {
		if crate::db::is_url(&dest.to_string_lossy()) {
			return Err(DataError::Format(
				"import into a project file (.db) first; copying into PostgreSQL comes later"
					.into(),
			));
		}
		if dest.exists() {
			return Err(DataError::Format(format!(
				"\"{}\" already exists",
				dest.display()
			)));
		}
		// A .prj project keeps its data beside it (EI7's default layout).
		let data = if mdb
			.extension()
			.and_then(|e| e.to_str())
			.is_some_and(|e| e.eq_ignore_ascii_case("prj"))
		{
			crate::open::prj_data(mdb)?
		} else {
			mdb.to_path_buf()
		};
		let m = crate::mdb::MdbProject::open(&data)?;
		if let Some(dir) = dest.parent().filter(|d| !d.as_os_str().is_empty()) {
			std::fs::create_dir_all(dir)
				.map_err(|e| DataError::Format(e.to_string()))?;
		}
		std::fs::copy(m.sqlite_file(), dest)
			.map_err(|e| DataError::Format(e.to_string()))?;
		let p = Project::open(dest).inspect_err(|_| {
			let _ = std::fs::remove_file(dest);
		})?;
		p.upgrade()?;
		// Access projects already carry explicit canvas positions.
		p.mark_positioned_fields()?;
		p.plain_dates()?;
		Ok(p)
	}

	/// Access keeps a date as a date and time ("1995-07-04 00:00:00"); a
	/// Date field keeps only the day, as Sieben saves it, so one column
	/// never holds the same kind of value two ways.
	pub(super) fn plain_dates(&self) -> Result<(), DataError> {
		for name in self.form_names()? {
			let form = self.form(&name)?;
			for f in form.fields.iter().filter(|f| f.def.kind == FieldType::Date) {
				let table = form.page_table(f.page_id);
				if !self.db
					.columns(&table)
					.unwrap_or_default()
					.iter()
					.any(|c| c.eq_ignore_ascii_case(&f.def.name))
				{
					continue;
				}
				let col = format!("\"{}\"", f.def.name.replace('"', "\"\""));
				self.db.exec(
					&format!("UPDATE \"{table}\" SET {col} = substr({col}, 1, 10) WHERE {col} LIKE '____-__-__ 00:00:00'"),
					&[],
				)?;
			}
		}
		Ok(())
	}

	pub(super) fn mark_positioned_fields(&self) -> Result<(), DataError> {
		self.db.exec("UPDATE metaFields SET ManualPlacement = 1 WHERE ControlLeftPositionPercentage IS NOT NULL AND ControlTopPositionPercentage IS NOT NULL", &[])?;
		Ok(())
	}

	/// Bring an older project's layout and save-time columns up to date.
	pub(super) fn upgrade(&self) -> Result<(), DataError> {
		match self.number_ids() {
			// a project on read-only storage can still be looked at
			Err(e) if !e.to_string().contains("readonly") => return Err(e),
			_ => {}
		}
		let columns = self.db.columns("metaFields")?;
		let has = |name| columns.iter().any(|c| c.eq_ignore_ascii_case(name));
		let add_layout = !has("LayoutIndex");
		let add_placement = !has("ManualPlacement");
		if add_layout || add_placement {
			let tx = self.db.begin()?;
			if add_layout {
				self.db.batch(
					"ALTER TABLE metaFields ADD COLUMN LayoutIndex INTEGER",
				)?;
			}
			if add_placement {
				self.db.batch(
					"ALTER TABLE metaFields ADD COLUMN ManualPlacement INTEGER",
				)?;
				self.mark_positioned_fields()?;
			}
			tx.commit()?;
		}
		for f in self.form_names()? {
			let cols = self.db.columns(&f)?;
			let has = |c: &str| cols.iter().any(|x| x.eq_ignore_ascii_case(c));
			if !has("GlobalRecordId") {
				continue; // a form nobody has entered into: no data table yet
			}
			for c in [
				"FKEY",
				"FirstSaveLogonName",
				"FirstSaveTime",
				"LastSaveLogonName",
				"LastSaveTime",
			] {
				if !has(c) {
					self.db.batch(&format!(
						"ALTER TABLE {} ADD COLUMN {} TEXT;",
						q(&f),
						c
					))?;
				}
			}
			if self.is_shared() {
				self.sync_shared_sequence(&f)?;
			}
		}
		Ok(())
	}

	/// Projects imported from Access have plain id columns, so a new form,
	/// page or field would get no id. Make those columns number themselves,
	/// and give a form left without an id (Sieben 0.2.1) its id and a page.
	pub(super) fn number_ids(&self) -> Result<(), DataError> {
		if self.is_shared() {
			return Ok(());
		}
		let mut unnumbered = Vec::new();
		let tx = self.db.begin()?;
		for (table, id) in [
			("metaViews", "ViewId"),
			("metaPages", "PageId"),
			("metaFields", "FieldId"),
			("metaGridColumns", "GridColumnId"),
			("metaImages", "ImageId"),
			("metaBackgrounds", "BackgroundId"),
		] {
			if !self.lacks_key(table, id)? {
				continue;
			}
			if table == "metaViews" {
				unnumbered =
					self.db.rows(
						"SELECT Name FROM metaViews WHERE ViewId IS NULL",
						&[],
					)?
					.iter()
					.map(|r| txt(&r[0]))
					.collect();
			}
			self.rebuild_with_key(table, id)?;
		}
		for form in unnumbered {
			if self.db.has_table(&form)? {
				self.create_page(&form, "Page 1")?;
			}
		}
		tx.commit()
	}

	/// A table whose id column is no key, though its ids could be one.
	pub(super) fn lacks_key(&self, table: &str, id: &str) -> Result<bool, DataError> {
		let columns =
			self.db.rows("SELECT name, pk FROM pragma_table_info(?1)", &vals![table])?;
		let keyed = columns.iter().any(|c| c[1].int().unwrap_or(0) > 0);
		if keyed || !columns.iter().any(|c| txt(&c[0]).eq_ignore_ascii_case(id)) {
			return Ok(false);
		}
		let unusable = self.db.value(
			&format!("SELECT COUNT({id}) - COUNT(DISTINCT {id}) \
				+ COUNT(CASE WHEN typeof({id}) NOT IN ('integer', 'null') THEN 1 END) FROM {table}"),
			&[],
		)?;
		Ok(unusable.int() == Some(0))
	}

	pub(super) fn rebuild_with_key(&self, table: &str, id: &str) -> Result<(), DataError> {
		let columns: Vec<String> = self
			.db
			.rows(
				"SELECT name, type, \"notnull\", dflt_value FROM pragma_table_info(?1)",
				&vals![table],
			)?
			.iter()
			.map(|c| {
				let name = txt(&c[0]);
				if name.eq_ignore_ascii_case(id) {
					return format!("{} INTEGER PRIMARY KEY", q(&name));
				}
				let mut column = format!("{} {}", q(&name), txt(&c[1]));
				if c[2].int() == Some(1) {
					column += " NOT NULL";
				}
				if let Some(default) = c[3].text() {
					column += &format!(" DEFAULT {default}");
				}
				column
			})
			.collect();
		self.db.batch(&format!(
			"CREATE TABLE sieben_rebuild ({});
			 INSERT INTO sieben_rebuild SELECT * FROM {table} ORDER BY {id} IS NULL, {id};
			 DROP TABLE {table};
			 ALTER TABLE sieben_rebuild RENAME TO {table};",
			columns.join(", ")
		))
	}

	/// Older shared projects supplied UniqueKey explicitly. Move their
	/// sequence past the existing records before using it for new ones.
	pub(super) fn sync_shared_sequence(&self, table: &str) -> Result<(), DataError> {
		let table = q(table);
		let seq = "pg_get_serial_sequence(?1, 'uniquekey')::regclass";
		let behind = format!("SELECT COALESCE(pg_sequence_last_value({seq}), 0) < \
			COALESCE((SELECT MAX(UniqueKey) FROM {table}), 0)");
		if self.db.value(&behind, &vals![&table])?.int() != Some(1) {
			return Ok(());
		}
		let tx = self.db.begin()?;
		// Concurrent opens that both find a legacy sequence must not reset it twice.
		self.db.rows(
			&format!("SELECT pg_advisory_xact_lock({seq}::oid::bigint)::text"),
			&vals![&table],
		)?;
		self.db.value(
			&format!("SELECT setval({seq}, last_key) FROM \
			(SELECT MAX(UniqueKey) AS last_key FROM {table}) AS keys \
			WHERE last_key > COALESCE(pg_sequence_last_value({seq}), 0)"),
			&vals![&table],
		)?;
		tx.commit()
	}

	/// Open an existing project: a file, or a postgresql:// address.
	pub fn open(path: &Path) -> Result<Project, DataError> {
		let loc = path.to_string_lossy().to_string();
		let db = if crate::db::is_url(&loc) {
			Db::postgres(&loc)?
		} else {
			if !path.exists() {
				return Err(DataError::Format(format!(
					"there is no file at \"{}\"",
					path.display()
				)));
			}
			Db::sqlite(path)?
		};
		if !db.has_table("metaViews")? {
			let what = if db.is_pg() {
				"this database holds no Epi Info project yet (make one with New project)"
					.to_string()
			} else {
				format!(
					"\"{}\" is not an Epi Info project (no forms)",
					path.display()
				)
			};
			return Err(DataError::Format(what));
		}
		let p = Project { path: path.to_path_buf(), db, way: None.into() };
		p.upgrade()?;
		Ok(p)
	}
}
