//! Which letters a text file's bytes stand for. Files are UTF-8; Excel's
//! plain "CSV" is not, and its é would stop the reader.

use crate::{ColumnData, DataError, Dataset};
use std::io::{BufRead, BufReader};
use std::path::Path;

/// What to do with a file that is not in UTF-8 and has to be.
pub const SAVE_AGAIN: &str =
	"This file is not in UTF-8. In Excel, save it as “CSV UTF-8”, then try again.";

/// The bytes in UTF-8, and whether that was a guess: a file with no mark of
/// its own that is not UTF-8 is read as Windows-1252, and the person is told.
pub fn to_utf8(bytes: Vec<u8>) -> (Vec<u8>, bool) {
	if marked(&bytes) {
		return (encoding_rs::UTF_16LE.decode(&bytes).0.into_owned().into_bytes(), false);
	}
	if std::str::from_utf8(&bytes).is_ok() {
		return (bytes, false);
	}
	let text = encoding_rs::WINDOWS_1252.decode_without_bom_handling(&bytes).0;
	(text.into_owned().into_bytes(), true)
}

/// UTF-16 says so in its first two bytes.
fn marked(bytes: &[u8]) -> bool {
	bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff])
}

/// Whether the file begins with UTF-16's mark.
pub(crate) fn file_marked(path: &Path) -> Result<bool, DataError> {
	Ok(marked(BufReader::new(std::fs::File::open(path)?).fill_buf()?))
}

/// A CSV problem, in plain words where the letters are the cause.
pub(crate) fn csv_error(e: &csv::Error) -> DataError {
	match e.kind() {
		csv::ErrorKind::Utf8 { .. } => DataError::Format(SAVE_AGAIN.into()),
		_ => DataError::Csv(e.to_string()),
	}
}

/// Mark the columns whose letters were guessed.
pub(crate) fn mark(data: &mut Dataset) {
	for column in &mut data.columns {
		let guessed = |text: &String| !text.is_ascii();
		column.letters_guessed = guessed(&column.name)
			|| matches!(&column.data, ColumnData::Text(v) if v.iter().flatten().any(guessed));
	}
}

/// What to tell the person about `names`, the columns with guessed letters.
pub fn note(names: &[&str]) -> String {
	format!(
		"This file is not in UTF-8. Letters such as é were read as Western European (Windows-1252), in: {}. If a word looks wrong, save the file in Excel as “CSV UTF-8” and read it again.",
		names.join(", ")
	)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::csv_reader::read_csv_path;

	fn read(bytes: &[u8]) -> Dataset {
		let dir = tempfile::tempdir().unwrap();
		let path = dir.path().join("list.csv");
		std::fs::write(&path, bytes).unwrap();
		read_csv_path(&path).unwrap()
	}

	#[test]
	fn plain_csv_from_excel_is_read_and_said() {
		let data = read(b"ID,Name,Town\n1,Jos\xe9,Bern\n2,Ann,Z\xfcrich\n3,Bob,Bern\n");
		assert_eq!(data.columns[1].data.display(0).as_deref(), Some("José"));
		assert_eq!(data.columns[2].data.display(1).as_deref(), Some("Zürich"));
		assert_eq!(data.read_notes(), [note(&["Name", "Town"])]);
	}

	#[test]
	fn utf8_and_marked_files_need_no_note() {
		let text = "ID,Name\n1,José\n2,မောင်\n";
		let wide: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
		let wide_big: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
		for bytes in [
			text.as_bytes().to_vec(),
			[b"\xef\xbb\xbf", text.as_bytes()].concat(),
			[b"\xff\xfe".as_slice(), &wide].concat(),
			[b"\xfe\xff".as_slice(), &wide_big].concat(),
		] {
			let data = read(&bytes);
			assert_eq!(data.columns[0].name, "ID");
			assert_eq!(data.columns[1].data.display(1).as_deref(), Some("မောင်"));
			assert!(data.read_notes().is_empty());
		}
	}

	#[test]
	fn another_fault_keeps_its_own_message() {
		let dir = tempfile::tempdir().unwrap();
		let path = dir.path().join("list.csv");
		std::fs::write(&path, "A,B\n1,2,3\n").unwrap();
		let said = read_csv_path(&path).unwrap_err().to_string();
		assert!(said.contains("fields"), "{said}");
	}
}
