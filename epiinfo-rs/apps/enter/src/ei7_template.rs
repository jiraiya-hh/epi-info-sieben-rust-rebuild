//! Epi Info 7 templates (.xml) as Sieben templates: the field groups,
//! pages, forms and projects of EI7's template library, added to a form
//! with "Add a template" like our own.
//!
//! The XML is `Template → Project → View (a form; its CheckCode) → Page →
//! Field`; each `<Field>` carries the columns of EI7's metaFields table.
//! Choices live in `<SourceTable TableName="…"><Item column="value"/>`.

use crate::templates::Template;
use epi_data::project::{FieldDef, FieldType, FontSpec};
use roxmltree::Node;

/// What an EI7 template brings: the template, its check code (EI7's own,
/// kept as written), and what could not come over (plain sentences).
#[derive(Debug, Default)]
pub struct Ei7Template {
	pub template: Template,
	pub check_code: String,
	pub notes: Vec<String>,
}

/// Read an EI7 template; `name` is used when the file names none.
pub fn read(xml: &str, name: &str) -> Result<Ei7Template, String> {
	let xml = xml.trim_start_matches('\u{feff}');
	let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
	let root = doc.root_element();
	if root.tag_name().name() != "Template" {
		return Err("this is not an Epi Info 7 template".into());
	}
	let tables: Vec<Node> =
		root.descendants().filter(|n| n.tag_name().name() == "SourceTable").collect();
	let mut out = Ei7Template::default();
	out.template.name =
		root.attribute("Name").filter(|n| !n.trim().is_empty()).unwrap_or(name).to_string();
	for view in root.descendants().filter(|n| n.tag_name().name() == "View") {
		let code = view.attribute("CheckCode").unwrap_or("").replace("\r\n", "\n");
		if !code.trim().is_empty() {
			out.check_code.push_str(code.trim_end());
			out.check_code.push('\n');
		}
		for page in view.children().filter(|n| n.tag_name().name() == "Page") {
			let mut fields: Vec<Node> = page
				.children()
				.filter(|n| n.tag_name().name() == "Field")
				.collect();
			fields.sort_by_key(|f| num(f, "TabIndex").unwrap_or(0.0) as i64);
			let defs = fields
				.iter()
				.filter_map(|f| field(*f, &tables, &mut out.notes))
				.collect();
			out.template
				.pages
				.push((page.attribute("Name").unwrap_or("Page").to_string(), defs));
		}
	}
	if out.template.pages.iter().all(|(_, f)| f.is_empty()) {
		return Err("the template has no questions".into());
	}
	Ok(out)
}

fn attr<'a>(n: &Node<'a, '_>, a: &str) -> &'a str {
	n.attribute(a).unwrap_or("").trim()
}

fn num(n: &Node, a: &str) -> Option<f64> {
	attr(n, a).parse().ok()
}

fn yes(n: &Node, a: &str) -> bool {
	attr(n, a).eq_ignore_ascii_case("true")
}

fn font(n: &Node, prefix: &str) -> Option<FontSpec> {
	let family = attr(n, &format!("{prefix}FontFamily"));
	let size = num(n, &format!("{prefix}FontSize"))?;
	(!family.is_empty()).then(|| FontSpec {
		family: family.to_string(),
		style: match attr(n, &format!("{prefix}FontStyle")) {
			"" => "Regular".into(),
			s => s.to_string(),
		},
		size,
	})
}

/// One `<Field>` as a field definition, or a note when Sieben cannot hold it.
fn field(f: Node, tables: &[Node], notes: &mut Vec<String>) -> Option<FieldDef> {
	let name = attr(&f, "Name");
	let id = num(&f, "FieldTypeId").unwrap_or(0.0) as i64;
	let kind = match FieldType::from_id(id) {
		// a Codes field's other columns need their target fields: a plain list
		Some(FieldType::Codes) => FieldType::LegalValues,
		Some(k @ (FieldType::Related | FieldType::Grid | FieldType::Mirror)) => {
			notes.push(format!("{name} ({k:?}) was not brought over."));
			return None;
		}
		Some(k) => k,
		None => {
			notes.push(format!("{name} (field type {id}) was not brought over."));
			return None;
		}
	};
	let mut d = FieldDef::new(name, attr(&f, "PromptText"), kind);
	d.required = yes(&f, "IsRequired");
	d.read_only = yes(&f, "IsReadOnly");
	d.repeat_last = yes(&f, "ShouldRepeatLast");
	d.lower = Some(attr(&f, "Lower").to_string()).filter(|v| !v.is_empty());
	d.upper = Some(attr(&f, "Upper").to_string()).filter(|v| !v.is_empty());
	d.max_length = num(&f, "MaxLength").filter(|m| *m > 0.0).map(|m| m as u32);
	d.top = num(&f, "ControlTopPositionPercentage").unwrap_or(d.top);
	d.left = num(&f, "ControlLeftPositionPercentage").unwrap_or(d.left);
	d.width = num(&f, "ControlWidthPercentage").unwrap_or(d.width);
	d.height = num(&f, "ControlHeightPercentage").unwrap_or(d.height);
	if let (Some(x), Some(y)) =
		(num(&f, "PromptLeftPositionPercentage"), num(&f, "PromptTopPositionPercentage"))
	{
		d.prompt_position = Some((x, y));
	}
	d.prompt_font = font(&f, "Prompt");
	d.control_font = font(&f, "Control");
	d.choices = choices(&f, kind, tables);
	if matches!(kind, FieldType::LegalValues | FieldType::CommentLegal) && d.choices.is_empty()
	{
		notes.push(format!("{name}: its list of choices was not in the template."));
	}
	Some(d)
}

/// A list's choices (from its source table), or a group's member fields.
fn choices(f: &Node, kind: FieldType, tables: &[Node]) -> Vec<String> {
	let list = attr(f, "List");
	if kind == FieldType::Group || (kind == FieldType::Option && !list.is_empty()) {
		// a group: its fields; options: "A,B||…" (the part before ||)
		let part = list.split("||").next().unwrap_or("");
		return part
			.split(',')
			.map(str::trim)
			.filter(|s| !s.is_empty())
			.map(String::from)
			.collect();
	}
	let (table, column) = (attr(f, "SourceTableName"), attr(f, "TextColumnName"));
	let Some(t) = tables.iter().find(|t| attr(t, "TableName").eq_ignore_ascii_case(table))
	else {
		return Vec::new();
	};
	t.children()
		.filter(|i| i.tag_name().name() == "Item")
		.filter_map(|i| {
			i.attributes()
				.find(|a| a.name().eq_ignore_ascii_case(column))
				.or_else(|| i.attributes().next())
				.map(|a| a.value().to_string())
		})
		.collect()
}

#[cfg(test)]
mod tests {
	use super::*;

	fn library(path: &str) -> Ei7Template {
		let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
			.join("../../../cdc-epi-info-7/Epi.Core/Templates")
			.join(path);
		read(&std::fs::read_to_string(file).unwrap(), "t").unwrap()
	}

	fn find<'a>(t: &'a Ei7Template, name: &str) -> &'a FieldDef {
		t.template.pages.iter().flat_map(|(_, f)| f).find(|f| f.name == name).unwrap()
	}

	#[test]
	fn a_field_template_with_lists() {
		let t = library("Fields/States.xml");
		let state = find(&t, "State");
		assert_eq!(state.kind, FieldType::CommentLegal);
		assert_eq!(state.choices.first().map(String::as_str), Some("AK-Alaska"));
		assert!(state.choices.len() > 50, "{}", state.choices.len());
		let demo = library("Fields/Demographics.xml");
		let group = find(&demo, "Demographics");
		assert_eq!(group.kind, FieldType::Group);
		assert!(group.choices.iter().any(|m| m == "DOB"));
		assert!(find(&demo, "Sex").choices.iter().any(|c| c == "F-Female"));
	}

	#[test]
	fn a_page_template_keeps_its_check_code() {
		let t = library("Pages/Antibiotics.xml");
		assert_eq!(t.template.pages.len(), 1);
		assert_eq!(t.template.pages[0].0, "Antibiotics");
		assert_eq!(t.template.pages[0].1.len() + t.notes.len(), 38, "{:?}", t.notes);
		assert!(t.check_code.contains("Field Azithro\n\tClick"), "{}", &t.check_code[..80]);
		let p = find(&t, "Azithro");
		assert!(p.top > 0.0 && p.left > 0.0, "positions kept");
	}

	#[test]
	fn a_page_template_goes_into_a_form() {
		let t = library("Pages/Antibiotics.xml");
		let dir = tempfile::tempdir().unwrap();
		let mut p =
			epi_data::project::Project::create(&dir.path().join("t.db"), "T").unwrap();
		let page = p.add_form("Case").unwrap().pages[0].page_id;
		let added = crate::templates::apply(&mut p, "Case", page, &t.template).unwrap();
		let form = p.form("Case").unwrap();
		assert_eq!(added, t.template.pages[0].1.len());
		assert!(form.field("AzithroDOI").is_some());
	}

	#[test]
	fn other_xml_is_refused() {
		assert!(read("<Other/>", "x").is_err());
	}
}
