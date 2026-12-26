//! Forms that belong together: a form, the forms its buttons open, and the
//! forms that open it. A local copy always holds all of them, so that a record
//! never travels without the one it belongs to.

use crate::db::{Db, Val};
use crate::project::{q, txt, Form, Project};
use crate::DataError;
use std::collections::{BTreeMap, BTreeSet};

/// The form and all forms linked with it, those above first.
pub(super) fn family(project: &Project, name: &str) -> Result<Vec<Form>, DataError> {
	let first = project.load_form(name)?;
	let links: Vec<(i64, i64)> = project
		.db
		.rows(
			"SELECT DISTINCT ViewId, RelatedViewId FROM metaFields WHERE RelatedViewId IS NOT NULL",
			&[],
		)?
		.iter()
		.filter_map(|row| Some((row[0].int()?, row[1].int()?)))
		.collect();
	let mut names = BTreeMap::new();
	for row in project.db.rows("SELECT ViewId, Name FROM metaViews", &[])? {
		names.insert(row[0].int().unwrap_or_default(), txt(&row[1]));
	}
	let mut forms = Vec::new();
	for id in parents_first(first.view_id, &links) {
		// a button may name a form that is gone
		if let Some(name) = names.get(&id) {
			forms.push(project.load_form(name)?);
		}
	}
	Ok(forms)
}

/// All views linked with `first`, in the order they can be written.
fn parents_first(first: i64, links: &[(i64, i64)]) -> Vec<i64> {
	let mut left = BTreeSet::from([first]);
	loop {
		let more: Vec<i64> = links
			.iter()
			.filter(|(from, to)| left.contains(from) != left.contains(to))
			.flat_map(|(from, to)| [*from, *to])
			.collect();
		if more.is_empty() {
			break;
		}
		left.extend(more);
	}
	let mut order = Vec::new();
	while let Some(any) = left.first().copied() {
		let waits = |id: &i64| {
			links.iter().any(|(from, to)| to == id && from != id && left.contains(from))
		};
		// forms that open each other in a circle: begin somewhere
		let next = left.iter().copied().find(|id| !waits(id)).unwrap_or(any);
		left.remove(&next);
		order.push(next);
	}
	order
}

/// Which of these records are in one of the forms and not deleted. `lock`
/// keeps others from deleting them until the transaction ends.
pub(super) fn alive(
	db: &Db,
	forms: &[Form],
	ids: &BTreeSet<String>,
	lock: bool,
) -> Result<BTreeSet<String>, DataError> {
	let locking = if lock { db.locking(" FOR SHARE") } else { "" };
	let ids: Vec<Val> = ids.iter().cloned().map(Val::Text).collect();
	let mut alive = BTreeSet::new();
	for form in forms {
		for some in ids.chunks(400) {
			let marks = (1..=some.len()).map(|i| format!("?{i}")).collect::<Vec<_>>();
			let sql = format!(
				"SELECT GlobalRecordId FROM {} WHERE COALESCE(RECSTATUS, 1) <> 0
				AND GlobalRecordId IN ({}){locking}",
				q(&form.name),
				marks.join(", ")
			);
			alive.extend(db.rows(&sql, some)?.iter().map(|row| txt(&row[0])));
		}
	}
	Ok(alive)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_family_is_whole_and_parents_come_first() {
		let links = [(5, 2), (2, 1), (5, 1), (8, 9)];
		for start in [5, 2, 1] {
			assert_eq!(parents_first(start, &links), [5, 2, 1]);
		}
		assert_eq!(parents_first(9, &links), [8, 9]);
		assert_eq!(parents_first(3, &links), [3]);
		// in a circle, and a form that opens itself
		assert_eq!(parents_first(2, &[(1, 2), (2, 1), (2, 2)]), [1, 2]);
	}
}
