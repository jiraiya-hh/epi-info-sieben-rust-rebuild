//! Terms of a regression model (LOGISTIC, REGRESS) turned into columns,
//! as `StatisticsRepository/EIDummyVariables.vb` does.
//!
//! * Yes/No → 1 for Yes, named "VAR (Yes/No)".
//! * Two values → 1 for the higher, "VAR (high/low)".
//! * Text with more values, or a number written in parentheses `(VAR)` →
//!   one dummy per value except the reference, "VAR (value/ref)".
//! * Other numbers (and dates, as day numbers) are continuous.
//! * `A*B` is an interaction: the products of A's and B's columns.
//! * Without the constant (REGRESS/LOGISTIC NOINTERCEPT), the first
//!   single-variable categorical term keeps every level, "VAR (value)", as
//!   R codes `y ~ x - 1`; later terms keep a reference level as usual.
//!
//! A record missing the outcome or any term is left out. (Epi Info's
//! LOGISTIC lets a missing value of a `(VAR)` term slip into the reference
//! group; here it is left out like the others.)

use crate::values::{key, Key};
use epi_data::{ColumnData, Dataset};
use epi_stats::linear::LinearError;
use epi_stats::logistic::FitError;

#[derive(Debug, Clone, PartialEq)]
pub struct ModelVar {
	pub name: String,
	pub discrete: bool,
	pub reference: Option<String>,
}

impl ModelVar {
	/// The spelling shared by Analysis and Dashboard.
	pub fn command(&self) -> String {
		let name = crate::program::name_ref(&self.name);
		if let Some(group) = &self.reference {
			let value = match group.parse::<f64>() {
				Ok(n) if n.is_finite() && epi_data::number_text(n) == *group => {
					group.clone()
				}
				_ => format!("\"{}\"", group.replace('"', "\"\"")),
			};
			return format!("({name}, REF={value})");
		}
		if self.discrete {
			format!("({name})")
		} else {
			name
		}
	}

	pub(crate) fn grouped(&self, terms: &[TermSpec]) -> bool {
		self.discrete
			|| terms.iter().flat_map(|t| &t.vars).any(|v| {
				v.name.eq_ignore_ascii_case(&self.name) && v.reference.is_some()
			})
	}
}

/// One term of the model: a variable, or an interaction `A*B*...`.
#[derive(Debug, Clone, PartialEq)]
pub struct TermSpec {
	pub vars: Vec<ModelVar>,
}

impl TermSpec {
	fn plain(name: &str) -> Self {
		let var = ModelVar { name: name.to_string(), discrete: false, reference: None };
		Self { vars: vec![var] }
	}

	/// "AGE", "(AGEGROUP)", "VANILLA*SEX".
	pub fn parse(text: &str) -> TermSpec {
		// The CLI also accepts raw column names, including spaces and commas.
		if text.contains(',') {
			return crate::program::parser::parse_term(text)
				.unwrap_or_else(|_| Self::plain(text));
		}
		let vars = text
			.split('*')
			.map(|p| {
				let p = p.trim();
				let discrete = p.starts_with('(') && p.ends_with(')');
				let name = p
					.trim_matches(|c| c == '(' || c == ')')
					.trim()
					.trim_matches(|c| c == '[' || c == ']');
				ModelVar { name: name.to_string(), discrete, reference: None }
			})
			.collect();
		TermSpec { vars }
	}
}

#[derive(Debug, Clone, PartialEq)]
pub enum ModelError {
	NoSuchVariable(String),
	/// The outcome is not Yes/No or 0/1.
	OutcomeNotBinary(String),
	/// COXPH: no record has the failure value.
	NoFailures(String, String),
	/// REGRESS: the outcome is not a number.
	OutcomeNotNumeric(String),
	/// A term has a single value.
	OneValue(String),
	NoTerms,
	Reference(String),
	/// Logistic fit failed.
	Fit(FitError),
	/// Linear fit failed.
	Linear(LinearError),
	/// WEIGHTVAR problem.
	Weight(String),
	/// COXPH time function problem (the message says what).
	TimeFunction(String),
}

impl std::fmt::Display for ModelError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			ModelError::NoSuchVariable(v) => write!(f, "there is no variable called \"{v}\""),
			ModelError::TimeFunction(m) | ModelError::Reference(m) => write!(f, "{m}"),
			ModelError::OutcomeNotBinary(v) => {
				write!(f, "the outcome \"{v}\" must be Yes/No or a number holding only 0 and 1; recode it first")
			}
			ModelError::NoFailures(v, x) => write!(f, "no record has {v} = {x}, so there are no failures; check the failure value in brackets"),
			ModelError::OutcomeNotNumeric(v) => write!(f, "the outcome \"{v}\" must be a number for REGRESS"),
			ModelError::OneValue(v) => write!(f, "\"{v}\" has only one value among the records used, so it cannot be a term"),
			ModelError::NoTerms => write!(f, "name at least one term after the ="),
			ModelError::Fit(e) => write!(f, "{e}"),
			ModelError::Linear(e) => write!(f, "{e}"),
			ModelError::Weight(e) => write!(f, "{e}"),
		}
	}
}

impl std::error::Error for ModelError {}

/// A model column built from one variable: name and value per used row.
struct Coded {
	name: String,
	values: Vec<f64>,
}

/// The model's columns over the records used.
pub(crate) struct Design<'a> {
	pub outcome: &'a epi_data::Column,
	/// Rows with no missing value in the outcome or any term.
	pub rows: Vec<usize>,
	pub names: Vec<String>,
	/// One row per record, predictors in term order (no intercept).
	pub x: Vec<Vec<f64>>,
	/// For each column of `x`, the index of the term it came from.
	pub term_of: Vec<usize>,
	pub missing: u64,
	/// Set when NOINTERCEPT used R's cell-means coding for the first term.
	pub note: Option<String>,
}

impl Design<'_> {
	/// Columns to check for curvature in a logistic or Cox model.
	pub(crate) fn numeric_terms(&self, data: &Dataset, terms: &[TermSpec]) -> Vec<usize> {
		let mut numbers = Vec::new();
		for (j, &term) in self.term_of.iter().enumerate() {
			let [v] = &terms[term].vars[..] else { continue };
			let col = data.column(&v.name).expect("checked by design");
			if matches!(col.data, epi_data::ColumnData::Number(_))
				&& !is_categorical(col, &self.rows, v.grouped(terms))
			{
				numbers.push(j);
			}
		}
		numbers
	}
}

pub(crate) fn term_names(terms: &[TermSpec]) -> Vec<String> {
	terms.iter()
		.map(|t| t.vars.iter().map(|v| v.name.as_str()).collect::<Vec<_>>().join("*"))
		.collect()
}

/// Frequency weights for the design's rows (WEIGHTVAR); a record missing its
/// weight was already left out (the weight is one of the design's extras).
pub(crate) fn row_weights(
	data: &Dataset,
	d: &Design,
	weight: Option<&str>,
) -> Result<Option<Vec<f64>>, ModelError> {
	let Some(w) = weight else { return Ok(None) };
	let all =
		crate::weights::weights(data, w).map_err(|e| ModelError::Weight(e.to_string()))?;
	Ok(Some(d.rows.iter().map(|&i| all[i].unwrap_or(0.0)).collect()))
}

/// Records missing any of `extra` (MATCHVAR) are left out too; the constant
/// is kept (intercept = true).
pub(crate) fn design_with<'a>(
	data: &'a Dataset,
	outcome: &str,
	terms: &[TermSpec],
	extra: &[&str],
) -> Result<Design<'a>, ModelError> {
	design_full(data, outcome, terms, extra, true)
}

/// As [`design_with`]; `intercept = false` applies R's `y ~ x - 1` coding to
/// the first single-variable categorical term (one column per level, no
/// reference). Later categorical terms keep reference coding as usual.
pub(crate) fn design_full<'a>(
	data: &'a Dataset,
	outcome: &str,
	terms: &[TermSpec],
	extra: &[&str],
	intercept: bool,
) -> Result<Design<'a>, ModelError> {
	if terms.is_empty() {
		return Err(ModelError::NoTerms);
	}
	let col = |n: &str| data.column(n).ok_or_else(|| ModelError::NoSuchVariable(n.into()));
	let out = col(outcome)?;
	let mut used = vec![out];
	for e in extra {
		used.push(col(e)?);
	}
	for t in terms {
		for v in &t.vars {
			let c = col(&v.name)?;
			if !used.iter().any(|u| u.name == c.name) {
				used.push(c);
			}
		}
	}
	let rows: Vec<usize> =
		(0..data.rows()).filter(|&i| used.iter().all(|c| !c.data.is_missing(i))).collect();
	let missing = (data.rows() - rows.len()) as u64;
	let mut names = Vec::new();
	let mut term_of = Vec::new();
	let mut columns: Vec<Vec<f64>> = Vec::new();
	let mut full_coded = false;
	let mut note = None;
	for (ti, t) in terms.iter().enumerate() {
		// cartesian product of each variable's columns
		let mut acc: Vec<Coded> =
			vec![Coded { name: String::new(), values: vec![1.0; rows.len()] }];
		for var in &t.vars {
			let v = &var.name;
			let reference = reference(terms, v)?;
			let discrete = var.discrete || reference.is_some();
			let c = data.column(v).expect("checked above");
			let all_levels = !intercept
				&& !full_coded && t.vars.len() == 1
				&& is_categorical(c, &rows, discrete);
			if all_levels {
				full_coded = true;
				note = Some(format!(
					"No constant: {v} has one row per value, as R's lm/glm(y ~ {v} - 1) codes it."
				));
			}
			let coded = code(c, &rows, discrete, all_levels, reference)?;
			acc = acc
				.iter()
				.flat_map(|a| {
					coded.iter().map(move |b| Coded {
						name: if a.name.is_empty() {
							b.name.clone()
						} else {
							format!("{} * {}", a.name, b.name)
						},
						values: a
							.values
							.iter()
							.zip(&b.values)
							.map(|(p, q)| p * q)
							.collect(),
					})
				})
				.collect();
		}
		for c in acc {
			names.push(c.name);
			term_of.push(ti);
			columns.push(c.values);
		}
	}
	let x = (0..rows.len()).map(|r| columns.iter().map(|c| c[r]).collect()).collect();
	Ok(Design { outcome: out, rows, names, x, term_of, missing, note })
}

// A comparison applies to every occurrence, including products.
pub(crate) fn reference<'a>(
	terms: &'a [TermSpec],
	name: &str,
) -> Result<Option<&'a str>, ModelError> {
	let mut found = None;
	for v in terms.iter().flat_map(|term| &term.vars) {
		if !v.name.eq_ignore_ascii_case(name) {
			continue;
		}
		let Some(value) = v.reference.as_deref() else { continue };
		if found.is_some_and(|old| old != value) {
			return Err(ModelError::Reference(format!(
				"Choose only one comparison group for {name}."
			)));
		}
		found = Some(value);
	}
	Ok(found)
}

/// Whether [`code`] turns this variable into dummies (Yes/No, two values,
/// text, or a number written in parentheses) rather than one continuous
/// column. A single value counts here too, so `code` can report it as before.
pub(crate) fn is_categorical(c: &epi_data::Column, rows: &[usize], discrete: bool) -> bool {
	if let ColumnData::YesNo(_) = &c.data {
		return true;
	}
	if discrete || matches!(c.data, ColumnData::Text(_)) {
		return true;
	}
	let mut levels: Vec<Key> = Vec::new();
	for &i in rows {
		let k = key(&c.data, i);
		if !levels.contains(&k) {
			// a third value settles it: an ID column has one per record
			if levels.len() == 2 {
				return false;
			}
			levels.push(k);
		}
	}
	true
}

/// The groups among `rows` for the comparison picker, in the same order as the
/// model. Empty when there are more than `limit`.
pub fn comparison_groups(c: &epi_data::Column, rows: &[usize], limit: usize) -> Vec<String> {
	let mut groups: Vec<(Key, usize)> = Vec::new();
	for &i in rows {
		if c.data.is_missing(i) {
			continue;
		}
		let k = key(&c.data, i);
		if groups.iter().any(|(value, _)| *value == k) {
			continue;
		}
		if groups.len() == limit {
			return Vec::new();
		}
		groups.push((k, i));
	}
	sort_levels(c, &mut groups);
	groups.into_iter().filter_map(|(_, i)| c.label(i)).collect()
}

fn sort_levels(c: &epi_data::Column, levels: &mut [(Key, usize)]) {
	levels.sort_by(|a, b| crate::values::compare(c, &a.0, &b.0));
}

/// The distinct values of a variable in Epi Info's order, each with a row
/// that holds it. The first is the reference.
fn levels(
	c: &epi_data::Column,
	rows: &[usize],
	reference: Option<&str>,
) -> Result<Vec<(Key, usize)>, ModelError> {
	let mut levels: Vec<(Key, usize)> = Vec::new();
	for (n, &i) in rows.iter().enumerate() {
		if epi_stats::cancel::checkpoint(n) {
			return Err(ModelError::Linear(LinearError::Stopped));
		}
		let k = key(&c.data, i);
		if !levels.iter().any(|(l, _)| *l == k) {
			levels.push((k, i));
		}
	}
	sort_levels(c, &mut levels);
	if let Some(value) = reference {
		let names: Vec<_> =
			levels.iter().map(|(_, i)| c.label(*i).unwrap_or_default()).collect();
		let matches = |name: &String| {
			name == value
				|| matches!(c.data, ColumnData::YesNo(_))
					&& name.eq_ignore_ascii_case(value)
		};
		let Some(index) = names.iter().position(matches) else {
			let present =
				if names.is_empty() { "none".into() } else { names.join(", ") };
			let name = &c.name;
			let message =
				format!("{name} has no group \"{value}\" in the records used.");
			return Err(ModelError::Reference(format!(
				"{message} Groups present: {present}."
			)));
		};
		if names.iter().filter(|name| matches(name)).count() > 1 {
			return Err(ModelError::Reference(format!(
				"More than one group of {} is named \"{value}\".",
				c.name
			)));
		}
		levels[..=index].rotate_right(1);
	}
	Ok(levels)
}

/// The names of a categorical variable's values, the reference first.
pub(crate) fn level_names(
	c: &epi_data::Column,
	rows: &[usize],
	reference: Option<&str>,
) -> Result<Vec<String>, ModelError> {
	Ok(levels(c, rows, reference)?
		.iter()
		.map(|(_, row)| c.label(*row).unwrap_or_default())
		.collect())
}

/// The model columns for one variable over the used rows. With `all_levels`
/// (the first categorical term under NOINTERCEPT) every level becomes a 0/1
/// column named "VAR (value)"; otherwise reference coding is kept.
fn code(
	c: &epi_data::Column,
	rows: &[usize],
	discrete: bool,
	all_levels: bool,
	reference: Option<&str>,
) -> Result<Vec<Coded>, ModelError> {
	if let (ColumnData::YesNo(v), None) = (&c.data, reference) {
		if all_levels {
			let no = Coded {
				name: format!("{} (No)", c.name),
				values: rows
					.iter()
					.map(|&i| if v[i] == Some(false) { 1.0 } else { 0.0 })
					.collect(),
			};
			let yes = Coded {
				name: format!("{} (Yes)", c.name),
				values: rows
					.iter()
					.map(|&i| if v[i] == Some(true) { 1.0 } else { 0.0 })
					.collect(),
			};
			return Ok(vec![no, yes]);
		}
		let values =
			rows.iter().map(|&i| if v[i] == Some(true) { 1.0 } else { 0.0 }).collect();
		return Ok(vec![Coded { name: format!("{} (Yes/No)", c.name), values }]);
	}
	if !is_categorical(c, rows, discrete) {
		let values = rows
			.iter()
			.map(|&i| if let Key::Num(v) = key(&c.data, i) { v } else { f64::NAN })
			.collect();
		return Ok(vec![Coded { name: c.name.clone(), values }]);
	}
	let levels = levels(c, rows, reference)?;
	if levels.len() < 2 {
		return Err(ModelError::OneValue(c.name.clone()));
	}
	let shown = |row: usize| c.label(row).unwrap_or_default();
	if all_levels {
		return Ok(levels
			.iter()
			.map(|(k, r)| Coded {
				name: format!("{} ({})", c.name, shown(*r)),
				values: rows
					.iter()
					.map(|&i| if key(&c.data, i) == *k { 1.0 } else { 0.0 })
					.collect(),
			})
			.collect());
	}
	let base = &levels[0];
	if levels.len() == 2 {
		let hi = &levels[1];
		let name = format!("{} ({}/{})", c.name, shown(hi.1), shown(base.1));
		let values = rows
			.iter()
			.map(|&i| if key(&c.data, i) == hi.0 { 1.0 } else { 0.0 })
			.collect();
		return Ok(vec![Coded { name, values }]);
	}
	Ok(levels[1..]
		.iter()
		.map(|(k, r)| Coded {
			name: format!("{} ({}/{})", c.name, shown(*r), shown(base.1)),
			values: rows
				.iter()
				.map(|&i| if key(&c.data, i) == *k { 1.0 } else { 0.0 })
				.collect(),
		})
		.collect())
}
