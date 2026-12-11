use crate::widgets::parse;
use std::path::Path;

type Rows = Vec<[String; 3]>;
const NAMES: [&str; 3] = ["Exposure score", "Cases", "Controls"];
const HEADERS: &str = "The file needs columns named Exposure score, Cases and Controls.";

pub(super) fn file(path: &Path) -> Result<Rows, String> {
	let (first, rest) = epi_data::excel::list_rows(path).map_err(|e| e.to_string())?;
	rows(first, rest, true)
}

pub(super) fn paste(text: &str) -> Result<Rows, String> {
	let delimiter = if text.lines().next().unwrap_or("").contains('\t') { b'\t' } else { b',' };
	let mut reader = csv::ReaderBuilder::new()
		.delimiter(delimiter)
		.has_headers(false)
		.flexible(true)
		.from_reader(text.as_bytes());
	let mut records = reader.records().map(|r| {
		r.map(|r| r.iter().map(str::to_owned).collect()).map_err(|e| e.to_string())
	});
	let first = records.next().transpose()?.unwrap_or_default();
	rows(first, records.collect::<Result<_, _>>()?, false)
}

fn rows(first: Vec<String>, rest: Vec<Vec<String>>, header_required: bool) -> Result<Rows, String> {
	let mut columns = [None; 3];
	for (i, cell) in first.iter().enumerate() {
		let name = cell.split_whitespace().collect::<String>().to_ascii_lowercase();
		let index = match name.as_str() {
			"exposurescore" | "score" | "exposure" => 0,
			"cases" => 1,
			"controls" => 2,
			_ => continue,
		};
		columns[index] = Some(i);
	}
	let header = header_required || columns.iter().any(Option::is_some);
	let indices = if header {
		let [Some(s), Some(a), Some(b)] = columns else { return Err(HEADERS.into()) };
		[s, a, b]
	} else {
		[0, 1, 2]
	};
	let mut out = Vec::new();
	for (i, row) in (!header).then_some(first).into_iter().chain(rest).enumerate() {
		let cells = indices.map(|j| row.get(j).map_or("", |s| s.trim()));
		if cells.contains(&"") {
			continue;
		}
		for (name, cell) in NAMES.iter().zip(cells) {
			if parse(cell).is_none() {
				return Err(format!(
					"Row {}: {name} is not a number.",
					i + 1 + usize::from(header)
				));
			}
		}
		out.push(cells.map(str::to_owned));
	}
	Ok(out)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn aliases_and_order() {
		for score in ["Score", "Exposure", " Exposure SCORE "] {
			let text = format!("Controls,ignored,{score},CASES\n3,x,1,2");
			assert_eq!(paste(&text).unwrap(), [["1", "2", "3"]]);
		}
	}

	#[test]
	fn headerless_and_blank_cells() {
		assert_eq!(
			paste("0\t4\t5\n1\t \tbad\n2\t6\t7").unwrap(),
			[["0", "4", "5"], ["2", "6", "7"]]
		);
	}

	#[test]
	fn bad_number() {
		assert_eq!(
			paste("Score,Cases,Controls\n1,2,3\n2,,3\n3,no,6").unwrap_err(),
			"Row 4: Cases is not a number."
		);
	}

	#[test]
	fn missing_column() {
		assert_eq!(paste("Score,Controls\n1,2").unwrap_err(), HEADERS);
	}

	#[test]
	fn csv_file() {
		let dir = tempfile::tempdir().unwrap();
		let path = dir.path().join("trend.csv");
		std::fs::write(&path, "Cases,Controls,Score\n5,6,0\n").unwrap();
		assert_eq!(file(&path).unwrap(), [["0", "5", "6"]]);
	}
}
