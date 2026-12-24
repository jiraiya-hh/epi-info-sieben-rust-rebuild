//! A dashboard as a program file, and its refresh.

use super::*;

pub(super) fn read_place(line: Option<&&str>) -> Option<Place> {
	let json = line?.trim().strip_prefix(PLACE_MARK)?;
	let v: serde_json::Value = serde_json::from_str(json).ok()?;
	let col: u8 = v["col"].as_u64()?.try_into().ok()?;
	let row = v["row"].as_u64()?.try_into().ok()?;
	let w: u8 = v["w"].as_u64()?.try_into().ok()?;
	let h = v["h"].as_u64()?.try_into().ok()?;
	(w >= 3 && u16::from(col) + u16::from(w) <= 12 && h >= 4).then_some(Place {
		col,
		row,
		w,
		h,
	})
}

pub(super) fn read_saved_time(c: &mut Card, lines: &[&str], line: usize, above: Option<&&str>) {
	let time = if above.is_some_and(|l| l.trim().starts_with(PLACE_MARK.trim_end())) {
		line.checked_sub(3).and_then(|i| lines.get(i))
	} else {
		above
	};
	read_time_comment(c, time.copied().unwrap_or_default());
}

pub(super) fn time_comment(c: &Card) -> Option<String> {
	(c.kind == Kind::Map && c.chart == "Points" && !c.time_field.trim().is_empty()).then(|| {
		format!(
			"{TIME_MARK}{}",
			serde_json::json!({"field": c.time_field.trim(), "step": c.time_step, "cumulative": c.time_cumulative})
		)
	})
}

pub(super) fn read_time_comment(c: &mut Card, line: &str) {
	let Some(text) = line.trim().strip_prefix(TIME_MARK.trim_end()) else { return };
	let Ok(v) = serde_json::from_str::<serde_json::Value>(text.trim()) else { return };
	c.time_field = v["field"].as_str().unwrap_or_default().into();
	c.time_step = ["Day", "Week", "Month"]
		.into_iter()
		.find(|s| v["step"].as_str() == Some(*s))
		.unwrap_or("Day")
		.into();
	c.time_cumulative = v["cumulative"].as_bool().unwrap_or(true);
}

/// A growth chart's children: each ID among the selected records, sorted.
pub(super) fn growth_children(s: &Session, c: &Card) -> Vec<String> {
	s.data.as_ref()
		.and_then(|d| {
			d.column(&c.growth.id_field).map(|col| {
				(0..d.rows())
					.filter(|&i| s.selected.as_ref().is_none_or(|mask| mask[i]))
					.filter_map(|i| col.data.display(i))
					.collect::<std::collections::BTreeSet<_>>()
					.into_iter()
					.collect()
			})
		})
		.unwrap_or_default()
}

pub(super) fn map_groups(s: &Session, c: &Card) -> Vec<String> {
	if c.kind != Kind::Map || c.chart != "Points" || c_empty(&c.c) {
		return Vec::new();
	}
	s.data.as_ref()
		.and_then(|d| d.column(&c.c).map(|col| (d, col)))
		.map(|(d, col)| {
			(0..d.rows())
				.filter(|&i| s.selected.as_ref().is_none_or(|mask| mask[i]))
				.filter_map(|i| col.label(i))
				.collect::<std::collections::BTreeSet<_>>()
				.into_iter()
				.collect()
		})
		.unwrap_or_default()
}

/// The data's variables, and those holding dates (for the playback picker).
pub(super) fn variable_names(s: &Session) -> (Vec<String>, Vec<String>) {
	let Some(d) = s.data.as_ref() else { return Default::default() };
	let dates = d
		.columns
		.iter()
		.filter(|c| matches!(c.data, ColumnData::Date(_) | ColumnData::DateTime(_)))
		.map(|c| c.name.clone())
		.collect();
	(d.names().iter().map(|n| n.to_string()).collect(), dates)
}

pub(super) fn map_times(s: &Session, c: &Card) -> Vec<Date> {
	if c.kind != Kind::Map || c.chart != "Points" || c.time_field.trim().is_empty() {
		return Vec::new();
	}
	s.data.as_ref()
		.and_then(|d| d.column(&c.time_field).map(|col| (d, col)))
		.map(|(d, col)| {
			(0..d.rows())
				.filter(|&i| s.selected.as_ref().is_none_or(|mask| mask[i]))
				.filter_map(|i| match &col.data {
					ColumnData::Date(v) => v[i],
					ColumnData::DateTime(v) => v[i].map(|d| d.date()),
					_ => None,
				})
				.collect::<std::collections::BTreeSet<_>>()
				.into_iter()
				.collect()
		})
		.unwrap_or_default()
}

/// Keep only the records that meet `condition`, within those now kept.
pub(super) fn select(s: &mut Session, condition: &str) -> Result<(), String> {
	let program = parse(&format!("SELECT {condition}")).map_err(|e| e.message)?;
	s.run(&program).map_err(|e| e.message)
}

/// After a card with its own filter: back to the canvas filter. If that
/// fails the refresh stops; the next cards would count the wrong records.
pub(super) fn restore_filter(s: &mut Session, canvas: &str) -> Result<(), String> {
	select(s, "")
		.and_then(|()| if canvas.is_empty() { Ok(()) } else { select(s, canvas) })
		.map_err(|e| format!("Filter: {e}"))
}

pub(super) fn apply_recodes(s: &mut Session, recodes: &[Recode]) -> Vec<Option<String>> {
	// one that cannot run is reported, not fatal
	recodes.iter()
		.map(|r| {
			match r.problem() {
				Some(p) => Err(p),
				None => parse(&r.statements())
					.map_err(|e| e.message)
					.and_then(|p| s.run(&p).map_err(|e| e.message)),
			}
			.err()
		})
		.collect()
}

impl Dashboard {
	pub(super) fn read_line(&self, source: &str) -> String {
		let f = self.form.trim();
		let plain = f.chars().all(|c| c.is_alphanumeric() || c == '_')
			&& !f.starts_with(|c: char| c.is_ascii_digit());
		let heading = self.heading.map_or_else(String::new, |n| format!(" HEADER={n}"));
		match (f.is_empty(), plain) {
			(true, _) => format!("READ {{{source}}}{heading}"),
			(false, true) => format!("READ {{{source}}}:{f}{heading}"),
			(false, false) => format!("READ {{{source}}}:[{f}]{heading}"),
		}
	}

	/// The dashboard as an Analysis program.
	pub fn to_program(&self) -> String {
		let mut p = String::from(
			"* Epi Info dashboard: open in Dashboard, or run in Analysis\n",
		);
		p.push_str(&self.read_line(&epi_data::postgres_security::stored_address(
			self.source.trim(),
		)));
		p.push('\n');
		for r in &self.recodes {
			match r.problem() {
				// kept as settings only: the file stays readable
				Some(why) => p.push_str(&format!(
					"{RECODE_MARK}{}\n* (not run yet: {})\n",
					r.to_json(),
					why.replace('\n', " ")
				)),
				None => p.push_str(&r.statements()),
			}
		}
		let canvas = self.filter.trim();
		if !canvas.is_empty() {
			p.push_str(&format!("SELECT {canvas}\n"));
		}
		for c in &self.cards {
			// a card not filled in yet would make the file unreadable
			if let Some(why) = c.problem() {
				p.push_str(&format!("* {} not saved: {why}\n", c.kind.label()));
				continue;
			}
			let own = c.filter.trim();
			if !own.is_empty() {
				p.push_str(&format!("{CARD_FILTER_MARK}\nSELECT {own}\n"));
			}
			if let Some(comment) = time_comment(c) {
				p.push_str(&format!("{comment}\n"));
			}
			if let Some(Place { col, row, w, h }) = c.place {
				p.push_str(&format!(
				"{PLACE_MARK}{{\"col\":{col},\"row\":{row},\"w\":{w},\"h\":{h}}}\n"
			));
			}
			if let Some(comment) = crate::surveillance::comment(c) {
				p.push_str(&format!("{comment}\n"));
			}
			p.push_str(&c.command());
			p.push('\n');
			if !own.is_empty() {
				// back to the dashboard's filter for the next card
				p.push_str("SELECT\n");
				if !canvas.is_empty() {
					p.push_str(&format!("SELECT {canvas}\n"));
				}
			}
		}
		p
	}

	/// Write only a program Dashboard can reopen. Keep the old file on any error.
	pub fn save(&self, path: &Path) -> Result<(), String> {
		use std::io::Write;
		fn check_filter(label: &str, condition: &str) -> Result<(), String> {
			if !condition.trim().is_empty() {
				epi_analysis::program::parse_expr(condition)
					.map_err(|e| format!("{label}: {}", e.message))?;
				if condition.trim().lines().count() != 1 {
					return Err(format!(
						"{label}: enter one condition on one line"
					));
				}
			}
			Ok(())
		}
		check_filter("Dashboard filter", &self.filter)?;
		for (i, card) in self.cards.iter().enumerate() {
			if card.kind == Kind::Map
				&& card.chart != "Points" && (!card.lat.is_empty()
				|| !card.lon.is_empty() || !card
				.point_group
				.is_empty()) && (card.lat.is_empty() || card.lon.is_empty())
			{
				return Err(format!(
					"Card {}: choose both latitude and longitude for the point layer",
					i + 1
				));
			}
			if card.kind == Kind::Chart && card.chart == "Growth chart" {
				if let Some(reason) = card.problem() {
					return Err(format!("Card {}: {reason}", i + 1));
				}
			}
			check_filter(&format!("Card {} filter", i + 1), &card.filter)?;
		}
		let program = self.to_program();
		Self::from_program(&program)?;
		let dir = path
			.parent()
			.filter(|p| !p.as_os_str().is_empty())
			.unwrap_or(Path::new("."));
		std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
		let mut draft = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
		draft.write_all(program.as_bytes())
			.and_then(|_| draft.as_file().sync_all())
			.map_err(|e| e.to_string())?;
		draft.persist(path).map_err(|e| e.to_string())?;
		Ok(())
	}

	/// Read a saved dashboard (or any program with READ and card commands).
	pub fn from_program(src: &str) -> Result<Dashboard, String> {
		enum Event<'a> {
			Statement(&'a epi_analysis::program::Located),
			Surveillance(Box<Card>),
		}

		let prog = parse(src).map_err(|e| e.to_string())?;
		let lines: Vec<&str> = src.lines().collect();
		let mut d = Dashboard::default();
		for l in &lines {
			if let Some(r) =
				l.trim().strip_prefix(RECODE_MARK.trim_end())
					.and_then(|j| Recode::from_json(j.trim()))
			{
				d.recodes.push(r);
			}
		}
		let mut events: Vec<(usize, Event)> =
			prog.iter().map(|s| (s.line, Event::Statement(s))).collect();
		events.extend(lines.iter().enumerate().filter_map(|(i, line)| {
			crate::surveillance::from_comment(line)
				.map(|c| (i + 1, Event::Surveillance(Box::new(c))))
		}));
		events.sort_by_key(|(line, _)| *line);
		// a SELECT under the card mark belongs to the next card; any other
		// is the dashboard's filter (set once, then restored after cards)
		let mut pending: Option<String> = None;
		for (line, event) in events {
			let above = line.checked_sub(2).and_then(|i| lines.get(i));
			let place = read_place(above);
			let s = match event {
				Event::Surveillance(mut c) => {
					c.place = place;
					c.filter = pending.take().unwrap_or_default();
					d.cards.push(*c);
					continue;
				}
				Event::Statement(s) => s,
			};
			let card_filter = pending.take();
			match &s.stmt {
				Stmt::Read { path, what, heading, .. } => {
					d.heading = *heading;
					d.source = path.clone();
					d.form = what.clone().unwrap_or_default();
				}
				Stmt::Select(Some(_)) => {
					let line = lines.get(s.line - 1).copied().unwrap_or("");
					let cond = line
						.trim()
						.get(6..)
						.unwrap_or("")
						.trim()
						.to_string();
					let marked = s.line >= 2
						&& lines.get(s.line - 2).is_some_and(|l| {
							l.trim() == CARD_FILTER_MARK
						});
					if marked {
						pending = Some(cond);
					} else if d.filter.is_empty() {
						d.filter = cond;
					}
				}
				st => {
					if let Some(mut c) = Card::from_stmt(st) {
						read_saved_time(&mut c, &lines, line, above);
						c.place = place;
						c.filter = card_filter.unwrap_or_default();
						d.cards.push(c);
					}
				}
			}
		}
		if d.source.is_empty() {
			return Err(NOT_A_DASHBOARD.into());
		}
		d.restore_places();
		Ok(d)
	}

	/// Read the data, apply the filter and run every card.
	#[cfg(test)]
	pub fn run(&self, base: &Path) -> Result<Results, String> {
		self.run_cached(base, &mut None, epi_data::DateOrder::default())
	}

	/// Read the data, apply the filter and run every card. `cache` keeps the file
	/// as read, for the next refresh. A card that fails shows its own error and the
	/// others still run.
	pub fn run_cached(
		&self,
		base: &Path,
		cache: &mut Option<ReadPreview>,
		order: epi_data::DateOrder,
	) -> Result<Results, String> {
		let mut s = Session::new(base.to_path_buf());
		s.display_date_order = order;
		let read = parse(&self.read_line(self.source.trim())).map_err(|e| e.to_string())?;
		let path = epi_data::resolve(base, self.source.trim());
		let table = (!self.form.trim().is_empty()).then(|| self.form.trim().to_string());
		s.read_preview = ReadPreview::for_refresh(cache, path, table, self.heading, order)
			.map_err(|e| e.to_string())?;
		s.run(&read).map_err(|e| e.message)?;
		let total = s.data.as_ref().map_or(0, |d| d.rows());
		let date_notes = s.data.as_ref().map(|d| d.read_notes()).unwrap_or_default();
		let recode_errors = apply_recodes(&mut s, &self.recodes);
		let (vars, date_vars) = variable_names(&s);
		let canvas = self.filter.trim();
		if !canvas.is_empty() {
			select(&mut s, canvas).map_err(|e| format!("Filter: {e}"))?;
		}
		let shown = s.selected.as_ref().map_or(total, |v| v.iter().filter(|x| **x).count());
		let mut cards = Vec::new();
		for c in &self.cards {
			let children = if c.kind == Kind::Chart && c.chart == "Growth chart" {
				growth_children(&s, c)
			} else {
				Vec::new()
			};
			let groups = map_groups(&s, c);
			let times = map_times(&s, c);
			if let Some(p) = c.problem() {
				cards.push(CardOut {
					children,
					groups,
					times,
					error: Some(format!("To show this card: {p}")),
					..Default::default()
				});
				continue;
			}
			let own = c.filter.trim();
			let own_failed =
				if own.is_empty() { None } else { select(&mut s, own).err() };
			if let Some(e) = own_failed {
				cards.push(CardOut {
					groups,
					times,
					error: Some(format!("This card's filter: {e}")),
					..Default::default()
				});
				restore_filter(&mut s, canvas)?;
				continue;
			}
			if crate::surveillance::is_card(c.kind) {
				cards.push(CardOut {
					children,
					groups,
					times,
					..crate::surveillance::run(&s, c)
				});
				if !own.is_empty() {
					restore_filter(&mut s, canvas)?;
				}
				continue;
			}
			s.frequency_output = Some(Vec::new());
			s.list_output = (c.kind == Kind::List).then(Default::default);
			let (before, graphs_before) = (s.output.len(), s.graphs.len());
			let result = parse(&c.command())
				.map_err(|e| e.message)
				.and_then(|p| s.run(&p).map_err(|e| e.message));
			let text: String = s.output[before..]
				.lines()
				.filter(|l| !l.trim().starts_with("[graph "))
				.map(|l| format!("{l}\n"))
				.collect();
			let mut frequencies = s.frequency_output.take().unwrap_or_default();
			for f in &mut frequencies {
				f.range = f.range.start - before..f.range.end - before;
			}
			let text = if frequencies.is_empty() {
				text.trim_matches('\n').to_owned()
			} else {
				s.output[before..].to_owned()
			};
			cards.push(CardOut {
				children,
				groups,
				times,
				list: s.list_output.take().filter(|_| result.is_ok()),
				frequencies,
				text,
				graphs: s.graphs[graphs_before..].to_vec(),
				error: result.err(),
			});
			if !own.is_empty() {
				restore_filter(&mut s, canvas)?;
			}
		}
		Ok(Results { total, shown, cards, vars, date_vars, recode_errors, date_notes })
	}
}
