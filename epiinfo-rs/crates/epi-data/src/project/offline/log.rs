use super::grids;
use crate::db::{Db, Val};
use crate::project::{grid_table, q, records, txt, Form, StoredField};
use crate::DataError;
use std::collections::BTreeMap;

pub(super) const SCHEMA: &str = "CREATE TABLE SiebenSendLog (
	GlobalRecordId TEXT PRIMARY KEY, Agreed TEXT, Attempted TEXT, NeedsCheck INTEGER NOT NULL DEFAULT 0, Batch TEXT)";

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Record {
	pub(super) status: i64,
	pub(super) saved_at: Option<String>,
	pub(super) fkey: Option<String>,
	pub(super) answers: BTreeMap<String, Val>,
	#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
	pub(super) grids: BTreeMap<String, Vec<GridRow>>,
}

/// One active row of a grid, with its filled cells by column name.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct GridRow {
	pub(super) row_id: Option<String>,
	pub(super) global_id: Option<String>,
	pub(super) cells: BTreeMap<String, Val>,
}

type Records = BTreeMap<String, Record>;

pub(super) fn read_records(db: &Db, form: &Form) -> Result<Records, DataError> {
	read_batch(db, form, "", &[], false)
}

pub(super) fn read_selected(
	db: &Db,
	form: &Form,
	ids: impl Iterator<Item = String>,
	lock: bool,
) -> Result<Records, DataError> {
	let ids: Vec<_> = ids.map(Val::Text).collect();
	let mut records = Records::new();
	for params in ids.chunks(400) {
		let marks =
			(1..=params.len()).map(|i| format!("?{i}")).collect::<Vec<_>>().join(", ");
		let filter = format!("WHERE GlobalRecordId IN ({marks})");
		records.extend(read_batch(db, form, &filter, params, lock)?);
	}
	Ok(records)
}

/// Records by ID with their answers from every page. `lock` keeps others from
/// changing them on the server until the transaction ends.
fn read_batch(
	db: &Db,
	form: &Form,
	filter: &str,
	params: &[Val],
	lock: bool,
) -> Result<Records, DataError> {
	let locking = if lock { db.locking(" FOR UPDATE") } else { "" };
	let rows = db.rows(
		&format!(
			"SELECT GlobalRecordId, COALESCE(RECSTATUS, 1), LastSaveTime, NULLIF(FKEY, '') FROM {} \
		{filter} ORDER BY GlobalRecordId{locking}",
			q(&form.name)
		),
		params,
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
					fkey: r[3].text(),
					answers: BTreeMap::new(),
					grids: BTreeMap::new(),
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
		for row in db.rows(
			&format!("SELECT GlobalRecordId, {columns} FROM {table} {filter}"),
			params,
		)? {
			if let Some(record) = records.get_mut(&txt(&row[0])) {
				record.answers.extend(fields
					.iter()
					.cloned()
					.zip(row.into_iter().skip(1)));
			}
		}
	}
	let owners = format!("SELECT GlobalRecordId FROM {} {filter}", q(&form.name));
	read_grids(db, form, &owners, params, &mut records)?;
	Ok(records)
}

/// Add their grid rows to the records. A row belongs to its record by FKEY.
fn read_grids(
	db: &Db,
	form: &Form,
	owners: &str,
	params: &[Val],
	records: &mut Records,
) -> Result<(), DataError> {
	for field in grids(form) {
		let name = &field.def.name;
		let table = grid_table(form, field.page_id, name);
		let cols = cell_columns(db, &table, field)?;
		let sql = format!(
			"SELECT FKEY, UniqueRowId, GlobalRecordId{} FROM {} WHERE FKEY IN ({owners}) AND COALESCE(RECSTATUS, 1) <> 0 ORDER BY UniqueKey",
			select_cells(&cols), q(&table)
		);
		for row in db.rows(&sql, params)? {
			if let Some(record) = records.get_mut(&txt(&row[0])) {
				let cells = field
					.def
					.grid
					.iter()
					.zip(row.iter().skip(3))
					.filter(|(_, v)| **v != Val::Null)
					.map(|(c, v)| (c.name.clone(), v.clone()))
					.collect();
				record.grids.entry(name.clone()).or_default().push(GridRow {
					row_id: row[1].text(),
					global_id: row[2].text(),
					cells,
				});
			}
		}
	}
	Ok(())
}

/// The quoted columns of a grid's cells, in the order of the form.
pub(super) fn cell_columns(
	db: &Db,
	table: &str,
	field: &StoredField,
) -> Result<Vec<String>, DataError> {
	let mut cols = records::grid_columns(db, table, field)?;
	cols.truncate(field.def.grid.len());
	Ok(cols)
}

pub(super) fn select_cells(cols: &[String]) -> String {
	cols.iter().map(|c| format!(", {c}")).collect()
}

pub(super) fn grid_rows<'a>(record: Option<&'a Record>, name: &str) -> &'a [GridRow] {
	record.and_then(|r| r.grids.get(name)).map_or(&[], Vec::as_slice)
}

pub(super) fn same_cells(a: &[GridRow], b: &[GridRow]) -> bool {
	a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.cells == b.cells)
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct LogEntry {
	pub(super) agreed: Option<Record>,
	pub(super) attempted: Option<Record>,
	pub(super) needs_check: bool,
	pub(super) batch: Option<String>,
	/// Versions that went to the base in files, the oldest first.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub(super) attempts: Vec<Record>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Pending {
	pub(super) form: String,
	pub(super) id: String,
	pub(super) local: Record,
	pub(super) log: LogEntry,
}

impl Record {
	pub(super) fn same_answers(&self, other: &Self) -> bool {
		self.status == other.status
			&& self.fkey == other.fkey
			&& self.answers == other.answers
			&& self.grids.len() == other.grids.len()
			&& self.grids
				.iter()
				.all(|(name, rows)| same_cells(rows, grid_rows(Some(other), name)))
	}
}

/// The records of these forms that the base does not have yet, in the order
/// of the forms.
pub(super) fn pending(db: &Db, forms: &[Form]) -> Result<Vec<Pending>, DataError> {
	let mut history = BTreeMap::new();
	for row in db.rows(
		"SELECT GlobalRecordId, Agreed, Attempted, NeedsCheck, Batch FROM SiebenSendLog",
		&[],
	)? {
		history.insert(
			txt(&row[0]),
			LogEntry {
				agreed: decode(&row[1])?,
				attempted: decode(&row[2])?,
				needs_check: row[3].int() == Some(1),
				batch: row[4].text(),
				attempts: Vec::new(),
			},
		);
	}
	let mut attempts = super::packet::attempts(db)?;
	let mut pending = Vec::new();
	for form in forms {
		for (id, local) in read_records(db, form)? {
			let mut log = history.remove(&id).unwrap_or_default();
			log.attempts = attempts.remove(&id).unwrap_or_default();
			let unchanged =
				log.agreed.as_ref().is_some_and(|base| base.same_answers(&local));
			let settled = log.attempted.is_none() && log.attempts.is_empty();
			let sent = unchanged && settled && !log.needs_check;
			if local.status != 0 && !sent {
				pending.push(Pending { form: form.name.clone(), id, local, log });
			}
		}
	}
	Ok(pending)
}

pub(super) fn decode(value: &Val) -> Result<Option<Record>, DataError> {
	value.text()
		.map(|text| {
			serde_json::from_str(&text).map_err(|_| {
				DataError::Format("The local send log could not be read.".into())
			})
		})
		.transpose()
}
