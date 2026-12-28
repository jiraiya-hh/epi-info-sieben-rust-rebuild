//! MEANS: descriptive statistics of a numeric variable, optionally by the
//! values of a second variable, with tests comparing the groups.
//!
//! Replaces the data handling of `Epi.Analysis.Statistics/Means.cs`; the
//! statistics are `epi_stats::means`. Records missing either variable are
//! left out; groups are in the order Epi Info uses (stored value ascending),
//! with value labels.

use crate::values::{key, Key};
use epi_data::{ColumnData, Dataset};
use epi_stats::means::{compare, describe, paired, Descriptives, GroupTests, Paired};

#[derive(Debug, Clone, PartialEq)]
pub struct MeansResult {
	pub variable: String,
	/// The grouping variable, if any.
	pub by: Option<String>,
	/// (group label, statistics); one unlabelled entry without `by`.
	pub groups: Vec<(String, Descriptives)>,
	/// Tests across the groups (two or more groups).
	pub tests: Option<GroupTests>,
	/// Records left out because a value is missing.
	pub missing: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PairedMeans {
	pub first: String,
	pub second: String,
	pub result: Paired,
	/// First minus second, for each complete pair.
	pub differences: Vec<f64>,
	/// Records left out because either value is missing.
	pub missing: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MeansError {
	Stopped,
	NoSuchVariable(String),
	NotNumeric(String),
	NoData(String),
	TooFewPairs,
}

impl std::fmt::Display for MeansError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			MeansError::Stopped => write!(f, "Stopped"),
			MeansError::NoSuchVariable(v) => {
				write!(f, "there is no variable called \"{v}\"")
			}
			MeansError::NotNumeric(v) => {
				write!(f, "\"{v}\" is not numeric, so it has no mean")
			}
			MeansError::NoData(v) => write!(f, "\"{v}\" has no values"),
			MeansError::TooFewPairs => {
				write!(
					f,
					"TTEST needs at least two records with both values present"
				)
			}
		}
	}
}

impl std::error::Error for MeansError {}

/// Paired TTEST: complete records only, with the first measurement minus the second.
pub fn paired_means(data: &Dataset, first: &str, second: &str) -> Result<PairedMeans, MeansError> {
	let a = data.column(first).ok_or_else(|| MeansError::NoSuchVariable(first.into()))?;
	let ColumnData::Number(x) = &a.data else {
		return Err(MeansError::NotNumeric(a.name.clone()));
	};
	let b = data.column(second).ok_or_else(|| MeansError::NoSuchVariable(second.into()))?;
	let ColumnData::Number(y) = &b.data else {
		return Err(MeansError::NotNumeric(b.name.clone()));
	};
	let rows: Vec<usize> =
		(0..data.rows()).filter(|&i| x[i].is_some() && y[i].is_some()).collect();
	let first_values: Vec<f64> = rows.iter().map(|&i| x[i].expect("filtered")).collect();
	let second_values: Vec<f64> = rows.iter().map(|&i| y[i].expect("filtered")).collect();
	let result = paired(&first_values, &second_values, 0.95).ok_or(MeansError::TooFewPairs)?;
	Ok(PairedMeans {
		first: a.name.clone(),
		second: b.name.clone(),
		result,
		differences: first_values.iter().zip(&second_values).map(|(a, b)| a - b).collect(),
		missing: (data.rows() - rows.len()) as u64,
	})
}

/// The values of a number, group by group, in the order Epi Info shows them.
pub(crate) struct Grouped {
	pub variable: String,
	pub by: Option<String>,
	pub groups: Vec<(String, Vec<f64>)>,
	/// Records left out because a value is missing.
	pub missing: u64,
}

/// Collect the values of `variable` for all records, or for each value of `by`.
pub(crate) fn grouped(
	data: &Dataset,
	variable: &str,
	by: Option<&str>,
) -> Result<Grouped, MeansError> {
	let col =
		data.column(variable).ok_or_else(|| MeansError::NoSuchVariable(variable.into()))?;
	let ColumnData::Number(values) = &col.data else {
		return Err(MeansError::NotNumeric(col.name.clone()));
	};
	let by_col = match by {
		Some(b) => {
			Some(data.column(b).ok_or_else(|| MeansError::NoSuchVariable(b.into()))?)
		}
		None => None,
	};
	let rows: Vec<usize> = (0..data.rows())
		.take_while(|&i| !epi_stats::cancel::checkpoint(i))
		.filter(|&i| values[i].is_some() && by_col.is_none_or(|c| !c.data.is_missing(i)))
		.collect();
	let missing = (data.rows() - rows.len()) as u64;
	if rows.is_empty() {
		return Err(MeansError::NoData(col.name.clone()));
	}

	let mut groups: Vec<(Key, String, Vec<f64>)> = Vec::new();
	for (n, &i) in rows.iter().enumerate() {
		if epi_stats::cancel::checkpoint(n) {
			return Err(MeansError::Stopped);
		}
		let (k, label) = match by_col {
			Some(c) => (key(&c.data, i), c.label(i).unwrap_or_default()),
			None => (Key::Missing, String::new()),
		};
		let x = values[i].expect("filtered");
		match groups.iter_mut().find(|g| g.0 == k) {
			Some(g) => g.2.push(x),
			None => groups.push((k, label, vec![x])),
		}
	}
	if let Some(c) = by_col {
		groups.sort_by(|a, b| crate::values::compare(c, &a.0, &b.0));
	}
	Ok(Grouped {
		variable: col.name.clone(),
		by: by_col.map(|c| c.name.clone()),
		groups: groups.into_iter().map(|(_, label, values)| (label, values)).collect(),
		missing,
	})
}

/// MEANS of a number, for all records or for each value of `by` with the tests
/// between groups. Records with either missing are left out and counted.
pub fn means(data: &Dataset, variable: &str, by: Option<&str>) -> Result<MeansResult, MeansError> {
	let g = grouped(data, variable, by)?;
	let tests = if g.groups.len() >= 2 {
		compare(&g.groups.iter().map(|(_, values)| values.clone()).collect::<Vec<_>>())
	} else {
		None
	};
	Ok(MeansResult {
		variable: g.variable,
		by: g.by,
		groups: g
			.groups
			.into_iter()
			.map(|(label, values)| (label, describe(&values).expect("non-empty")))
			.collect(),
		tests,
		missing: g.missing,
	})
}

/// MEANS OUTTABLE: one row per variable, stratum and group, with the
/// statistics of the report (a tidy table to READ, WRITE or GRAPH).
/// `parts` = (variable's result, stratum value); the stratum column appears
/// only with `strata`, the group column only when a result has `by`.
pub fn means_table(parts: &[(&MeansResult, Option<String>)], strata: Option<&str>) -> Dataset {
	use epi_data::Column;
	let by = parts.iter().find_map(|(r, _)| r.by.clone());
	let (mut var, mut st, mut grp) = (Vec::new(), Vec::new(), Vec::new());
	let mut stats: Vec<Vec<Option<f64>>> = vec![Vec::new(); 11];
	for (r, s) in parts {
		for (label, d) in &r.groups {
			var.push(Some(r.variable.clone()));
			st.push(s.clone());
			grp.push(Some(label.clone()));
			let vals = [
				d.obs, d.total, d.mean, d.variance, d.std_dev, d.min, d.p25,
				d.median, d.p75, d.max, d.mode,
			];
			for (c, v) in stats.iter_mut().zip(vals) {
				c.push(v.is_finite().then_some(v));
			}
		}
	}
	let mut columns = vec![Column::new("Variable", ColumnData::Text(var))];
	if let Some(s) = strata {
		columns.push(Column::new(s, ColumnData::Text(st)));
	}
	if let Some(b) = by {
		columns.push(Column::new(b, ColumnData::Text(grp)));
	}
	let names = [
		"Obs", "Total", "Mean", "Variance", "StdDev", "Minimum", "P25", "Median", "P75",
		"Maximum", "Mode",
	];
	for (n, c) in names.iter().zip(stats) {
		columns.push(Column::new(*n, ColumnData::Number(c)));
	}
	Dataset { columns }
}
