//! Read an Epi Info 7 dashboard (.cvs7) as a Sieben dashboard.
//!
//! A .cvs7 is XML: `dashboardHelper` (project, form, filters, recodes)
//! and `Gadgets`, each with its place on the canvas (`top`, `left`).
//! Gadgets with a Sieben card become that card, in reading order (top to
//! bottom, then left to right). The rest are listed by name and place, so
//! whoever owns the report can see what still needs rebuilding.

use crate::model::{Card, Dashboard, How, Kind, Recode};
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
	let at = |g: &Node, a: &str| {
		g.attribute(a).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0)
	};
	gadgets.sort_by(|x, y| {
		(at(x, "top"), at(x, "left"))
			.partial_cmp(&(at(y, "top"), at(y, "left")))
			.unwrap_or(std::cmp::Ordering::Equal)
	});
	for g in gadgets {
		let cards = cards(g);
		if cards.is_empty() {
			left_out.push(format!(
				"{} at {:.0}, {:.0} (left, top) has no Sieben card yet.",
				gadget_name(g),
				at(&g, "left"),
				at(&g, "top")
			));
		}
		dash.cards.extend(cards);
	}
	Ok(Read { dash, left_out })
}

/// The project, form, filters and recodes in an Epi Info 7 helper block.
pub fn helper(h: Node, file: &Path, left_out: &mut Vec<String>) -> Dashboard {
	let mut dash = Dashboard {
		source: source(&text(h, "projectPath"), file),
		form: text(h, "viewName"),
		filter: filter(h),
		..Default::default()
	};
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
		"CrosstabControl",
		"TwoByTwoTableControl",
		"MeansControl",
		"LineListControl",
		"ChartControl",
		"ColumnChartGadget",
		"PieChartGadget",
		"LineChartGadget",
		"HistogramChartGadget",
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
		other => other,
	};
	let heading = text(g, "customHeading");
	if heading.is_empty() {
		t.to_string()
	} else {
		format!("{t} \"{heading}\"")
	}
}

/// The Sieben cards for one gadget (none when it has no equivalent).
fn cards(g: Node) -> Vec<Card> {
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
				.map(|v| card(Kind::Frequency, v, "", ""))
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
			let vars: Vec<&str> = child(g, "listFields")
				.into_iter()
				.flat_map(|m| m.children())
				.filter_map(|v| v.text().map(str::trim))
				.filter(|v| !v.is_empty())
				.collect();
			vec![card(Kind::List, &vars.join(" "), "", "")]
		}
		"ChartControl" => {
			let chart = match text(g, "chartType").as_str() {
				"Pie" => "Pie",
				"Bar" => "Bar",
				"Line" => "Line",
				"EpiCurve" => "Epi Curve",
				_ => "Column",
			};
			let var = [
				text(g, "singleVariable"),
				text(g, "dateVariable"),
				text(g, "xAxisVariable"),
			]
			.into_iter()
			.find(|v| !v.is_empty())
			.unwrap_or_default();
			vec![card(Kind::Chart, &var, &text(g, "strataVariable"), chart)]
		}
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
		_ => Vec::new(),
	}
	.into_iter()
	.filter(|c| !c.a.is_empty())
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
				out.push_str(&text.replace('"', "'"));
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
		expr: String::new(),
		numeric,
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
	// days since 1970-01-01 to a civil date (Howard Hinnant's method)
	let z = days + 719_468;
	let era = z.div_euclid(146_097);
	let doe = z - era * 146_097;
	let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
	let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
	let mp = (5 * doy + 2) / 153;
	let d = doy - (153 * mp + 2) / 5 + 1;
	let m = if mp < 10 { mp + 3 } else { mp - 9 };
	let y = yoe + era * 400 + i64::from(m <= 2);
	Some(format!("{y:04}-{m:02}-{d:02}"))
}

#[cfg(test)]
mod tests {
	use super::*;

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
	fn reads_cards_in_order_filters_and_recodes() {
		let r = read(CANVAS, Path::new("/nowhere/x.cvs7")).unwrap();
		let d = &r.dash;
		assert_eq!(d.source, r"C:\Somewhere\Outbreak.prj");
		assert_eq!(d.form, "Survey");
		assert_eq!(
			d.filter,
			r#"(Sex = "Male") OR (Onset >= "2/21/2007" and Onset <= "2/28/2007 23:59:59")"#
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
	fn other_xml_is_refused() {
		assert!(read("<Other/>", Path::new("x.cvs7")).is_err());
	}
}
