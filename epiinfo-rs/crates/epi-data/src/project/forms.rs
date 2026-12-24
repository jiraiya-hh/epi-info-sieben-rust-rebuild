//! Forms, pages and the reading of their fields.

use super::*;

impl Project {
	pub fn form_names(&self) -> Result<Vec<String>, DataError> {
		Ok(self.db
			.rows("SELECT Name FROM metaViews ORDER BY ViewId", &[])?
			.iter()
			.map(|r| txt(&r[0]))
			.collect())
	}

	/// Apply a group of project changes in one transaction.
	pub fn edit<T>(
		&mut self,
		apply: impl FnOnce(&mut Self) -> Result<T, DataError>,
	) -> Result<T, DataError> {
		let nested = self.db.in_transaction.get();
		self.db.batch(if nested { "SAVEPOINT project_edit" } else { "BEGIN" })?;
		self.db.in_transaction.set(true);
		let result = apply(self).and_then(|value| {
			self.db.batch(if nested { "RELEASE project_edit" } else { "COMMIT" })?;
			Ok(value)
		});
		if result.is_err() {
			let _ = self.db.batch(if nested {
				"ROLLBACK TO project_edit; RELEASE project_edit"
			} else {
				"ROLLBACK"
			});
		}
		self.db.in_transaction.set(nested);
		result
	}

	/// Add a form with one page ("Page 1"); its data tables are made.
	pub fn add_form(&mut self, name: &str) -> Result<Form, DataError> {
		self.create_form(name)
	}

	pub(super) fn create_form(&self, name: &str) -> Result<Form, DataError> {
		check_name(name).map_err(DataError::Format)?;
		if self.form_names()?.iter().any(|f| f.eq_ignore_ascii_case(name)) {
			return Err(DataError::Format(format!(
				"there is already a form called \"{name}\""
			)));
		}
		let tx = self.db.begin()?;
		self.db.exec(
			"INSERT INTO metaViews (Name, Width, Height) VALUES (?1, 780, 1016)",
			&vals![name],
		)?;
		self.db.batch(&format!(
			"CREATE TABLE {} (UniqueKey INTEGER PRIMARY KEY AUTOINCREMENT, RECSTATUS INTEGER NOT NULL DEFAULT 1, GlobalRecordId TEXT NOT NULL UNIQUE,
              FKEY TEXT, FirstSaveLogonName TEXT, FirstSaveTime TEXT, LastSaveLogonName TEXT, LastSaveTime TEXT);",
			q(name)
		))?;
		self.grant_clinic_record_access(name, true)?;
		tx.commit()?;
		self.create_page(name, "Page 1")?;
		self.form(name)
	}

	/// Add a page at the end of a form.
	pub fn add_page(&mut self, form: &str, page_name: &str) -> Result<Page, DataError> {
		self.create_page(form, page_name)
	}

	pub(super) fn create_page(&self, form: &str, page_name: &str) -> Result<Page, DataError> {
		let view: i64 = self.view_id(form)?;
		let tx = self.db.begin()?;
		let position = self
			.db
			.value("SELECT COUNT(*) FROM metaPages WHERE ViewId = ?1", &vals![view])?
			.int()
			.unwrap_or(0);
		let page_id = self.db.insert(
			"INSERT INTO metaPages (Name, Position, ViewId) VALUES (?1, ?2, ?3)",
			&vals![page_name, position, view],
			"PageId",
		)?;
		let fname = txt(&self
			.db
			.value("SELECT Name FROM metaViews WHERE ViewId = ?1", &vals![view])?);
		let table = format!("{fname}{page_id}");
		self.db.batch(&format!(
			"CREATE TABLE {} (GlobalRecordId TEXT PRIMARY KEY);",
			q(&table)
		))?;
		self.grant_clinic_record_access(&table, false)?;
		// existing records get an (empty) row on the new page
		self.db.exec(
			&format!(
				"INSERT INTO {} (GlobalRecordId) SELECT GlobalRecordId FROM {}",
				q(&table),
				q(&fname)
			),
			&[],
		)?;
		tx.commit()?;
		Ok(Page { page_id, name: page_name.into(), position, background: None })
	}

	pub(super) fn view_id(&self, form: &str) -> Result<i64, DataError> {
		self.db.value(
			"SELECT ViewId FROM metaViews WHERE lower(Name) = lower(?1)",
			&vals![form],
		)?
		.int()
		.ok_or_else(|| {
			DataError::Format(format!("no form called \"{form}\" in this project"))
		})
	}

	/// One metaFields row (as `form` selects it) as a field; `None` for a
	/// field type this program does not know.
	pub(super) fn stored_field(
		&self,
		r: &[Val],
		unique: &std::collections::HashSet<i64>,
	) -> Result<Option<StoredField>, DataError> {
		let Some(kind) = FieldType::from_id(r[5].int().unwrap_or(0)) else {
			return Ok(None);
		};
		let opt = |v: &Val| v.text();
		let (list, src, col) = (opt(&r[11]), opt(&r[12]), opt(&r[13]));
		let choices = match kind {
			FieldType::Option | FieldType::Group => list
				.as_deref()
				.map(|l| {
					l.split("||")
						.next()
						.unwrap_or("")
						.split(',')
						.map(|s| s.trim().to_string())
						.filter(|s| !s.is_empty())
						.collect()
				})
				.unwrap_or_default(),
			FieldType::LegalValues | FieldType::CommentLegal => {
				match (src, col.clone()) {
					(Some(t), Some(c)) => {
						self.db.rows(
							&format!("SELECT {} FROM {}", q(&c), q(&t)),
							&[],
						)?
						.iter()
						.filter_map(|x| x[0].text())
						.collect()
					}
					_ => Vec::new(),
				}
			}
			_ => Vec::new(),
		};
		Ok(Some(StoredField {
			field_id: r[0].int().unwrap_or(0),
			page_id: r[1].int().unwrap_or(0),
			tab_index: r[2].int().unwrap_or(0),
			layout_index: r[25].int(),
			def: FieldDef {
				// a check box from Epi Info 7 has no question of its own: its
				// text is drawn beside the box, so it stands where the box is
				prompt_position: placed(r, kind).then(|| {
					match (r[23].real(), r[24].real()) {
						(None, None) if kind == FieldType::Checkbox => (
							r[15].real().unwrap_or(0.0),
							r[14].real().unwrap_or(0.0),
						),
						(x, y) => (x.unwrap_or(0.0), y.unwrap_or(0.0)),
					}
				}),
				name: txt(&r[3]),
				prompt: txt(&r[4]),
				kind,
				unique: unique.contains(&r[0].int().unwrap_or(0)),
				required: r[6].int().unwrap_or(0) != 0,
				read_only: r[7].int().unwrap_or(0) != 0,
				lower: opt(&r[8]),
				upper: opt(&r[9]),
				max_length: r[10]
					.int()
					.filter(|x| *x > 0)
					.and_then(|x| u32::try_from(x).ok()),
				group_columns: list
					.as_deref()
					.and_then(|v| v.split_once("||columns="))
					.and_then(|(_, n)| n.parse().ok())
					.filter(|n| (1..=3).contains(n)),
				choices,
				repeat_last: r[19].int().unwrap_or(0) != 0,
				mirror_of: if kind == FieldType::Mirror {
					r[21].text()
				} else {
					None
				},
				grid: if kind == FieldType::Grid {
					self.grid_columns(r[0].int().unwrap_or(0))?
				} else {
					Vec::new()
				},
				code_table: match (kind, &r[12].text(), &r[20].text()) {
					(FieldType::Codes, Some(t), cond) => self.code_table(
						t,
						col.as_deref(),
						cond.as_deref().unwrap_or(""),
					)?,
					_ => Vec::new(),
				},
				top: r[14].real().unwrap_or(0.0),
				left: r[15].real().unwrap_or(0.0),
				width: r[16].real().unwrap_or(0.3),
				height: r[17].real().unwrap_or(0.04),
				related: opt(&r[18]),
				prompt_font: FontSpec::read(&r[26], &r[27], &r[28]),
				control_font: FontSpec::read(&r[29], &r[30], &r[31]),
				// .NET keeps ARGB signed; 0 or a transparent colour = none
				background: r[32]
					.int()
					.map(|c| c as i32 as u32)
					.filter(|c| c >> 24 != 0),
			},
		}))
	}

	/// A form's pages and fields.
	pub fn form(&self, name: &str) -> Result<Form, DataError> {
		let form = self.load_form(name)?;
		self.ensure_data_tables(&form)?;
		Ok(form)
	}

	/// Read a form's design: its paper, pages and fields.
	pub(super) fn load_form(&self, name: &str) -> Result<Form, DataError> {
		let view_id = self.view_id(name)?;
		let setup = self.db.rows(
			"SELECT Name, Width, Height, Orientation, LabelAlign FROM metaViews WHERE ViewId = ?1",
			&vals![view_id],
		)?;
		let row = setup
			.first()
			.ok_or_else(|| DataError::Format("Form no longer exists".into()))?;
		let fname = txt(&row[0]);
		let dimension =
			|n: usize, fallback| row[n].int().filter(|&v| v > 0).unwrap_or(fallback);
		let paper = (dimension(1, 780), dimension(2, 1016));
		let landscape = txt(&row[3]).eq_ignore_ascii_case("landscape");
		let label_beside = txt(&row[4]).eq_ignore_ascii_case("horizontal");
		let mut pages = Vec::new();
		for r in self.db.rows(
			"SELECT PageId, Name, Position, COALESCE(BackgroundId, 0) FROM metaPages WHERE ViewId = ?1 ORDER BY Position",
			&vals![view_id],
		)? {
			pages.push(Page {
				page_id: r[0].int().unwrap_or(0),
				name: txt(&r[1]),
				position: r[2].int().unwrap_or(0),
				background: self.background(r[3].int().unwrap_or(0))?,
			});
		}
		let rows = self.db.rows(
			"SELECT f.FieldId, f.PageId, COALESCE(f.TabIndex, 0), f.Name, COALESCE(f.PromptText, ''), f.FieldTypeId, f.IsRequired, f.IsReadOnly,
                    f.Lower, f.Upper, f.MaxLength, f.List, f.SourceTableName, f.TextColumnName,
                    COALESCE(f.ControlTopPositionPercentage, 0), COALESCE(f.ControlLeftPositionPercentage, 0),
                    COALESCE(f.ControlWidthPercentage, 0.3), COALESCE(f.ControlHeightPercentage, 0.04),
                    (SELECT v.Name FROM metaViews v WHERE v.ViewId = f.RelatedViewId), COALESCE(f.ShouldRepeatLast, 0), f.RelateCondition,
                    (SELECT s.Name FROM metaFields s WHERE s.FieldId = f.SourceFieldId), f.ManualPlacement, f.PromptLeftPositionPercentage, f.PromptTopPositionPercentage, f.LayoutIndex,
                    f.PromptFontFamily, f.PromptFontStyle, f.PromptFontSize, f.ControlFontFamily, f.ControlFontStyle, f.ControlFontSize,
                    f.BackgroundColor
             FROM metaFields f JOIN metaPages p ON p.PageId = f.PageId
             WHERE f.ViewId = ?1 ORDER BY p.Position, f.TabIndex, f.FieldId",
			&vals![view_id],
		)?;
		let index_sql = if self.db.is_pg() {
			"SELECT indexname::text FROM pg_indexes WHERE schemaname = current_schema() AND indexname LIKE 'epi_unique_%'"
		} else {
			"SELECT name FROM sqlite_master WHERE type = 'index' AND name LIKE 'epi_unique_%'"
		};
		let unique: std::collections::HashSet<i64> = self
			.db
			.rows(index_sql, &[])?
			.iter()
			.filter_map(|r| r[0].text()?.strip_prefix("epi_unique_")?.parse().ok())
			.collect();
		let mut fields = Vec::new();
		for r in rows {
			if let Some(f) = self.stored_field(&r, &unique)? {
				fields.push(f);
			}
		}
		name_code_columns(&mut fields);
		Ok(Form { view_id, name: fname, pages, fields, paper, landscape, label_beside })
	}

	/// Recreate a form's data tables, empty, when they are missing (DELETE
	/// TABLES drops a data table and keeps the form's design). Epi Info 7's
	/// Enter does the same on opening such a form (EnterMainForm.cs,
	/// CreateDataTableForView); it asks for a table name and starting ID, here
	/// the stored name is kept and numbering starts at 1.
	pub(super) fn ensure_data_tables(&self, form: &Form) -> Result<(), DataError> {
		if !self.db.has_table(&form.name)? {
			self.db.batch(&format!(
				"CREATE TABLE {} (UniqueKey INTEGER PRIMARY KEY AUTOINCREMENT, RECSTATUS INTEGER NOT NULL DEFAULT 1, GlobalRecordId TEXT NOT NULL UNIQUE,
                  FKEY TEXT, FirstSaveLogonName TEXT, FirstSaveTime TEXT, LastSaveLogonName TEXT, LastSaveTime TEXT);",
				q(&form.name)
			))?;
			self.grant_clinic_record_access(&form.name, true)?;
		}
		for page in &form.pages {
			let table = form.page_table(page.page_id);
			if self.db.has_table(&table)? {
				continue;
			}
			let mut cols = vec!["GlobalRecordId TEXT PRIMARY KEY".to_string()];
			for f in form
				.fields
				.iter()
				.filter(|f| f.page_id == page.page_id && f.def.kind.has_data())
			{
				cols.push(format!("{} {}", q(&f.def.name), f.def.kind.sql_type()));
			}
			self.db.batch(&format!(
				"CREATE TABLE {} ({});",
				q(&table),
				cols.join(", ")
			))?;
			self.grant_clinic_record_access(&table, false)?;
			// a page table holds one row per record, as add_page makes it
			self.db.exec(
				&format!(
					"INSERT INTO {} (GlobalRecordId) SELECT GlobalRecordId FROM {}",
					q(&table),
					q(&form.name)
				),
				&[],
			)?;
			for f in form
				.fields
				.iter()
				.filter(|f| f.page_id == page.page_id && f.def.unique)
			{
				self.unique_index(&table, f.field_id, &f.def.name)?;
			}
		}
		Ok(())
	}

	/// A Codes field's table as [header, rows…]: its own column first, then
	/// the columns that fill fields (headers "#FieldId" until resolved).
	pub(super) fn code_table(
		&self,
		table: &str,
		own: Option<&str>,
		cond: &str,
	) -> Result<Vec<Vec<String>>, DataError> {
		let Some(actual) = self.db.table(table)? else { return Ok(Vec::new()) };
		let pairs: Vec<(String, String)> = cond
			.split(',')
			.filter_map(|p| p.split_once(':'))
			.map(|(c, id)| (c.trim().to_string(), id.trim().to_string()))
			.collect();
		let cols_stored = self.db.columns(&actual)?;
		let find =
			|c: &str| cols_stored.iter().find(|x| x.eq_ignore_ascii_case(c)).cloned();
		let own = own
			.and_then(find)
			.or_else(|| cols_stored.first().cloned())
			.unwrap_or_default();
		let mut cols = vec![own.clone()];
		let mut head = vec![own];
		for (c, id) in &pairs {
			if let Some(c) = find(c) {
				cols.push(c);
				head.push(format!("#{id}"));
			}
		}
		let sel: Vec<String> = cols.iter().map(|c| q(c)).collect();
		let mut out = vec![head];
		for r in self
			.db
			.rows(&format!("SELECT {} FROM {}", sel.join(", "), q(&actual)), &[])?
		{
			out.push(r.iter().map(|v| v.text().unwrap_or_default()).collect());
		}
		Ok(out)
	}
}
