//! SUMMARIZE, MERGE and RELATE: making a dataset from groups, or from two
//! datasets. Plain data operations; the command language calls them.
//!
//! Keys are compared as shown (so the number 1 and the text "1" match; text
//! ignores case and surrounding spaces). Values keep their kind where they
//! can: a field in both datasets keeps the current dataset's kind, and the
//! other's values are converted to it (text always works).

use crate::values::key;
use epi_data::{Column, ColumnData, Dataset};

/// An aggregate of SUMMARIZE: `name::FUNC(var)`.
#[derive(Debug, Clone, PartialEq)]
pub struct Aggregate {
	pub name: String,
	/// COUNT, SUM, AVG, MIN, MAX, FIRST, LAST, STDEV, VAR (any case).
	pub func: String,
	/// None for COUNT() (records).
	pub var: Option<String>,
}

fn column<'a>(d: &'a Dataset, name: &str) -> Result<&'a Column, String> {
	d.column(name).ok_or_else(|| format!("there is no variable called \"{name}\""))
}

fn as_number(c: &ColumnData, i: usize) -> Option<f64> {
	match c {
		ColumnData::Number(v) => v[i],
		ColumnData::YesNo(v) => v[i].map(|b| if b { 1.0 } else { 0.0 }),
		ColumnData::Date(v) => v[i].map(|d| d.days as f64),
		ColumnData::DateTime(v) => v[i].map(|d| d.seconds as f64),
		ColumnData::Text(v) => v[i].as_deref().and_then(|t| t.trim().parse().ok()),
	}
}

/// One SUMMARIZE aggregate (COUNT, SUM, AVG ...) over each group of rows.
fn aggregate(d: &Dataset, a: &Aggregate, groups: &[Vec<usize>]) -> ColumnData {
	let f = a.func.to_ascii_uppercase();
	let col = a.var.as_deref().map(|v| d.column(v).expect("checked"));
	match (f.as_str(), col) {
		("FIRST" | "LAST", Some(c)) => {
			let pick: Vec<usize> = groups
				.iter()
				.map(|g| if f == "FIRST" { g[0] } else { g[g.len() - 1] })
				.collect();
			one(d, &c.name).take_rows(&pick).columns.remove(0).data
		}
		("MIN" | "MAX", Some(c))
			if matches!(c.data, ColumnData::Date(_) | ColumnData::DateTime(_)) =>
		{
			let pick: Vec<Option<usize>> = groups
				.iter()
				.map(|g| {
					let present =
						g.iter().copied()
							.filter(|&i| !c.data.is_missing(i));
					if f == "MIN" {
						present.min_by_key(|&i| {
							as_number(&c.data, i).unwrap_or(0.0) as i64
						})
					} else {
						present.max_by_key(|&i| {
							as_number(&c.data, i).unwrap_or(0.0) as i64
						})
					}
				})
				.collect();
			one(d, &c.name).take_rows_opt(&pick).columns.remove(0).data
		}
		_ => ColumnData::Number(
			groups.iter()
				.map(|g| {
					let vals: Vec<f64> = match col {
						Some(c) => g
							.iter()
							.filter_map(|&i| as_number(&c.data, i))
							.collect(),
						None => vec![1.0; g.len()],
					};
					let n = vals.len() as f64;
					let mean = vals.iter().sum::<f64>() / n;
					let var = vals
						.iter()
						.map(|x| (x - mean).powi(2))
						.sum::<f64>() / (n - 1.0);
					match f.as_str() {
						"COUNT" => Some(n),
						_ if vals.is_empty() => None,
						"SUM" => Some(vals.iter().sum()),
						"AVG" => Some(mean),
						"MIN" => vals.iter().copied().reduce(f64::min),
						"MAX" => vals.iter().copied().reduce(f64::max),
						"VAR" => (n > 1.0).then_some(var),
						_ => (n > 1.0).then(|| var.sqrt()),
					}
				})
				.collect(),
		),
	}
}

/// SUMMARIZE: one row per group of `strata` (all records as one group when
/// none), with each aggregate. Group columns keep their kind and labels.
pub fn summarize(d: &Dataset, aggs: &[Aggregate], strata: &[String]) -> Result<Dataset, String> {
	let scols: Vec<&Column> = strata.iter().map(|s| column(d, s)).collect::<Result<_, _>>()?;
	for a in aggs {
		let f = a.func.to_ascii_uppercase();
		if !["COUNT", "SUM", "AVG", "MIN", "MAX", "FIRST", "LAST", "STDEV", "VAR"]
			.contains(&f.as_str())
		{
			return Err(format!("{}() is not a SUMMARIZE function (COUNT, SUM, AVG, MIN, MAX, FIRST, LAST, STDEV, VAR)", a.func));
		}
		match &a.var {
			Some(v) => {
				column(d, v)?;
			}
			None if f != "COUNT" => {
				return Err(format!("{}() needs a variable, e.g. {}(AGE)", f, f))
			}
			None => {}
		}
	}
	// groups in Epi Info order (stored values ascending)
	let mut rows: Vec<usize> = (0..d.rows()).collect();
	let keys = |i: usize| scols.iter().map(|c| key(&c.data, i)).collect::<Vec<_>>();
	rows.sort_by(|&a, &b| {
		keys(a).iter()
			.zip(keys(b).iter())
			.zip(&scols)
			.map(|((x, y), c)| crate::values::compare(c, x, y))
			.find(|o| o.is_ne())
			.unwrap_or(std::cmp::Ordering::Equal)
			.then(a.cmp(&b))
	});
	let mut groups: Vec<Vec<usize>> = Vec::new();
	for i in rows {
		match groups.last_mut() {
			Some(g) if keys(g[0]) == keys(i) => g.push(i),
			_ => groups.push(vec![i]),
		}
	}
	if strata.is_empty() && groups.is_empty() {
		groups.push(Vec::new());
	}
	let firsts: Vec<usize> = groups.iter().filter_map(|g| g.first().copied()).collect();
	let mut out = Dataset { columns: Vec::new() };
	for c in &scols {
		let mut col = d
			.take_rows(&firsts)
			.columns
			.into_iter()
			.find(|x| x.name == c.name)
			.expect("strata column");
		col.name = c.name.clone();
		out.columns.push(col);
	}
	for a in aggs {
		out.columns.push(Column::new(a.name.clone(), aggregate(d, a, &groups)));
	}
	Ok(out)
}

/// A dataset of just one column (to take rows from).
fn one(d: &Dataset, name: &str) -> Dataset {
	Dataset { columns: d.column(name).into_iter().cloned().collect() }
}

/// The match text of record `i`'s key (several fields joined).
fn key_text(d: &Dataset, cols: &[String], i: usize) -> Option<String> {
	let mut parts = Vec::new();
	for c in cols {
		let t = d.column(c)?.data.display(i)?;
		parts.push(t.trim().to_lowercase());
	}
	Some(parts.join("\u{1f}"))
}

fn key_label(d: &Dataset, cols: &[String], i: usize) -> String {
	cols.iter()
		.map(|c| {
			d.column(c)
				.and_then(|c| c.data.display(i))
				.unwrap_or_else(|| "(missing)".into())
		})
		.collect::<Vec<_>>()
		.join(" / ")
}

/// Put `src[j]` into `dst[i]`, converting to `dst`'s kind; false if it
/// cannot be converted.
fn set_from(dst: &mut ColumnData, i: usize, src: &ColumnData, j: usize) -> bool {
	let text = src.display(j);
	match dst {
		ColumnData::Text(v) => v[i] = text,
		ColumnData::Number(v) => match (src, &text) {
			(ColumnData::Number(s), _) => v[i] = s[j],
			(_, None) => v[i] = None,
			(_, Some(t)) => match t.trim().parse() {
				Ok(x) => v[i] = Some(x),
				Err(_) => return false,
			},
		},
		ColumnData::YesNo(v) => match (src, &text) {
			(ColumnData::YesNo(s), _) => v[i] = s[j],
			(_, None) => v[i] = None,
			(_, Some(t)) => match t.trim().to_ascii_lowercase().as_str() {
				"yes" | "1" | "true" => v[i] = Some(true),
				"no" | "0" | "false" => v[i] = Some(false),
				_ => return false,
			},
		},
		ColumnData::Date(v) => match &text {
			None => v[i] = None,
			// `with_dates` already turned 05/02/2026 into 2026-02-05; what is
			// left with slashes could not be read safely
			Some(t) => match epi_data::DateOrder::YearMonthDay.parse(t) {
				Some(d) => v[i] = Some(d),
				None => return false,
			},
		},
		ColumnData::DateTime(v) => match &text {
			None => v[i] = None,
			Some(t) => match epi_data::DateOrder::YearMonthDay.parse_time(t) {
				Some(d) => v[i] = Some(d),
				None => return false,
			},
		},
	}
	true
}

/// A column of `n` missing values of the same kind as `like`.
fn empty_like(like: &ColumnData, n: usize) -> ColumnData {
	match like {
		ColumnData::Number(_) => ColumnData::Number(vec![None; n]),
		ColumnData::Text(_) => ColumnData::Text(vec![None; n]),
		ColumnData::YesNo(_) => ColumnData::YesNo(vec![None; n]),
		ColumnData::Date(_) => ColumnData::Date(vec![None; n]),
		ColumnData::DateTime(_) => ColumnData::DateTime(vec![None; n]),
	}
}

fn grow(c: &mut ColumnData, extra: usize) {
	match c {
		ColumnData::Number(v) => v.extend(std::iter::repeat_n(None, extra)),
		ColumnData::Text(v) => v.extend(std::iter::repeat_n(None, extra)),
		ColumnData::YesNo(v) => v.extend(std::iter::repeat_n(None, extra)),
		ColumnData::Date(v) => v.extend(std::iter::repeat_n(None, extra)),
		ColumnData::DateTime(v) => v.extend(std::iter::repeat_n(None, extra)),
	}
}

/// What MERGE does with the other file's records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeMode {
	/// Matched records get the other's values; unmatched are added (the
	/// default).
	Both,
	/// Only fill in matched records.
	Update,
	/// Only add the unmatched records.
	Append,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct MergeReport {
	pub updated: usize,
	pub appended: usize,
	pub skipped: usize,
	pub skipped_keys: Vec<String>,
	/// Values that could not be converted to the field's kind (field, count).
	pub not_converted: Vec<(String, usize)>,
}

/// Copy row `j` of `other` into row `i` of `out`: every non-key field
/// that has a value. Values that do not fit are counted in `bad` by field.
fn update_row(
	out: &mut Dataset,
	i: usize,
	other: &Dataset,
	j: usize,
	ko: &[String],
	bad: &mut std::collections::BTreeMap<String, usize>,
) {
	for c in &other.columns {
		if ko.iter().any(|x| x.eq_ignore_ascii_case(&c.name)) || c.data.is_missing(j) {
			continue;
		}
		let dst = out
			.columns
			.iter_mut()
			.find(|x| x.name.eq_ignore_ascii_case(&c.name))
			.expect("added above");
		if !set_from(&mut dst.data, i, &c.data, j) {
			*bad.entry(c.name.clone()).or_default() += 1;
		}
	}
}

/// `other` with its text dates (05/02/2026) written YYYY-MM-DD where they go
/// into a date column of `cur`, each column read one way throughout.
fn with_dates<'a>(
	cur: &Dataset,
	other: &'a Dataset,
	keys: &[(String, String)],
) -> std::borrow::Cow<'a, Dataset> {
	let mut out = std::borrow::Cow::Borrowed(other);
	for (i, c) in other.columns.iter().enumerate() {
		let ColumnData::Text(values) = &c.data else { continue };
		let target = keys
			.iter()
			.find(|(_, k)| k.eq_ignore_ascii_case(&c.name))
			.map_or(&c.name, |(k, _)| k);
		let into_date = cur.column(target).is_some_and(|t| {
			matches!(t.data, ColumnData::Date(_) | ColumnData::DateTime(_))
		});
		let texts = values.iter().flatten().map(String::as_str);
		let order = epi_data::date::written_order(texts, epi_data::date::typing()).0;
		let (true, Some(order)) = (into_date, order) else { continue };
		let read = |t: &String| match order.parse_time(t) {
			Some(time) => time.to_string(),
			None => t.clone(),
		};
		out.to_mut().columns[i].data =
			ColumnData::Text(values.iter().map(|v| v.as_ref().map(read)).collect());
	}
	out
}

/// MERGE: records of `other` update the matching records of `cur` (by key)
/// and/or are added to it. `keys` pairs (current field, other field).
pub fn merge(
	cur: &Dataset,
	other: &Dataset,
	keys: &[(String, String)],
	mode: MergeMode,
) -> Result<(Dataset, MergeReport), String> {
	let other = &*with_dates(cur, other, keys);
	let (kc, ko): (Vec<String>, Vec<String>) = keys.iter().cloned().unzip();
	for k in &kc {
		column(cur, k)?;
	}
	for k in &ko {
		column(other, k)?;
	}
	let n = cur.rows();
	let mut out = cur.clone();
	// new fields from the other dataset
	for c in &other.columns {
		if out.column(&c.name).is_none()
			&& !ko.iter().any(|k| k.eq_ignore_ascii_case(&c.name))
		{
			out.columns.push(Column {
				name: c.name.clone(),
				data: empty_like(&c.data, n),
				labels: c.labels.clone(),
				text_order: c.text_order.clone(),
				prompt: c.prompt.clone(),
				dates: None,
				repeats: None,
				letters_guessed: false,
			});
		}
	}
	let mut index: std::collections::HashMap<String, Vec<usize>> =
		std::collections::HashMap::new();
	for i in 0..n {
		if let Some(k) = key_text(cur, &kc, i) {
			index.entry(k).or_default().push(i);
		}
	}
	let mut report = MergeReport::default();
	let mut bad: std::collections::BTreeMap<String, usize> = Default::default();
	let mut appended_rows: Vec<usize> = Vec::new();
	for j in 0..other.rows() {
		let k = key_text(other, &ko, j);
		match k.as_ref().and_then(|k| index.get(k)) {
			Some(targets) => {
				if mode == MergeMode::Append {
					report.skipped += 1;
					if report.skipped_keys.len() < 10 {
						report.skipped_keys.push(key_label(other, &ko, j));
					}
					continue;
				}
				for &i in targets {
					update_row(&mut out, i, other, j, &ko, &mut bad);
				}
				report.updated += targets.len();
			}
			None => {
				if mode != MergeMode::Update {
					appended_rows.push(j);
				}
			}
		}
	}
	// appended records: the other's values (keys mapped to the current names)
	let start = out.rows();
	for c in out.columns.iter_mut() {
		grow(&mut c.data, appended_rows.len());
	}
	for (r, &j) in appended_rows.iter().enumerate() {
		for c in &other.columns {
			let target = match ko.iter().position(|x| x.eq_ignore_ascii_case(&c.name)) {
				Some(p) => kc[p].clone(),
				None => c.name.clone(),
			};
			if let Some(dst) = out
				.columns
				.iter_mut()
				.find(|x| x.name.eq_ignore_ascii_case(&target))
			{
				if !set_from(&mut dst.data, start + r, &c.data, j) {
					*bad.entry(c.name.clone()).or_default() += 1;
				}
			}
		}
	}
	report.appended = appended_rows.len();
	report.not_converted = bad.into_iter().collect();
	Ok((out, report))
}

/// What RELATE does when a key is there more than once in the other table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Repeats {
	/// The record repeats for each row (Epi Info 7).
	#[default]
	Repeat,
	/// ONCE: each record stays one record.
	Once,
	/// UNIQUE: an error.
	Stop,
}

/// The options of RELATE.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RelateHow {
	/// Only the records with a match.
	pub matching: bool,
	pub repeats: Repeats,
	/// A new Yes/No variable: was the key there?
	pub found: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct RelateReport {
	/// Current records with at least one match.
	pub matched: usize,
	/// Current records with none.
	pub unmatched: usize,
	/// Each key without a match and its records, the most frequent first.
	pub unmatched_keys: Vec<(String, usize)>,
	/// Keys of the other table that no current record has, in its order.
	pub unused_keys: Vec<String>,
	/// ONCE: the fields left out, as they differ between rows of one key.
	pub left_out: Vec<String>,
	pub duplicates: Vec<DuplicateKey>,
	/// Records in use in the result.
	pub rows: usize,
	/// The record of the current data behind each record of the result.
	pub from: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateKey {
	pub value: String,
	pub occurrences: usize,
	pub matched_records: usize,
}

/// RELATE: each record of `cur` with the fields of the matching records of
/// `other` (a record repeats for each match). `all` keeps records without a
/// match (their related fields empty); otherwise only matched ones stay.
/// A field name already in `cur` gets `prefix` and a dot.
pub fn relate(
	cur: &Dataset,
	other: &Dataset,
	keys: &[(String, String)],
	all: bool,
	prefix: &str,
) -> Result<(Dataset, RelateReport), String> {
	relate_checked(
		cur,
		other,
		keys,
		prefix,
		&RelateHow { matching: !all, ..Default::default() },
		&vec![true; cur.rows()],
	)
}

/// The columns of `other` that differ between the rows of one key.
fn differing(other: &Dataset, repeated: &[(&String, &Vec<usize>)]) -> Vec<String> {
	let differs = |c: &&epi_data::Column| {
		repeated.iter().any(|(_, rows)| {
			let first = c.data.display(rows[0]);
			rows.iter().any(|&j| c.data.display(j) != first)
		})
	};
	other.columns.iter().filter(differs).map(|c| c.name.clone()).collect()
}

/// The keys that `other` has more than once, not yet matched.
fn duplicates(
	other: &Dataset,
	keys: &[String],
	repeated: &[(&String, &Vec<usize>)],
) -> Vec<DuplicateKey> {
	let one = |rows: &Vec<usize>| DuplicateKey {
		value: key_label(other, keys, rows[0]),
		occurrences: rows.len(),
		matched_records: 0,
	};
	repeated.iter().map(|(_, rows)| one(rows)).collect()
}

/// The rows of each key.
fn rows_of_keys(table: &Dataset, keys: &[String]) -> std::collections::HashMap<String, Vec<usize>> {
	let mut index = std::collections::HashMap::<String, Vec<usize>>::new();
	for j in 0..table.rows() {
		if let Some(k) = key_text(table, keys, j) {
			index.entry(k).or_default().push(j);
		}
	}
	index
}

/// `now` marks the records in use (selected, not deleted). All are joined, so
/// that they can come back, but only these are counted in the report.
pub(crate) fn relate_checked(
	cur: &Dataset,
	other: &Dataset,
	keys: &[(String, String)],
	prefix: &str,
	how: &RelateHow,
	now: &[bool],
) -> Result<(Dataset, RelateReport), String> {
	let (kc, ko): (Vec<String>, Vec<String>) = keys.iter().cloned().unzip();
	for k in &kc {
		column(cur, k)?;
	}
	for k in &ko {
		column(other, k)?;
	}
	let index = rows_of_keys(other, &ko);
	let mut repeated: Vec<_> = index.iter().filter(|(_, rows)| rows.len() > 1).collect();
	repeated.sort_by_key(|(_, rows)| rows[0]);
	let once = how.repeats == Repeats::Once;
	if how.repeats == Repeats::Stop {
		if let Some((_, rows)) = repeated.first() {
			let value = key_label(other, &ko, rows[0]);
			return Err(format!(
				"{} {value} appears {} times; UNIQUE needs one row per key",
				ko.join(" / "),
				rows.len()
			));
		}
	}
	let duplicate_index: std::collections::HashMap<_, _> =
		repeated.iter().enumerate().map(|(i, (key, _))| (key.as_str(), i)).collect();
	let (mut left, mut right): (Vec<usize>, Vec<Option<usize>>) = (Vec::new(), Vec::new());
	let mut report = RelateReport {
		left_out: if once { differing(other, &repeated) } else { Vec::new() },
		duplicates: duplicates(other, &ko, &repeated),
		..Default::default()
	};
	// where each key without a match sits in the report
	let mut missing: std::collections::HashMap<Option<String>, usize> =
		std::collections::HashMap::new();
	let mut used = std::collections::HashSet::new();
	for (i, &now) in now.iter().enumerate() {
		let key = key_text(cur, &kc, i);
		match key.as_ref().and_then(|k| index.get(k)) {
			Some(js) => {
				if now {
					let k = key.as_deref();
					if let Some(&at) = k.and_then(|k| duplicate_index.get(k)) {
						report.duplicates[at].matched_records += 1;
					}
					report.matched += 1;
					used.insert(js[0]);
				}
				let js = if once { &js[..1] } else { &js[..] };
				for &j in js {
					left.push(i);
					right.push(Some(j));
				}
			}
			None => {
				if now {
					report.unmatched += 1;
					let keys = &mut report.unmatched_keys;
					let at = *missing.entry(key).or_insert_with(|| {
						keys.push((key_label(cur, &kc, i), 0));
						keys.len() - 1
					});
					keys[at].1 += 1;
				}
				if !how.matching {
					left.push(i);
					right.push(None);
				}
			}
		}
	}
	// the names behind the most records are the ones to check first
	report.unmatched_keys.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
	let mut unused: Vec<usize> =
		index.values().map(|rows| rows[0]).filter(|j| !used.contains(j)).collect();
	unused.sort_unstable();
	report.unused_keys = unused.into_iter().map(|j| key_label(other, &ko, j)).collect();
	let mut out = cur.take_rows(&left);
	let rel = other.take_rows_opt(&right);
	for mut c in rel.columns {
		if ko.iter().any(|k| k.eq_ignore_ascii_case(&c.name))
			|| report.left_out.contains(&c.name)
		{
			continue;
		}
		if out.column(&c.name).is_some() {
			c.name = format!("{prefix}.{}", c.name);
		}
		out.columns.push(c);
	}
	if let Some(name) = &how.found {
		if out.column(name).is_some() {
			return Err(format!("\"{name}\" already exists: choose another name"));
		}
		let found = right.iter().map(|j| Some(j.is_some())).collect();
		out.columns.push(epi_data::Column::new(name, ColumnData::YesNo(found)));
	}
	report.rows = left.iter().filter(|&&i| now[i]).count();
	report.from = left;
	Ok((out, report))
}
