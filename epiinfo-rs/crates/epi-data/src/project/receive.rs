//! Records that arrive from elsewhere already complete, with their own ID
//! (a phone's), saved once however often they are sent.

use super::*;

/// What became of a record that arrived.
#[derive(Debug, Clone, PartialEq)]
pub struct Received {
	/// False: it was here already, and stays as it is.
	pub new: bool,
	/// Unique fields whose value another record already had: the field,
	/// the value sent, and the one saved (`A1` as `A1-2`).
	pub renamed: Vec<(String, String, String)>,
}

impl Project {
	/// The project's own ID, and its name.
	pub fn identity(&self) -> Result<(String, String), DataError> {
		let row = self.db.row("SELECT ProjectId, ProjectName FROM metaDbInfo", &[])?;
		let row = row.ok_or_else(|| DataError::Format("the project has no ID".into()))?;
		Ok((txt(&row[0]), txt(&row[1])))
	}

	/// Save a record under its own ID. Sent again, it changes nothing here
	/// (someone may have corrected it since), except that pictures which had
	/// not arrived yet are added. Values outside the form's limits are kept:
	/// the caller says what is wrong with them. Two people away from the
	/// office can give the same ID: the second record is saved with a number
	/// added to it, not lost.
	pub fn receive_record(
		&mut self,
		form: &Form,
		gid: &str,
		who: &str,
		values: &[(String, FieldValue)],
	) -> Result<Received, DataError> {
		let tx = self.db.begin()?;
		let new = !self.has_record(form, gid)?;
		let renamed = if new {
			let (who, when) = (Some(who.to_string()), Some(now_text()));
			let info = keep::SaveInfo {
				status: 1,
				fkey: None,
				first_who: who.clone(),
				first_time: when.clone(),
				last_who: who,
				last_time: when,
			};
			let mut values = values.to_vec();
			let renamed = self.make_unique(form, gid, &mut values)?;
			self.insert_copy(form, gid, &info)?;
			self.write_values(form, gid, &values)?;
			renamed
		} else {
			self.add_missing_pictures(form, gid, values)?;
			self.renamed_before(form, gid, values)?
		};
		tx.commit()?;
		Ok(Received { new, renamed })
	}

	/// Add a number to each text that must be unique and is not.
	fn make_unique(
		&self,
		form: &Form,
		gid: &str,
		values: &mut [(String, FieldValue)],
	) -> Result<Vec<(String, String, String)>, DataError> {
		let mut renamed = Vec::new();
		for one in values.iter_mut() {
			let (name, FieldValue::Text(sent)) = one.clone() else { continue };
			let mut n = 1;
			while self.unique_clash(form, gid, std::slice::from_ref(one))?.is_some() {
				n += 1;
				one.1 = FieldValue::Text(format!("{sent}-{n}"));
			}
			if n > 1 {
				renamed.push((name, sent.clone(), format!("{sent}-{n}")));
			}
		}
		Ok(renamed)
	}

	/// The numbers `make_unique` added when this record first came: whoever
	/// sends it again may not have heard of them.
	fn renamed_before(
		&self,
		form: &Form,
		gid: &str,
		values: &[(String, FieldValue)],
	) -> Result<Vec<(String, String, String)>, DataError> {
		let stored = self.load(form, gid)?;
		let mut renamed = Vec::new();
		for (name, value) in values {
			let unique = form.field(name).is_some_and(|f| f.def.unique);
			let here = stored.iter().find(|(n, _)| n == name).map(|(_, v)| v);
			let (true, FieldValue::Text(sent), Some(FieldValue::Text(saved))) =
				(unique, value, here)
			else {
				continue;
			};
			let added =
				saved.strip_prefix(sent.as_str()).and_then(|s| s.strip_prefix('-'));
			if added.is_some_and(|n| n.parse::<u32>().is_ok()) {
				renamed.push((name.clone(), sent.clone(), saved.clone()));
			}
		}
		Ok(renamed)
	}

	/// Whether the form has a record with this ID (a deleted one counts).
	pub fn has_record(&self, form: &Form, gid: &str) -> Result<bool, DataError> {
		let sql =
			format!("SELECT COUNT(*) FROM {} WHERE GlobalRecordId = ?1", q(&form.name));
		Ok(self.db.value(&sql, &vals![gid])?.int().unwrap_or(0) > 0)
	}

	fn add_missing_pictures(
		&self,
		form: &Form,
		gid: &str,
		values: &[(String, FieldValue)],
	) -> Result<(), DataError> {
		for (name, value) in values {
			let (FieldValue::Image(bytes), Some(f)) = (value, form.field(name)) else {
				continue;
			};
			let column = q(&f.def.name);
			self.db.exec(
				&format!(
					"UPDATE {} SET {column} = ?1 WHERE GlobalRecordId = ?2 AND {column} IS NULL",
					q(&form.page_table(f.page_id))
				),
				&[Val::Blob(bytes.clone()), Val::Text(gid.to_string())],
			)?;
		}
		Ok(())
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_record_sent_twice_is_saved_once_and_office_changes_stay() {
		let dir = tempfile::tempdir().unwrap();
		let mut p = Project::create(&dir.path().join("p.db"), "P").unwrap();
		let page = p.add_form("Visit").unwrap().pages[0].page_id;
		let mut id = FieldDef::new("CaseID", "", FieldType::Text);
		id.unique = true;
		p.add_field("Visit", page, &id).unwrap();
		p.add_field("Visit", page, &FieldDef::new("Photo", "", FieldType::Image)).unwrap();
		let form = p.form("Visit").unwrap();
		let text = |t: &str| ("CaseID".to_string(), FieldValue::Text(t.into()));
		let photo = ("Photo".to_string(), FieldValue::Image(vec![1, 2, 3]));

		let first = p.receive_record(&form, "g1", "phone", &[text("A")]).unwrap();
		assert_eq!(first, Received { new: true, renamed: vec![] });
		p.save(&form, Some("g1"), &[text("B")]).unwrap();
		let again = p.receive_record(&form, "g1", "phone", &[text("A"), photo.clone()]);
		assert!(!again.unwrap().new);
		assert_eq!(p.load(&form, "g1").unwrap(), [text("B"), photo]);
		// the same CaseID from others: kept, told apart, and said
		for (gid, saved) in [("g2", "B-2"), ("g3", "B-3")] {
			let other = p.receive_record(&form, gid, "phone", &[text("B")]).unwrap();
			let renamed = [("CaseID".into(), "B".into(), saved.to_string())];
			assert_eq!(other, Received { new: true, renamed: renamed.to_vec() });
			assert_eq!(p.load(&form, gid).unwrap()[0], text(saved));
			// sent again by someone who did not hear the first answer
			let again = p.receive_record(&form, gid, "phone", &[text("B")]).unwrap();
			assert_eq!(again, Received { new: false, renamed: renamed.to_vec() });
		}
		// a record deleted here does not come back
		p.set_deleted(&form, "g1", true).unwrap();
		p.receive_record(&form, "g1", "phone", &[text("A")]).unwrap();
		assert_eq!(p.records(&form).unwrap().iter().filter(|r| r.deleted).count(), 1);
		assert_eq!(p.identity().unwrap().1, "P");
	}
}
