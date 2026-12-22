use crate::db::{Db, Val};
use crate::project::{q, txt, Form};
use crate::DataError;
use std::collections::BTreeMap;

pub(super) const SCHEMA: &str = "CREATE TABLE SiebenSendLog (
	GlobalRecordId TEXT PRIMARY KEY, Agreed TEXT, Attempted TEXT, NeedsCheck INTEGER NOT NULL DEFAULT 0)";

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Record {
	pub(super) status: i64,
	pub(super) saved_at: Option<String>,
	pub(super) answers: BTreeMap<String, Val>,
}

pub(super) fn read_records(db: &Db, form: &Form) -> Result<BTreeMap<String, Record>, DataError> {
	let rows = db.rows(
		&format!(
			"SELECT GlobalRecordId, COALESCE(RECSTATUS, 1), LastSaveTime FROM {}",
			q(&form.name)
		),
		&[],
	)?;
	let mut records: BTreeMap<_, _> = rows
		.into_iter()
		.map(|r| {
			(
				txt(&r[0]),
				Record {
					status: r[1].int().unwrap_or(1),
					saved_at: r[2]
						.text()
						.filter(|time| !time.trim().is_empty()),
					answers: BTreeMap::new(),
				},
			)
		})
		.collect();
	for page in &form.pages {
		let fields: Vec<_> = form
			.fields
			.iter()
			.filter(|f| f.page_id == page.page_id && f.def.kind.has_data())
			.map(|f| f.def.name.clone())
			.collect();
		if fields.is_empty() {
			continue;
		}
		let columns = fields.iter().map(|f| q(f)).collect::<Vec<_>>().join(", ");
		let table = q(&form.page_table(page.page_id));
		for row in
			db.rows(&format!("SELECT GlobalRecordId, {columns} FROM {table}"), &[])?
		{
			if let Some(record) = records.get_mut(&txt(&row[0])) {
				record.answers.extend(fields
					.iter()
					.cloned()
					.zip(row.into_iter().skip(1)));
			}
		}
	}
	Ok(records)
}
