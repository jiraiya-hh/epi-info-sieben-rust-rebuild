//! Growth charts and printed records.

use super::*;

/// The form that opens this visit form, with the child's values.
pub(super) fn child_of_visit(
	e: &Entry,
	parent: &str,
) -> Result<(epi_data::project::Form, model::Buffer), String> {
	let opens = |f: &epi_data::project::Form| {
		f.fields.iter().any(|x| x.def.related.as_deref() == Some(e.form.name.as_str()))
	};
	for name in e.project.form_names().map_err(|x| x.to_string())? {
		let form = e.project.form(&name).map_err(|x| x.to_string())?;
		if opens(&form) {
			let values = model::load(&e.project, &form, parent)
				.map_err(|x| x.to_string())?;
			return Ok((form, values));
		}
	}
	Err("the child's form was not found".into())
}

/// The related form that holds this child's visits, if there is one.
pub(super) fn visit_form(e: &Entry) -> Result<Option<epi_data::project::Form>, String> {
	for name in e.form.fields.iter().filter_map(|f| f.def.related.as_deref()) {
		let form = e.project.form(name).map_err(|x| x.to_string())?;
		if growth::fits(&form) {
			return Ok(Some(form));
		}
	}
	Ok(None)
}

impl App {
	/// More → Growth chart for this child: the Dashboard with one growth
	/// chart of this child's visits (from the child's record or a visit).
	pub(super) fn growth_chart(&mut self) {
		let Some(e) = &self.entry else { return };
		let plan = match e.parent.as_deref() {
			// on a visit: the child is the parent record
			Some(parent) => child_of_visit(e, parent).and_then(|(child, values)| {
				growth::plan(&child, &values, Some(parent), Some(&e.form))
			}),
			None => visit_form(e).and_then(|visits| {
				growth::plan(
					&e.form,
					&e.buf,
					e.current_id().as_deref(),
					visits.as_ref(),
				)
			}),
		};
		let p = match plan {
			Ok(p) => p,
			Err(m) => {
				self.status = format!("No growth chart: {m}.");
				return;
			}
		};
		let file = std::env::temp_dir().join(format!("sieben-growth-{}.pgm", p.form));
		let source = epi_data::postgres_security::stored_address(
			&self.resolved().to_string_lossy(),
		);
		let text = growth::program(&source, &p);
		self.status = match std::fs::write(&file, text).map_err(|e| e.to_string()).and_then(
			|()| {
				epi_ui::launch::launch_postgres(
					"epi-dashboard",
					"Epi Info Dashboard",
					&[file.display().to_string()],
					self.secret.as_deref(),
				)
			},
		) {
			Ok(()) => format!(
				"Opening the growth chart ({}, {})…",
				p.measure, p.indicator
			),
			Err(err) => format!("Could not open the growth chart: {err}"),
		};
	}

	/// The form with this record (or every record) as a page to print, as
	/// Epi Info's Print. The record being typed is saved first.
	pub(super) fn print(&mut self, all: bool) {
		if !self.save_current() {
			return;
		}
		let Some(e) = &self.entry else { return };
		let rules =
			match e.project.rules(&e.form) {
				Ok(rules) => rules,
				Err(err) => {
					self.status = format!("Not printed: the form's rules could not be read: {err}");
					return;
				}
			};
		let project = std::path::Path::new(&self.path)
			.file_stem()
			.map(|s| s.to_string_lossy().to_string())
			.unwrap_or_else(|| "project".into());
		let mut recs: Vec<(String, Vec<String>)> = Vec::new();
		if all {
			for (k, r) in e.records.iter().enumerate().filter(|(_, r)| !r.deleted) {
				// a record left out must not go unseen: print all or say why not
				match model::load(&e.project, &e.form, &r.global_id) {
					Ok(v) => recs.push((format!("Record {}", k + 1), v)),
					Err(err) => {
						self.status = format!(
							"Not printed: record {} could not be read: {err}",
							k + 1
						);
						return;
					}
				}
			}
		} else {
			recs.push((e.position_text(), e.buf.clone()));
		}
		if recs.is_empty() {
			self.status = "No records to print.".into();
			return;
		}
		let which = if all {
			"all".to_string()
		} else {
			e.current_id()
				.map(|g| g.chars().take(8).collect())
				.unwrap_or_else(|| "new".into())
		};
		let out = epi_data::resolve(
			&std::env::current_dir().unwrap_or_default(),
			&format!("~/Documents/EpiInfo/{}-{}-{which}.html", project, e.form.name),
		);
		self.status = match epi_data::files::write_file(
			&out,
			printform::html_records(&project, &e.form, &rules, &recs),
		) {
			Ok(()) => format!(
				"{} (print it from the browser)",
				epi_ui::files::open_with_desktop(&out)
			),
			Err(err) => format!("Could not save the page to print: {err}"),
		};
	}
}
