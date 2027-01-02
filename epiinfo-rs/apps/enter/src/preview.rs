//! Preview: one page of the form as a web page, laid out as the Form
//! Designer puts it (Epi Info 7's pixels, fonts in points, group boxes, the
//! page's background). The fields can be typed in and Tab follows the tab
//! order, but nothing is saved.

use crate::canvas::{page_layout, Laid};
use crate::Entry;
use epi_data::project::{Background, FieldDef, FieldType, FontSpec, Form};

fn esc(t: &str) -> String {
	t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Bytes as base64, for a picture inside the page.
fn base64(bytes: &[u8]) -> String {
	const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
	let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
	for chunk in bytes.chunks(3) {
		let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
		let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
		for k in 0..4 {
			if k <= chunk.len() {
				out.push(ABC[(n >> (18 - 6 * k) & 63) as usize] as char);
			} else {
				out.push('=');
			}
		}
	}
	out
}

fn picture_type(bytes: &[u8]) -> &'static str {
	match bytes {
		[0x89, b'P', b'N', b'G', ..] => "image/png",
		[0xFF, 0xD8, ..] => "image/jpeg",
		[b'G', b'I', b'F', ..] => "image/gif",
		[b'B', b'M', ..] => "image/bmp",
		_ => "image/webp",
	}
}

/// CSS for a stored font (any family falls back to Noto Sans / sans-serif).
fn font_css(spec: Option<&FontSpec>) -> String {
	let f = spec.cloned().unwrap_or_else(FontSpec::standard);
	// Segoe UI where it is installed, else Selawik (embedded below)
	let selawik = if segoe_bold(&f.family).is_some() { "'Selawik'," } else { "" };
	format!(
		"font-family:'{}',{selawik}'Noto Sans','Noto Sans Myanmar',sans-serif;font-size:{}pt;{}{}",
		esc(&f.family).replace('\'', ""),
		f.size,
		if f.bold() || segoe_bold(&f.family) == Some(true) { "font-weight:bold;" } else { "" },
		if f.italic() { "font-style:italic;" } else { "" }
	)
}

/// Weight implied by a Segoe UI text face recorded as a family name.
fn segoe_bold(family: &str) -> Option<bool> {
	match family.trim().to_ascii_lowercase().as_str() {
		"segoe ui" | "segoe ui light" | "segoe ui semilight" => Some(false),
		"segoe ui semibold" | "segoe ui bold" | "segoe ui black" => Some(true),
		_ => None,
	}
}

/// Selawik inside the page, when a field asks for Segoe UI (SIL OFL 1.1).
fn selawik_faces(form: &Form) -> String {
	let used = form.fields.iter().any(|f| {
		[&f.def.prompt_font, &f.def.control_font]
			.into_iter()
			.flatten()
			.any(|s| segoe_bold(&s.family).is_some())
	});
	if !used {
		return String::new();
	}
	[(epi_ui::form_fonts::SELAWIK, "normal"), (epi_ui::form_fonts::SELAWIK_BOLD, "bold")]
		.iter()
		.map(|(bytes, weight)| {
			format!(
				"@font-face{{font-family:'Selawik';font-weight:{weight};src:url(data:font/ttf;base64,{})}}\n",
				base64(bytes)
			)
		})
		.collect()
}

fn background_css(b: Option<&Background>) -> String {
	let Some(b) = b else { return "background:#fff;".into() };
	let mut css = match b.color {
		Some(c) => {
			let [_, r, g, bl] = c.to_be_bytes();
			format!("background-color:rgb({r},{g},{bl});")
		}
		None => "background-color:#fff;".into(),
	};
	if let Some(img) = &b.image {
		css += &format!(
			"background-image:url(data:{};base64,{});",
			picture_type(img),
			base64(img)
		);
		css += match b.layout.to_ascii_lowercase().as_str() {
			"tile" => "background-repeat:repeat;",
			"stretch" => "background-repeat:no-repeat;background-size:100% 100%;",
			"center" => "background-repeat:no-repeat;background-position:center;",
			_ => "background-repeat:no-repeat;background-position:left top;",
		};
	}
	css
}

fn place(r: &eframe::egui::Rect) -> String {
	format!(
		"left:{}px;top:{}px;width:{}px;height:{}px;",
		r.left(),
		r.top(),
		r.width(),
		r.height()
	)
}

/// The choices a list shows (codes: the first column of the code table).
fn choices(def: &FieldDef) -> Vec<String> {
	match def.kind {
		FieldType::YesNo => vec!["Yes".into(), "No".into()],
		FieldType::Codes => {
			def.code_table.iter().skip(1).filter_map(|r| r.first().cloned()).collect()
		}
		_ => def.choices.clone(),
	}
}

/// The box a field is typed into, as an HTML control.
fn control(def: &FieldDef, tab: i64, laid: &Laid) -> String {
	let style = format!(
		"position:absolute;{}{}",
		place(&laid.control),
		font_css(def.control_font.as_ref())
	);
	let ro = if def.read_only || def.kind == FieldType::AutoId || def.kind == FieldType::Mirror
	{
		" readonly"
	} else {
		""
	};
	let attrs =
		format!("tabindex=\"{tab}\" title=\"{}\" style=\"{style}\"{ro}", esc(&def.name));
	match def.kind {
		FieldType::Multiline => format!("<textarea {attrs}></textarea>"),
		FieldType::Date => format!("<input type=\"date\" {attrs}>"),
		FieldType::Time => format!("<input type=\"time\" {attrs}>"),
		FieldType::DateTime => format!("<input type=\"datetime-local\" {attrs}>"),
		FieldType::Number => format!("<input inputmode=\"decimal\" {attrs}>"),
		FieldType::Phone => format!("<input type=\"tel\" {attrs}>"),
		FieldType::Uppercase => {
			format!("<input {attrs} oninput=\"this.value=this.value.toUpperCase()\">")
		}
		FieldType::Checkbox => {
			let text = if laid.single {
				format!(" {}", esc(&def.prompt))
			} else {
				String::new()
			};
			format!(
				"<label style=\"{style}display:flex;align-items:center;gap:6px\"><input type=\"checkbox\" tabindex=\"{tab}\">{text}</label>"
			)
		}
		FieldType::Option => {
			let radios: String = def
				.choices
				.iter()
				.map(|c| format!("<label><input type=\"radio\" name=\"{}\" tabindex=\"{tab}\"> {}</label> ", esc(&def.name), esc(c)))
				.collect();
			format!("<div style=\"{style}\">{radios}</div>")
		}
		FieldType::YesNo
		| FieldType::LegalValues
		| FieldType::CommentLegal
		| FieldType::Codes => {
			let opts: String = choices(def)
				.iter()
				.map(|c| format!("<option>{}</option>", esc(c)))
				.collect();
			format!("<select {attrs}><option></option>{opts}</select>")
		}
		FieldType::Grid => {
			let heads: String =
				def.grid.iter()
					.map(|c| format!("<th>{}</th>", esc(&c.text)))
					.collect();
			let cells: String = def.grid.iter().map(|_| "<td><input></td>").collect();
			format!("<div class=\"grid\" style=\"{style}\"><table><tr>{heads}</tr><tr>{cells}</tr></table></div>")
		}
		FieldType::Image => format!("<div class=\"photo\" style=\"{style}\">Photo</div>"),
		FieldType::Related | FieldType::CommandButton => format!(
			"<button tabindex=\"{tab}\" style=\"{style}\">{}</button>",
			esc(&def.prompt)
		),
		FieldType::Mirror => format!(
			"<input {attrs} placeholder=\"= {}\">",
			esc(def.mirror_of.as_deref().unwrap_or(""))
		),
		_ => format!("<input {attrs}>"),
	}
}

/// The page as a web page.
pub(super) fn html(form: &Form, page_id: i64) -> String {
	let (size, laid) = page_layout(form, page_id);
	let page = form.pages.iter().find(|p| p.page_id == page_id);
	let page_name = page.map_or("", |p| p.name.as_str());
	let mut body = String::new();
	// groups first, behind the fields inside them
	let mut order: Vec<&Laid> = laid.iter().collect();
	order.sort_by_key(|l| form.fields[l.index].def.kind != FieldType::Group);
	for l in order {
		let f = &form.fields[l.index];
		let def = &f.def;
		match def.kind {
			FieldType::Group => {
				body += &format!(
				"<fieldset title=\"{}\" style=\"{}{}\"><legend style=\"{}\">{}</legend></fieldset>\n",
				esc(&def.name),
				place(&l.control),
				def.background.map_or(String::new(), |c| {
					let [a, r, g, b] = c.to_be_bytes();
					format!("background:rgba({r},{g},{b},{:.2});", f32::from(a) / 255.0)
				}),
				font_css(def.control_font.as_ref()),
				esc(&def.prompt)
			)
			}
			FieldType::Label => {
				body += &format!(
					"<div class=\"label\" title=\"{}\" style=\"{}width:{}px;height:auto;{}\">{}</div>\n",
					esc(&def.name),
					place(&l.control),
					l.control.width(),
					font_css(def.control_font.as_ref()),
					esc(&def.prompt)
				)
			}
			_ => {
				if !l.single && !def.prompt.is_empty() {
					body += &format!(
						"<div class=\"prompt\" style=\"left:{}px;top:{}px;{}\">{}{}</div>\n",
						l.prompt.left(),
						l.prompt.top(),
						font_css(def.prompt_font.as_ref()),
						esc(&def.prompt),
						if def.required { " *" } else { "" }
					);
				}
				body += &control(def, f.tab_index.max(1), l);
				body.push('\n');
			}
		}
	}
	format!(
		"<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\"><title>{form} · {page} (preview)</title>\n<style>\n{faces}\
		body{{margin:0;padding:16px;background:#e8e8e8;font-family:'Noto Sans',sans-serif}}\n\
		.note{{margin:0 0 10px;color:#444;font-size:14px}}\n\
		.page{{position:relative;box-shadow:0 1px 4px rgba(0,0,0,.3);overflow:hidden}}\n\
		.page *{{box-sizing:border-box}}\n\
		.prompt,.label{{position:absolute;white-space:nowrap}}\n\
		.label{{white-space:pre-wrap}}\n\
		fieldset{{position:absolute;margin:0;padding:0;border:1px solid #888;border-radius:3px}}\n\
		legend:empty{{display:none}}
		legend{{padding:0 3px;margin-left:6px}}\n\
		input,select,textarea,button{{margin:0;padding:1px 4px;border:1px solid #7a7a7a;background:#fff}}\n\
		.grid{{overflow:auto;border:1px solid #7a7a7a;background:#fff}} .grid table{{border-collapse:collapse;width:100%}}\n\
		.grid th,.grid td{{border:1px solid #ccc;padding:0;font-weight:normal}} .grid input{{border:0;width:100%}}\n\
		.photo{{border:1px dashed #888;display:flex;align-items:center;justify-content:center;color:#666;background:#fafafa}}\n\
		</style></head><body>\n<p class=\"note\">Preview of <b>{form}</b> · page <b>{page}</b>. Type and press Tab to try it; nothing here is saved.</p>\n\
		<div class=\"page\" style=\"width:{w}px;height:{h}px;{bg}\">\n{body}</div>\n</body></html>\n",
		form = esc(&form.name),
		page = esc(page_name),
		w = size.x,
		h = size.y,
		bg = background_css(page.and_then(|p| p.background.as_ref())),
		faces = selawik_faces(form),
	)
}

/// Write the page's preview and open it in the browser; says what happened.
pub(super) fn open(e: &Entry, page_id: i64) -> String {
	let safe: String =
		e.form.name.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
	let out = epi_data::pages::folder().join(format!("sieben-preview-{safe}-{page_id}.html"));
	match std::fs::write(&out, html(&e.form, page_id)) {
		Ok(()) => epi_ui::files::open_with_desktop(&out),
		Err(err) => format!("Could not write the preview: {err}"),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn surveillance_semibold_uses_embedded_bold_face() {
		let css = font_css(Some(&FontSpec::new("Segoe UI Semibold", "Regular", 21.75)));
		assert!(css.contains("'Segoe UI Semibold','Selawik'"));
		assert!(css.contains("font-weight:bold;"));
		assert_eq!(segoe_bold("Segoe UI Symbol"), None);
	}

	#[test]
	fn base64_matches_the_standard() {
		assert_eq!(base64(b""), "");
		assert_eq!(base64(b"f"), "Zg==");
		assert_eq!(base64(b"fo"), "Zm8=");
		assert_eq!(base64(b"foo"), "Zm9v");
		assert_eq!(base64(b"foobar"), "Zm9vYmFy");
	}

	#[test]
	fn preview_places_each_field_in_tab_order() {
		use epi_data::project::Project;
		let path = std::env::temp_dir()
			.join(format!("sieben-preview-{}.db", std::process::id()));
		let _ = std::fs::remove_file(&path);
		let mut project = Project::create(&path, "Study").unwrap();
		let form = project.add_form("Cases").unwrap();
		let page = form.pages[0].page_id;
		for (name, kind, x) in
			[("Age", FieldType::Number, 0.1), ("Sex", FieldType::YesNo, 0.5)]
		{
			let mut def = FieldDef::new(name, &format!("{name}?"), kind);
			def.prompt_position = Some((x, 0.1));
			(def.left, def.top) = (x, 0.13);
			project.add_field("Cases", page, &def).unwrap();
		}
		let form = project.form("Cases").unwrap();
		let html = html(&form, page);
		assert!(html.contains("Age?") && html.contains("<select tabindex=\"2\""), "{html}");
		assert!(
			html.contains("left:78px;top:101.6")
				|| html.contains("left:78px;top:102px"),
			"{html}"
		);
		drop(project);
		std::fs::remove_file(path).unwrap();
	}
}
