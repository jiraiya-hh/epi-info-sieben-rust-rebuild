//! A form made from a spreadsheet.

use super::*;

/// The form-from-a-spreadsheet box: what will be made, then Make.
pub fn sheet_box(ui: &mut egui::Ui, e: &mut Entry, d: &mut Designer) -> Option<String> {
	let plan = d.sheet.as_mut()?;
	let workbook = plan.sheet_count > 1;
	let (mut make, mut cancel) = (false, false);
	egui::Frame::group(ui.style()).show(ui, |ui| {
		if workbook {
			workbook_preview(ui, plan);
		} else {
			single_sheet_preview(ui, &plan.file, &mut plan.forms[0]);
		}
		if let Some(empty) = &plan.empty_form {
			ui.checkbox(
				&mut plan.replace_empty,
				format!("Remove the empty form {empty}"),
			);
		}
		let count = plan.forms.iter().filter(|form| form.selected).count();
		let label = if workbook {
			tr("Make {n} forms").replace("{n}", &count.to_string())
		} else {
			tr("Make the form").to_owned()
		};
		ui.horizontal(|ui| {
			make = ui.add_enabled(count > 0, egui::Button::new(label)).clicked();
			cancel = ui.button(tr("Cancel")).clicked();
		});
	});
	if cancel {
		d.sheet = None;
		return None;
	}
	if !make {
		return None;
	}

	match make_sheet_forms(&mut e.project, plan) {
		Ok((name, message)) => {
			d.sheet = None;
			d.message = message;
			Some(name)
		}
		Err(error) => {
			if workbook {
				d.message = tr("Could not make the forms: {error}")
					.replace("{error}", &error);
			} else {
				d.sheet = None;
				d.message = format!("Could not make the form: {error}");
			}
			None
		}
	}
}

pub(super) fn single_sheet_preview(
	ui: &mut egui::Ui,
	file: &std::path::Path,
	form: &mut SheetForm,
) {
	let n: usize = form.template.pages.iter().map(|(_, fields)| fields.len()).sum();
	let file = file.file_name().unwrap_or_default().to_string_lossy();
	ui.label(egui::RichText::new(format!("A form from {file}")).strong());
	ui.label(if form.design {
		format!(
			"A questionnaire sheet: {n} question(s) on {} page(s)",
			form.template.pages.len()
		)
	} else {
		format!(
			"A line list: {n} column(s) become fields; {} row(s) of data",
			form.data.rows()
		)
	});
	ui.horizontal(|ui| {
		ui.label(tr("Form name"));
		ui.add(egui::TextEdit::singleline(&mut form.form_name).desired_width(160.0));
	});
	form.row_option(ui);
	form.ignored_preview(ui);
	sheet_preview(ui, &form.template);
}

pub(super) fn workbook_preview(ui: &mut egui::Ui, plan: &mut SheetPlan) {
	let heading = tr("This workbook has {n} sheets — one form each:")
		.replace("{n}", &plan.sheet_count.to_string());
	ui.label(egui::RichText::new(heading).strong());
	for form in &mut plan.forms {
		ui.horizontal_wrapped(|ui| {
			ui.checkbox(&mut form.selected, &form.sheet_name);
			ui.add_enabled(
				form.selected,
				egui::TextEdit::singleline(&mut form.form_name)
					.desired_width(160.0)
					.hint_text(tr("Form name")),
			);
		});
		if form.selected {
			form.row_option(ui);
			form.ignored_preview(ui);
		}
	}
	for name in &plan.empty_sheets {
		ui.label(tr("Empty sheet skipped: {sheet}").replace("{sheet}", name));
	}
}

/// "Starts as" as typed: for a text or list field a plain value (Iris-setosa)
/// is taken as text, quotes added; quoted text, functions and keywords
/// stay as they are.
pub(super) fn starts_as(kind: FieldType, typed: &str) -> String {
	let v = typed.trim();
	let texty =
		matches!(
			kind,
			FieldType::Text
				| FieldType::Uppercase | FieldType::Multiline
				| FieldType::LegalValues | FieldType::CommentLegal
				| FieldType::Codes
		);
	let keyword = v.chars().all(|c| c.is_ascii_uppercase() || c == '_');
	if !texty || v.is_empty() || v.starts_with('"') || v.contains('(') || keyword {
		return v.to_string();
	}
	format!("\"{}\"", v.replace('"', ""))
}

/// The fields a sheet will make, with their types, before anything is made.
pub(super) fn sheet_preview(ui: &mut egui::Ui, t: &crate::templates::Template) {
	let fields: Vec<_> = t.pages.iter().flat_map(|(_, f)| f).collect();
	egui::ScrollArea::vertical().max_height(220.0).id_salt("sheet-preview").show(ui, |ui| {
		egui::Grid::new("sheet-preview-grid")
			.num_columns(3)
			.spacing([16.0, 4.0])
			.striped(true)
			.show(ui, |ui| {
				for f in fields {
					ui.label(&f.name);
					ui.label(egui::RichText::new(f.kind.label()).weak());
					ui.label(egui::RichText::new(f.choices.join(", "))
						.small()
						.weak());
					ui.end_row();
				}
			});
	});
}

/// Remove an empty form (no fields, no records) after its replacement is
/// made; the note to add to the message.
pub(super) fn remove_empty_form(project: &mut epi_data::project::Project, name: &str) -> String {
	let removed = project.form(name).and_then(|f| {
		let empty = f.fields.is_empty() && !project.has_records(&f)?;
		if empty {
			project.delete_form(&f)?;
		}
		Ok(empty)
	});
	match removed {
		Ok(true) => format!("; the empty form {name} was removed"),
		_ => String::new(),
	}
}

pub(super) fn make_sheet_forms(
	project: &mut Project,
	plan: &SheetPlan,
) -> Result<(String, String), String> {
	let selected = || plan.forms.iter().filter(|form| form.selected);
	let first = selected().next().ok_or("no sheet selected")?.form_name.trim();
	let apply = |project: &mut Project| {
		selected()
			.map(|form| make_sheet_form(project, form.form_name.trim(), form))
			.collect::<Result<Vec<_>, _>>()
	};
	let messages = if plan.sheet_count > 1 {
		project.edit(|project| apply(project).map_err(DataError::Format))
			.map_err(|error| error.to_string())?
	} else {
		apply(project)?
	};
	let mut message = messages.join("; ");
	if let (Some(empty), true) = (&plan.empty_form, plan.replace_empty) {
		message.push_str(&remove_empty_form(project, empty));
	}
	Ok((first.to_owned(), message))
}

/// Make the form a spreadsheet plan describes: its fields from the
/// template, and the sheet's records when asked. Returns the message.
pub(super) fn make_sheet_form(
	project: &mut epi_data::project::Project,
	name: &str,
	plan: &SheetForm,
) -> Result<String, String> {
	let f = project.add_form(name).map_err(|x| x.to_string())?;
	let n = crate::templates::apply(project, name, f.pages[0].page_id, &plan.template)?;
	let rows = if plan.bring_rows && !plan.design {
		crate::templates::import_rows(project, name, &plan.data)?
	} else {
		0
	};
	Ok(if rows > 0 {
		format!("Form {name} made: {n} fields, {rows} records")
	} else {
		format!("Form {name} made: {n} fields")
	})
}

#[test]
pub(super) fn spreadsheet_limits_reach_the_form() {
	use epi_data::project::{validate, FieldValue};
	use epi_data::write::{write_xlsx, WriteMode};

	let dir = tempfile::tempdir_in(std::env::temp_dir()).unwrap();
	let file = dir.path().join("limits.xlsx");
	let mut project = Project::create(&dir.path().join("survey.db"), "Survey").unwrap();

	for (name, csv, lo, hi) in [
		("MinMax", "Question,Type,Min,Max\nAge,Number,60,110\n", "60", "110"),
		("LowerUpper", "Question,Type,Lower,Upper\nAge,Number,40,95\n", "40", "95"),
		("Range", "Question,Type,Range\nAge,Number,30-150\n", "30", "150"),
		("Signed", "Question,Type,Range\nAge,Number,-30--10\n", "-30", "-10"),
	] {
		let data = epi_data::csv_reader::read_csv(csv.as_bytes()).unwrap();
		write_xlsx(&file, None, &data, WriteMode::Replace).unwrap();
		let plan =
			SheetForm::new(name.into(), epi_data::open(&file, None).unwrap()).unwrap();
		assert!(plan.ignored.is_empty());
		make_sheet_form(&mut project, name, &plan).unwrap();
		let form = project.form(name).unwrap();
		let def = &form.field("Age").unwrap().def;
		assert_eq!((def.lower.as_deref(), def.upper.as_deref()), (Some(lo), Some(hi)));
		let (lo, hi): (f64, f64) = (lo.parse().unwrap(), hi.parse().unwrap());
		assert!(validate(def, &FieldValue::Number(lo - 1.0)).is_err());
		assert!(validate(def, &FieldValue::Number(hi + 1.0)).is_err());
		assert!(validate(def, &FieldValue::Number(lo)).is_ok());
	}
}

#[test]
pub(super) fn spreadsheet_skip_rules_and_ignored_columns() {
	let csv = b"Question,Name,Type,Show only if,Notes,Colour\n\
		Drug,Drug,Text,SelfMed = (+),,\n\
		Reason,Reason,Text,SelfMed = (-),,\n\
		Food,Food,Text,Drug = aspirin,,\n\
		Details,Details,Text,SelfMed = (+) AND Drug = aspirin,,\n\
		Other,Other,Text,Unknown = 1,,\n\
		Self-medication,SelfMed,Yes/No,,,\n";
	let data = epi_data::csv_reader::read_csv(csv.as_slice()).unwrap();
	let plan = SheetForm::new("Survey".into(), data).unwrap();
	assert_eq!(
		plan.ignored,
		[
			"Notes",
			"Colour",
			"Show only if (Details): SelfMed = (+) AND Drug = aspirin",
			"Show only if (Other): Unknown = 1",
		]
	);

	let dir = tempfile::tempdir_in(std::env::temp_dir()).unwrap();
	let mut project = Project::create(&dir.path().join("survey.db"), "Test").unwrap();
	make_sheet_form(&mut project, "Survey", &plan).unwrap();
	let form = project.form("Survey").unwrap();
	let rules = project.show_if_rules(&form).unwrap();
	let code = project.check_code(&form).unwrap();
	assert_eq!(rules.len(), 3);
	for (field, expression) in [
		("Drug", "SelfMed = (+)"),
		("Reason", "SelfMed = (-)"),
		("Food", "Drug = \"aspirin\""),
	] {
		assert!(rules.contains(&(field.into(), expression.into())));
		assert!(code.contains(expression));
	}
}

#[test]
pub(super) fn workbook_sheets_make_separate_forms() {
	use epi_data::write::{write_xlsx, WriteMode};
	use std::io::Write;

	let dir = tempfile::tempdir_in(std::env::temp_dir()).unwrap();
	let file = dir.path().join("forms.xlsx");
	let mut book = zip::ZipWriter::new(std::fs::File::create(&file).unwrap());
	let mut part = |name: &str, data: &[u8]| {
		book.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
		book.write_all(data).unwrap();
	};
	let mut sheets = String::new();
	let mut rels = String::new();
	for (i, (name, csv)) in [
		("Case list", "Age,Village\n24,North\n"),
		("Case-list", "Question,Name,Type\nOnset date,Onset,Date\n"),
		("Empty", ""),
	]
	.into_iter()
	.enumerate()
	{
		let sheet = i + 1;
		let source = dir.path().join(format!("{sheet}.xlsx"));
		let data = if csv.is_empty() {
			Dataset::default()
		} else {
			epi_data::csv_reader::read_csv(csv.as_bytes()).unwrap()
		};
		write_xlsx(&source, Some(name), &data, WriteMode::New).unwrap();
		let mut archive =
			zip::ZipArchive::new(std::fs::File::open(source).unwrap()).unwrap();
		let mut xml = Vec::new();
		let mut entry = archive.by_name("xl/worksheets/sheet1.xml").unwrap();
		std::io::copy(&mut entry, &mut xml).unwrap();
		part(&format!("xl/worksheets/sheet{sheet}.xml"), &xml);
		sheets.push_str(&format!(
			"<sheet name=\"{name}\" sheetId=\"{sheet}\" r:id=\"rId{sheet}\"/>"
		));
		rels.push_str(&format!("<Relationship Id=\"rId{sheet}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{sheet}.xml\"/>"));
	}
	part("xl/workbook.xml", format!("<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets>{sheets}</sheets></workbook>").as_bytes());
	part("xl/_rels/workbook.xml.rels", format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{rels}</Relationships>").as_bytes());
	book.finish().unwrap();

	let names = epi_data::excel::sheet_names(&file).unwrap();
	let mut project = Project::create(&dir.path().join("forms.db"), "Forms").unwrap();
	let mut plan = SheetPlan { file, ..Default::default() };
	plan.read_workbook(names, &mut Vec::new()).unwrap();
	assert_eq!(plan.empty_sheets, ["Empty"]);
	assert_eq!(plan.forms[1].form_name, "CaseList1");
	plan.forms[1].form_name = "CaseList".into();
	assert!(make_sheet_forms(&mut project, &plan).is_err());
	assert!(project.form_names().unwrap().is_empty());
	plan.forms[1].form_name = "Questionnaire".into();
	assert_eq!(make_sheet_forms(&mut project, &plan).unwrap().0, "CaseList");
	for (name, fields, has_records) in [
		("CaseList", &["Age", "Village"][..], true),
		("Questionnaire", &["Onset"][..], false),
	] {
		let form = project.form(name).unwrap();
		assert_eq!(
			form.fields.iter().map(|f| f.def.name.as_str()).collect::<Vec<_>>(),
			fields
		);
		assert_eq!(project.has_records(&form).unwrap(), has_records);
	}
	assert_eq!(project.form_names().unwrap().len(), 2);
}
