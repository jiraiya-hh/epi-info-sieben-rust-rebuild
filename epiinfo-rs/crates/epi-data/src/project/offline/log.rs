use crate::db::{Db, Val};
use crate::project::{q, txt, Form};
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
	let locking = if lock { " FOR UPDATE" } else { "" };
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
	Ok(records)
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct LogEntry {
	pub(super) agreed: Option<Record>,
	pub(super) attempted: Option<Record>,
	pub(super) needs_check: bool,
	pub(super) batch: Option<String>,
}

#[derive(Debug, PartialEq)]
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
			},
		);
	}
	let mut pending = Vec::new();
	for form in forms {
		for (id, local) in read_records(db, form)? {
			let log = history.remove(&id).unwrap_or_default();
			let unchanged =
				log.agreed.as_ref().is_some_and(|base| base.same_answers(&local));
			let sent = unchanged && log.attempted.is_none() && !log.needs_check;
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
