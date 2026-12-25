//! Read an Epi Info 7 dashboard (.cvs7) as a Sieben dashboard.
//!
//! A .cvs7 is XML: `dashboardHelper` (project, form, filters, recodes)
//! and `Gadgets`, each with its place on the canvas (`top`, `left`).
//! Gadgets with a Sieben card become that card, in reading order (top to
//! bottom, then left to right). The rest are listed by name and place, so
//! whoever owns the report can see what still needs rebuilding.

use crate::model::{names_text, Card, Dashboard, How, Kind, Place, Recode};
use epi_analysis::program::name_ref;
use roxmltree::Node;
use std::path::Path;

/// The dashboard, and what could not be brought over (plain sentences).
pub struct Read {
	pub dash: Dashboard,
	pub left_out: Vec<String>,
}

/// Read `xml` (the text of `file`); the project is looked for beside it.
pub fn read(xml: &str, file: &Path) -> Result<Read, String> {
	let xml = xml.trim_start_matches('\u{feff}');
	let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
	let root = doc.root_element();
	if root.tag_name().name() != "DashboardCanvas" {
		return Err("this is not an Epi Info 7 dashboard (.cvs7)".into());
	}
	let mut left_out = Vec::new();
	let mut dash = Dashboard::default();
	if let Some(h) = child(root, "dashboardHelper") {
		dash = helper(h, file, &mut left_out);
	}
	let mut gadgets: Vec<Node> = child(root, "Gadgets")
		.map(|g| g.children().filter(Node::is_element).collect())
		.unwrap_or_default();
	gadgets.sort_by(|x, y| {
		(coordinate(*x, "top"), coordinate(*x, "left"))
			.partial_cmp(&(coordinate(*y, "top"), coordinate(*y, "left")))
			.unwrap_or(std::cmp::Ordering::Equal)
	});
	let span = gadgets.iter().fold(1200.0_f64, |span, &g| {
		span.max(coordinate(g, "left") + dimension(g, "width").unwrap_or(0.0))
	});
	// EI7 group fields (Group_Symptoms) stand for their member fields
	let uses_groups =
		|g: &Node| matches!(kind_of(*g), "CombinedFrequencyControl" | "LineListControl");
	let groups = if gadgets.iter().any(uses_groups) {
		let base = file.parent().unwrap_or_else(|| Path::new("."));
		epi_data::field_groups(&epi_data::resolve(base, &dash.source), &dash.form)
			.unwrap_or_default()
	} else {
		Default::default()
	};
	for g in gadgets {
		let mut cards = cards(g, &groups);
		if let Some(why) = regression_problem(g) {
			cards.clear();
			left_out.push(format!("{} was not brought over: {why}.", gadget_name(g)));
		} else if !cards.is_empty() {
			left_out.extend(differences(g));
		} else {
			left_out.push(format!(
				"{} at {:.0}, {:.0} (left, top) has no Sieben card yet.",
				gadget_name(g),
				coordinate(g, "left"),
				coordinate(g, "top")
			));
		}
		let place = gadget_place(g, span / 12.0);
		for card in &mut cards {
			card.place = Some(place);
		}
		dash.cards.extend(cards);
	}
	if !dash.settle_places(None) {
		dash.reset_places();
	}
	Ok(Read { dash, left_out })
}

fn coordinate(g: Node, attr: &str) -> f64 {
	g.attribute(attr).and_then(pixel_value).unwrap_or(0.0)
}

fn pixel_value(value: &str) -> Option<f64> {
	value.trim().parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0)
}

fn dimension(g: Node, name: &str) -> Option<f64> {
	pixel_value(&text(g, name)).or_else(|| g.attribute(name).and_then(pixel_value))
}

fn gadget_place(g: Node, step: f64) -> Place {
	let w = dimension(g, "width").map_or(6, |v| (v / step).round().clamp(3.0, 12.0) as u8);
	let h = dimension(g, "height").map_or(10, |v| (v / 40.0).round().max(4.0) as u16);
	let col = ((coordinate(g, "left") / step).round() as u8).min(12 - w);
	let row = ((coordinate(g, "top") / 40.0).round() as u16).min(u16::MAX - h);
	Place { col, row, w, h }
}

/// The project, form, filters and recodes in an Epi Info 7 helper block.
pub fn helper(h: Node, file: &Path, left_out: &mut Vec<String>) -> Dashboard {
	let project = source(&text(h, "projectPath"), file);
	let spreadsheet = file.with_extension("xlsx");
	let source = if project.is_empty() && spreadsheet.is_file() {
		spreadsheet.display().to_string()
	} else {
		project
	};
	let view = text(h, "viewName");
	let form = if view.is_empty() {
		text(h, "tableName").trim_end_matches('$').to_string()
	} else {
		view
	};
	let mut dash = Dashboard { source, form, filter: filter(h), ..Default::default() };
	if text(h, "useAdvancedDataFilterCondition").eq_ignore_ascii_case("true") {
		left_out.push(format!(
			"The advanced filter ({}) was not brought over.",
			text(h, "advancedDataFilterCondition")
		));
	}
	for rule in child(h, "dashboardRules").into_iter().flat_map(|r| r.children()) {
		if !rule.is_element() {
			continue;
		}
		match recode(rule) {
			Some(r) => dash.recodes.push(r),
			None => left_out.push(format!(
				"The rule \"{}\" was not brought over.",
				text(rule, "friendlyRule")
			)),
		}
	}
	dash
}

pub fn child<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
	n.children().find(|c| c.tag_name().name() == name)
}

/// The trimmed text of a child element ("" when absent).
pub fn text(n: Node, name: &str) -> String {
	child(n, name).and_then(|c| c.text()).unwrap_or("").trim().to_string()
}

/// The file beside the Epi Info 7 file when it is there (Epi Info 7 saves
/// the path of the computer it was made on), else the path as written.
pub fn source(project: &str, file: &Path) -> String {
	let name = project.rsplit(['\\', '/']).next().unwrap_or(project);
	match file.parent().map(|d| d.join(name)) {
		Some(p) if !name.is_empty() && p.exists() => p.display().to_string(),
		_ => project.to_string(),
	}
}

/// The gadget's type, e.g. `EpiDashboard.Gadgets.Charting.PieChartGadget`
/// → `PieChartGadget` (a crosstab may be saved under `frequencyGadget`).
fn kind_of(g: Node) -> &'static str {
	let t = g.attribute("gadgetType").unwrap_or(g.tag_name().name());
	let t = t.rsplit('.').next().unwrap_or(t);
	[
		"FrequencyControl",
		"CombinedFrequencyControl",
		"RatesControl",
		"CrosstabControl",
		"TwoByTwoTableControl",
		"MeansControl",
		"LineListControl",
		"ChartControl",
		"ColumnChartGadget",
		"PieChartGadget",
		"LineChartGadget",
		"HistogramChartGadget",
		"AreaChartGadget",
		"ScatterChartGadget",
		"AberrationControl",
		"AberrationChartGadget",
		"LogisticRegressionControl",
		"LinearRegressionControl",
	]
	.into_iter()
	.find(|k| k.eq_ignore_ascii_case(t))
	.unwrap_or("")
}

/// A gadget's name as Epi Info 7 shows it.
fn gadget_name(g: Node) -> String {
	let t = g.attribute("gadgetType").unwrap_or(g.tag_name().name());
	let t = t.rsplit('.').next().unwrap_or(t);
	let t = t.trim_end_matches("Control").trim_end_matches("Gadget");
	let t = match t {
		"StandardText" => "Text box",
		"StandardImage" => "Picture",
		"CombinedFrequency" => "Combined frequency",
		"Rates" => "Rates",
		"LogisticRegression" => "Logistic regression",
		"LinearRegression" => "Linear regression",
		"Aberration" | "AberrationChart" => "Aberration detection",
		other => other,
	};
	let heading = text(g, "customHeading");
	if heading.is_empty() {
		t.to_string()
	} else {
		format!("{t} \"{heading}\"")
	}
}

fn combined_card(g: Node, groups: &std::collections::HashMap<String, Vec<String>>) -> Card {
	let mut c = Card::new(Kind::CombinedFrequency);
	c.filter = filter(g);
	for field in child(g, "groupFields")
		.into_iter()
		.flat_map(|fields| fields.children())
		.filter_map(|field| field.text().map(str::trim))
		.filter(|field| !field.is_empty())
	{
		c.surveillance
			.fields
			.extend(groups.get(field).cloned().unwrap_or_else(|| vec![field.into()]));
	}
	c.surveillance.high_to_low = text(g, "sort").eq_ignore_ascii_case("hightolow");
	c.surveillance.true_value = text(g, "trueValue");
	c
}

fn rate_aggregate(g: Node, side: &str) -> crate::surveillance::Aggregate {
	crate::surveillance::Aggregate {
		field: text(g, &format!("{side}Variable")),
		sum: text(g, &format!("{side}AggFxVariable")).eq_ignore_ascii_case("sum"),
		condition: child(g, &format!("{side}DataFilter")).map(filter).unwrap_or_default(),
	}
}

fn rate_card(g: Node) -> Card {
	let mut c = Card::new(Kind::Rates);
	c.filter = filter(g);
	c.surveillance.numerator = rate_aggregate(g, "numer");
	c.surveillance.denominator = rate_aggregate(g, "denom");
	c.surveillance.group = text(g, "groupVariable");
	c.surveillance.multiplier = text(g, "rateMultiplierString").parse().unwrap_or(100.0);
	c
}

/// A setting of a gadget ("" when absent or Epi Info 7's "(none)").
fn setting(g: Node, names: &[&str]) -> String {
	names.iter()
		.map(|name| text(g, name))
		.find(|value| !value.is_empty() && value != "(none)")
		.unwrap_or_default()
}

/// The exposures of a regression as typed: AGE (GROUP) VANILLA*SEX.
fn regression_terms(g: Node) -> String {
	let term = |c: Node| {
		let name = c.text().map(str::trim).filter(|name| !name.is_empty())?;
		match c.tag_name().name() {
			"covariate" => Some(name_ref(name)),
			"dummy" => Some(format!("({})", name_ref(name))),
			"interactionTerm" => {
				let parts = name.split('*').map(|part| name_ref(part.trim()));
				Some(parts.collect::<Vec<_>>().join("*"))
			}
			_ => None,
		}
	};
	child(g, "covariates")
		.into_iter()
		.flat_map(|terms| terms.children())
		.filter_map(term)
		.collect::<Vec<_>>()
		.join(" ")
}

/// Why a regression cannot become a card: the card has no such setting, and
/// without it the model would be another one.
fn regression_problem(g: Node) -> Option<String> {
	if !matches!(kind_of(g), "LogisticRegressionControl" | "LinearRegressionControl") {
		return None;
	}
	let weight = setting(g, &["weightVariable"]);
	let matched = setting(g, &["matchVariable"]);
	if !weight.is_empty() {
		Some(format!("it is weighted by {weight}; use the command in Analysis"))
	} else if !matched.is_empty() {
		Some(format!("it is matched on {matched}; use LOGISTIC in Analysis"))
	} else if text(g, "intercept").eq_ignore_ascii_case("false") {
		Some("it has no intercept; use NOINTERCEPT in Analysis".into())
	} else if text(g, "linkFunction").eq_ignore_ascii_case("log") {
		Some("it is a log-binomial model, which Sieben does not have".into())
	} else {
		None
	}
}

fn aberration_card(g: Node) -> Card {
	let mut c = Card::new(Kind::Aberration);
	c.filter = filter(g);
	c.surveillance.date_field = text(g, "mainVariable");
	c.surveillance.count_field = setting(g, &["weightVar", "weightVariable"]);
	// Epi Info 7's lag time is the days averaged, right before the day judged
	c.surveillance.lag = 0;
	c.surveillance.baseline = text(g, "lagtime").parse().unwrap_or(7);
	c
}

/// What a card does otherwise than its gadget did, so that nobody takes the
/// new numbers for the old ones.
fn differences(g: Node) -> Vec<String> {
	let kind = kind_of(g);
	let name = gadget_name(g);
	let mut found = Vec::new();
	let weight = setting(g, &["weightVariable", "weightVar"]);
	if !weight.is_empty() && !kind.starts_with("Aberration") {
		found.push(format!(
			"{name} was weighted by {weight}; the card counts records, so its numbers differ."
		));
	}
	let many = child(g, "strataVariables")
		.map(|s| setting(s, &["strataVariable"]))
		.unwrap_or_default();
	let strata =
		Some(setting(g, &["strataVariable"])).filter(|s| !s.is_empty()).unwrap_or(many);
	let splits = matches!(
		kind,
		"ChartControl"
			| "ColumnChartGadget" | "LineChartGadget"
			| "HistogramChartGadget"
			| "AreaChartGadget"
	);
	if !strata.is_empty() && !splits {
		found.push(format!(
			"{name} was split by {strata}; the card shows all records together."
		));
	}
	let second = setting(g, &["secondYVar"]);
	if !second.is_empty() {
		found.push(format!("{name}: the second axis ({second}) was not brought over."));
	}
	if kind.starts_with("Aberration") {
		let deviations = Some(text(g, "deviations")).filter(|d| !d.is_empty());
		let deviations = deviations.unwrap_or_else(|| "3".into());
		if deviations.parse() != Ok(2.0) {
			found.push(format!(
				"{name} marked days above {deviations} standard deviations; the card marks days above 2."
			));
		}
	}
	let limits = text(g, "pvalue");
	if kind.ends_with("RegressionControl") && !limits.is_empty() && limits != "95" {
		found.push(format!("{name} had {limits}% limits; the card gives 95%."));
	}
	found
}

/// The one chart gadget of older Epi Info 7 canvases, which names its type.
fn old_chart_card(g: Node) -> Card {
	let chart = match text(g, "chartType").as_str() {
		"Pie" => "Pie",
		"Bar" => "Bar",
		"Line" => "Line",
		"EpiCurve" => "Epi Curve",
		_ => "Column",
	};
	let var = [text(g, "singleVariable"), text(g, "dateVariable"), text(g, "xAxisVariable")]
		.into_iter()
		.find(|v| !v.is_empty())
		.unwrap_or_default();
	Card {
		a: var,
		b: text(g, "strataVariable"),
		chart: chart.into(),
		filter: filter(g),
		..Card::new(Kind::Chart)
	}
}

/// The Sieben cards for one gadget (none when it has no equivalent).
fn cards(g: Node, groups: &std::collections::HashMap<String, Vec<String>>) -> Vec<Card> {
	let main = text(g, "mainVariable");
	let card = |kind: Kind, a: &str, b: &str, chart: &str| {
		let mut c = Card::new(kind);
		c.a = a.to_string();
		c.b = b.to_string();
		if !chart.is_empty() {
			c.chart = chart.to_string();
		}
		c.filter = filter(g);
		c
	};
	match kind_of(g) {
		"CombinedFrequencyControl" => vec![combined_card(g, groups)],
		"RatesControl" => vec![rate_card(g)],
		"FrequencyControl" => {
			// newer canvases list several variables, one table each
			let many: Vec<String> = child(g, "mainVariables")
				.into_iter()
				.flat_map(|m| m.children())
				.filter_map(|v| v.text().map(str::trim))
				.filter(|v| !v.is_empty())
				.map(String::from)
				.collect();
			let vars = if many.is_empty() { vec![main] } else { many };
			vars.iter()
				.filter(|v| !v.is_empty())
				.map(|v| {
					card(
						Kind::Frequency,
						&names_text(std::slice::from_ref(v)),
						"",
						"",
					)
				})
				.collect()
		}
		"CrosstabControl" => {
			vec![card(Kind::Table, &main, &text(g, "crosstabVariable"), "")]
		}
		"TwoByTwoTableControl" => {
			vec![card(
				Kind::Table,
				&text(g, "exposureVariable"),
				&text(g, "outcomeVariable"),
				"",
			)]
		}
		"MeansControl" => vec![card(Kind::Means, &main, &text(g, "crosstabVariable"), "")],
		"LineListControl" => {
			let vars: Vec<String> = child(g, "listFields")
				.into_iter()
				.flat_map(|m| m.children())
				.filter_map(|v| v.text().map(str::trim))
				.filter(|v| !v.is_empty())
				.flat_map(|v| {
					let members = groups
						.iter()
						.find(|(k, _)| k.eq_ignore_ascii_case(v));
					members.map_or_else(
						|| vec![v.to_string()],
						|(_, m)| m.clone(),
					)
				})
				.collect();
			vec![card(Kind::List, &names_text(&vars), "", "")]
		}
		"ChartControl" => vec![old_chart_card(g)],
		"ColumnChartGadget" => {
			vec![card(Kind::Chart, &main, &text(g, "strataVariable"), "Column")]
		}
		"PieChartGadget" => vec![card(Kind::Chart, &main, "", "Pie")],
		"LineChartGadget" => {
			vec![card(Kind::Chart, &main, &text(g, "strataVariable"), "Line")]
		}
		"HistogramChartGadget" => {
			vec![card(Kind::Chart, &main, &text(g, "strataVariable"), "Epi Curve")]
		}
		"AreaChartGadget" => {
			vec![card(Kind::Chart, &main, &text(g, "strataVariable"), "Area")]
		}
		"ScatterChartGadget" => {
			vec![card(Kind::Chart, &main, &text(g, "outcomeVariable"), "Scatter")]
		}
		"AberrationControl" | "AberrationChartGadget" => vec![aberration_card(g)],
		"LogisticRegressionControl" => {
			vec![card(Kind::Logistic, &main, &regression_terms(g), "")]
		}
		"LinearRegressionControl" => {
			vec![card(Kind::Linear, &main, &regression_terms(g), "")]
		}
		_ => Vec::new(),
	}
	.into_iter()
	.filter(|c| !c.a.is_empty() || crate::surveillance::is_card(c.kind))
	.collect()
}

/// The `dataFilters` of a node as one condition in the Analysis language.
fn filter(n: Node) -> String {
	let Some(f) = child(n, "dataFilters") else { return String::new() };
	let mut out = String::new();
	for c in f.children().filter(|c| c.tag_name().name() == "filterCondition") {
		if text(c, "isEnabled").eq_ignore_ascii_case("false") {
			continue;
		}
		let cond = condition(&text(c, "condition"));
		if cond.is_empty() {
			continue;
		}
		if !out.is_empty() {
			let join = text(c, "joinType").to_uppercase();
			out.push_str(if join == "OR" { " OR " } else { " AND " });
		}
		out.push_str(&cond);
	}
	out
}

/// One saved condition, `([Sex] = 'Male')` or
/// `(DateOfAcc >= #2/21/2007# and DateOfAcc <= #2/28/2007 23:59:59#)`,
/// in the Analysis language: `(Sex = "Male")`, dates as quoted text.
fn condition(sql: &str) -> String {
	// the text is escaped twice in the file
	let s = sql.replace("&gt;", ">").replace("&lt;", "<").replace("&amp;", "&");
	let mut out = String::new();
	let mut chars = s.chars().peekable();
	while let Some(ch) = chars.next() {
		match ch {
			'[' | ']' => {}
			'\'' | '#' => {
				let text: String =
					chars.by_ref().take_while(|c| *c != ch).collect();
				out.push('"');
				// EI7 saves #2/21/2007# month first, whatever the settings
				let day = (ch == '#')
					.then(|| epi_data::DateTime::parse(&text))
					.flatten();
				match day {
					Some(t) if t.time() == (0, 0, 0) => {
						out.push_str(&t.date().to_string());
					}
					Some(t) => out.push_str(&t.to_string()),
					None => out.push_str(&text.replace('"', "'")),
				}
				out.push('"');
			}
			_ => out.push(ch),
		}
	}
	let out = out.replace(" is not null", " <> (.)").replace(" is null", " = (.)");
	let out = out.replace(" IS NOT NULL", " <> (.)").replace(" IS NULL", " = (.)");
	// SQL's % wildcard is * in the Analysis language
	if out.to_lowercase().contains(" like ") {
		out.replace('%', "*")
	} else {
		out
	}
}

/// A recode rule (Epi Info 7's "Recode" in Defined Variables).
fn recode(rule: Node) -> Option<Recode> {
	let t = rule.attribute("ruleType")?;
	if t.ends_with("Rule_ConditionalAssign") {
		return conditional(rule);
	}
	if t.ends_with("Rule_SimpleAssign") {
		return elapsed(rule);
	}
	if !t.ends_with("Rule_Recode") {
		return None;
	}
	let rows = child(rule, "recodeTable")?
		.children()
		.filter(|r| r.tag_name().name() == "recodeTableRow")
		.map(|r| {
			let cells: Vec<String> = r
				.children()
				.filter(|c| c.tag_name().name() == "recodeTableData")
				.map(|c| {
					let t = c.text().unwrap_or("").trim();
					t.replace("&lt;", "<")
						.replace("&gt;", ">")
						.replace("&amp;", "&")
				})
				.collect();
			match cells.as_slice() {
				[from, to, value] => (from.clone(), to.clone(), value.clone()),
				[from, value] => (from.clone(), String::new(), value.clone()),
				_ => Default::default(),
			}
		})
		.collect();
	let numeric = !text(rule, "destinationColumnType").ends_with("String");
	Some(Recode {
		how: How::Ranges,
		name: text(rule, "destinationColumnName"),
		source: text(rule, "sourceColumnName"),
		rows,
		otherwise: text(rule, "elseValue"),
		numeric,
		..Default::default()
	})
}

/// "Assign X the value V when …, otherwise W": one condition row.
fn conditional(rule: Node) -> Option<Recode> {
	let yes_no = text(rule, "destinationColumnType").ends_with("Boolean");
	let value = |v: String| match (yes_no, v.to_lowercase().as_str()) {
		(true, "true") => "(+)".to_string(),
		(true, "false") => "(-)".to_string(),
		_ => v,
	};
	let cond = filter(rule);
	if cond.is_empty() {
		return None;
	}
	let use_else = text(rule, "useElse").eq_ignore_ascii_case("true");
	Some(Recode {
		how: How::Conditional,
		name: text(rule, "destinationColumnName"),
		rows: vec![(cond, String::new(), value(text(rule, "assignValue")))],
		otherwise: if use_else { value(text(rule, "elseValue")) } else { String::new() },
		numeric: yes_no || !text(rule, "destinationColumnType").ends_with("String"),
		..Default::default()
	})
}

/// "Assign X the difference in years (months, days, hours, minutes)
/// between A and B"; other simple assigns are not brought over.
fn elapsed(rule: Node) -> Option<Recode> {
	let unit = match text(rule, "assignmentType").as_str() {
		"3" => "YEARS",
		"4" => "MONTHS",
		"5" => "DAYS",
		"6" => "HOURS",
		"7" => "MINUTES",
		_ => return None,
	};
	let args: Vec<String> = child(rule, "parameterList")?
		.children()
		.filter(|p| p.tag_name().name() == "parameter")
		.map(|p| {
			let v = p.text().unwrap_or("").trim();
			match (p.attribute("type"), p.attribute("unit")) {
				(Some("literal"), Some("ticks")) => {
					Some(format!("\"{}\"", ticks_date(v)?))
				}
				(Some("literal"), _) => Some(format!("\"{v}\"")),
				_ => Some(v.to_string()),
			}
		})
		.collect::<Option<_>>()?;
	let [a, b] = args.as_slice() else { return None };
	Some(Recode {
		how: How::Expression,
		name: text(rule, "destinationColumnName"),
		expr: format!("{unit}({a}, {b})"),
		numeric: true,
		..Default::default()
	})
}

/// .NET ticks (100 ns since 1 Jan 0001) as YYYY-MM-DD.
fn ticks_date(t: &str) -> Option<String> {
	let days = t.parse::<i64>().ok()? / 864_000_000_000 - 719_162;
	let (y, m, d) = epi_data::date::Date { days: days.try_into().ok()? }.ymd();
	Some(format!("{y:04}-{m:02}-{d:02}"))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn sample(folder: &str, name: &str, companions: &[&str]) -> (tempfile::TempDir, Read) {
		let dir = tempfile::tempdir().unwrap();
		let source = Path::new(env!("CARGO_MANIFEST_DIR"))
			.join("../../../cdc-epi-info-7/Epi.Core/Projects")
			.join(folder);
		for file in std::iter::once(name).chain(companions.iter().copied()) {
			std::fs::copy(source.join(file), dir.path().join(file)).unwrap();
		}
		let file = dir.path().join(name);
		let xml = std::fs::read_to_string(&file).unwrap();
		(dir, read(&xml, &file).unwrap())
	}

	const CANVAS: &str = r#"<DashboardCanvas>
  <dashboardHelper>
    <projectPath>C:\Somewhere\Outbreak.prj</projectPath>
    <viewName>Survey</viewName>
    <useAdvancedDataFilterCondition>False</useAdvancedDataFilterCondition>
    <dataFilters recordProcessScope="undeleted">
      <filterCondition>
        <condition>([Sex] = 'Male')</condition>
        <isEnabled>true</isEnabled><joinType></joinType>
      </filterCondition>
      <filterCondition>
        <condition>(Onset &amp;gt;= #2/21/2007# and Onset &amp;lt;= #2/28/2007 23:59:59#)</condition>
        <isEnabled>true</isEnabled><joinType>or</joinType>
      </filterCondition>
    </dataFilters>
    <dashboardRules>
      <rule ruleType="EpiDashboard.Rules.Rule_Recode">
        <friendlyRule>Recode Age to AgeGroup</friendlyRule>
        <sourceColumnName>Age</sourceColumnName>
        <destinationColumnName>AgeGroup</destinationColumnName>
        <destinationColumnType>System.String</destinationColumnType>
        <elseValue></elseValue>
        <recodeTable>
          <recodeTableRow><recodeTableData>LOVALUE</recodeTableData><recodeTableData>10</recodeTableData><recodeTableData>0 to &amp;lt;10</recodeTableData></recodeTableRow>
        </recodeTable>
      </rule>
      <rule ruleType="EpiDashboard.Rules.Rule_Format"><friendlyRule>Format Onset</friendlyRule></rule>
    </dashboardRules>
  </dashboardHelper>
  <Gadgets>
    <meansGadget top="500" left="76" gadgetType="EpiDashboard.MeansControl"><mainVariable>Temp</mainVariable><crosstabVariable>Sex</crosstabVariable></meansGadget>
    <standardTextReportGadget top="22" left="379" gadgetType="EpiDashboard.Gadgets.Reporting.StandardTextControl"><text>Title</text></standardTextReportGadget>
    <frequencyGadget top="101" left="634" gadgetType="EpiDashboard.FrequencyControl"><mainVariable>ILL</mainVariable>
      <dataFilters recordProcessScope="undeleted"><filterCondition><condition>([Age2] &amp;gt; 50)</condition><isEnabled>true</isEnabled></filterCondition></dataFilters>
    </frequencyGadget>
    <frequencyGadget top="900" left="76" gadgetType="EpiDashboard.CrosstabControl"><mainVariable>Food</mainVariable><crosstabVariable>ILL</crosstabVariable></frequencyGadget>
    <histogramChartGadget top="101" left="76" gadgetType="EpiDashboard.Gadgets.Charting.HistogramChartGadget"><mainVariable>Onset</mainVariable><strataVariable></strataVariable></histogramChartGadget>
    <lineListGadget top="1200" left="76" gadgetType="EpiDashboard.LineListControl"><listFields><listField>Age</listField><listField>Sex</listField></listFields></lineListGadget>
  </Gadgets>
</DashboardCanvas>"#;

	#[test]
	fn oswego_gadgets_keep_their_columns_and_sizes() {
		let projects = std::env::var_os("EPI_SAMPLES").map_or_else(
			|| {
				Path::new(env!("CARGO_MANIFEST_DIR"))
					.join("../../../cdc-epi-info-7/Epi.Core/Projects")
			},
			std::path::PathBuf::from,
		);
		let path = projects.join("Sample/Oswego.cvs7");
		let xml = std::fs::read_to_string(&path).unwrap();
		let r = read(&xml, &path).unwrap();
		let places: Vec<_> = r.dash.cards.iter().map(|c| c.place.unwrap()).collect();
		assert_eq!(places[0], Place { col: 1, row: 0, w: 5, h: 8 });
		assert_eq!(places[1], Place { col: 6, row: 0, w: 6, h: 10 });
		assert!(places.windows(2).all(|p| (p[0].row, p[0].col) <= (p[1].row, p[1].col)));
	}

	#[test]
	fn reads_cards_in_order_filters_and_recodes() {
		let r = read(CANVAS, Path::new("/nowhere/x.cvs7")).unwrap();
		let d = &r.dash;
		assert_eq!(d.source, r"C:\Somewhere\Outbreak.prj");
		assert_eq!(d.form, "Survey");
		assert_eq!(
			d.filter,
			r#"(Sex = "Male") OR (Onset >= "2007-02-21" and Onset <= "2007-02-28 23:59:59")"#
		);
		let got: Vec<(Kind, &str, &str, &str)> =
			d.cards.iter()
				.map(|c| (c.kind, c.a.as_str(), c.b.as_str(), c.chart.as_str()))
				.collect();
		assert_eq!(
			got,
			[
				(Kind::Chart, "Onset", "", "Epi Curve"),
				(Kind::Frequency, "ILL", "", ""),
				(Kind::Means, "Temp", "Sex", ""),
				(Kind::Table, "Food", "ILL", ""),
				(Kind::List, "Age Sex", "", ""),
			]
		);
		assert_eq!(d.cards[1].filter, "(Age2 > 50)");
		assert_eq!(d.recodes.len(), 1);
		assert_eq!(
			d.recodes[0].rows[0],
			("LOVALUE".into(), "10".into(), "0 to <10".into())
		);
		assert!(!d.recodes[0].numeric);
		assert_eq!(r.left_out.len(), 2, "{:?}", r.left_out);
		assert!(r.left_out[0].contains("Format Onset"));
		assert!(r.left_out[1].starts_with("Text box at 379, 22"), "{}", r.left_out[1]);
	}

	#[test]
	fn the_project_beside_the_file_is_used() {
		let dir = tempfile::tempdir().unwrap();
		std::fs::write(dir.path().join("Outbreak.prj"), "").unwrap();
		let r = read(CANVAS, &dir.path().join("x.cvs7")).unwrap();
		assert_eq!(r.dash.source, dir.path().join("Outbreak.prj").display().to_string());
	}

	#[test]
	fn assigns_become_defined_variables() {
		assert_eq!(ticks_date("634717728000000000").unwrap(), "2012-05-05");
		let xml = r#"<DashboardCanvas><dashboardHelper><dashboardRules>
<rule ruleType="EpiDashboard.Rules.Rule_SimpleAssign"><assignmentType>3</assignmentType><destinationColumnName>Age2</destinationColumnName><parameterList><parameter type="fieldName">DOB</parameter><parameter type="literal" unit="ticks">634717728000000000</parameter></parameterList></rule>
<rule ruleType="EpiDashboard.Rules.Rule_ConditionalAssign"><destinationColumnName>Old</destinationColumnName><destinationColumnType>System.Boolean</destinationColumnType><assignValue>True</assignValue><useElse>True</useElse><elseValue>False</elseValue>
<dataFilters><filterCondition><condition>([Age2] &amp;gt; 50)</condition><isEnabled>true</isEnabled></filterCondition></dataFilters></rule>
</dashboardRules></dashboardHelper></DashboardCanvas>"#;
		let r = read(xml, Path::new("x.cvs7")).unwrap();
		assert!(r.left_out.is_empty(), "{:?}", r.left_out);
		assert_eq!(r.dash.recodes[0].expr, r#"YEARS(DOB, "2012-05-05")"#);
		let old = &r.dash.recodes[1];
		assert_eq!(old.rows[0], ("(Age2 > 50)".into(), String::new(), "(+)".into()));
		assert_eq!(old.otherwise, "(-)");
	}

	#[test]
	fn combined_frequency_comes_from_the_salmonellosis_canvas() {
		let (dir, r) = sample(
			"Salmonellosis",
			"TrainingCanvas.cvs7",
			&["Salmonellosis.prj", "Salmonellosis.mdb"],
		);
		let card = r.dash.cards.iter().find(|c| c.kind == Kind::CombinedFrequency).unwrap();
		assert_eq!(
			card.surveillance.fields,
			[
				"Asymptomatic",
				"Fever",
				"Vomiting",
				"Diarrhea",
				"OtherSymptom",
				"Nausea",
				"AbdominalPain"
			]
		);
		assert!(card.surveillance.high_to_low);
		let mut dashboard = r.dash.clone();
		dashboard.cards.retain(|c| c.kind == Kind::CombinedFrequency);
		let reopened = Dashboard::from_program(&dashboard.to_program()).unwrap();
		assert_eq!(reopened, dashboard);
		let results = reopened.run(dir.path()).unwrap();
		let out = &results.cards[0];
		assert!(out.error.is_none(), "{:?}", out.error);
		let vomiting = out.text.lines().find(|line| line.starts_with("Vomiting")).unwrap();
		assert!(vomiting.contains("102") && vomiting.contains("33.0%"), "{vomiting}");
		assert!(!r.left_out.iter().any(|line| line.starts_with("Combined frequency")));
	}

	#[test]
	fn rates_come_from_the_sample_canvas_and_run() {
		let name = "MosquitoesPresentTrue_per_HouseInRegion.cvs7";
		let (dir, r) =
			sample("Sample", name, &["MosquitoesPresentTrue_per_HouseInRegion.xlsx"]);
		let card = r.dash.cards.iter().find(|c| c.kind == Kind::Rates).unwrap();
		assert_eq!(card.surveillance.numerator.field, "HouseID");
		assert_eq!(card.surveillance.denominator.field, "HouseID");
		assert_eq!(card.surveillance.numerator.condition, "(MosquitoesPresent = 1)");
		assert!(card.surveillance.denominator.condition.is_empty());
		assert!(!card.surveillance.numerator.sum && !card.surveillance.denominator.sum);
		assert_eq!(
			(card.surveillance.group.as_str(), card.surveillance.multiplier),
			("Region", 100.0)
		);
		assert_eq!(r.dash.form, "Sheet1");
		assert_eq!(
			r.dash.source,
			dir.path().join(name).with_extension("xlsx").display().to_string()
		);
		let mut dashboard = r.dash.clone();
		dashboard.cards.retain(|c| c.kind == Kind::Rates);
		let reopened = Dashboard::from_program(&dashboard.to_program()).unwrap();
		assert_eq!(reopened, dashboard);
		let results = reopened.run(dir.path()).unwrap();
		assert!(results.cards[0].error.is_none(), "{:?}", results.cards[0].error);
		assert!(results.cards[0].text.lines().count() > 1);
	}

	fn gadgets(xml: &str) -> Read {
		let xml = format!("<DashboardCanvas><Gadgets>{xml}</Gadgets></DashboardCanvas>");
		read(&xml, Path::new("x.cvs7")).unwrap()
	}

	#[test]
	fn regressions_keep_their_terms() {
		// a logistic gadget is saved under the linear one's name
		let r = gadgets(
			r#"<linearRegressionGadget top="0" left="0" gadgetType="EpiDashboard.LogisticRegressionControl"><mainVariable>ILL</mainVariable><weightVariable></weightVariable><matchVariable></matchVariable><linkFunction>Logit</linkFunction><pvalue>95</pvalue><intercept>True</intercept><covariates><covariate>AGE</covariate><covariate>First Meal</covariate><dummy>SEX</dummy><interactionTerm>AGE*First Meal</interactionTerm></covariates></linearRegressionGadget>
<linearRegressionGadget top="900" left="0" gadgetType="EpiDashboard.LinearRegressionControl"><mainVariable>Temp</mainVariable><pvalue>90</pvalue><intercept>True</intercept><covariates><covariate>AGE</covariate></covariates></linearRegressionGadget>"#,
		);
		let commands: Vec<_> = r.dash.cards.iter().map(Card::command).collect();
		assert_eq!(
			commands,
			[
				"LOGISTIC ILL = AGE [First Meal] (SEX) AGE*[First Meal]",
				"REGRESS Temp = AGE"
			]
		);
		assert_eq!(r.left_out, ["Linear regression had 90% limits; the card gives 95%."]);
		let dash = Dashboard { source: "x.csv".into(), ..r.dash };
		assert_eq!(Dashboard::from_program(&dash.to_program()).unwrap(), dash);
	}

	#[test]
	fn a_regression_the_card_cannot_fit_is_left_out_with_the_reason() {
		for (setting, reason) in [
			("<weightVariable>W</weightVariable>", "weighted by W"),
			("<matchVariable>PairID</matchVariable>", "matched on PairID"),
			("<intercept>False</intercept>", "no intercept"),
			("<linkFunction>Log</linkFunction>", "log-binomial"),
		] {
			let r = gadgets(&format!(
				r#"<g gadgetType="EpiDashboard.LogisticRegressionControl"><mainVariable>ILL</mainVariable>{setting}<covariates><covariate>AGE</covariate></covariates></g>"#
			));
			assert!(r.dash.cards.is_empty(), "{setting}");
			assert_eq!(r.left_out.len(), 1);
			assert!(r.left_out[0].contains(reason), "{}", r.left_out[0]);
		}
	}

	#[test]
	fn area_scatter_and_aberration_become_cards() {
		let r = gadgets(
			r#"<a top="0" left="0" gadgetType="EpiDashboard.Gadgets.Charting.AreaChartGadget"><mainVariable>Onset</mainVariable><strataVariable>Sex</strataVariable></a>
<b top="900" left="0" gadgetType="EpiDashboard.Gadgets.Charting.ScatterChartGadget"><mainVariable>Height</mainVariable><outcomeVariable>Weight</outcomeVariable></b>
<c top="1800" left="0" gadgetType="EpiDashboard.AberrationControl"><mainVariable>Onset</mainVariable><weightVar>Cases</weightVar><lagtime>14</lagtime><deviations>3</deviations></c>"#,
		);
		let cards = &r.dash.cards;
		let charts: Vec<_> = cards[..2]
			.iter()
			.map(|c| (c.chart.as_str(), c.a.as_str(), c.b.as_str()))
			.collect();
		assert_eq!(charts, [("Area", "Onset", "Sex"), ("Scatter", "Height", "Weight")]);
		let s = &cards[2].surveillance;
		assert_eq!((s.date_field.as_str(), s.count_field.as_str()), ("Onset", "Cases"));
		assert_eq!((s.lag, s.baseline), (0, 14));
		assert_eq!(r.left_out.len(), 1, "{:?}", r.left_out);
		assert!(r.left_out[0].contains("above 3 standard deviations"));
	}

	#[test]
	fn lost_weights_and_strata_are_said() {
		let r = gadgets(
			r#"<f gadgetType="EpiDashboard.FrequencyControl"><mainVariable>ILL</mainVariable><weightVariable>Cases</weightVariable><strataVariables><strataVariable>Sex</strataVariable></strataVariables></f>"#,
		);
		assert_eq!(r.dash.cards.len(), 1);
		assert_eq!(r.left_out.len(), 2, "{:?}", r.left_out);
		assert!(r.left_out[0].contains("weighted by Cases"));
		assert!(r.left_out[1].contains("split by Sex"));
	}

	#[test]
	fn other_xml_is_refused() {
		assert!(read("<Other/>", Path::new("x.cvs7")).is_err());
	}
}
