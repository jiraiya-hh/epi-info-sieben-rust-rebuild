//! "View data": the records as they are now, on a page in the browser to
//! sort, filter and search. Like View() in R, it changes nothing.

use super::*;
use epi_data::{ColumnData, DateOrder};
use std::fmt::Write;

/// More cells than this make a page some browsers cannot open.
const MOST_CELLS: usize = 4_000_000;

/// Text for a script inside a page: no quote, tag or line can end it early.
fn json(text: &str) -> String {
	let mut out = String::with_capacity(text.len() + 2);
	out.push('"');
	for c in text.chars() {
		match c {
			'"' => out.push_str("\\\""),
			'\\' => out.push_str("\\\\"),
			'<' | '>' | '&' | '\u{2028}' | '\u{2029}' | '\0'..='\u{1f}' => {
				out.push_str(&format!("\\u{:04x}", c as u32));
			}
			_ => out.push(c),
		}
	}
	out.push('"');
	out
}

fn list(items: impl Iterator<Item = Option<String>>) -> String {
	let items: Vec<String> = items.map(|v| v.unwrap_or_else(|| "null".into())).collect();
	format!("[{}]", items.join(","))
}

/// Numbers and dates sort by size, not as text.
fn sort_key(data: &ColumnData, row: usize) -> Option<String> {
	match data {
		ColumnData::Number(v) => v[row].map(|x| x.to_string()),
		ColumnData::Date(v) => v[row].map(|d| d.days.to_string()),
		ColumnData::DateTime(v) => v[row].map(|t| t.seconds.to_string()),
		_ => None,
	}
}

fn page(name: &str, columns: &[&epi_data::Column], rows: &[usize], order: DateOrder) -> String {
	let most = MOST_CELLS / columns.len().max(1);
	let (rows, left_out) = (&rows[..rows.len().min(most)], rows.len().saturating_sub(most));
	let mut data = format!(
		"{{\"name\":{},\"left_out\":{left_out},\"rows\":{},\"cols\":[",
		json(name),
		list(rows.iter().map(|i| Some((i + 1).to_string())))
	);
	for (k, column) in columns.iter().enumerate() {
		let number =
			matches!(column.data, ColumnData::Number(_)) && column.labels.is_none();
		let sized = number
			|| matches!(column.data, ColumnData::Date(_) | ColumnData::DateTime(_));
		let keys = if sized {
			list(rows.iter().map(|&i| sort_key(&column.data, i)))
		} else {
			"null".into()
		};
		let values =
			list(rows.iter().map(|&i| column.label_in(i, order).map(|v| json(&v))));
		let comma = if k > 0 { "," } else { "" };
		// writing to a String cannot fail
		let _ = write!(
			data,
			"{comma}{{\"name\":{},\"number\":{number},\"keys\":{keys},\"values\":{values}}}",
			json(&column.name)
		);
	}
	data.push_str("]}");
	include_str!("../assets/view.html").replacen("/*DATA*/null", &data, 1)
}

impl App {
	/// The records in use, in a private page that goes when Analysis closes.
	pub(super) fn view_data(&mut self) {
		use std::io::Write;
		let Some(session) = &self.session else { return };
		let Some((columns, rows)) = session.shown() else { return };
		let name = session.data_name.as_deref().unwrap_or("Data");
		let html = page(name, &columns, &rows, session.display_date_order);
		let page = tempfile::Builder::new()
			.prefix("sieben-view-")
			.suffix(".html")
			.tempfile_in(epi_data::pages::folder())
			.and_then(|mut f| {
				f.write_all(html.as_bytes()).map(|()| f.into_temp_path())
			});
		match page {
			Ok(page) => {
				self.status = open_with_desktop(&page);
				self.print_pages.push(page);
			}
			Err(e) => self.status = format!("Could not prepare the data to view: {e}"),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_page_holds_the_records_in_use_and_nothing_can_break_out() {
		let dir = tempfile::tempdir().unwrap();
		let rows = "ID,Name,Onset,Secret\n3,</script><b>x,2025-03-04,s\n1,\"a \"\"q\"\" \\\",2025-02-10,s\n2,,,s\n9,Gone,,s\n";
		std::fs::write(dir.path().join("a.csv"), rows).unwrap();
		let mut s = Session::new(dir.path());
		let program = "READ {a.csv}\nHIDE Secret\nSELECT ID < 9\nSORT ID";
		s.run(&parse(program).unwrap()).unwrap();
		let (columns, rows) = s.shown().unwrap();
		assert_eq!(rows, [1, 2, 0], "selected, and in SORT order");
		let html = page("a.csv", &columns, &rows, DateOrder::DayMonthYear);
		assert!(!html.contains("Secret") && !html.contains("Gone"));
		assert_eq!(html.matches("</script>").count(), 1);
		assert!(html.contains(
			r#""values":["a \"q\" \\",null,"\u003c/script\u003e\u003cb\u003ex"]"#
		));
		assert!(html.contains(r#""rows":[2,3,1]"#), "the place in the file");
		assert!(html.contains(r#""values":["10/02/2025",null,"04/03/2025"]"#));
		assert!(!html.contains("/*DATA*/"));
	}
}
