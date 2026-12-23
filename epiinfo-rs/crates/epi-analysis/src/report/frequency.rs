//! Frequency tables as text.

use super::*;

pub fn freq(t: &FreqTable) -> String {
	freq_with(t, Show::default())
}

/// Tabular display of a FREQ or MEANS result. The text report retains the classic limits.
#[derive(Clone, Debug)]
pub struct FrequencyOutput {
	pub range: std::ops::Range<usize>,
	pub rows: Vec<Vec<String>>,
	pub header_rows: Vec<usize>,
	pub missing: u64,
	pub tail: String,
	pub statistic: String,
	pub web_table: bool,
}

impl FrequencyOutput {
	pub fn new(range: std::ops::Range<usize>, table: &FreqTable, limits: bool) -> Self {
		let mut header = vec![
			table.variable.clone(),
			"Frequency".into(),
			"Percent".into(),
			"Cum. percent".into(),
		];
		if limits {
			header.extend(["Exact 95% lower".into(), "Exact 95% upper".into()]);
		}
		let mut rows = vec![header];
		for r in &table.rows {
			let mut row = vec![
				r.label.clone(),
				r.count.to_string(),
				format!("{:.2}%", r.percent),
				format!("{:.2}%", r.cum_percent),
			];
			if limits {
				let (lo, hi) =
					if table.method == epi_stats::freq::LimitMethod::Exact {
						(r.lower, r.upper)
					} else {
						let (lo, hi) = epi_stats::binomial::clopper_pearson(
							table.total,
							r.count,
							0.95,
						);
						(100.0 * lo, 100.0 * hi)
					};
				row.extend([format!("{lo:.2}%"), format!("{hi:.2}%")]);
			}
			rows.push(row);
		}
		let mut total = vec![
			"Total".into(),
			table.total.to_string(),
			"100.00%".into(),
			"100.00%".into(),
		];
		total.resize(rows[0].len(), String::new());
		rows.push(total);
		Self {
			range,
			rows,
			header_rows: vec![0],
			missing: table.missing,
			tail: String::new(),
			statistic: String::new(),
			web_table: true,
		}
	}

	pub fn table1(start: usize, table: &crate::table1::Table1) -> Self {
		let mut rows = vec![vec!["Variable".into()]];
		rows[0].extend(table.columns.iter().cloned());
		for row in &table.rows {
			let mut cells = vec![row.label.clone()];
			cells.extend(table.row_cells(row));
			rows.push(cells);
		}
		Self {
			range: start..start,
			rows,
			header_rows: vec![0],
			missing: 0,
			tail: table.footnote().into(),
			statistic: String::new(),
			web_table: true,
		}
	}

	/// Render the same cells used by the on-screen table.
	pub fn html_table(&self) -> String {
		let mut html = String::from("<table>");
		for (i, row) in self.rows.iter().enumerate() {
			let tag = if self.header_rows.contains(&i) { "th" } else { "td" };
			html.push_str("<tr>");
			for cell in row {
				let text = cell
					.replace('&', "&amp;")
					.replace('<', "&lt;")
					.replace('>', "&gt;");
				write!(html, "<{tag}>{text}</{tag}>").unwrap();
			}
			html.push_str("</tr>");
		}
		html.push_str("</table>");
		if self.missing > 0 {
			write!(html, "<p>{} missing, excluded</p>", self.missing).unwrap();
		}
		if !self.tail.is_empty() {
			let tail = self
				.tail
				.replace('&', "&amp;")
				.replace('<', "&lt;")
				.replace('>', "&gt;");
			write!(html, "<p>{tail}</p>").unwrap();
		}
		html
	}

	pub fn means(range: std::ops::Range<usize>, m: &MeansResult) -> Self {
		let title = format!(
			"{} {}",
			m.variable,
			m.by.as_deref().map(|b| format!("by {b}")).unwrap_or_default()
		);
		let group = m.by.clone().unwrap_or_default();
		let mut rows = vec![
			vec![title],
			vec![
				group.clone(),
				"Obs".into(),
				"Total".into(),
				"Mean".into(),
				"Variance".into(),
				"Std Dev".into(),
			],
		];
		let mut header_rows = vec![0, 1];
		for (label, d) in &m.groups {
			rows.push(vec![
				label.clone(),
				format!("{:.0}", d.obs),
				format!("{:.4}", d.total),
				format!("{:.4}", d.mean),
				format!("{:.4}", d.variance),
				format!("{:.4}", d.std_dev),
			]);
		}
		header_rows.push(rows.len());
		rows.push(vec![
			group.clone(),
			"Minimum".into(),
			"25%".into(),
			"Median".into(),
			"75%".into(),
			"Maximum".into(),
			"Mode".into(),
		]);
		for (label, d) in &m.groups {
			let tie = if d.mode_tied { " (multiple)" } else { "" };
			rows.push(vec![
				label.clone(),
				format!("{}", d.min),
				format!("{}", d.p25),
				format!("{}", d.median),
				format!("{}", d.p75),
				format!("{}", d.max),
				format!("{}{tie}", d.mode),
			]);
		}
		header_rows.push(rows.len());
		rows.push(vec![group.clone(), "Mean".into(), "LCL 95%".into(), "UCL 95%".into()]);
		for (label, d) in &m.groups {
			let (lo, hi) = mean_ci(d)
				.map_or(("—".into(), "—".into()), |(a, b)| (num(a), num(b)));
			rows.push(vec![label.clone(), num(d.mean), lo, hi]);
		}
		header_rows.push(rows.len());
		rows.push(vec![group, "Shapiro–Wilk W".into(), "p-value".into()]);
		for (label, d) in &m.groups {
			rows.push(vec![
				label.clone(),
				d.shapiro.map_or_else(|| "—".into(), |s| format!("{:.4}", s.w)),
				d.shapiro.map_or_else(|| "—".into(), |s| p(s.p)),
			]);
		}
		means_tukey_rows(&mut rows, &mut header_rows, m);
		let statistic = if m.tests.is_none() {
			let d = &m.groups[0].1;
			format!(
				"T statistic {} · df {:.0} · p {}",
				num(d.t_zero),
				d.obs - 1.0,
				p(d.t_zero_p)
			)
		} else {
			String::new()
		};
		let tail = m.tests.as_ref().map_or_else(String::new, |t| {
			let mut text = String::new();
			means_tests(&mut text, m, t);
			text
		});
		Self {
			range,
			rows,
			header_rows,
			missing: m.missing,
			tail,
			statistic,
			web_table: false,
		}
	}
}

pub(crate) fn text_row(
	out: &mut String,
	cells: impl IntoIterator<Item = impl AsRef<str>>,
	widths: &[usize],
) {
	let mut cells = cells.into_iter().zip(widths);
	if let Some((first, width)) = cells.next() {
		write!(out, "  {:<width$}", first.as_ref(), width = *width).unwrap();
	}
	for (cell, width) in cells {
		write!(out, "  {:>width$}", cell.as_ref(), width = *width).unwrap();
	}
	out.truncate(out.trim_end_matches(' ').len());
	out.push('\n');
}

pub fn freq_with(t: &FreqTable, show: Show) -> String {
	let mut o = String::new();
	let w =
		t.rows.iter()
			.map(|r| r.label.chars().count())
			.max()
			.unwrap_or(0)
			.max(t.variable.len())
			.max(5);
	o.push('\n');
	text_row(
		&mut o,
		[t.variable.as_str(), "Frequency", "Percent", "Cum. Percent"],
		&[w, 9, 8, 12],
	);
	for r in &t.rows {
		writeln!(
			o,
			"  {:<w$}  {:>9}  {:>7.2}%  {:>11.2}%",
			r.label, r.count, r.percent, r.cum_percent
		)
		.unwrap();
	}
	writeln!(o, "  {:<w$}  {:>9}  {:>7.2}%  {:>11.2}%", "Total", t.total, 100.0, 100.0)
		.unwrap();
	if !show.statistics {
		if t.missing > 0 {
			writeln!(o, "  ({} missing, not counted)", t.missing).unwrap();
		}
		return o;
	}
	let method = match t.method {
		epi_stats::freq::LimitMethod::Exact => "Exact",
		epi_stats::freq::LimitMethod::Wilson => "Wilson",
	};
	writeln!(o, "\n  {method} 95% Conf Limits").unwrap();
	for r in &t.rows {
		writeln!(o, "  {:<w$}  {:>7.2}%  {:>7.2}%", r.label, r.lower, r.upper).unwrap();
	}
	if t.missing > 0 {
		writeln!(o, "  ({} missing, not counted)", t.missing).unwrap();
	}
	o
}
