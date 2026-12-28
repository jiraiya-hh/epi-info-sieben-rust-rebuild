use epi_data::{Column, ColumnData, Dataset};
use std::collections::{HashMap, HashSet};

fn field<'a>(data: &'a Dataset, name: &str) -> Result<&'a Column, String> {
	data.column(name).ok_or_else(|| format!("unknown variable {name}"))
}

/// Interleave values in record order, preserving each column's stored type.
pub(super) fn long(
	data: &Dataset,
	vars: &[String],
	names: &str,
	values: &str,
	id: &str,
) -> Result<Dataset, String> {
	field(data, id)?;
	let columns = vars.iter().map(|name| field(data, name)).collect::<Result<Vec<_>, _>>()?;
	let mut used = HashSet::new();
	for col in &columns {
		if col.name.eq_ignore_ascii_case(id) || !used.insert(col.name.to_ascii_lowercase())
		{
			return Err(format!("cannot reshape {} more than once or as ID", col.name));
		}
	}
	let mut out = data.clone();
	out.columns.retain(|col| !used.contains(&col.name.to_ascii_lowercase()));
	if names.eq_ignore_ascii_case(values)
		|| out.column(names).is_some()
		|| out.column(values).is_some()
	{
		return Err("RESHAPE LONG output names must be distinct from each other and the carried variables".into());
	}
	let rows: Vec<_> =
		(0..data.rows()).flat_map(|i| std::iter::repeat_n(i, columns.len())).collect();
	let mut out = out.take_rows(&rows);
	let source_names = (0..data.rows())
		.flat_map(|_| columns.iter().map(|c| Some(c.name.clone())))
		.collect();
	out.columns.push(Column::new(names, ColumnData::Text(source_names)));
	let mut value = Column::new(values, interleave(&columns, data.rows())?);
	if columns.iter().all(|col| col.labels == columns[0].labels) {
		value.labels = columns[0].labels.clone();
	}
	if columns.iter().all(|col| col.text_order == columns[0].text_order) {
		value.text_order = columns[0].text_order.clone();
	}
	out.columns.push(value);
	Ok(out)
}

/// The columns' values in one column: for each record, one value of every
/// column in turn. Columns of different kinds are refused.
fn interleave(columns: &[&Column], rows: usize) -> Result<ColumnData, String> {
	use ColumnData::{Date, DateTime, Number, Text, YesNo};
	Ok(match columns[0].data {
		Text(_) => {
			Text(gather(
				columns,
				rows,
				|d| if let Text(v) = d { Some(v) } else { None },
			)?)
		}
		Number(_) => Number(gather(columns, rows, |d| {
			if let Number(v) = d {
				Some(v)
			} else {
				None
			}
		})?),
		YesNo(_) => {
			YesNo(gather(
				columns,
				rows,
				|d| if let YesNo(v) = d { Some(v) } else { None },
			)?)
		}
		Date(_) => {
			Date(gather(
				columns,
				rows,
				|d| if let Date(v) = d { Some(v) } else { None },
			)?)
		}
		DateTime(_) => DateTime(gather(columns, rows, |d| {
			if let DateTime(v) = d {
				Some(v)
			} else {
				None
			}
		})?),
	})
}

/// [`interleave`] for one kind of value. `values_of` gives a column's values,
/// or `None` when the column is of another kind.
fn gather<T: Clone>(
	columns: &[&Column],
	rows: usize,
	values_of: fn(&ColumnData) -> Option<&Vec<Option<T>>>,
) -> Result<Vec<Option<T>>, String> {
	let mut values = Vec::with_capacity(columns.len());
	for col in columns {
		values.push(values_of(&col.data).ok_or_else(|| {
			format!(
				"RESHAPE LONG variables have mixed types: {} and {}",
				columns[0].name, col.name
			)
		})?);
	}
	Ok((0..rows).flat_map(|row| values.iter().map(move |v| v[row].clone())).collect())
}

fn key(col: &Column, row: usize) -> Option<String> {
	match &col.data {
		ColumnData::Number(v) => {
			v[row].map(|n| if n == 0.0 { "0".into() } else { n.to_string() })
		}
		_ => col.data.display(row),
	}
}

fn wide_name(value: &str, level: &str) -> String {
	let prefix = format!("{value}_");
	// LONG stores the full source name. Keep its prefix on the way back.
	let name = if level.get(..prefix.len()).is_some_and(|s| s.eq_ignore_ascii_case(&prefix)) {
		level.to_string()
	} else {
		format!("{prefix}{level}")
	};
	name.chars()
		.enumerate()
		.map(|(i, c)| {
			if c.is_ascii_alphabetic() || c == '_' || (i > 0 && c.is_ascii_digit()) {
				c
			} else {
				'_'
			}
		})
		.collect()
}

/// RESHAPE WIDE: one record for each `id`, with a column of `value` for each
/// value of `by`. Two records for the same id and `by` are an error, since one
/// would be lost.
pub(super) fn wide(data: &Dataset, value: &str, by: &str, id: &str) -> Result<Dataset, String> {
	let (value, by, id) = (field(data, value)?, field(data, by)?, field(data, id)?);
	if value.name == by.name || value.name == id.name || by.name == id.name {
		return Err("RESHAPE WIDE requires distinct value, BY and ID variables".into());
	}
	let mut ids = HashMap::new();
	let mut levels = HashMap::new();
	let mut cells = HashMap::new();
	let mut id_rows = Vec::new();
	let mut names = Vec::new();
	let mut used = HashSet::from([id.name.to_ascii_lowercase()]);
	for row in 0..data.rows() {
		let id_key = key(id, row);
		let id_index = *ids.entry(id_key.clone()).or_insert_with(|| {
			id_rows.push(row);
			id_rows.len() - 1
		});
		let level = key(by, row);
		let shown = level.as_deref().unwrap_or("Missing");
		let level_index = match levels.entry(level.clone()) {
			std::collections::hash_map::Entry::Occupied(entry) => *entry.get(),
			std::collections::hash_map::Entry::Vacant(entry) => {
				let base = wide_name(&value.name, shown);
				let mut name = base.clone();
				let mut suffix = 2;
				while !used.insert(name.to_ascii_lowercase()) {
					name = format!("{base}_{suffix}");
					suffix += 1;
				}
				let index = names.len();
				names.push(name);
				*entry.insert(index)
			}
		};
		if cells.insert((id_index, level_index), row).is_some() {
			let id_value = id_key.as_deref().unwrap_or("Missing");
			return Err(format!(
				"RESHAPE WIDE duplicate {}={id_value}, {}={shown}",
				id.name, by.name
			));
		}
	}
	let mut columns = vec![id.take_rows(&id_rows)];
	let source = Dataset { columns: vec![value.clone()] };
	for (i, name) in names.into_iter().enumerate() {
		let rows =
			(0..id_rows.len()).map(|j| cells.get(&(j, i)).copied()).collect::<Vec<_>>();
		let mut col = source.take_rows_opt(&rows).columns.remove(0);
		col.name = name;
		columns.push(col);
	}
	Ok(Dataset { columns })
}
