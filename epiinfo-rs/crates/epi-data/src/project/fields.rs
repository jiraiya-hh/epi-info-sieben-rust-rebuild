//! Adding, changing, moving and deleting fields.

use super::*;

/// The same column, perhaps with another heading or other choices.
pub(super) fn same_grid_column(a: &GridColumn, b: &GridColumn) -> bool {
	a.kind == b.kind && a.name.eq_ignore_ascii_case(&b.name)
}

impl Project {
	/// The data column after an edit: dropped and re-added when the type
	/// changed, renamed when only the name did.
	pub(super) fn change_data_column(
		&self,
		table: &str,
		old: &FieldDef,
		def: &FieldDef,
		(renamed, retyped): (bool, bool),
	) -> Result<(), DataError> {
		if retyped {
			if old.kind.has_data() {
				self.db.batch(&format!(
					"ALTER TABLE {} DROP COLUMN {};",
					q(table),
					q(&old.name)
				))?;
			}
			if def.kind.has_data() {
				self.db.batch(&format!(
					"ALTER TABLE {} ADD COLUMN {} {};",
					q(table),
					q(&def.name),
					def.kind.sql_type()
				))?;
			}
		} else if renamed && def.kind.has_data() {
			self.db.batch(&format!(
				"ALTER TABLE {} RENAME COLUMN {} TO {};",
				q(table),
				q(&old.name),
				q(&def.name)
			))?;
		}
		Ok(())
	}

	/// Add a field to a page (at the end of the tab order).
	pub fn add_field(
		&mut self,
		form: &str,
		page_id: i64,
		def: &FieldDef,
	) -> Result<StoredField, DataError> {
		self.create_field(form, page_id, def, None)
	}

	/// Paste or restore a set of fields as one edit, including their data tables.
	pub fn add_fields<'a>(
		&self,
		form: &str,
		fields: impl IntoIterator<Item = (i64, &'a FieldDef)>,
	) -> Result<Vec<StoredField>, DataError> {
		let tx = self.db.begin()?;
		let mut made = Vec::new();
		for (page, def) in fields {
			made.push(self.create_field(form, page, def, None)?);
		}
		tx.commit()?;
		Ok(made)
	}

	/// Restore a canvas history step with its original field references and navigation order.
	pub fn restore_fields(&self, form: &str, fields: &[StoredField]) -> Result<(), DataError> {
		let tx = self.db.begin()?;
		for field in fields {
			self.create_field(form, field.page_id, &field.def, Some(field))?;
		}
		tx.commit()
	}

	pub(super) fn validate_new_field(
		&self,
		form: &str,
		page_id: i64,
		def: &FieldDef,
	) -> Result<(Form, Option<i64>), DataError> {
		check_name(&def.name).map_err(DataError::Format)?;
		let f = self.form(form)?;
		if f.field(&def.name).is_some() {
			return Err(DataError::Format(format!(
				"there is already a field called \"{}\" in {}",
				def.name, f.name
			)));
		}
		if !f.pages.iter().any(|p| p.page_id == page_id) {
			return Err(DataError::Format(format!(
				"form {} has no page {page_id}",
				f.name
			)));
		}
		check_choices(def)?;
		let related_id = self.related_view(&f, def)?;
		check_links(&f, def)?;
		Ok((f, related_id))
	}

	/// Add a field to a page, with its data column and its lists. A new field without
	/// a position goes below the page's last one; `restore` puts a deleted field
	/// back with its old tab order and links.
	pub(super) fn create_field(
		&self,
		form: &str,
		page_id: i64,
		def: &FieldDef,
		restore: Option<&StoredField>,
	) -> Result<StoredField, DataError> {
		let (f, related_id) = self.validate_new_field(form, page_id, def)?;
		let page_fields = || f.fields.iter().filter(|x| x.page_id == page_id);
		let tab = restore.map_or_else(
			|| page_fields().map(|x| x.tab_index + 1).max().unwrap_or(1),
			|f| f.tab_index,
		);
		// no position given: below the page's last field
		let mut def = def.clone();
		if restore.is_none() && def.prompt_position.is_none() && def.top <= 0.0 {
			def.top = page_fields().map(|x| x.def.top).fold(0.0, f64::max) + 0.05;
		}
		let def = &def;
		let (px, py) = def.prompt_position.unwrap_or(((def.left - 0.25).max(0.0), def.top));
		let (prompt_font, control_font) = def.fonts_or_standard();
		let tx = self.db.begin()?;
		// lists: option fields keep theirs in List; legal values and comment
		// legal in a code table, as Epi Info does
		let (list, source, column) = self.store_choices(&f.name, def)?;
		let field_id = self.db.insert(
			"INSERT INTO metaFields (UniqueId, Name, PromptText, ControlFontFamily, ControlFontStyle, ControlFontSize,
                ControlTopPositionPercentage, ControlLeftPositionPercentage, ControlHeightPercentage, ControlWidthPercentage,
                TabIndex, PromptFontFamily, PromptFontStyle, PromptFontSize, PromptTopPositionPercentage, PromptLeftPositionPercentage,
                IsRequired, IsReadOnly, MaxLength, Lower, Upper, SourceTableName, CodeColumnName, TextColumnName,
                DataTableName, FieldTypeId, List, ViewId, PageId, ShouldRepeatLast, ManualPlacement)
             VALUES (?1, ?2, ?3, ?25, ?26, ?27, ?4, ?5, ?6, ?7, ?8, ?28, ?29, ?30, ?23, ?9,
                ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?24)",
			&vals![
				format!("{{{}}}", new_guid().to_uppercase()),
				&def.name,
				&def.prompt,
				def.top,
				def.left,
				def.height,
				def.width,
				tab,
				px,
				def.required,
				def.read_only,
				def.max_length,
				&def.lower,
				&def.upper,
				source,
				column,
				&f.name,
				def.kind as i64,
				list,
				f.view_id,
				page_id,
				def.repeat_last,
				py,
				def.prompt_position.is_some(),
				&control_font.family,
				&control_font.style,
				control_font.size,
				&prompt_font.family,
				&prompt_font.style,
				prompt_font.size
			],
			"FieldId",
		)?;
		// Reconnect older layout steps and mirror references before storing any
		// dependent metadata. A conflicting primary key rolls the whole restore back.
		let field_id = if let Some(old) = restore {
			self.db.exec("UPDATE metaFields SET FieldId = ?1, LayoutIndex = ?2 WHERE FieldId = ?3",
				&vals![old.field_id, old.layout_index, field_id])?;
			old.field_id
		} else {
			field_id
		};
		if def.background.is_some() {
			self.write_fonts(field_id, def)?;
		}
		if let Some(r) = related_id {
			self.db.exec(
				"UPDATE metaFields SET RelatedViewId = ?1 WHERE FieldId = ?2",
				&vals![r, field_id],
			)?;
			self.db.exec(
				"UPDATE metaViews SET IsRelatedView = 1 WHERE ViewId = ?1",
				&vals![r],
			)?;
		}
		if def.kind.has_data() {
			self.db.batch(&format!(
				"ALTER TABLE {} ADD COLUMN {} {};",
				q(&f.page_table(page_id)),
				q(&def.name),
				def.kind.sql_type()
			))?;
		}
		if def.unique {
			self.unique_index(&f.page_table(page_id), field_id, &def.name)?;
		}
		tx.commit()?;
		self.store_fills(&f.name, field_id, def)?;
		Ok(StoredField {
			field_id,
			page_id,
			tab_index: tab,
			layout_index: restore.and_then(|f| f.layout_index),
			def: def.clone(),
		})
	}

	/// A grid's columns from metaGridColumns (system columns left out).
	pub(super) fn grid_columns(&self, field_id: i64) -> Result<Vec<GridColumn>, DataError> {
		if !self.db.has_table("metaGridColumns")? {
			return Ok(Vec::new());
		}
		let rows = self.db.rows(
			"SELECT Name, COALESCE(Text, Name), FieldTypeId, SourceTableName, TextColumnName FROM metaGridColumns WHERE FieldId = ?1 AND FieldTypeId NOT IN (22, 24, 26, 28) ORDER BY Position, GridColumnId",
			&vals![field_id],
		)?;
		let mut out = Vec::new();
		for r in rows {
			let id = r[2].int().unwrap_or(1);
			let kind = match FieldType::from_id(id) {
				Some(
					k @ (FieldType::Number
					| FieldType::Date
					| FieldType::YesNo
					| FieldType::LegalValues),
				) => k,
				Some(FieldType::Checkbox) => FieldType::YesNo,
				Some(FieldType::CommentLegal | FieldType::Codes) => {
					FieldType::LegalValues
				}
				_ => FieldType::Text,
			};
			let choices = match (kind, r[3].text(), r[4].text()) {
				(FieldType::LegalValues, Some(t), Some(c)) => match self
					.db
					.table(&t)?
				{
					Some(t) => {
						let cols = self.db.columns(&t)?;
						let c = cols
							.iter()
							.find(|x| x.eq_ignore_ascii_case(&c))
							.cloned()
							.unwrap_or(c);
						self.db.rows(
							&format!("SELECT {} FROM {}", q(&c), q(&t)),
							&[],
						)?
						.iter()
						.filter_map(|x| x[0].text())
						.collect()
					}
					None => Vec::new(),
				},
				_ => Vec::new(),
			};
			out.push(GridColumn { name: txt(&r[0]), text: txt(&r[1]), kind, choices });
		}
		Ok(out)
	}

	/// A grid's columns into metaGridColumns, its data table made (or
	/// given new columns), as Epi Info lays them out.
	pub(super) fn store_grid(
		&self,
		form_name: &str,
		field_id: i64,
		def: &FieldDef,
	) -> Result<(), DataError> {
		let form = self.form(form_name)?;
		let f = form
			.fields
			.iter()
			.find(|x| x.field_id == field_id)
			.ok_or_else(|| DataError::Format("grid field not found".into()))?;
		let table = grid_table(&form, f.page_id, &def.name);
		let tx = self.db.begin()?;
		self.write_grid_design(form_name, &table, field_id, def)?;
		tx.commit()
	}

	fn write_grid_design(
		&self,
		form_name: &str,
		table: &str,
		field_id: i64,
		def: &FieldDef,
	) -> Result<(), DataError> {
		if def.grid.is_empty() {
			return Err(DataError::Format(format!("{} needs its columns", def.name)));
		}
		self.create_grid_metadata()?;
		self.db.exec("DELETE FROM metaGridColumns WHERE FieldId = ?1", &vals![field_id])?;
		for (n, t) in [
			("UniqueRowId", 28i64),
			("RECSTATUS", 22),
			("FKEY", 24),
			("GlobalRecordId", 26),
		] {
			self.db.exec("INSERT INTO metaGridColumns (Name, Position, IsReadOnly, FieldId, FieldTypeId, IsUniqueField) VALUES (?1, ?2, 1, ?3, ?4, ?5)", &vals![n, if n == "RECSTATUS" { 1i64 } else { 0 }, field_id, t, n == "GlobalRecordId"])?;
		}
		for (k, c) in def.grid.iter().enumerate() {
			let (src, col) = if c.kind == FieldType::LegalValues {
				let t = format!("code{}{}{}", form_name, def.name, c.name)
					.to_lowercase();
				self.db.batch(&format!(
					"DROP TABLE IF EXISTS {0}; CREATE TABLE {0} ({1} TEXT);",
					q(&t),
					q(&c.name)
				))?;
				for ch in &c.choices {
					self.db.exec(
						&format!("INSERT INTO {} VALUES (?1)", q(&t)),
						&vals![ch],
					)?;
				}
				(Some(t), Some(c.name.clone()))
			} else {
				(None, None)
			};
			self.db.exec(
				"INSERT INTO metaGridColumns (Name, Position, Text, Width, SourceTableName, CodeColumnName, TextColumnName, FieldId, FieldTypeId) VALUES (?1, ?2, ?3, 100, ?4, ?5, ?5, ?6, ?7)",
				&vals![&c.name, k as i64 + 2, &c.text, src, col, field_id, c.kind as i64],
			)?;
		}
		self.create_grid_table(table, def)
	}

	pub(super) fn create_grid_metadata(&self) -> Result<(), DataError> {
		self.db.batch(
			"CREATE TABLE IF NOT EXISTS metaGridColumns (GridColumnId INTEGER PRIMARY KEY, Name TEXT NOT NULL, Size INTEGER, Position INTEGER NOT NULL DEFAULT 0,
               Text TEXT, ShouldRepeatLast INTEGER NOT NULL DEFAULT 0, IsRequired INTEGER NOT NULL DEFAULT 0, IsReadOnly INTEGER NOT NULL DEFAULT 0,
               Pattern TEXT, Upper TEXT, Lower TEXT, Width INTEGER, SourceTableName TEXT, CodeColumnName TEXT, TextColumnName TEXT,
               Sort INTEGER NOT NULL DEFAULT 0, IsExclusiveTable INTEGER NOT NULL DEFAULT 0, DataTableName TEXT, FieldId INTEGER NOT NULL,
               FieldTypeId INTEGER NOT NULL, IsUniqueField INTEGER NOT NULL DEFAULT 0);",
		)
	}

	pub(super) fn create_grid_table(
		&self,
		table: &str,
		def: &FieldDef,
	) -> Result<(), DataError> {
		if !self.db.has_table(table)? {
			self.db.batch(&format!(
				"CREATE TABLE {} (UniqueKey INTEGER PRIMARY KEY AUTOINCREMENT, UniqueRowId TEXT, GlobalRecordId TEXT, RECSTATUS INTEGER NOT NULL DEFAULT 1, FKEY TEXT);",
				q(table)
			))?;
			self.grant_clinic_grid_access(table)?;
		}
		let have = self.db.columns(table)?;
		for c in &def.grid {
			if !have.iter().any(|h| h.eq_ignore_ascii_case(&c.name)) {
				self.db.batch(&format!(
					"ALTER TABLE {} ADD COLUMN {} {};",
					q(table),
					q(&c.name),
					c.kind.sql_type()
				))?;
			}
		}
		Ok(())
	}

	/// Before a grid's design changes: refuse if a column that goes, or gets
	/// another type, holds answers; and free the names new columns need.
	fn make_way_for_grid(
		&self,
		form: &Form,
		grid: &StoredField,
		new: &[GridColumn],
	) -> Result<(), DataError> {
		let name = grid_table(form, grid.page_id, &grid.def.name);
		let Some(table) = self.db.table(&name)? else { return Ok(()) };
		if self.db.is_pg() {
			// nobody adds an answer between the check and the change
			self.db.pg_batch(&format!(
				"LOCK TABLE {} IN ACCESS EXCLUSIVE MODE",
				q(&table)
			))?;
		}
		let old = &grid.def.grid;
		for col in old.iter().filter(|c| !new.iter().any(|n| same_grid_column(c, n))) {
			if self.grid_column_used(&table, &col.name)? {
				return Err(DataError::GridColumnHasAnswers(col.text.clone()));
			}
		}
		for col in new.iter().filter(|c| !old.iter().any(|o| same_grid_column(c, o))) {
			// answers of a column lost earlier come back with its name
			if !self.grid_column_used(&table, &col.name)? {
				self.retire_grid_column(&table, &col.name)?;
			}
		}
		Ok(())
	}

	/// Does an active row have an answer in this column?
	fn grid_column_used(&self, table: &str, name: &str) -> Result<bool, DataError> {
		let columns = self.db.columns(table)?;
		let Some(stored) = columns.iter().find(|c| c.eq_ignore_ascii_case(name)) else {
			return Ok(false);
		};
		let sql = format!(
			"SELECT 1 FROM {} WHERE COALESCE(RECSTATUS, 1) <> 0 AND {} IS NOT NULL LIMIT 1",
			q(table),
			q(stored)
		);
		Ok(self.db.row(&sql, &[])?.is_some())
	}

	/// Give a column without answers another name, so that a new one of another
	/// type can have its place. What deleted rows hold in it stays.
	fn retire_grid_column(&self, table: &str, name: &str) -> Result<(), DataError> {
		let columns = self.db.columns(table)?;
		let has = |name: &str| columns.iter().find(|c| c.eq_ignore_ascii_case(name));
		let Some(stored) = has(name) else { return Ok(()) };
		let mut n = 1;
		while has(&format!("epi_retired_{n}")).is_some() {
			n += 1;
		}
		self.db.batch(&format!(
			"ALTER TABLE {} RENAME COLUMN {} TO epi_retired_{n}",
			q(table),
			q(stored)
		))
	}

	/// Lists of a field as stored: (List, SourceTableName, column), making
	/// the code table for legal values / comment legal.
	pub(super) fn store_choices(
		&self,
		form: &str,
		def: &FieldDef,
	) -> Result<StoredLists, DataError> {
		Ok(match def.kind {
			FieldType::Group if def.group_columns.is_some() => (
				Some(format!(
					"{}||columns={}",
					def.choices.join(","),
					def.group_columns.unwrap_or(1)
				)),
				None,
				None,
			),
			FieldType::Option | FieldType::Group => {
				(Some(def.choices.join(",")), None, None)
			}
			FieldType::LegalValues | FieldType::CommentLegal => {
				let table = format!("code{form}{}", def.name).to_lowercase();
				self.db.batch(&format!(
					"DROP TABLE IF EXISTS {0}; CREATE TABLE {0} ({1} TEXT);",
					q(&table),
					q(&def.name)
				))?;
				for c in &def.choices {
					self.db.exec(
						&format!("INSERT INTO {} VALUES (?1)", q(&table)),
						&vals![c],
					)?;
				}
				(None, Some(table), Some(def.name.clone()))
			}
			FieldType::Codes => {
				let head = def.code_table.first().ok_or_else(|| {
					DataError::Format(format!(
						"{} needs its code table",
						def.name
					))
				})?;
				let table = format!("code{form}{}", def.name).to_lowercase();
				let cols: Vec<String> =
					head.iter().map(|h| format!("{} TEXT", q(h))).collect();
				self.db.batch(&format!(
					"DROP TABLE IF EXISTS {0}; CREATE TABLE {0} ({1});",
					q(&table),
					cols.join(", ")
				))?;
				let marks: Vec<String> =
					(1..=head.len()).map(|k| format!("?{k}")).collect();
				for row in &def.code_table[1..] {
					let v: Vec<Val> = (0..head.len())
						.map(|k| {
							Val::Text(
								row.get(k)
									.cloned()
									.unwrap_or_default(),
							)
						})
						.collect();
					self.db.exec(
						&format!(
							"INSERT INTO {} VALUES ({})",
							q(&table),
							marks.join(", ")
						),
						&v,
					)?;
				}
				(None, Some(table), Some(head[0].clone()))
			}
			_ => (None, None, None),
		})
	}

	/// Codes fields: which field each code-table column fills, as Epi Info
	/// keeps it (RelateCondition "column:FieldId,…").
	pub(super) fn store_fills(
		&self,
		form_name: &str,
		field_id: i64,
		def: &FieldDef,
	) -> Result<(), DataError> {
		if def.kind == FieldType::Grid {
			return self.store_grid(form_name, field_id, def);
		}
		if def.kind == FieldType::Mirror {
			let form = self.form(form_name)?;
			let src = def.mirror_of.as_deref().and_then(|n| form.field(n)).ok_or_else(
				|| {
					DataError::Format(format!(
						"{}: choose the field it shows",
						def.name
					))
				},
			)?;
			self.db.exec(
				"UPDATE metaFields SET SourceFieldId = ?1 WHERE FieldId = ?2",
				&vals![src.field_id, field_id],
			)?;
			return Ok(());
		}
		if def.kind != FieldType::Codes {
			return Ok(());
		}
		let form = self.form(form_name)?;
		let head = def.code_table.first().cloned().unwrap_or_default();
		let mut pairs = Vec::new();
		for col in head.iter().skip(1) {
			let f = form.field(col).ok_or_else(|| {
				DataError::Format(format!(
					"{}: there is no field {col} to fill",
					def.name
				))
			})?;
			pairs.push(format!("{col}:{}", f.field_id));
		}
		self.db.exec(
			"UPDATE metaFields SET RelateCondition = ?1 WHERE FieldId = ?2",
			&vals![pairs.join(","), field_id],
		)?;
		Ok(())
	}

	pub(super) fn unique_index(
		&self,
		table: &str,
		id: i64,
		field: &str,
	) -> Result<(), DataError> {
		self.db.batch(&format!(
			"CREATE UNIQUE INDEX epi_unique_{id} ON {} ({})",
			q(table),
			q(field)
		))
	}

	/// Change a field's design. Its prompt, rules and choices can change at
	/// any time; its name and type only while the form has no records (so
	/// entered data never changes meaning or disappears).
	pub fn update_field(
		&mut self,
		form: &Form,
		field_id: i64,
		def: &FieldDef,
	) -> Result<(), DataError> {
		let old = form
			.fields
			.iter()
			.find(|f| f.field_id == field_id)
			.ok_or_else(|| {
				DataError::Format(format!("no field {field_id} in {}", form.name))
			})?
			.clone();
		let renamed =
			!def.name.eq_ignore_ascii_case(&old.def.name) || def.name != old.def.name;
		if renamed {
			check_name(&def.name).map_err(DataError::Format)?;
			if form.fields.iter().any(|f| {
				f.field_id != field_id && f.def.name.eq_ignore_ascii_case(&def.name)
			}) {
				return Err(DataError::Format(format!(
					"there is already a field called \"{}\" in {}",
					def.name, form.name
				)));
			}
		}
		let retyped = def.kind != old.def.kind;
		if (renamed || retyped) && self.has_records(form)? {
			return Err(DataError::Format(format!(
				"{} already has records, so {}'s name and type stay as they are (the data would change meaning); add a new field instead",
				form.name, old.def.name
			)));
		}
		check_choices(def)?;
		let table = form.page_table(old.page_id);
		let related_id = self.related_view(form, def)?;
		check_links(form, def)?;
		let tx = self.db.begin()?;
		if old.def.kind == FieldType::Grid {
			let same = !renamed && !retyped;
			self.make_way_for_grid(form, &old, if same { &def.grid } else { &[] })?;
		}
		if old.def.unique && (!def.unique || retyped) {
			self.db.batch(&format!("DROP INDEX epi_unique_{field_id}"))?;
		}
		self.change_data_column(&table, &old.def, def, (renamed, retyped))?;
		if def.unique && (!old.def.unique || retyped) {
			self.unique_index(&table, field_id, &def.name)?;
		}
		if renamed || retyped {
			// an old code table goes with the old name
			let old_code = format!("code{}{}", form.name, old.def.name).to_lowercase();
			self.db.batch(&format!("DROP TABLE IF EXISTS {};", q(&old_code)))?;
		}
		let (list, source, column) = self.store_choices(&form.name, def)?;
		if def.kind == FieldType::Related {
			self.db.exec(
				"UPDATE metaFields SET RelatedViewId = ?1 WHERE FieldId = ?2",
				&vals![related_id, field_id],
			)?;
			if let Some(r) = related_id {
				self.db.exec(
					"UPDATE metaViews SET IsRelatedView = 1 WHERE ViewId = ?1",
					&vals![r],
				)?;
			}
		}
		self.db.exec(
			"UPDATE metaFields SET Name = ?1, PromptText = ?2, FieldTypeId = ?3, IsRequired = ?4, IsReadOnly = ?5, MaxLength = ?6,
                Lower = ?7, Upper = ?8, List = ?9, SourceTableName = ?10, CodeColumnName = ?11, TextColumnName = ?11, ShouldRepeatLast = ?13,
                ControlTopPositionPercentage = CASE WHEN ManualPlacement = 1 THEN ControlTopPositionPercentage ELSE ?14 END,
                ControlLeftPositionPercentage = CASE WHEN ManualPlacement = 1 THEN ControlLeftPositionPercentage ELSE ?15 END WHERE FieldId = ?12",
			&vals![&def.name, &def.prompt, def.kind as i64, def.required, def.read_only, def.max_length, &def.lower, &def.upper, list, source, column, field_id, def.repeat_last, def.top, def.left],
		)?;
		self.write_fonts(field_id, def)?;
		if def.kind == FieldType::Grid {
			let table = grid_table(form, old.page_id, &def.name);
			self.write_grid_design(&form.name, &table, field_id, def)?;
		}
		tx.commit()?;
		if def.kind != FieldType::Grid {
			self.store_fills(&form.name, field_id, def)?;
		}
		if renamed {
			let foreign = self.foreign_check_code(form)?;
			for r in self.rules(form)? {
				let f2 = if r.field.eq_ignore_ascii_case(&old.def.name) {
					def.name.clone()
				} else {
					r.field.clone()
				};
				let e2 = rename_in(&r.expression, &old.def.name, &def.name);
				if f2 != r.field || e2 != r.expression {
					self.db.exec(
						"DELETE FROM metaRules WHERE ViewId = ?1 AND FieldName = ?2 AND Kind = ?3",
						&vals![form.view_id, &r.field, r.kind.name()],
					)?;
					self.put_rule(form.view_id, &f2, r.kind, &e2, &r.message)?;
				}
			}
			let fresh = self.form(&form.name)?;
			self.write_check_code(&fresh, &foreign)?;
		}
		Ok(())
	}

	/// Remove a field. Refused if any record has a value in it.
	pub fn delete_field(&mut self, form: &Form, field_id: i64) -> Result<(), DataError> {
		let f = form
			.fields
			.iter()
			.find(|f| f.field_id == field_id)
			.ok_or_else(|| {
				DataError::Format(format!("no field {field_id} in {}", form.name))
			})?
			.clone();
		let table = form.page_table(f.page_id);
		if f.def.kind == FieldType::Grid && self.values_in(form, field_id)? > 0 {
			return Err(DataError::Format(format!(
				"{} has rows in some records, so it stays",
				f.def.name
			)));
		}
		if f.def.kind.has_data() {
			let used =
				self.db.value(
					&format!(
						"SELECT COUNT(*) FROM {} WHERE {} IS NOT NULL",
						q(&table),
						q(&f.def.name)
					),
					&[],
				)?
				.int()
				.unwrap_or(0);
			if used > 0 {
				return Err(DataError::Format(format!("{} has data in {used} record(s), so it stays; you can hide it later with check code", f.def.name)));
			}
		}
		let foreign = self.foreign_check_code(form)?;
		let tx = self.db.begin()?;
		if f.def.unique {
			self.db.batch(&format!("DROP INDEX epi_unique_{field_id}"))?;
		}
		if f.def.kind.has_data() {
			self.db.batch(&format!(
				"ALTER TABLE {} DROP COLUMN {};",
				q(&table),
				q(&f.def.name)
			))?;
		}
		let code = format!("code{}{}", form.name, f.def.name).to_lowercase();
		self.db.batch(&format!("DROP TABLE IF EXISTS {};", q(&code)))?;
		if f.def.kind == FieldType::Grid {
			self.db.batch(&format!(
				"DROP TABLE IF EXISTS {};",
				q(&grid_table(form, f.page_id, &f.def.name))
			))?;
			if self.db.has_table("metaGridColumns")? {
				self.db.exec(
					"DELETE FROM metaGridColumns WHERE FieldId = ?1",
					&vals![field_id],
				)?;
			}
		}
		self.db.exec("DELETE FROM metaFields WHERE FieldId = ?1", &vals![field_id])?;
		tx.commit()?;
		self.ensure_rules()?;
		self.db.exec(
			"DELETE FROM metaRules WHERE ViewId = ?1 AND FieldName = ?2",
			&vals![form.view_id, &f.def.name],
		)?;
		let fresh = self.form(&form.name)?;
		self.write_check_code(&fresh, &foreign)?;
		Ok(())
	}

	/// Epi Info keeps one paper size and orientation for all pages of a form.
	pub fn set_paper(
		&self,
		form: &mut Form,
		size: (i64, i64),
		landscape: bool,
	) -> Result<(), DataError> {
		let orientation = if landscape { "Landscape" } else { "Portrait" };
		let count = self.db.exec("UPDATE metaViews SET Width = ?1, Height = ?2, Orientation = ?3 WHERE ViewId = ?4",
			&vals![size.0, size.1, orientation, form.view_id])?;
		if count != 1 {
			return Err(DataError::Format("Form no longer exists".into()));
		}
		form.paper = size;
		form.landscape = landscape;
		Ok(())
	}

	/// Store the fonts a field has (those left `None` stay as they are).
	pub(super) fn write_fonts(&self, field_id: i64, def: &FieldDef) -> Result<(), DataError> {
		if let Some(c) = def.background {
			self.db.exec(
				"UPDATE metaFields SET BackgroundColor = ?1 WHERE FieldId = ?2",
				&vals![c as i32 as i64, field_id],
			)?;
		}
		if let Some(f) = &def.prompt_font {
			self.db.exec(
				"UPDATE metaFields SET PromptFontFamily = ?1, PromptFontStyle = ?2, PromptFontSize = ?3 WHERE FieldId = ?4",
				&vals![&f.family, &f.style, f.size, field_id],
			)?;
		}
		if let Some(f) = &def.control_font {
			self.db.exec(
				"UPDATE metaFields SET ControlFontFamily = ?1, ControlFontStyle = ?2, ControlFontSize = ?3 WHERE FieldId = ?4",
				&vals![&f.family, &f.style, f.size, field_id],
			)?;
		}
		Ok(())
	}

	/// Page Setup's default prompt alignment (metaViews.LabelAlign).
	pub fn set_label_align(&self, form: &mut Form, beside: bool) -> Result<(), DataError> {
		let align = if beside { "Horizontal" } else { "Vertical" };
		self.db.exec(
			"UPDATE metaViews SET LabelAlign = ?1 WHERE ViewId = ?2",
			&vals![align, form.view_id],
		)?;
		form.label_beside = beside;
		Ok(())
	}

	/// The fields inside a group box (its List, as Epi Info 7 keeps it).
	pub fn set_group_members(
		&self,
		field: &mut StoredField,
		members: &[String],
	) -> Result<(), DataError> {
		if field.def.kind != FieldType::Group {
			return Err(DataError::Format(format!(
				"{} is not a group",
				field.def.name
			)));
		}
		let mut list = members.join(",");
		if let Some(n) = field.def.group_columns {
			list = format!("{list}||columns={n}");
		}
		self.db.exec(
			"UPDATE metaFields SET List = ?1 WHERE FieldId = ?2",
			&vals![list, field.field_id],
		)?;
		field.def.choices = members.to_vec();
		Ok(())
	}

	/// Background row `id` (0 = none), with its image.
	pub(super) fn background(&self, id: i64) -> Result<Option<Background>, DataError> {
		if id <= 0 || !self.db.has_table("metaBackgrounds")? {
			return Ok(None);
		}
		let rows = self.db.rows(
			"SELECT COALESCE(ImageId, 0), ImageLayout, Color FROM metaBackgrounds WHERE BackgroundId = ?1",
			&vals![id],
		)?;
		let Some(r) = rows.first() else { return Ok(None) };
		let image_id = r[0].int().unwrap_or(0);
		let image = if image_id > 0 && self.db.has_table("metaImages")? {
			self.db.rows(
				"SELECT Image FROM metaImages WHERE ImageId = ?1",
				&vals![image_id],
			)?
			.first()
			.and_then(|r| match &r[0] {
				Val::Blob(b) if !b.is_empty() => Some(b.clone()),
				_ => None,
			})
		} else {
			None
		};
		// .NET keeps Color as a signed 32-bit ARGB; 0 means "no colour"
		let color = r[2].int().filter(|c| *c != 0).map(|c| c as i32 as u32);
		Ok(Some(Background {
			color,
			image,
			layout: r[1].text().unwrap_or_else(|| "None".into()),
		}))
	}

	/// Format > Background for one page: a colour and/or an image, or
	/// `None` for a plain page. Stored in metaBackgrounds / metaImages as
	/// Epi Info 7 does, so its Form Designer shows the same page.
	pub fn set_background(
		&self,
		page_id: i64,
		background: Option<&Background>,
	) -> Result<(), DataError> {
		self.db.batch(
			"CREATE TABLE IF NOT EXISTS metaImages (ImageId INTEGER PRIMARY KEY, Image BLOB, ImageUniqueValue INTEGER);
			 CREATE TABLE IF NOT EXISTS metaBackgrounds (BackgroundId INTEGER PRIMARY KEY, ImageId INTEGER, ImageLayout TEXT, Color INTEGER);",
		)?;
		let tx = self.db.begin()?;
		let old =
			self.db.value(
				"SELECT COALESCE(BackgroundId, 0) FROM metaPages WHERE PageId = ?1",
				&vals![page_id],
			)?
			.int()
			.unwrap_or(0);
		if old > 0 {
			let shared =
				self.db.value(
					"SELECT COUNT(*) FROM metaPages WHERE BackgroundId = ?1",
					&vals![old],
				)?
				.int()
				.unwrap_or(0);
			if shared <= 1 {
				self.db.exec(
					"DELETE FROM metaImages WHERE ImageId = (SELECT ImageId FROM metaBackgrounds WHERE BackgroundId = ?1)",
					&vals![old],
				)?;
				self.db.exec(
					"DELETE FROM metaBackgrounds WHERE BackgroundId = ?1",
					&vals![old],
				)?;
			}
		}
		let mut id = 0;
		if let Some(b) = background.filter(|b| b.color.is_some() || b.image.is_some()) {
			// the next id by hand, as Epi Info 7 does (GetMaxBackgroundId):
			// tables brought in from Access have no key that counts by itself
			let next = |table: &str, column: &str| -> Result<i64, DataError> {
				Ok(self
					.db
					.value(&format!("SELECT COALESCE(MAX({column}), 0) + 1 FROM {table}"), &[])?
					.int()
					.unwrap_or(1))
			};
			let image_id = match &b.image {
				Some(bytes) => {
					let n = next("metaImages", "ImageId")?;
					self.db.exec(
						"INSERT INTO metaImages (ImageId, Image) VALUES (?1, ?2)",
						&vals![n, bytes.clone()],
					)?;
					Some(n)
				}
				None => None,
			};
			let color = b.color.map(|c| c as i32 as i64);
			id = next("metaBackgrounds", "BackgroundId")?;
			self.db.exec(
				"INSERT INTO metaBackgrounds (BackgroundId, ImageId, ImageLayout, Color) VALUES (?1, ?2, ?3, ?4)",
				&vals![id, image_id, &b.layout, color],
			)?;
		}
		self.db.exec(
			"UPDATE metaPages SET BackgroundId = ?1 WHERE PageId = ?2",
			&vals![id, page_id],
		)?;
		tx.commit()
	}

	/// Save just the design coordinates. Tab order and record values are separate.
	pub fn position_field(
		&self,
		field: &mut StoredField,
		prompt: (f64, f64),
		control: (f64, f64),
	) -> Result<(), DataError> {
		self.position_and_size(field, prompt, control, (field.def.width, field.def.height))
	}

	pub fn position_and_size(
		&self,
		field: &mut StoredField,
		prompt: (f64, f64),
		control: (f64, f64),
		size: (f64, f64),
	) -> Result<(), DataError> {
		if ![size.0, size.1].iter().all(|x| x.is_finite() && *x > 0.0 && *x <= 1.0) {
			return Err(DataError::Format("Invalid field size".into()));
		}
		if ![prompt.0, prompt.1, control.0, control.1]
			.into_iter()
			.all(|n| (0.0..=1.0).contains(&n))
		{
			return Err(DataError::Format("Position is outside the page".into()));
		}
		let count = self.db.exec(
			"UPDATE metaFields SET ManualPlacement = 1, PromptLeftPositionPercentage = ?1,
			 PromptTopPositionPercentage = ?2, ControlLeftPositionPercentage = ?3,
			 ControlTopPositionPercentage = ?4, ControlWidthPercentage = ?7, ControlHeightPercentage = ?8 WHERE FieldId = ?5 AND PageId = ?6",
			&vals![prompt.0, prompt.1, control.0, control.1, field.field_id, field.page_id, size.0, size.1],
		)?;
		if count != 1 {
			return Err(DataError::Format(
				"The field no longer exists on this page".into(),
			));
		}
		(field.def.width, field.def.height) = size;
		field.def.prompt_position = Some(prompt);
		(field.def.left, field.def.top) = control;
		Ok(())
	}

	/// Restore just the canvas geometry, including a legacy field's automatic position.
	pub fn restore_layout(&self, target: &StoredField) -> Result<(), DataError> {
		let f = &target.def;
		let (px, py) = f.prompt_position.unwrap_or(((f.left - 0.25).max(0.0), f.top));
		let n = self.db.exec("UPDATE metaFields SET ManualPlacement = ?1, PromptLeftPositionPercentage = ?2,
			PromptTopPositionPercentage = ?3, ControlLeftPositionPercentage = ?4, ControlTopPositionPercentage = ?5,
			ControlWidthPercentage = ?6, ControlHeightPercentage = ?7 WHERE FieldId = ?8 AND PageId = ?9",
			&vals![i64::from(f.prompt_position.is_some()), px, py, f.left, f.top, f.width, f.height, target.field_id, target.page_id])?;
		if n != 1 {
			return Err(DataError::Format(
				"Field no longer exists on this page".into(),
			));
		}
		Ok(())
	}

	/// Move a field one place up or down within its page.
	pub fn move_field(
		&mut self,
		form: &Form,
		field_id: i64,
		up: bool,
	) -> Result<(), DataError> {
		let f = form
			.fields
			.iter()
			.find(|f| f.field_id == field_id)
			.ok_or_else(|| DataError::Format(format!("no field {field_id}")))?;
		let mut on_page: Vec<i64> = form
			.fields
			.iter()
			.filter(|x| x.page_id == f.page_id)
			.map(|x| x.field_id)
			.collect();
		let i = on_page.iter().position(|&x| x == field_id).expect("on its page");
		let j = if up {
			i.checked_sub(1)
		} else {
			(i + 1 < on_page.len()).then_some(i + 1)
		};
		let Some(j) = j else { return Ok(()) };
		on_page.swap(i, j);
		self.write_tab_order(f.page_id, &on_page, false)
	}

	/// Move one field to a numbered position, preserving the order of its neighbours.
	pub fn set_tab_position(
		&mut self,
		form: &Form,
		field: &StoredField,
		position: usize,
	) -> Result<(), DataError> {
		let mut ids: Vec<_> = form
			.fields
			.iter()
			.filter(|f| f.page_id == field.page_id)
			.map(|f| f.field_id)
			.collect();
		let old = ids
			.iter()
			.position(|id| *id == field.field_id)
			.ok_or_else(|| DataError::Format("Field no longer exists".into()))?;
		if position >= ids.len() {
			return Err(DataError::Format("Tab position is outside the page".into()));
		}
		ids.remove(old);
		ids.insert(position, field.field_id);
		self.write_tab_order(field.page_id, &ids, true)
	}

	pub(super) fn write_tab_order(
		&mut self,
		page: i64,
		on_page: &[i64],
		preserve_layout: bool,
	) -> Result<(), DataError> {
		let tx = self.db.begin()?;
		if preserve_layout {
			self.db.exec(
				"UPDATE metaFields SET LayoutIndex = COALESCE(TabIndex, 0) WHERE PageId = ?1 AND LayoutIndex IS NULL",
				&vals![page],
			)?;
		}
		for (k, id) in on_page.iter().enumerate() {
			let count = self.db.exec(
				"UPDATE metaFields SET TabIndex = ?1 WHERE FieldId = ?2 AND PageId = ?3",
				&vals![k as i64 + 1, *id, page],
			)?;
			if count != 1 {
				return Err(DataError::Format(
					"Field no longer exists on this page".into(),
				));
			}
		}
		tx.commit()?;
		Ok(())
	}

	pub fn rename_page(&mut self, page_id: i64, name: &str) -> Result<(), DataError> {
		if name.trim().is_empty() {
			return Err(DataError::Format("a page needs a name".into()));
		}
		self.db.exec(
			"UPDATE metaPages SET Name = ?1 WHERE PageId = ?2",
			&vals![name.trim(), page_id],
		)?;
		Ok(())
	}

	/// Remove an empty page (not the form's only one).
	pub fn delete_page(&mut self, form: &Form, page_id: i64) -> Result<(), DataError> {
		if form.pages.len() <= 1 {
			return Err(DataError::Format("a form keeps at least one page".into()));
		}
		if form.fields.iter().any(|f| f.page_id == page_id) {
			return Err(DataError::Format(
				"move or delete the page's fields first".into(),
			));
		}
		let tx = self.db.begin()?;
		self.db.batch(&format!("DROP TABLE IF EXISTS {};", q(&form.page_table(page_id))))?;
		self.db.exec("DELETE FROM metaPages WHERE PageId = ?1", &vals![page_id])?;
		let rest: Vec<i64> = form
			.pages
			.iter()
			.filter(|p| p.page_id != page_id)
			.map(|p| p.page_id)
			.collect();
		for (k, id) in rest.iter().enumerate() {
			self.db.exec(
				"UPDATE metaPages SET Position = ?1 WHERE PageId = ?2",
				&vals![k as i64, *id],
			)?;
		}
		tx.commit()?;
		Ok(())
	}

	/// How many records have a value in a field.
	pub fn values_in(&self, form: &Form, field_id: i64) -> Result<usize, DataError> {
		let f = form
			.fields
			.iter()
			.find(|f| f.field_id == field_id)
			.ok_or_else(|| DataError::Format(format!("no field {field_id}")))?;
		if f.def.kind == FieldType::Grid {
			return Ok(match self.db.table(&grid_table(form, f.page_id, &f.def.name))? {
				Some(t) => self
					.db
					.value(&format!("SELECT COUNT(DISTINCT FKEY) FROM {}", q(&t)), &[])?
					.int()
					.unwrap_or(0) as usize,
				None => 0,
			});
		}
		if !f.def.kind.has_data() {
			return Ok(0);
		}
		let n =
			self.db.value(
				&format!(
					"SELECT COUNT(*) FROM {} WHERE {} IS NOT NULL",
					q(&form.page_table(f.page_id)),
					q(&f.def.name)
				),
				&[],
			)?
			.int()
			.unwrap_or(0);
		Ok(n as usize)
	}

	/// Remove a field together with whatever was entered in it. Cannot be
	/// undone (ask first).
	pub fn delete_field_and_data(
		&mut self,
		form: &Form,
		field_id: i64,
	) -> Result<(), DataError> {
		let f = form
			.fields
			.iter()
			.find(|f| f.field_id == field_id)
			.ok_or_else(|| DataError::Format(format!("no field {field_id}")))?
			.clone();
		if f.def.kind.has_data() {
			self.db.exec(
				&format!(
					"UPDATE {} SET {} = NULL",
					q(&form.page_table(f.page_id)),
					q(&f.def.name)
				),
				&[],
			)?;
		}
		if f.def.kind == FieldType::Grid {
			if let Some(t) = self.db.table(&grid_table(form, f.page_id, &f.def.name))? {
				self.db.exec(&format!("DELETE FROM {}", q(&t)), &[])?;
			}
		}
		self.delete_field(form, field_id)
	}

	/// Remove a form: its fields, pages, records and data tables. Cannot be
	/// undone (ask first).
	pub fn delete_form(&mut self, form: &Form) -> Result<(), DataError> {
		self.ensure_rules()?;
		let tx = self.db.begin()?;
		for f in &form.fields {
			let code = format!("code{}{}", form.name, f.def.name).to_lowercase();
			self.db.batch(&format!("DROP TABLE IF EXISTS {};", q(&code)))?;
			if f.def.kind == FieldType::Grid {
				self.db.batch(&format!(
					"DROP TABLE IF EXISTS {};",
					q(&grid_table(form, f.page_id, &f.def.name))
				))?;
			}
		}
		for p in &form.pages {
			self.db.batch(&format!(
				"DROP TABLE IF EXISTS {};",
				q(&form.page_table(p.page_id))
			))?;
		}
		self.db.batch(&format!("DROP TABLE IF EXISTS {};", q(&form.name)))?;
		self.db.exec("DELETE FROM metaFields WHERE ViewId = ?1", &vals![form.view_id])?;
		self.db.exec("DELETE FROM metaPages WHERE ViewId = ?1", &vals![form.view_id])?;
		self.db.exec("DELETE FROM metaViews WHERE ViewId = ?1", &vals![form.view_id])?;
		self.db.exec("DELETE FROM metaRules WHERE ViewId = ?1", &vals![form.view_id])?;
		tx.commit()?;
		Ok(())
	}
}
