//! The form's data dictionary, as Epi Info's MakeView makes it: every field
//! page by page — name, question, type, what it accepts, choices and rules —
//! as one web page to read, print or send with the data.

use epi_data::project::{FieldType, Form, Rule, RuleKind};
use epi_ui::lang::tr;

fn esc(t: &str) -> String {
	t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// What a field accepts, in words.
fn accepts(f: &epi_data::project::FieldDef) -> String {
	let mut a = Vec::new();
	match (f.kind, &f.lower, &f.upper) {
		(FieldType::Number | FieldType::Date, Some(l), Some(u)) => {
			a.push(tr("{lower} to {upper}").replace("{lower}", l).replace("{upper}", u))
		}
		(FieldType::Number | FieldType::Date, Some(l), None) => {
			a.push(tr("from {lower}").replace("{lower}", l))
		}
		(FieldType::Number | FieldType::Date, None, Some(u)) => {
			a.push(tr("up to {upper}").replace("{upper}", u))
		}
		_ => {}
	}
	if let Some(m) = f.max_length {
		a.push(tr("at most {count} characters").replace("{count}", &m.to_string()));
	}
	match f.kind {
		FieldType::Option => {
			a.extend(f.choices.iter().enumerate().map(|(i, c)| format!("{i} = {c}")))
		}
		FieldType::LegalValues | FieldType::CommentLegal => {
			a.extend(f.choices.iter().cloned())
		}
		FieldType::YesNo | FieldType::Checkbox => a.push(tr("Yes / No").into()),
		FieldType::Time => a.push("HH:MM".into()),
		FieldType::Date => a.push("YYYY-MM-DD".into()),
		FieldType::Related => a
			.push(tr("opens {form}")
				.replace("{form}", f.related.as_deref().unwrap_or("?"))),
		FieldType::Grid => a.extend(f
			.grid
			.iter()
			.map(|c| format!("{} ({})", c.text, tr(c.kind.label())))),
		FieldType::Mirror => a.push(tr("shows {field}")
			.replace("{field}", f.mirror_of.as_deref().unwrap_or("?"))),
		FieldType::Codes => {
			if let Some(head) = f.code_table.first() {
				a.push(tr("fills {fields}")
					.replace("{fields}", &head[1..].join(", ")));
			}
			a.extend(f.code_table.iter().skip(1).map(|r| r.join(" → ")));
		}
		_ => {}
	}
	a.join("<br>")
}

/// The whole page.
pub fn html(project: &str, form: &Form, rules: &[Rule]) -> String {
	let data_fields = form.fields.iter().filter(|f| f.def.kind.has_data()).count();
	let mut body = String::new();
	let mut n = 0;
	for p in &form.pages {
		let page = tr("Page {number}: {name}")
			.replace("{number}", &(p.position + 1).to_string())
			.replace("{name}", &esc(&p.name));
		body.push_str(&format!(
			"<h2>{page}</h2>\n<table><thead><tr><th>#</th><th>{}</th><th>{}</th><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr></thead><tbody>\n",
			tr("Name"),
			tr("Question"),
			tr("Type"),
			tr("Accepts"),
			tr("Entry"),
			tr("Rules")
		));
		for f in form.fields.iter().filter(|f| f.page_id == p.page_id) {
			let d = &f.def;
			if d.kind == FieldType::Label {
				body.push_str(&format!(
					"<tr class=\"label\"><td></td><td colspan=\"6\">{}</td></tr>\n",
					esc(&d.prompt)
				));
				continue;
			}
			n += 1;
			let mut entry = Vec::new();
			if d.required {
				entry.push(tr("required"));
			}
			if d.read_only {
				entry.push(tr("read only"));
			}
			if d.repeat_last {
				entry.push(tr("repeats last value"));
			}
			let mut r = Vec::new();
			for rule in rules.iter().filter(|x| x.field.eq_ignore_ascii_case(&d.name)) {
				let e = format!("<code>{}</code>", esc(&rule.expression));
				r.push(match rule.kind {
					RuleKind::ShowIf => tr("Shown only if {expression}")
						.replace("{expression}", &e),
					RuleKind::Calculate => tr("Calculated as {expression}")
						.replace("{expression}", &e),
					RuleKind::Check if rule.message.is_empty() => {
						tr("Must hold: {expression}")
							.replace("{expression}", &e)
					}
					RuleKind::Check => {
						tr("Must hold: {expression} — “{message}”")
							.replace("{expression}", &e)
							.replace("{message}", &esc(&rule.message))
					}
					RuleKind::Default => tr("Starts as {expression}")
						.replace("{expression}", &e),
				});
			}
			body.push_str(&format!(
				"<tr><td>{n}</td><td><code>{}</code></td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>\n",
				esc(&d.name),
				esc(&d.prompt),
				esc(tr(d.kind.label())),
				accepts(d),
				entry.join(", "),
				r.join("<br>")
			));
		}
		body.push_str("</tbody></table>\n");
	}
	let today = {
		let secs = std::time::SystemTime::now()
			.duration_since(std::time::UNIX_EPOCH)
			.map_or(0, |d| d.as_secs() as i64);
		epi_data::DateTime { seconds: secs }.date().to_string()
	};
	let form_name = esc(&form.name);
	let title = tr("{form} — data dictionary").replace("{form}", &form_name);
	let heading = tr("{form}: data dictionary").replace("{form}", &form_name);
	let meta = tr(
		"Project {project} · {pages} page(s) · {data_fields} fields with data · made {today}",
	)
	.replace("{project}", &esc(project))
	.replace("{pages}", &form.pages.len().to_string())
	.replace("{data_fields}", &data_fields.to_string())
	.replace("{today}", &today);
	format!(
		"<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{title}</title>\n<style>\nbody {{ background:#fcfcfb; color:#0b0b0b; font-family: 'Noto Sans', 'Noto Sans Myanmar', sans-serif; max-width: 1200px; margin: 24px auto; padding: 0 16px; }}\nh1 {{ font-family: 'Noto Sans', sans-serif; font-weight:600; font-size: 22px; margin-bottom: 4px; }}\nh2 {{ font-size: 16px; margin: 22px 0 8px; }}\n.meta {{ color:#52514e; font-size: 13px; }}\ntable {{ border-collapse: collapse; width: 100%; font-size: 13px; }}\nth, td {{ border-bottom: 1px solid #e1e0d9; padding: 6px 8px; text-align: left; vertical-align: top; }}\nth {{ color:#52514e; font-weight: 600; }}\ntr.label td {{ font-weight: 600; background: #f2f1ec; }}\ncode {{ font-size: 12px; }}\n@media print {{ body {{ margin: 0; max-width: none; }} }}\n</style></head><body>\n<h1>{heading}</h1>\n<p class=\"meta\">{meta}</p>\n{body}</body></html>\n"
	)
}

#[cfg(test)]
mod tests {
	use crate::model::create_demo;
	use epi_data::project::{Project, RuleKind};

	#[test]
	fn dictionary_lists_every_field_with_its_rules() {
		let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../target/tmp-enter-tests");
		std::fs::create_dir_all(&dir).unwrap();
		let p = dir.join("dict.db");
		let _ = std::fs::remove_file(&p);
		create_demo(&p).unwrap();
		let mut pr = Project::open(&p).unwrap();
		let f = pr.form("Outbreak").unwrap();
		pr.set_rule(&f, "Onset", RuleKind::ShowIf, Some(("Ill = (+)", ""))).unwrap();
		let rules = pr.rules(&f).unwrap();
		let h = super::html("demo", &f, &rules);
		assert!(h.starts_with("<!doctype html>") && h.contains("Outbreak: data dictionary"));
		for f in f.fields.iter().filter(|f| f.def.kind.has_data()) {
			assert!(
				h.contains(&format!("<code>{}</code>", f.def.name)),
				"{}",
				f.def.name
			);
		}
		assert!(h.contains("0 to 120")
			&& h.contains("1- Male")
			&& h.contains("Shown only if <code>Ill = (+)</code>")
			&& h.contains("required"));
		assert!(h.contains("Page 2: Illness"));
	}
}

#[cfg(test)]
#[test]
fn write_sample_page() {
	if let Ok(out) = std::env::var("DICT_OUT") {
		let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../target/tmp-enter-tests");
		let p = dir.join("dict-sample.db");
		let _ = std::fs::remove_file(&p);
		crate::model::create_demo(&p).unwrap();
		let pr = epi_data::project::Project::open(&p).unwrap();
		let f = pr.form("Outbreak").unwrap();
		std::fs::write(out, html("demo", &f, &pr.rules(&f).unwrap())).unwrap();
	}
}
