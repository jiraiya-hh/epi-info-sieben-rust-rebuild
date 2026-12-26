//! Values as typed and as stored.

use super::*;

/// A field's stored value as the text the entry widget shows.
pub fn to_text(def: &FieldDef, v: &FieldValue) -> String {
	match v {
		FieldValue::Missing => String::new(),
		FieldValue::Text(t) if def.kind == FieldType::CommentLegal => {
			// stored as the code; shown as the whole "code- meaning"
			def.choices
				.iter()
				.find(|c| comment_code(c) == t.trim())
				.cloned()
				.unwrap_or_else(|| t.clone())
		}
		FieldValue::Text(t) => t.clone(),
		FieldValue::Number(x) => {
			if x.fract() == 0.0 && x.abs() < 1e15 {
				format!("{}", *x as i64)
			} else {
				format!("{x}")
			}
		}
		FieldValue::Date(d) => d.to_string(),
		FieldValue::DateTime(d) => d.to_string(),
		FieldValue::Bool(b) => if *b { "Yes" } else { "No" }.into(),
		FieldValue::Choice(i) => i.to_string(),
		FieldValue::Image(b) => stored_photo(b.len()),
	}
}

/// What an image field's box holds for a picture already in the record.
pub fn stored_photo(bytes: usize) -> String {
	format!("{STORED}{} KB)", bytes.div_ceil(1000))
}

/// Read a picture file for an image field: it must be a picture this app
/// can show (JPEG, PNG, WebP) and at most 10 MB.
pub fn read_picture(path: &str) -> Result<Vec<u8>, String> {
	let p = epi_data::resolve(&std::env::current_dir().unwrap_or_default(), path.trim());
	let meta =
		std::fs::metadata(&p).map_err(|_| format!("there is no file {}", p.display()))?;
	if meta.len() as usize > epi_data::project::MAX_IMAGE {
		return Err(format!(
			"the picture is {} MB; at most 10 MB (make it smaller first)",
			meta.len() / 1_000_000
		));
	}
	let b = std::fs::read(&p).map_err(|e| e.to_string())?;
	match image::guess_format(&b) {
		Ok(
			image::ImageFormat::Jpeg
			| image::ImageFormat::Png
			| image::ImageFormat::WebP,
		) => Ok(b),
		_ => Err("not a picture this can take (JPEG, PNG or WebP)".into()),
	}
}

/// An empty record.
pub fn blank(form: &Form) -> Buffer {
	vec![String::new(); form.fields.len()]
}

/// Load a record into a buffer.
pub fn load(project: &Project, form: &Form, global_id: &str) -> Result<Buffer, DataError> {
	let vals = project.load(form, global_id)?;
	form.fields
		.iter()
		.map(|f| {
			if f.def.kind == FieldType::Grid {
				return project
					.grid_rows_with_ids(form, &f.def.name, global_id)
					.map(|r| grid_text(&r));
			}
			Ok(vals.iter()
				.find(|(n, _)| *n == f.def.name)
				.map(|(_, v)| to_text(&f.def, v))
				.unwrap_or_default())
		})
		.collect()
}

/// A grid's rows as its buffer text: rows on lines, cells split by tabs.
pub fn grid_text(rows: &[Vec<String>]) -> String {
	rows.iter()
		.map(|r| {
			r.iter().map(|c| c.replace(['\t', '\n'], " "))
				.collect::<Vec<_>>()
				.join("\t")
		})
		.collect::<Vec<_>>()
		.join("\n")
}

/// A grid buffer back into rows of `n` cells.
pub fn grid_rows(text: &str, n: usize) -> Vec<Vec<String>> {
	let mut rows = grid_buffer_rows(text, n);
	for row in &mut rows {
		row.truncate(n);
	}
	rows
}

/// Decode the cells and the hidden ID slot together for editing and saving.
pub fn grid_buffer_rows(text: &str, n: usize) -> Vec<Vec<String>> {
	if text.is_empty() {
		return Vec::new();
	}
	text.split('\n')
		.map(|l| {
			let mut r: Vec<String> = l.split('\t').map(str::to_string).collect();
			r.resize(n + 1, String::new());
			r
		})
		.collect()
}

/// What is wrong in a grid's cells, if anything.
pub fn grid_problem(def: &epi_data::project::FieldDef, text: &str) -> Option<String> {
	for (r, row) in grid_rows(text, def.grid.len()).iter().enumerate() {
		if row.iter().all(|c| c.trim().is_empty()) {
			continue;
		}
		for (c, cell) in def.grid.iter().zip(row) {
			let t = cell.trim();
			if t.is_empty() {
				continue;
			}
			let ok = match c.kind {
				FieldType::Number => epi_data::project::finite_number(t).is_some(),
				FieldType::Date => epi_data::date::typing().parse_one(t).is_some(),
				FieldType::YesNo => {
					matches!(
						t.to_lowercase().as_str(),
						"yes" | "no" | "y" | "n" | "1" | "0"
					)
				}
				FieldType::LegalValues => {
					c.choices.is_empty() || c.choices.iter().any(|x| x == t)
				}
				_ => true,
			};
			if !ok {
				return Some(format!(
					"row {}, {}: \"{t}\" is not right",
					r + 1,
					c.text
				));
			}
		}
	}
	None
}

/// Turn the buffer into values, checking each field (errors per field:
/// index into `form.fields`, message). Hidden fields are saved empty and
/// not checked.
pub fn values_shown(
	form: &Form,
	buf: &Buffer,
	shown: &[bool],
) -> Result<Vec<(String, FieldValue)>, FieldErrors> {
	let (mut out, mut errs) = (Vec::new(), Vec::new());
	for (i, f) in form.fields.iter().enumerate() {
		if !f.def.kind.has_data() {
			continue;
		}
		if !shown.get(i).copied().unwrap_or(true) {
			out.push((f.def.name.clone(), FieldValue::Missing));
			continue;
		}
		if f.def.kind == FieldType::Image {
			let t = buf[i].trim();
			if t.starts_with(STORED) {
				continue; // the picture already in the record stays
			}
			match if t.is_empty() {
				Ok(FieldValue::Missing)
			} else {
				read_picture(t).map(FieldValue::Image)
			}
			.and_then(|v| validate(&f.def, &v).map(|_| v))
			{
				Ok(v) => out.push((f.def.name.clone(), v)),
				Err(e) => errs.push((i, e)),
			}
			continue;
		}
		match parse_entry(f.def.kind, &buf[i]).and_then(|v| validate(&f.def, &v).map(|_| v))
		{
			Ok(v) => out.push((f.def.name.clone(), v)),
			Err(e) => errs.push((i, e)),
		}
	}
	if errs.is_empty() {
		Ok(out)
	} else {
		Err(errs)
	}
}

/// The distinct values of column `k` in the code table's rows for `chosen`.
/// Column `k`'s field after its Codes parent changed to `now`. A list
/// keeps its choice (`current`) only if the new parent allows it; any
/// other field takes the one matching value, or is emptied.
pub(super) fn code_child_value(
	table: &[Vec<String>],
	now: &str,
	k: usize,
	list: bool,
	current: &str,
) -> String {
	if now.is_empty() {
		return String::new();
	}
	let allowed = matching(table, now, k);
	if list {
		let keep = allowed.iter().any(|a| a == current.trim());
		return if keep { current.to_string() } else { String::new() };
	}
	match allowed.as_slice() {
		[one] => one.clone(),
		_ => String::new(),
	}
}

pub fn matching(table: &[Vec<String>], chosen: &str, k: usize) -> Vec<String> {
	let mut out: Vec<String> = Vec::new();
	for r in table.iter().skip(1).filter(|r| r.first().is_some_and(|c| c.trim() == chosen)) {
		if let Some(v) = r.get(k).map(|v| v.trim()).filter(|v| !v.is_empty()) {
			if !out.iter().any(|x| x == v) {
				out.push(v.to_string());
			}
		}
	}
	out
}

/// Codes fields, as Epi Info, when a choice changes (compared with
/// `before`; a record just opened is left as stored):
///
/// - a plain field it fills gets the value when exactly one row matches,
///   and is cleared otherwise — never left from an earlier choice;
/// - a field that is itself a list (a state's counties) is narrowed, not
///   filled; its choice is cleared if the new parent no longer allows it.
///
/// Changes cascade (a county cleared clears its code). True if anything
/// changed.
pub fn fill_codes(form: &Form, buf: &mut [String], before: &[String]) -> bool {
	let mut changed = false;
	// what each round compares with: first the values before, then the
	// values at the start of the round before (so a field changed in one
	// round has its own targets handled in the next: State → County → code)
	let mut prev: Vec<String> = before.to_vec();
	for _ in 0..4 {
		let start = buf.to_vec();
		let mut round = false;
		for (i, f) in form
			.fields
			.iter()
			.enumerate()
			.filter(|(_, f)| f.def.kind == FieldType::Codes)
		{
			let now = buf.get(i).map(|t| t.trim().to_string()).unwrap_or_default();
			if prev.get(i).map(|t| t.trim()) == Some(now.as_str()) {
				continue;
			}
			let Some(head) = f.def.code_table.first() else { continue };
			for (k, target) in head.iter().enumerate().skip(1) {
				let Some(j) = form
					.fields
					.iter()
					.position(|x| x.def.name.eq_ignore_ascii_case(target))
				else {
					continue;
				};
				if j >= buf.len() {
					continue;
				}
				let v = code_child_value(
					&f.def.code_table,
					&now,
					k,
					is_list(form.fields[j].def.kind),
					&buf[j],
				);
				if buf[j] != v {
					buf[j] = v;
					changed = true;
					round = true;
				}
			}
		}
		if !round {
			break;
		}
		prev = start;
	}
	changed
}

/// A list narrowed by another Codes field (a state's counties): the
/// choices allowed now, or None when not narrowed.
pub fn narrowed(form: &Form, buf: &[String], i: usize) -> Option<Vec<String>> {
	let name = &form.fields.get(i)?.def.name;
	for (p, f) in form
		.fields
		.iter()
		.enumerate()
		.filter(|(p, f)| *p != i && f.def.kind == FieldType::Codes)
	{
		let Some(k) =
			f.def.code_table.first().and_then(|h| {
				h.iter().skip(1).position(|t| t.eq_ignore_ascii_case(name))
			})
		else {
			continue;
		};
		let chosen = buf.get(p).map(|t| t.trim()).unwrap_or("");
		if !chosen.is_empty() {
			return Some(matching(&f.def.code_table, chosen, k + 1));
		}
	}
	None
}

/// The fields a Codes field fills (by index), with the field filling them.
pub fn filled_by(form: &Form) -> Vec<Option<usize>> {
	let mut by = vec![None; form.fields.len()];
	for (i, f) in form.fields.iter().enumerate().filter(|(_, f)| f.def.kind == FieldType::Codes)
	{
		for target in f.def.code_table.first().into_iter().flatten().skip(1) {
			// a list it narrows is still chosen by hand
			if let Some(j) = form.fields.iter().position(|x| {
				x.def.name.eq_ignore_ascii_case(target) && !is_list(x.def.kind)
			}) {
				by[j] = Some(i);
			}
		}
	}
	by
}

/// How a page is laid out: blocks of rows, each block plain or inside a
/// Group box (the group field's index); a row is one field or several side
/// by side. Only fields `visible` says are shown; group fields themselves
/// are titles, not rows.
pub fn page_blocks(
	form: &Form,
	page_id: Option<i64>,
	visible: impl Fn(usize) -> bool,
) -> Vec<(Option<usize>, Vec<Vec<usize>>)> {
	let vis: Vec<usize> = (0..form.fields.len())
		.filter(|&i| Some(form.fields[i].page_id) == page_id && visible(i))
		.collect();
	// which group box each field is in (Epi Info's Group lists its fields)
	let mut group_of: std::collections::HashMap<usize, usize> =
		std::collections::HashMap::new();
	for &g in vis.iter().filter(|&&g| form.fields[g].def.kind == FieldType::Group) {
		for name in &form.fields[g].def.choices {
			if let Some(j) = vis
				.iter()
				.copied()
				.find(|&j| form.fields[j].def.name.eq_ignore_ascii_case(name))
			{
				group_of.insert(j, g);
			}
		}
	}
	let mut blocks: Vec<(Option<usize>, Vec<Vec<usize>>)> = Vec::new();
	for &i in vis.iter().filter(|&&i| form.fields[i].def.kind != FieldType::Group) {
		let g = group_of.get(&i).copied();
		if blocks.last().is_none_or(|b| b.0 != g) {
			blocks.push((g, Vec::new()));
		}
		let rows = &mut blocks.last_mut().expect("pushed").1;
		let columns = g.and_then(|g| form.fields[g].def.group_columns);
		match rows.last_mut() {
			Some(row)
				if columns.map_or_else(
					|| epi_data::project::beside_previous(form, i),
					|n| row.len() < n,
				) =>
			{
				row.push(i)
			}
			_ => rows.push(vec![i]),
		}
	}
	blocks
}

/// GPS locations: pairs of number fields (latitude, longitude) such as
/// Latitude/Longitude or HomeLat/HomeLong, by field index.
pub fn gps_pairs(form: &Form) -> Vec<(usize, usize)> {
	fn stem(name: &str, ends: &[&str]) -> Option<String> {
		let l = name.to_lowercase();
		ends.iter().find_map(|e| l.strip_suffix(e).map(str::to_string))
	}
	let mut out = Vec::new();
	for (i, f) in form.fields.iter().enumerate() {
		if f.def.kind != FieldType::Number {
			continue;
		}
		let Some(s) = stem(&f.def.name, &["latitude", "lat"]) else { continue };
		let long = form.fields.iter().position(|g| {
			g.def.kind == FieldType::Number
				&& stem(&g.def.name, &["longitude", "long", "lon", "lng"])
					.as_deref() == Some(s.as_str())
		});
		if let Some(j) = long {
			out.push((i, j));
		}
	}
	out
}

/// A location pasted as one piece: "16.68, 97.21", "16.68N 97.21E", a map
/// link (".../@16.68,97.21,15z", "?q=16.68,97.21", "geo:16.68,97.21").
/// None unless it holds a latitude and a longitude in range.
pub fn parse_location(text: &str) -> Option<(f64, f64)> {
	let t = text.trim();
	let t = if let Some(i) = t.find('@') { &t[i + 1..] } else { t };
	let t = ["q=", "query=", "ll=", "geo:", "mlat="]
		.iter()
		.find_map(|k| t.find(k).map(|i| &t[i + k.len()..]))
		.unwrap_or(t);
	let t = t.replace("&mlon=", ",");
	// numbers, each with an optional hemisphere letter after it
	let mut nums: Vec<f64> = Vec::new();
	let chars: Vec<char> = t.chars().collect();
	let mut i = 0;
	while i < chars.len() && nums.len() < 2 {
		let c = chars[i];
		if c.is_ascii_digit()
			|| ((c == '-' || c == '+')
				&& chars.get(i + 1).is_some_and(|d| d.is_ascii_digit()))
		{
			let start = i;
			i += 1;
			while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
				i += 1;
			}
			let mut v: f64 = chars[start..i].iter().collect::<String>().parse().ok()?;
			let mut j = i;
			while j < chars.len() && chars[j] == ' ' {
				j += 1;
			}
			match chars.get(j).map(|c| c.to_ascii_uppercase()) {
				Some('S') | Some('W') => {
					v = -v.abs();
					i = j + 1;
				}
				Some('N') | Some('E') => i = j + 1,
				_ => {}
			}
			nums.push(v);
		} else {
			i += 1;
		}
	}
	match nums[..] {
		[lat, long]
			if (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&long) =>
		{
			Some((lat, long))
		}
		_ => None,
	}
}

/// A form's records; with a parent, only those linked to it.
pub(super) fn fetch(
	project: &Project,
	form: &Form,
	parent: Option<&str>,
) -> Result<Vec<RecordId>, DataError> {
	let mut r = project.records(form)?;
	if let Some(p) = parent {
		r.retain(|x| x.fkey.as_deref() == Some(p));
	}
	Ok(r)
}

/// One record as a dataset (one row), for evaluating rules. A field whose
/// text is not (yet) a valid value counts as missing.
pub fn record_dataset(form: &Form, buf: &Buffer) -> Dataset {
	let columns = form
		.fields
		.iter()
		.enumerate()
		.filter(|(_, f)| f.def.kind.has_data())
		.map(|(i, f)| {
			let v = parse_entry(
				f.def.kind,
				buf.get(i).map(String::as_str).unwrap_or(""),
			)
			.unwrap_or(FieldValue::Missing);
			let data = match f.def.kind {
				FieldType::Number | FieldType::Option => {
					ColumnData::Number(vec![match v {
						FieldValue::Number(x) => Some(x),
						FieldValue::Choice(c) => Some(c as f64),
						_ => None,
					}])
				}
				FieldType::YesNo | FieldType::Checkbox => {
					ColumnData::YesNo(vec![if let FieldValue::Bool(b) = v {
						Some(b)
					} else {
						None
					}])
				}
				FieldType::Date => {
					ColumnData::Date(vec![if let FieldValue::Date(d) = v {
						Some(d)
					} else {
						None
					}])
				}
				FieldType::DateTime => ColumnData::DateTime(vec![
					if let FieldValue::DateTime(d) = v {
						Some(d)
					} else {
						None
					},
				]),
				FieldType::CommentLegal => {
					ColumnData::Text(vec![if let FieldValue::Text(t) = v {
						Some(comment_code(&t).to_string())
					} else {
						None
					}])
				}
				_ => ColumnData::Text(vec![if let FieldValue::Text(t) = v {
					Some(t)
				} else {
					None
				}]),
			};
			Column::new(f.def.name.clone(), data)
		})
		.collect();
	Dataset { columns }
}

/// A calculated value as the text its field shows.
pub fn val_text(kind: FieldType, v: &Val) -> String {
	match v {
		Val::Missing => String::new(),
		Val::Num(x) if kind == FieldType::Number => {
			let r = (x * 1e6).round() / 1e6;
			if r.fract() == 0.0 {
				format!("{}", r as i64)
			} else {
				format!("{r}")
			}
		}
		Val::Num(x) if matches!(kind, FieldType::YesNo | FieldType::Checkbox) => {
			if *x != 0.0 { "Yes" } else { "No" }.into()
		}
		Val::Num(x) => format!("{x}"),
		Val::Bool(b) => if *b { "Yes" } else { "No" }.into(),
		Val::Text(t) => t.clone(),
		Val::Date(d) => d.to_string(),
		Val::DateTime(d) => {
			if kind == FieldType::Date {
				d.date().to_string()
			} else {
				d.to_string()
			}
		}
	}
}
