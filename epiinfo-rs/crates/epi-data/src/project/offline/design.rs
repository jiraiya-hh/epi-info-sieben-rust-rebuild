use super::{encode, insert_rows};
use crate::db::Val;
use crate::project::{q, txt, FieldType, Form, Project, RULES};
use crate::{vals, DataError};
use sha1::{Digest, Sha1};

#[derive(serde::Serialize)]
struct Table {
	name: String,
	columns: Vec<String>,
	rows: Vec<Vec<Val>>,
}

#[derive(serde::Serialize)]
pub(super) struct Design {
	tables: Vec<Table>,
	unique: Vec<i64>,
}

impl Design {
	pub(super) fn read(project: &Project, form: &Form) -> Result<Self, DataError> {
		let mut tables = Vec::new();
		let id = form.view_id;
		for (name, order) in [
			("metaViews", "ViewId"),
			("metaPages", "Position, PageId"),
			("metaFields", "PageId, TabIndex, FieldId"),
			("metaRules", "lower(FieldName), Kind"),
		] {
			if name != "metaRules" || project.db.has_table(name)? {
				let sql = format!(
					"SELECT * FROM {name} WHERE ViewId = {id} ORDER BY {order}"
				);
				let table = read_table(project, name, &sql)?;
				if name != "metaRules" || !table.rows.is_empty() {
					tables.push(table);
				}
			}
		}
		if form.pages.iter().any(|page| page.background.is_some()) {
			let sql = format!("SELECT * FROM metaBackgrounds WHERE BackgroundId IN 				(SELECT BackgroundId FROM metaPages WHERE ViewId = {id}) ORDER BY BackgroundId");
			tables.push(read_table(project, "metaBackgrounds", &sql)?);
		}
		let choices = project.db.rows("SELECT DISTINCT SourceTableName FROM metaFields WHERE ViewId = ?1 			AND SourceTableName IS NOT NULL AND SourceTableName <> '' ORDER BY SourceTableName", &vals![id])?;
		for row in choices {
			let name = txt(&row[0]);
			// Choice tables use the order in which choices were entered, as in load_form.
			tables.push(read_table(
				project,
				&name,
				&format!("SELECT * FROM {}", q(&name)),
			)?);
		}
		let mut unique: Vec<_> =
			form.fields.iter().filter(|f| f.def.unique).map(|f| f.field_id).collect();
		unique.sort_unstable();
		Ok(Self { tables, unique })
	}

	pub(super) fn fingerprint(&self) -> Result<String, DataError> {
		Ok(format!("{:x}", Sha1::digest(encode(self)?)))
	}

	pub(super) fn remove(&self, project: &Project) -> Result<(), DataError> {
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
				"metaBackgrounds" => project.db.batch("CREATE TABLE metaBackgrounds 					(BackgroundId INTEGER PRIMARY KEY, ImageId INTEGER, ImageLayout TEXT, Color INTEGER)")?,
				_ => {
					let columns = table.columns.iter().map(|c| format!("{} TEXT", q(c)))
						.collect::<Vec<_>>().join(", ");
					project.db.batch(&format!("CREATE TABLE {} ({columns})", q(&table.name)))?;
				}
			}
			insert_rows(&project.db, &table.name, &table.columns, &table.rows)?;
		}
		let name = project.form_names()?.remove(0);
		let form = project.form(&name)?;
		for field in form.fields.iter().filter(|f| self.unique.contains(&f.field_id)) {
			project.unique_index(
				&form.page_table(field.page_id),
				field.field_id,
				&field.def.name,
			)?;
		}
		Ok(())
	}
}

fn read_table(project: &Project, name: &str, sql: &str) -> Result<Table, DataError> {
	let (mut columns, rows) = project.db.table_rows(sql)?;
	if matches!(
		name,
		"metaViews" | "metaPages" | "metaFields" | "metaRules" | "metaBackgrounds"
	) {
		columns.iter_mut().for_each(|c| c.make_ascii_lowercase());
	}
	Ok(Table { name: name.to_owned(), columns, rows })
}

/// Refuse a form that a local copy cannot hold: images, grids, attachments, or a
/// link to or from another form.
pub(super) fn check_supported(project: &Project, form: &Form) -> Result<(), DataError> {
	let blocker = |feature: &str| {
		DataError::Format(format!(
			"Cannot take a local copy of {} because it has {feature}.",
			form.name
		))
	};
	for field in &form.fields {
		let feature = match field.def.kind {
			FieldType::Image => "an image field",
			FieldType::Related => "a related form (FKEY)",
			FieldType::Grid => "a grid",
			_ => continue,
		};
		return Err(blocker(&format!("{feature} named {}", field.def.name)));
	}
	if form.pages.iter().any(|p| p.background.as_ref().is_some_and(|b| b.image.is_some())) {
		return Err(blocker("a page background image"));
	}
	let tables = std::iter::once(form.name.clone())
		.chain(form.pages.iter().map(|p| form.page_table(p.page_id)));
	for name in tables {
		let attachment = project.db.value("SELECT column_name FROM information_schema.columns 			WHERE table_schema = current_schema() AND table_name = ?1 AND data_type = 'bytea' LIMIT 1", &vals![name])?;
		if let Some(column) = attachment.text() {
			return Err(blocker(&format!("an attachment column named {column}")));
		}
	}
	let related = project.db.row("SELECT 1 FROM metaViews WHERE ViewId = ?1 AND IsRelatedView <> 0 		UNION ALL SELECT 1 FROM metaFields WHERE RelatedViewId = ?1 LIMIT 1", &vals![form.view_id])?;
	let linked = project.db.row(
		&format!(
			"SELECT 1 FROM {} WHERE NULLIF(FKEY, '') IS NOT NULL LIMIT 1",
			q(&form.name)
		),
		&[],
	)?;
	if related.is_some() || linked.is_some() {
		return Err(blocker("a related form (FKEY)"));
	}
	Ok(())
}
