use epi_data::Dataset;
use std::collections::HashSet;
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

pub(super) fn names<'a>(data: &Dataset, reserved: impl Iterator<Item = &'a str>) -> Vec<String> {
	let mut used: HashSet<String> = reserved.map(str::to_ascii_lowercase).collect();
	data.columns
		.iter()
		.map(|column| {
			let base = snake_case(&column.name);
			let mut name = base.clone();
			for suffix in 2.. {
				if used.insert(name.clone()) {
					break;
				}
				name = format!("{base}_{suffix}");
			}
			name
		})
		.collect()
}

fn snake_case(name: &str) -> String {
	let chars: Vec<_> = name.nfkd().filter(|&c| !is_combining_mark(c)).collect();
	let mut base = String::new();
	for (i, &c) in chars.iter().enumerate() {
		if c.is_ascii_alphanumeric() {
			if c.is_ascii_uppercase() && i > 0 && word_boundary(&chars, i) {
				base.push('_');
			}
			base.push(c.to_ascii_lowercase());
		} else if !base.is_empty() && !base.ends_with('_') {
			base.push('_');
		}
	}
	base.truncate(base.trim_end_matches('_').len());
	if base.is_empty() || base.as_bytes()[0].is_ascii_digit() {
		base.insert(0, 'x');
	}
	base
}

fn word_boundary(chars: &[char], i: usize) -> bool {
	let prev = chars[i - 1];
	prev.is_ascii_lowercase()
		|| (prev.is_ascii_uppercase()
			&& chars.get(i + 1).is_some_and(char::is_ascii_lowercase))
}
