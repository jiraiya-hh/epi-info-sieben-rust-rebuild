use super::{encode, grids, insert_rows};
use crate::db::Val;
use crate::project::{grid_table, q, txt, FieldType, Form, Project, RULES};
use crate::{vals, DataError};
use sha1::{Digest, Sha1};

#[derive(serde::Serialize, serde::Deserialize)]
struct Table {
	name: String,
	columns: Vec<String>,
	rows: Vec<Vec<Val>>,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct Design {
	tables: Vec<Table>,
	unique: Vec<i64>,
}

impl Design {
	/// The design of these forms. For one form alone it must stay as it is:
	/// clinics hold fingerprints of it.
	pub(super) fn read(project: &Project, forms: &[Form]) -> Result<Self, DataError> {
		let mut tables = Vec::new();
		let ids: Vec<String> = forms.iter().map(|f| f.view_id.to_string()).collect();
		let ids = ids.join(", ");
		for (name, order) in [
			("metaViews", "ViewId"),
			("metaPages", "Position, PageId"),
			("metaFields", "PageId, TabIndex, FieldId"),
			("metaRules", rules_order(forms)),
		] {
			if name != "metaRules" || project.db.has_table(name)? {
				let sql = format!(
					"SELECT * FROM {name} WHERE ViewId IN ({ids}) ORDER BY {order}"
				);
				let table = read_table(project, name, &sql)?;
				if name != "metaRules" || !table.rows.is_empty() {
					tables.push(table);
				}
			}
		}
		if forms.iter().flat_map(|f| &f.pages).any(|page| page.background.is_some()) {
			let sql = format!("SELECT * FROM metaBackgrounds WHERE BackgroundId IN (SELECT BackgroundId FROM metaPages WHERE ViewId IN ({ids})) ORDER BY BackgroundId");
			tables.push(read_table(project, "metaBackgrounds", &sql)?);
		}
		let grid_ids = forms
			.iter()
			.flat_map(grids)
			.map(|f| f.field_id.to_string())
			.collect::<Vec<_>>()
			.join(", ");
		let grid_choices = if grid_ids.is_empty() {
			String::new()
		} else {
			let columns = project
				.db
				.columns("metaGridColumns")?
				.into_iter()
				.filter(|c| !c.eq_ignore_ascii_case("GridColumnId"))
				.map(|c| q(&c))
				.collect::<Vec<_>>()
				.join(", ");
			let sql = format!("SELECT {columns} FROM metaGridColumns WHERE FieldId IN ({grid_ids}) ORDER BY FieldId, Position, GridColumnId");
			tables.push(read_table(project, "metaGridColumns", &sql)?);
			format!(" UNION SELECT SourceTableName FROM metaGridColumns WHERE FieldId IN ({grid_ids}) AND SourceTableName IS NOT NULL AND SourceTableName <> ''")
		};
		let choices = project.db.rows(&format!("SELECT DISTINCT SourceTableName FROM metaFields WHERE ViewId IN ({ids}) AND SourceTableName IS NOT NULL AND SourceTableName <> ''{grid_choices} ORDER BY SourceTableName"), &[])?;
		for row in choices {
			let name = txt(&row[0]);
			// Choice tables use the order in which choices were entered, as in load_form.
			tables.push(read_table(
				project,
				&name,
				&format!("SELECT * FROM {}", q(&name)),
			)?);
		}
		let mut unique: Vec<_> = forms
			.iter()
			.flat_map(|f| &f.fields)
			.filter(|f| f.def.unique)
			.map(|f| f.field_id)
			.collect();
		unique.sort_unstable();
		Ok(Self { tables, unique })
	}

	pub(super) fn fingerprint(&self) -> Result<String, DataError> {
		Ok(format!("{:x}", Sha1::digest(encode(self)?)))
	}

	pub(super) fn remove(&self, project: &Project, forms: &[Form]) -> Result<(), DataError> {
		for form in forms {
			for field in grids(form) {
				let table = grid_table(form, field.page_id, &field.def.name);
				project.db.batch(&format!("DROP TABLE {}", q(&table)))?;
			}
		}
		for table in self.tables.iter().rev() {
			if matches!(
				table.name.as_str(),
				"metaViews" | "metaPages" | "metaFields" | "metaRules"
			) {
				project.db.batch(&format!("DELETE FROM {}", q(&table.name)))?;
			} else {
				project.db.batch(&format!("DROP TABLE {}", q(&table.name)))?;
			}
		}
		Ok(())
	}

	pub(super) fn install(&self, project: &Project) -> Result<(), DataError> {
		for table in &self.tables {
			match table.name.as_str() {
				"metaViews" | "metaPages" | "metaFields" => {}
				"metaRules" => project.db.batch(RULES)?,
				"metaGridColumns" => project.create_grid_metadata()?,
				"metaBackgrounds" => project.db.batch("CREATE TABLE metaBackgrounds (BackgroundId INTEGER PRIMARY KEY, ImageId INTEGER, ImageLayout TEXT, Color INTEGER)")?,
				_ => {
					let columns = table.columns.iter().map(|c| format!("{} TEXT", q(c)))
						.collect::<Vec<_>>().join(", ");
					project.db.batch(&format!("CREATE TABLE {} ({columns})", q(&table.name)))?;
				}
			}
			insert_rows(&project.db, &table.name, &table.columns, &table.rows)?;
		}
		for name in project.form_names()? {
			let form = project.form(&name)?;
			for field in grids(&form) {
				let table = grid_table(&form, field.page_id, &field.def.name);
				project.create_grid_table(&table, &field.def)?;
			}
			for field in
				form.fields.iter().filter(|f| self.unique.contains(&f.field_id))
			{
				project.unique_index(
					&form.page_table(field.page_id),
					field.field_id,
					&field.def.name,
				)?;
			}
		}
		Ok(())
	}
}

/// Rules of several forms may be for fields of the same name.
fn rules_order(forms: &[Form]) -> &'static str {
	if forms.len() == 1 {
		"lower(FieldName), Kind"
	} else {
		"ViewId, lower(FieldName), Kind"
	}
}

fn read_table(project: &Project, name: &str, sql: &str) -> Result<Table, DataError> {
	let (mut columns, rows) = project.db.table_rows(sql)?;
	if matches!(
		name,
		"metaViews"
			| "metaPages" | "metaFields"
			| "metaRules" | "metaBackgrounds"
			| "metaGridColumns"
	) {
		columns.iter_mut().for_each(|c| c.make_ascii_lowercase());
	}
	Ok(Table { name: name.to_owned(), columns, rows })
}

/// Refuse forms that a local copy cannot hold: images or attachments.
pub(super) fn check_supported(project: &Project, forms: &[Form]) -> Result<(), DataError> {
	forms.iter().try_for_each(|form| check_form(project, form))
}

fn check_form(project: &Project, form: &Form) -> Result<(), DataError> {
	let blocker = |feature: &str| {
		DataError::Format(format!(
			"Cannot take a local copy of {} because it has {feature}.",
			form.name
		))
	};
	for field in &form.fields {
		let feature = match field.def.kind {
			FieldType::Image => "an image field",
			FieldType::Grid => {
				check_grid_table(project, form, field)?;
				continue;
			}
			_ => continue,
		};
		return Err(blocker(&format!("{feature} named {}", field.def.name)));
	}
	if form.pages.iter().any(|p| p.background.as_ref().is_some_and(|b| b.image.is_some())) {
		return Err(blocker("a page background image"));
	}
	// a project file holds pictures in image fields only; those are done
	if !project.is_shared() {
		return Ok(());
	}
	let tables = std::iter::once(form.name.clone())
		.chain(form.pages.iter().map(|p| form.page_table(p.page_id)));
	for name in tables {
		let attachment = project.db.value("SELECT column_name FROM information_schema.columns WHERE table_schema = current_schema() AND table_name = ?1 AND data_type = 'bytea' LIMIT 1", &vals![name])?;
		if let Some(column) = attachment.text() {
			return Err(blocker(&format!("an attachment column named {column}")));
		}
	}
	Ok(())
}

pub(super) fn check_grid_table(
	project: &Project,
	form: &Form,
	field: &crate::project::StoredField,
) -> Result<String, DataError> {
	let table = grid_table(form, field.page_id, &field.def.name);
	if !project.db.has_table(&table)? {
		return Err(DataError::GridTableMissing(field.def.name.clone()));
	}
	Ok(table)
}
