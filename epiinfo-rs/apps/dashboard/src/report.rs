//! A dashboard as a web page.

use super::*;

/// The time of day now, in the computer's own time zone.
pub(super) fn clock() -> String {
	let t = epi_data::DateTime::local_now().to_string();
	t.split(' ').nth(1).unwrap_or(&t).to_string()
}

/// Keep surrounding report text while rendering frequency tables from their cells.
pub(super) fn card_report_html(out: &model::CardOut, esc: impl Fn(&str) -> String) -> String {
	use std::fmt::Write as _;

	let mut html = String::new();
	let mut start = 0;
	for table in out.frequencies.iter().filter(|table| table.web_table) {
		let prefix = &out.text[start..table.range.start];
		if !prefix.trim().is_empty() {
			write!(html, "<pre>{}</pre>", esc(prefix)).unwrap();
		}
		html.push_str(&table.html_table());
		start = table.range.end;
	}
	let tail = &out.text[start..];
	if !tail.trim().is_empty() {
		write!(html, "<pre>{}</pre>", esc(tail)).unwrap();
	}
	html
}

pub(super) fn line_list_html(
	list: &epi_analysis::program::interp::ListOutput,
	esc: impl Fn(&str) -> String,
) -> String {
	use std::fmt::Write as _;

	let mut html = String::from("<table class=\"line-list\"><thead><tr>");
	for heading in &list.headings {
		write!(html, "<th>{}</th>", esc(heading)).unwrap();
	}
	html.push_str("</tr></thead><tbody>");
	for row in &list.rows {
		html.push_str("<tr>");
		for cell in row {
			write!(html, "<td>{}</td>", esc(cell)).unwrap();
		}
		html.push_str("</tr>");
	}
	html.push_str("</tbody></table>");
	if list.omitted > 0 {
		let note = tr("…and {n} more").replace("{n}", &list.omitted.to_string());
		write!(html, "<p>{}</p>", esc(&note)).unwrap();
	}
	html
}

/// The dashboard as one web page: cards in a grid, charts as pictures.
pub(super) fn page_html(d: &Dashboard, r: &Results) -> String {
	let esc = |t: &str| t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
	let mut body = String::new();
	for (c, o) in d.cards.iter().zip(&r.cards) {
		let (col, w) = c.place.map_or((1, 6), |p| (p.col + 1, p.w));
		body.push_str(&format!(
			"<section{class} style=\"grid-column: {col} / span {w}\"><h2>{}</h2>",
			esc(&c.title()),
			class = if o.graphs.is_empty() { "" } else { " class=\"chart\"" }
		));
		if !c.filter.trim().is_empty() {
			body.push_str(&format!(
				"<p class=\"meta\">where {}</p>",
				esc(c.filter.trim())
			));
		}
		if let Some(e) = &o.error {
			body.push_str(&format!("<p class=\"error\">{}</p>", esc(e)));
		}
		for g in &o.graphs {
			body.push_str(&format!(
				"<figure>{}</figure>",
				epi_graph::svg(g, epi_graph::Theme::Light, 900.0, 480.0)
			));
		}
		if let Some(list) = &o.list {
			body.push_str(&line_list_html(list, esc));
		} else if (o.graphs.is_empty() || c.shows_graph_text()) && !o.text.is_empty() {
			body.push_str(&card_report_html(o, esc));
		}
		body.push_str("</section>\n");
	}
	let source = epi_data::postgres_security::saved_address(&d.source);
	// the page is shared: the file's name, not the folders of this computer
	let source = if source.contains("://") {
		source
	} else {
		source.rsplit(['/', '\\']).next().unwrap_or_default().to_string()
	};
	let source = if d.form.is_empty() { source } else { format!("{source}:{}", d.form) };
	let filter = if d.filter.trim().is_empty() {
		String::new()
	} else {
		format!(" · filter: {}", esc(d.filter.trim()))
	};
	format!(
		"<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>Dashboard</title>\n<style>\nbody {{ background:#fcfcfb; color:#0b0b0b; font-family: 'Noto Sans', sans-serif; margin: 24px auto; padding: 0 16px; max-width: 1400px; }}\nh1 {{ font-family: 'Noto Sans', sans-serif; font-weight:600; font-size: 22px; margin-bottom: 4px; }}\n.meta {{ color:#52514e; font-size: 13px; margin-bottom: 18px; }}\n.grid {{ display:grid; grid-template-columns: repeat(12, 1fr); gap: 16px; }}\n@media print, (max-width: 899px) {{ .grid {{ grid-template-columns: 1fr; }} .grid section {{ grid-column: 1 !important; }} }}\nsection {{ border: 1px solid #e1e0d9; border-radius: 8px; padding: 12px 14px; background: #fff; overflow-x: auto; }}\n@media print {{ .grid {{ display:block; }} section {{ overflow:visible; margin-bottom:16px; }} section.chart {{ break-inside:avoid; page-break-inside:avoid; }} figure svg {{ max-height:18cm; }} tr {{ break-inside:avoid; }} }}\n.line-list {{ table-layout:fixed; }}\n.line-list th, .line-list td {{ text-align:left; overflow-wrap:anywhere; white-space:pre-wrap; }}\nh2 {{ font-size: 15px; margin: 0 0 8px; }}\npre {{ font-size: 12px; line-height: 1.35; margin: 0; }}\ntable {{ border-collapse: collapse; width: 100%; font-size: 13px; }}\nth, td {{ padding: 4px 8px; border-bottom: 1px solid #e1e0d9; text-align: right; }}\nth:first-child, td:first-child {{ text-align: left; }}\nfigure {{ margin: 0; }} figure svg {{ max-width: 100%; height: auto; }}\n.error {{ color:#c0392b; }}\n</style></head><body>\n<h1>Dashboard</h1>\n<p class=\"meta\">{} · {} of {} records{} · {}</p>\n<div class=\"grid\">\n{body}</div>\n</body></html>\n",
		esc(&source),
		r.shown,
		r.total,
		filter,
		clock()
	)
}
