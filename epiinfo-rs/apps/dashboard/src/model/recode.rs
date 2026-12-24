//! New variables made in the dashboard, as commands.

use super::*;

impl Recode {
	/// What is wrong with an IF-THEN recode's rows.
	pub(super) fn conditional_problem(&self) -> Option<String> {
		let expr_ok = expr_problem;
		let rows: Vec<_> = self
			.rows
			.iter()
			.filter(|r| !(r.0.trim().is_empty() && r.2.trim().is_empty()))
			.collect();
		if rows.is_empty() {
			return Some("add at least one condition".into());
		}
		for (c, _, v) in rows {
			if c.trim().is_empty() {
				return Some("each row needs a condition, e.g. AGE < 5".into());
			}
			if let Some(p) = expr_ok(c.trim(), "the condition") {
				return Some(p);
			}
			if self.numeric && v.trim().parse::<f64>().is_err() {
				return Some(format!(
					"\"{v}\" is not a number (the new variable holds numbers)"
				));
			}
		}
		if self.numeric
			&& !self.otherwise.trim().is_empty()
			&& self.otherwise.trim().parse::<f64>().is_err()
		{
			return Some(format!("\"{}\" is not a number", self.otherwise.trim()));
		}
		None
	}

	/// What is missing or wrong before it can run.
	pub fn problem(&self) -> Option<String> {
		let ok_name = |n: &str| {
			n.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
				&& n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
		};
		if !ok_name(self.name.trim()) {
			return Some("give the new variable a name (letters, digits, _)".into());
		}
		if RESERVED.iter().any(|w| w.eq_ignore_ascii_case(self.name.trim()))
			|| parse(&format!("DEFINE {} NUMERIC", self.name.trim())).is_err()
		{
			return Some(format!(
				"\"{}\" is a word of the Analysis language; choose another name",
				self.name.trim()
			));
		}
		let expr_ok = expr_problem;
		match self.how {
			How::Expression => {
				if self.expr.trim().is_empty() {
					return Some(
						"type the expression, e.g. AGE * 12 or YEARS(DOB, VISITDATE)".into(),
					);
				}
				return expr_ok(self.expr.trim(), "the expression");
			}
			How::Conditional => return self.conditional_problem(),
			How::Clusters => {
				let c = &self.clusters;
				if [&c.lat, &c.lon, &c.date]
					.into_iter()
					.any(|field| field.trim().is_empty())
				{
					return Some("choose latitude, longitude and a date field"
						.into());
				}
				return parse(&self.statements()).err().map(|error| error.message);
			}
			How::Nearest => {
				let n = &self.nearest;
				if n.lat.is_empty() || n.lon.is_empty() || n.file.is_empty() {
					return Some(
						"choose latitude, longitude and a facilities file"
							.into(),
					);
				}
				let other = n.name_variable.trim();
				if !other.is_empty()
					&& (!ok_name(other)
						|| RESERVED
							.iter()
							.any(|w| w.eq_ignore_ascii_case(other)) || other
						.eq_ignore_ascii_case(self.name.trim()))
				{
					return Some(
						"give the nearest facility its own variable name"
							.into(),
					);
				}
				return parse(&self.statements()).err().map(|error| error.message);
			}
			How::Ranges => {}
		}
		self.range_problem()
	}

	/// What still has to be filled in before the ranges can be used.
	pub(super) fn range_problem(&self) -> Option<String> {
		if parse_expr_name(self.source.trim()).is_err() {
			return Some("choose the variable to recode".into());
		}
		if self.source.trim().is_empty() {
			return Some("choose the variable to recode".into());
		}
		let rows: Vec<_> = self
			.rows
			.iter()
			.filter(|r| {
				!(r.0.trim().is_empty()
					&& r.1.trim().is_empty() && r.2.trim().is_empty())
			})
			.collect();
		if rows.is_empty() {
			return Some("add at least one row".into());
		}
		for (f, t, v) in rows {
			if f.trim().is_empty() {
				return Some("each row needs a From value".into());
			}
			let bound = |x: &str, open: &str| {
				x.trim().eq_ignore_ascii_case(open)
					|| x.trim().parse::<f64>().is_ok() || epi_data::Date::parse(x)
					.is_some()
			};
			if !t.trim().is_empty() && !(bound(f, "LOVALUE") && bound(t, "HIVALUE")) {
				return Some(format!(
					"{f} – {t}: a range needs two numbers or two dates"
				));
			}
			if self.numeric && v.trim().parse::<f64>().is_err() {
				return Some(format!(
					"\"{v}\" is not a number (the new variable holds numbers)"
				));
			}
		}
		if self.numeric
			&& !self.otherwise.trim().is_empty()
			&& self.otherwise.trim().parse::<f64>().is_err()
		{
			return Some(format!("\"{}\" is not a number", self.otherwise.trim()));
		}
		None
	}

	pub(super) fn literal(&self, v: &str) -> String {
		let v = v.trim();
		if self.numeric {
			v.to_string()
		} else {
			format!("\"{}\"", v.replace('"', "'"))
		}
	}

	/// A value to compare the source with: a number as it is, else quoted.
	pub(super) fn key(v: &str) -> String {
		let v = v.trim();
		if v.parse::<f64>().is_ok() {
			v.to_string()
		} else {
			format!("\"{}\"", v.replace('"', "'"))
		}
	}

	/// The Analysis statements (with the settings line first).
	pub fn statements(&self) -> String {
		let (name, src) = (self.name.trim(), self.source.trim());
		let mut o = format!("{RECODE_MARK}{}\n", self.to_json());
		if self.how == How::Clusters {
			o.push_str(&self.clusters.statement(name));
			return o;
		}
		if self.how == How::Nearest {
			o.push_str(&self.nearest.statement(name));
			return o;
		}
		o.push_str(&format!(
			"DEFINE {name} {}\n",
			if self.numeric { "NUMERIC" } else { "TEXTINPUT" }
		));
		match self.how {
			How::Expression => {
				o.push_str(&format!("ASSIGN {name} = {}\n", self.expr.trim()));
				return o;
			}
			How::Conditional => {
				// the first condition that holds wins: later ones only fill
				// what is still empty
				for (k, (c, _, v)) in self
					.rows
					.iter()
					.filter(|r| !r.0.trim().is_empty())
					.enumerate()
				{
					let cond = if k == 0 {
						format!("({})", c.trim())
					} else {
						format!("{name} = (.) AND ({})", c.trim())
					};
					o.push_str(&format!(
						"IF {cond} THEN\n  ASSIGN {name} = {}\nEND\n",
						self.literal(v)
					));
				}
				if !self.otherwise.trim().is_empty() {
					o.push_str(&format!(
						"IF {name} = (.) THEN\n  ASSIGN {name} = {}\nEND\n",
						self.literal(&self.otherwise)
					));
				}
				return o;
			}
			How::Ranges => {}
			How::Nearest | How::Clusters => unreachable!(),
		}
		for (f, t, v) in self.rows.iter().filter(|r| !r.0.trim().is_empty()) {
			let (lo, hi) = (
				f.trim().eq_ignore_ascii_case("LOVALUE"),
				t.trim().eq_ignore_ascii_case("HIVALUE"),
			);
			let cond = match (t.trim().is_empty(), lo, hi) {
				(true, _, _) => format!("{src} = {}", Self::key(f)),
				(false, true, true) => format!("NOT {src} = (.)"),
				(false, true, false) => {
					format!("NOT {src} = (.) AND {src} < {}", Self::key(t))
				}
				(false, false, true) => format!("{src} >= {}", Self::key(f)),
				(false, false, false) => {
					format!(
						"{src} >= {} AND {src} < {}",
						Self::key(f),
						Self::key(t)
					)
				}
			};
			o.push_str(&format!(
				"IF {cond} THEN\n  ASSIGN {name} = {}\nEND\n",
				self.literal(v)
			));
		}
		if !self.otherwise.trim().is_empty() {
			o.push_str(&format!(
				"IF {name} = (.) AND NOT {src} = (.) THEN\n  ASSIGN {name} = {}\nEND\n",
				self.literal(&self.otherwise)
			));
		}
		o
	}

	pub(super) fn to_json(&self) -> String {
		let mut mark = serde_json::json!({ "how": self.how.key(), "name": self.name.trim(), "source": self.source.trim(), "expr": self.expr.trim(), "numeric": self.numeric, "otherwise": self.otherwise, "rows": self.rows.iter().map(|(f, t, v)| [f, t, v]).collect::<Vec<_>>() });
		let n = &self.nearest;
		if *n != Nearest::default() {
			mark["nearest"] = serde_json::json!({
				"lat": n.lat, "lon": n.lon, "file": n.file,
				"name_field": n.name_field, "name_variable": n.name_variable,
			});
		}
		if self.clusters != ClusterFields::default() || self.how == How::Clusters {
			let c = &self.clusters;
			mark["clusters"] = serde_json::json!({
				"lat": c.lat, "lon": c.lon, "date": c.date,
				"km": c.km, "days": c.days, "min_cases": c.min_cases,
			});
		}
		mark.to_string()
	}

	/// Read a defined variable from the line saved in the dashboard file. Settings
	/// missing in an older file are left empty.
	pub(super) fn from_json(t: &str) -> Option<Recode> {
		let v: serde_json::Value = serde_json::from_str(t).ok()?;
		let rows = v["rows"]
			.as_array()?
			.iter()
			.filter_map(|r| {
				Some((
					r[0].as_str()?.to_string(),
					r[1].as_str()?.to_string(),
					r[2].as_str()?.to_string(),
				))
			})
			.collect();
		let how = How::ALL
			.into_iter()
			.find(|h| Some(h.key()) == v["how"].as_str())
			.unwrap_or_default();
		let n = |key: &str| v["nearest"][key].as_str().unwrap_or_default().to_owned();
		let c = &v["clusters"];
		let field = |key: &str| c[key].as_str().unwrap_or_default().to_owned();
		let whole = |key: &str, default| {
			c[key].as_u64().and_then(|n| u32::try_from(n).ok()).unwrap_or(default)
		};
		Some(Recode {
			clusters: ClusterFields {
				lat: field("lat"),
				lon: field("lon"),
				date: field("date"),
				km: c["km"].as_f64().unwrap_or(1.0),
				days: whole("days", 14),
				min_cases: whole("min_cases", 2),
			},
			nearest: Nearest {
				lat: n("lat"),
				lon: n("lon"),
				file: n("file"),
				name_field: n("name_field"),
				name_variable: n("name_variable"),
			},
			how,
			name: v["name"].as_str()?.into(),
			source: v["source"].as_str().unwrap_or("").into(),
			rows,
			otherwise: v["otherwise"].as_str().unwrap_or("").into(),
			expr: v["expr"].as_str().unwrap_or("").into(),
			numeric: v["numeric"].as_bool().unwrap_or(false),
		})
	}

	/// Epi Info's "Fill ranges": rows from `start` to `end` in steps,
	/// named "0-4", "5-9", … (whole numbers) or "0 to < 2.5" otherwise,
	/// and a last row for the rest ("65+").
	pub fn fill_ranges(&mut self, start: f64, end: f64, step: f64) -> Result<(), String> {
		if !start.is_finite()
			|| !end.is_finite() || !step.is_finite()
			|| step <= 0.0 || end <= start
			|| (end - start) / step > 200.0
		{
			return Err(
				"ranges need start < end and a step that makes at most 200 rows"
					.into(),
			);
		}
		// Retain the decimal precision of the inputs when emitting each boundary.
		let precision = [start, step, end]
			.iter()
			.filter_map(|n| n.to_string().split_once('.').map(|(_, f)| f.len()))
			.max()
			.unwrap_or(0);
		let mut rows = Vec::new();
		let mut a = start;
		for index in 1..=200 {
			let computed = step.mul_add(f64::from(index), start);
			let b: f64 = format!("{computed:.precision$}")
				.parse::<f64>()
				.map_err(|e| e.to_string())?
				.min(end);
			if b <= a {
				return Err("step is too small to distinguish adjacent boundaries"
					.into());
			}
			let label = if a.fract() == 0.0 && b.fract() == 0.0 {
				format!("{a}-{}", b - 1.0)
			} else {
				format!("{a} to < {b}")
			};
			rows.push((a.to_string(), b.to_string(), label));
			a = b;
			if a == end {
				break;
			}
		}
		if a != end {
			return Err("ranges need at most 200 rows".into());
		}
		rows.push((end.to_string(), "HIVALUE".into(), format!("{end}+")));
		self.rows = rows;
		self.numeric = false;
		Ok(())
	}
}
