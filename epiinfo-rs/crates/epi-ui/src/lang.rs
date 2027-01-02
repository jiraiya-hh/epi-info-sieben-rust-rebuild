//! Languages: the labels of every window in Spanish, French, Portuguese,
//! or a coordinator's own language table, as Epi Info 7's language tables.
//!
//! A language table is a UTF-8 CSV: a header `English,<language>[,check]`,
//! then one row per text. A text with no row (or an empty one) stays in
//! English. The choice is read once, when a window opens.
//!
//! Where Epi Info 7 has the same text, its own Spanish, French and
//! Portuguese wording is used (CDC, Apache License 2.0), so people trained
//! on EI7 meet the words they know; the `check` column says "EI7" for those
//! and "review" for texts a native speaker should still read.

use std::collections::HashMap;
use std::sync::OnceLock;

/// The languages built in: (setting, name shown, table).
pub const BUILT_IN: [(&str, &str, &str); 3] = [
	("es", "Español", include_str!("../assets/lang/es.csv")),
	("fr", "Français", include_str!("../assets/lang/fr.csv")),
	("pt", "Português", include_str!("../assets/lang/pt.csv")),
];

static TABLE: OnceLock<HashMap<String, &'static str>> = OnceLock::new();

/// `english` in the chosen language (unchanged when it has no row).
pub fn tr(english: &str) -> &str {
	TABLE.get_or_init(|| load(&crate::settings::Defaults::load().language))
		.get(english)
		.copied()
		.unwrap_or(english)
}

/// The table for a setting: "", "en", a built-in code, or a CSV file path.
fn load(setting: &str) -> HashMap<String, &'static str> {
	let setting = setting.trim();
	let text = match BUILT_IN.iter().find(|(code, _, _)| *code == setting) {
		Some((_, _, table)) => table.to_string(),
		None if setting.is_empty() || setting == "en" => return HashMap::new(),
		None => std::fs::read_to_string(setting).unwrap_or_default(),
	};
	// leaked once per process: the table lives as long as the program
	let text: &'static str = Box::leak(text.into_boxed_str());
	table(text)
}

/// English → translation, from a language table's text.
pub fn table(text: &'static str) -> HashMap<String, &'static str> {
	let mut rows = parse_csv(text).into_iter();
	rows.next(); // header
	rows.filter_map(|r| {
		let (en, tr) = (r.first()?, r.get(1)?);
		let tr = tr.trim();
		(!tr.is_empty()).then(|| (en.clone(), &*Box::leak(tr.to_string().into_boxed_str())))
	})
	.collect()
}

/// CSV rows: commas separate fields; a field in double quotes may hold
/// commas, line breaks and doubled quotes ("").
pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
	let mut rows = Vec::new();
	let (mut row, mut field) = (Vec::new(), String::new());
	let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
	let mut quoted = false;
	while let Some(c) = chars.next() {
		match (c, quoted) {
			('"', true) if chars.peek() == Some(&'"') => {
				field.push('"');
				chars.next();
			}
			('"', _) => quoted = !quoted,
			(',', false) => row.push(std::mem::take(&mut field)),
			('\n', false) => {
				row.push(std::mem::take(&mut field));
				rows.push(std::mem::take(&mut row));
			}
			('\r', false) => {}
			_ => field.push(c),
		}
	}
	if !field.is_empty() || !row.is_empty() {
		row.push(field);
		rows.push(row);
	}
	rows.retain(|r| r.iter().any(|f| !f.is_empty()));
	rows
}

fn csv_field(s: &str) -> String {
	if s.contains([',', '"', '\n']) {
		format!("\"{}\"", s.replace('"', "\"\""))
	} else {
		s.to_string()
	}
}

/// A language table of every text the programs know, with the translations
/// of `language` (a built-in code, or "" for an empty second column), for a
/// coordinator to fill in.
pub fn export(language: &str) -> String {
	let (name, current) = BUILT_IN
		.iter()
		.find(|(code, _, _)| *code == language)
		.map_or(("Translation", HashMap::new()), |(_, name, t)| (*name, table(t)));
	let mut out = format!("English,{name}\n");
	for en in texts() {
		let tr = current.get(&en).copied().unwrap_or("");
		out.push_str(&format!("{},{}\n", csv_field(&en), csv_field(tr)));
	}
	out
}

/// Every text with a row in the built-in tables (a test keeps them
/// complete), in the order of the Spanish table.
pub fn texts() -> Vec<String> {
	let mut rows = parse_csv(BUILT_IN[0].2).into_iter();
	rows.next();
	rows.filter_map(|r| r.into_iter().next()).collect()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn csv_quotes_and_fallback() {
		let rows = parse_csv("English,Español\n\"Save, then close\",\"Guardar, luego cerrar\"\nSay \"\"hi\"\",x\n");
		assert_eq!(rows[1], ["Save, then close", "Guardar, luego cerrar"]);
		let t = table("English,X\nSave,Guardar\nOpen,\n");
		assert_eq!(t.get("Save"), Some(&"Guardar"));
		assert!(!t.contains_key("Open"), "an empty translation stays English");
	}

	#[test]
	fn export_loads_back() {
		let text: &'static str = Box::leak(export("fr").into_boxed_str());
		let t = table(text);
		assert_eq!(t.get("Options").copied(), Some("Options"));
		assert_eq!(
			t.get("Save defaults").copied(),
			table(BUILT_IN[1].2).get("Save defaults").copied()
		);
	}

	fn collect_translatable_text(text: &str, used: &mut std::collections::BTreeSet<String>) {
		for (at, _) in text.match_indices("tr(\"") {
			// a call of tr, not attr( or str(
			let before = text[..at].chars().next_back().unwrap_or(' ');
			if before.is_alphanumeric() || before == '_' {
				continue;
			}
			let rest = &text[at + 4..];
			if let Some(end) = rest.find("\")") {
				// a line that goes on in the next one
				let mut parts = rest[..end].split("\\\n");
				let mut text = parts.next().unwrap_or_default().to_string();
				parts.for_each(|more| text.push_str(more.trim_start()));
				used.insert(text.replace("\\\"", "\""));
			}
		}
	}

	/// Every tr("…") text in the sources has a row in each built-in table,
	/// so Export lists them all and no language misses one.
	#[test]
	fn built_in_tables_list_every_text() {
		let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
		let mut used = std::collections::BTreeSet::new();
		for dir in [
			"crates/epi-ui/src",
			"apps/launcher/src",
			"apps/enter/src",
			"apps/enter/src/phone",
			"apps/enter/src/offline",
			"apps/enter/src/computers",
			"apps/analysis/src",
			"apps/dashboard/src",
			"apps/statcalc/src",
		] {
			let Ok(entries) = std::fs::read_dir(root.join(dir)) else { continue };
			for e in entries.flatten().filter(|e| e.file_name() != "lang.rs") {
				let text = std::fs::read_to_string(e.path()).unwrap_or_default();
				collect_translatable_text(&text, &mut used);
			}
		}
		for (code, _, t) in BUILT_IN {
			let have: std::collections::HashSet<String> = parse_csv(t)
				.into_iter()
				.skip(1)
				.filter_map(|r| r.into_iter().next())
				.collect();
			let missing: Vec<&String> =
				used.iter().filter(|u| !have.contains(*u)).collect();
			assert!(missing.is_empty(), "{code}.csv lacks {missing:?}");
		}
	}
}
