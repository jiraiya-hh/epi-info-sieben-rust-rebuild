//! Phones that are far away: the form goes to them in a file, and their
//! records come back in one. Each record is saved as if ODK Collect had sent
//! it here itself.

use super::receive::{form_id, Arrival, Attachment, Target};
use epi_data::project::Project;
use epi_phone::packet::{FormFile, PhoneFile, VERSION};
use epi_ui::lang::tr;
use std::path::Path;

impl Target {
	/// The form for phones, as a file: with the lock for the records, and
	/// without any record.
	pub fn form_file(&self) -> Result<Vec<u8>, String> {
		let form = self.phone_form()?;
		let project = Project::open(&self.project).map_err(|e| e.to_string())?;
		// another version than over the Wi-Fi: a phone that has both must
		// not take them for the same form with different content
		let version = format!("{}-file", form.version);
		let is = |v: &str| format!(" version=\"{v}\"");
		let file = FormFile {
			sieben_phone_form: VERSION,
			id: form.id,
			title: form.title,
			xml: form.xml.replacen(&is(&form.version), &is(&version), 1),
			version,
			lock: project.file_lock().map_err(|e| e.to_string())?,
			spare: project.spare().map_err(|e| e.to_string())?,
		};
		file.write()
	}
}

/// What a phone's file would do here.
#[derive(Debug, Clone, PartialEq)]
pub struct PhoneLook {
	pub form: String,
	pub new: usize,
	pub again: usize,
	/// Nothing came from this phone before.
	pub first: bool,
}

/// What it did.
#[derive(Debug, Clone, PartialEq)]
pub struct PhoneTaken {
	pub new: usize,
	/// What to look at, and what could not be taken, for the person to read.
	pub notes: Vec<String>,
	/// Each record that has a place here now.
	pub arrivals: Vec<Arrival>,
	/// Why a record could not be taken, one line for each.
	pub refused: Vec<String>,
	/// None: nothing in the file could be taken.
	pub receipt: Option<Vec<u8>>,
}

/// Which form of this project the phone filled in.
fn form_of(project: &Project, id: &str) -> Result<String, String> {
	let (own, _) = project.identity().map_err(|e| e.to_string())?;
	for name in project.form_names().map_err(|e| e.to_string())? {
		let form = project.form(&name).map_err(|e| e.to_string())?;
		if form_id(&own, &form) == id {
			return Ok(name);
		}
	}
	Err(tr("The form of these records is not in this project.").into())
}

pub fn look(project: &Project, file: &PhoneFile) -> Result<PhoneLook, String> {
	let name = form_of(project, &file.form)?;
	let form = project.form(&name).map_err(|e| e.to_string())?;
	let mut new = 0;
	for record in &file.records {
		let known = project.has_record(&form, &record.id).map_err(|e| e.to_string())?;
		new += usize::from(!known);
	}
	let known = project.knows_phone(&file.sender).map_err(|e| e.to_string())?;
	Ok(PhoneLook { form: name, new, again: file.records.len() - new, first: !known })
}

/// Save every record that has a place here. One that has none does not hold
/// up the others: it is named, left out of the receipt, and so stays on the
/// phone.
pub fn take(path: &Path, file: &PhoneFile) -> Result<PhoneTaken, String> {
	let project = Project::open(path).map_err(|e| e.to_string())?;
	let target = Target { project: path.into(), form: form_of(&project, &file.form)? };
	let (mut arrivals, mut refused, mut notes) = (Vec::new(), Vec::new(), Vec::new());
	for record in &file.records {
		let files: Vec<Attachment> =
			record.files.iter().map(|f| (f.name.clone(), f.bytes.clone())).collect();
		match target.receive(&record.xml, &files, false, &file.name) {
			Ok(arrival) => {
				notes.extend(problems(&arrival));
				arrivals.push(arrival);
			}
			Err(why) => {
				let why = format!("{}: {why}", start_of(&record.id));
				notes.push(why.clone());
				refused.push(why);
			}
		}
	}
	let saved: Vec<String> = arrivals.iter().map(|a| a.id.clone()).collect();
	let receipt = if saved.is_empty() {
		None
	} else {
		Some(project.phone_receipt(file, &saved).map_err(|e| e.to_string())?)
	};
	let new = arrivals.iter().filter(|a| a.new).count();
	Ok(PhoneTaken { new, notes, arrivals, refused, receipt })
}

fn problems(arrival: &Arrival) -> Vec<String> {
	let name = if arrival.title.is_empty() {
		start_of(&arrival.id)
	} else {
		arrival.title.clone()
	};
	arrival.problems.iter().map(|p| format!("{name}: {p}")).collect()
}

fn start_of(id: &str) -> String {
	id.chars().take(8).collect()
}
