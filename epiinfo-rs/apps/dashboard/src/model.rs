//! A dashboard: one data source, recoded variables, an optional filter,
//! and cards. Each card is one Analysis command (with its own filter if
//! it has one), so a dashboard is saved as an Analysis program (READ, the
//! recodes, SELECT, then the cards) that the Analysis window can also run,
//! and every number matches Analysis.

use epi_analysis::program::{parse, Session, Stmt};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Frequency,
    Table,
    Means,
    Chart,
    List,
    Map,
    /// LOGISTIC outcome = exposures (Epi Info's Logistic Regression gadget).
    Logistic,
    /// REGRESS outcome = exposures (Linear Regression gadget).
    Linear,
}

impl Kind {
    pub const ALL: [Kind; 8] = [
        Kind::Frequency,
        Kind::Table,
        Kind::Means,
        Kind::Chart,
        Kind::Map,
        Kind::List,
        Kind::Logistic,
        Kind::Linear,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Frequency => "Frequency",
            Kind::Table => "Table (2×2 / M×N)",
            Kind::Means => "Means",
            Kind::Chart => "Chart",
            Kind::List => "Line list",
            Kind::Map => "Map",
            Kind::Logistic => "Logistic regression",
            Kind::Linear => "Linear regression",
        }
    }
}

/// Map card types.
pub const MAPS: [&str; 2] = ["Shaded areas", "Points"];
/// How shaded areas sum up the records.
pub const AGGS: [&str; 5] = ["COUNT", "SUM", "AVG", "MIN", "MAX"];

/// Chart types offered (GRAPHTYPE values).
pub const CHARTS: [&str; 9] =
    ["Epi Curve", "Column", "Bar", "Pie", "Line", "Area", "Scatter", "Box Plot", "Growth chart"];

/// One card.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub growth: epi_analysis::program::parser::GrowthSettings,
    pub kind: Kind,
    /// The variable (Frequency, Means, Chart), exposure (Table), or the
    /// variables, space-separated (List).
    pub a: String,
    /// Outcome (Table), group (Means), split by (Chart); may be empty.
    pub b: String,
    /// Chart type.
    pub chart: String,
    /// Epi curve interval, e.g. "1 day".
    pub interval: String,
    /// Map: the boundary file; the areas' key attribute (shaded) or the
    /// group variable (points); COUNT/SUM/AVG/MIN/MAX.
    pub file: String,
    pub c: String,
    pub agg: String,
    /// Map: OpenStreetMap under it.
    pub background: bool,
    /// This card only: a condition added to the dashboard's filter.
    pub filter: String,
    /// Map: nearby points as one circle with their number.
    pub cluster: bool,
    /// Shaded map: the records as points on top (latitude, longitude).
    pub lat: String,
    pub lon: String,
    pub point_group: String,
}

impl Card {
    pub fn new(kind: Kind) -> Card {
        let chart = match kind {
            Kind::Chart => "Column",
            Kind::Map => "Shaded areas",
            _ => "",
        };
        Card {
            growth: Default::default(),
            kind,
            a: String::new(),
            b: String::new(),
            chart: chart.into(),
            interval: String::new(),
            file: String::new(),
            c: String::new(),
            agg: if kind == Kind::Map { "COUNT".into() } else { String::new() },
            background: false,
            filter: String::new(),
            cluster: false,
            lat: String::new(),
            lon: String::new(),
            point_group: String::new(),
        }
    }

    /// The card's heading.
    pub fn title(&self) -> String {
        let (a, b) = (self.a.trim(), self.b.trim());
        match self.kind {
            Kind::Frequency => format!("Frequency of {a}"),
            Kind::Table => format!("{a} by {b}"),
            Kind::Means if b.is_empty() => format!("Mean {a}"),
            Kind::Means => format!("Mean {a} by {b}"),
            Kind::Chart if self.chart == "Growth chart" => {
                format!("Growth chart · {}", self.growth.child)
            }
            Kind::Chart if self.chart == "Scatter" => format!("{b} by {a}"),
            Kind::Chart if b.is_empty() => format!("{} of {a}", self.chart),
            Kind::Chart => format!("{} of {a} by {b}", self.chart),
            Kind::List => "Line list".into(),
            Kind::Map if self.chart == "Points" && c_empty(&self.c) => "Map of records".into(),
            Kind::Map if self.chart == "Points" => format!("Map of records by {}", self.c.trim()),
            Kind::Map if self.agg == "COUNT" => format!("Records by {b}"),
            Kind::Map => format!("{} of {a} by {b}", self.agg),
            Kind::Logistic => format!(
                "Logistic regression of {a} on {}",
                b.split_whitespace().collect::<Vec<_>>().join(", ")
            ),
            Kind::Linear => format!(
                "Linear regression of {a} on {}",
                b.split_whitespace().collect::<Vec<_>>().join(", ")
            ),
        }
    }

    /// What is missing before the card can run.
    pub fn problem(&self) -> Option<&'static str> {
        if self.kind == Kind::Chart && self.chart == "Growth chart" {
            if self.a.is_empty() || self.b.is_empty() {
                return Some("choose age and measurement fields");
            }
            if epi_analysis::graph::size_axis(&self.growth.indicator).is_some() && self.c.is_empty()
            {
                return Some("choose a length or height field");
            }
            if self.growth.id_field.is_empty() || self.growth.child.is_empty() {
                return Some("choose the child ID field and child");
            }
            if self.growth.sex.is_empty() {
                return Some("choose the sex of the reference");
            }
        }
        if self.kind == Kind::Map {
            let points = self.chart == "Points";
            return match (
                self.a.trim().is_empty(),
                self.b.trim().is_empty(),
                self.file.trim().is_empty(),
                self.c.trim().is_empty(),
            ) {
                (true, _, _, _) if points => Some("choose the latitude"),
                (_, true, _, _) if points => Some("choose the longitude"),
                _ if points => None,
                (true, _, _, _) => Some("choose the variable to count or sum"),
                (_, true, _, _) => Some("choose the variable naming each area"),
                (_, _, true, _) => Some("choose the map file (.kml, .geojson, .shp)"),
                (_, _, _, true) => Some("choose the map's matching attribute"),
                _ => None,
            };
        }
        match (self.kind, self.a.trim().is_empty(), self.b.trim().is_empty()) {
            (Kind::Logistic | Kind::Linear, true, _) => Some("choose the outcome"),
            (Kind::Logistic | Kind::Linear, _, true) => Some("add at least one exposure"),
            (_, true, _) => Some("choose a variable"),
            (Kind::Table, _, true) => Some("choose the outcome"),
            (Kind::Chart, _, true) if self.chart == "Scatter" => {
                Some("choose the second number (up the side)")
            }
            _ => None,
        }
    }

    /// The Analysis command.
    pub fn command(&self) -> String {
        let (a, b) = (self.a.trim(), self.b.trim());
        match self.kind {
            Kind::Frequency => format!("FREQ {a}"),
            Kind::Table => format!("TABLES {a} {b}"),
            Kind::Means if b.is_empty() => format!("MEANS {a}"),
            Kind::Means => format!("MEANS {a} {b}"),
            Kind::List => format!("LIST {a}"),
            Kind::Logistic => format!("LOGISTIC {a} = {b}"),
            Kind::Linear => format!("REGRESS {a} = {b}"),
            Kind::Map => {
                let (file, c) = (self.file.trim(), self.c.trim());
                if self.chart == "Points" {
                    let mut m = format!("MAP POINTS {a} {b}");
                    if !c.is_empty() {
                        m.push_str(&format!(" * {c}"));
                    }
                    if !file.is_empty() {
                        m.push_str(&format!(" :: {{{file}}}"));
                    }
                    if self.background {
                        m.push_str(" BACKGROUND=STREETS");
                    }
                    if self.cluster {
                        m.push_str(" CLUSTER");
                    }
                    m
                } else {
                    let c = if c.chars().all(|ch| ch.is_alphanumeric() || ch == '_') {
                        c.to_string()
                    } else {
                        format!("\"{c}\"")
                    };
                    let layer = match (self.lat.trim(), self.lon.trim()) {
                        (la, lo) if !la.is_empty() && !lo.is_empty() => {
                            let mut layer = format!(" POINTS {la} {lo}");
                            if !self.point_group.trim().is_empty() {
                                layer.push_str(&format!(" * {}", self.point_group.trim()));
                            }
                            layer
                        }
                        _ => String::new(),
                    };
                    format!(
                        "MAP {}({a}) {b} :: {{{file}}} : {c}{layer}{}",
                        self.agg,
                        if self.background { " BACKGROUND=STREETS" } else { "" }
                    )
                }
            }
            Kind::Chart => {
                if self.chart == "Growth chart" {
                    let size = if epi_analysis::graph::size_axis(&self.growth.indicator).is_some() {
                        self.c.as_str()
                    } else {
                        ""
                    };
                    let mut command = format!("GRAPH {a} {b} {size} GRAPHTYPE=\"Growth chart\"");
                    let g = &self.growth;
                    for (key, value) in [
                        ("IDFIELD", &g.id_field),
                        ("CHILD", &g.child),
                        ("REFERENCE", &g.reference),
                        ("INDICATOR", &g.indicator),
                        ("SEX", &g.sex),
                    ] {
                        command.push_str(&format!(" {key}=\"{}\"", value.replace('"', "\"\"")));
                    }
                    return command;
                }
                // a scatter's two numbers are both main variables
                let mut c = if self.chart == "Scatter" {
                    format!("GRAPH {a} {b}")
                } else if b.is_empty() {
                    format!("GRAPH {a}")
                } else {
                    format!("GRAPH {a} * {b}")
                };
                c.push_str(&format!(" GRAPHTYPE=\"{}\"", self.chart));
                if self.chart == "Epi Curve" && !self.interval.trim().is_empty() {
                    c.push_str(&format!(" INTERVAL=\"{}\"", self.interval.trim()));
                }
                c
            }
        }
    }

    /// A card from a command of a saved dashboard (None: not a card).
    fn from_stmt(s: &Stmt) -> Option<Card> {
        Some(match s {
            Stmt::Freq { vars, .. } => Card { a: vars.join(" "), ..Card::new(Kind::Frequency) },
            Stmt::Tables { exposure, outcome, .. } => {
                Card { a: exposure.clone(), b: outcome.clone(), ..Card::new(Kind::Table) }
            }
            Stmt::Means { var, by, .. } => {
                Card { a: var.clone(), b: by.clone().unwrap_or_default(), ..Card::new(Kind::Means) }
            }
            Stmt::List { vars, .. } => Card { a: vars.join(" "), ..Card::new(Kind::List) },
            Stmt::MapAreas { agg, var, key, shapes, feature_key, background, points, .. } => {
                let (lat, lon, point_group) = points
                    .as_ref()
                    .map(|(a, b, g)| (a.clone(), b.clone(), g.clone().unwrap_or_default()))
                    .unwrap_or_default();
                Card {
                    a: var.clone(),
                    b: key.clone(),
                    file: shapes.clone(),
                    c: feature_key.clone(),
                    agg: agg.clone(),
                    background: *background,
                    lat,
                    lon,
                    point_group,
                    ..Card::new(Kind::Map)
                }
            }
            Stmt::MapPoints { lat, lon, group, shapes, background, cluster, .. } => Card {
                a: lat.clone(),
                b: lon.clone(),
                c: group.clone().unwrap_or_default(),
                file: shapes.clone().unwrap_or_default(),
                chart: "Points".into(),
                background: *background,
                cluster: *cluster,
                ..Card::new(Kind::Map)
            },
            Stmt::Graph(g) => Card {
                c: g.more.get(1).cloned().unwrap_or_default(),
                growth: g.growth.clone(),
                a: g.var.clone(),
                b: g.more.first().cloned().or_else(|| g.by.clone()).unwrap_or_default(),
                chart: g.kind.clone(),
                interval: g.interval.clone().unwrap_or_default(),
                ..Card::new(Kind::Chart)
            },
            Stmt::Logistic { outcome, terms, match_var: None, weight: None, .. } => {
                Card { a: outcome.clone(), b: terms_text(terms), ..Card::new(Kind::Logistic) }
            }
            Stmt::Regress { outcome, terms, weight: None, .. } => {
                Card { a: outcome.clone(), b: terms_text(terms), ..Card::new(Kind::Linear) }
            }
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Dashboard {
    /// The data file, as typed.
    pub source: String,
    /// Form, table or sheet.
    pub form: String,
    /// New variables made from others (Epi Info's Defined Variables).
    pub recodes: Vec<Recode>,
    /// A SELECT condition, e.g. AGE > 15 AND ILL = (+).
    pub filter: String,
    pub cards: Vec<Card>,
}

/// Regression terms as typed: AGE (GROUP) VANILLA*SEX.
fn terms_text(terms: &[epi_analysis::TermSpec]) -> String {
    terms
        .iter()
        .map(|t| {
            t.vars
                .iter()
                .map(|(v, cat)| if *cat { format!("({v})") } else { v.clone() })
                .collect::<Vec<_>>()
                .join("*")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A new variable, as Epi Info's Defined Variables gadget makes them
/// (user guide ch. 8, "Creating a New Variable"):
///
/// - [`How::Ranges`], "With Recoded Value": each row gives a value for a
///   range of `source` (From up to, not including, To; LOVALUE and HIVALUE
///   for no limit) or for one value (To empty); records matching no row get
///   `otherwise` (when the source has a value).
/// - [`How::Expression`], "Simple Assignment" and "Assigned Expression":
///   `expr`, e.g. `AGE` or `YEARS(DOB, VISITDATE)`.
/// - [`How::Conditional`], "Conditional Assignment": each row is (a
///   condition, unused, a value); the first that holds wins; `otherwise`
///   for the rest.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Recode {
    pub how: How,
    pub name: String,
    pub source: String,
    /// (from, to, value), or (condition, "", value).
    pub rows: Vec<(String, String, String)>,
    pub otherwise: String,
    /// How::Expression: the formula.
    pub expr: String,
    /// The new variable holds numbers (else text).
    pub numeric: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum How {
    #[default]
    Ranges,
    Expression,
    Conditional,
}

impl How {
    pub const ALL: [How; 3] = [How::Ranges, How::Expression, How::Conditional];
    pub fn label(self) -> &'static str {
        match self {
            How::Ranges => "Recoded values",
            How::Expression => "Expression",
            How::Conditional => "Conditions",
        }
    }
    fn key(self) -> &'static str {
        match self {
            How::Ranges => "ranges",
            How::Expression => "expression",
            How::Conditional => "conditional",
        }
    }
}

/// Words of the Analysis language, not to be used as a variable's name.
const RESERVED: &[&str] = &[
    "AND",
    "OR",
    "NOT",
    "XOR",
    "MOD",
    "LIKE",
    "IF",
    "THEN",
    "ELSE",
    "END",
    "END-IF",
    "ASSIGN",
    "LET",
    "DEFINE",
    "SELECT",
    "READ",
    "RELATE",
    "MERGE",
    "WRITE",
    "RECODE",
    "FREQ",
    "TABLES",
    "MEANS",
    "LOGISTIC",
    "REGRESS",
    "KMSURVIVAL",
    "COXPH",
    "MATCH",
    "GRAPH",
    "MAP",
    "LIST",
    "SORT",
    "TYPEOUT",
    "SET",
    "DIALOG",
    "DELETE",
    "UNDELETE",
    "QUIT",
    "SUMMARIZE",
    "DISPLAY",
    "HIDE",
    "UNHIDE",
    "UNDEFINE",
    "HEADER",
    "ROUTEOUT",
    "CLOSEOUT",
    "CANCEL",
    "SYSTEMDATE",
    "SYSTEMTIME",
];

/// A plain variable name (no spaces, not empty).
fn parse_expr_name(n: &str) -> Result<(), ()> {
    if !n.is_empty() && n.chars().all(|c| c.is_alphanumeric() || c == '_') {
        Ok(())
    } else {
        Err(())
    }
}

/// The line above a card's own SELECT in a saved dashboard.
const CARD_FILTER_MARK: &str = "* For the next card only:";

/// The line that keeps a recode's settings in a saved dashboard.
const RECODE_MARK: &str = "* Recoded variable: ";

impl Recode {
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
        let expr_ok = |e: &str, what: &str| {
            epi_analysis::program::parse_expr(e)
                .err()
                .map(|err| format!("{what} {e}: {}", err.message))
        };
        match self.how {
            How::Expression => {
                if self.expr.trim().is_empty() {
                    return Some(
                        "type the expression, e.g. AGE * 12 or YEARS(DOB, VISITDATE)".into(),
                    );
                }
                return expr_ok(self.expr.trim(), "the expression");
            }
            How::Conditional => {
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
                return None;
            }
            How::Ranges => {}
        }
        if parse_expr_name(self.source.trim()).is_err() {
            return Some("choose the variable to recode".into());
        }
        if self.source.trim().is_empty() {
            return Some("choose the variable to recode".into());
        }
        let rows: Vec<_> = self
            .rows
            .iter()
            .filter(|r| !(r.0.trim().is_empty() && r.1.trim().is_empty() && r.2.trim().is_empty()))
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
                    || x.trim().parse::<f64>().is_ok()
                    || epi_data::Date::parse(x).is_some()
            };
            if !t.trim().is_empty() && !(bound(f, "LOVALUE") && bound(t, "HIVALUE")) {
                return Some(format!("{f} – {t}: a range needs two numbers or two dates"));
            }
            if self.numeric && v.trim().parse::<f64>().is_err() {
                return Some(format!("\"{v}\" is not a number (the new variable holds numbers)"));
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

    fn literal(&self, v: &str) -> String {
        let v = v.trim();
        if self.numeric {
            v.to_string()
        } else {
            format!("\"{}\"", v.replace('"', "'"))
        }
    }

    /// A value to compare the source with: a number as it is, else quoted.
    fn key(v: &str) -> String {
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
                for (k, (c, _, v)) in
                    self.rows.iter().filter(|r| !r.0.trim().is_empty()).enumerate()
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
        }
        for (f, t, v) in self.rows.iter().filter(|r| !r.0.trim().is_empty()) {
            let (lo, hi) = (
                f.trim().eq_ignore_ascii_case("LOVALUE"),
                t.trim().eq_ignore_ascii_case("HIVALUE"),
            );
            let cond = match (t.trim().is_empty(), lo, hi) {
                (true, _, _) => format!("{src} = {}", Self::key(f)),
                (false, true, true) => format!("NOT {src} = (.)"),
                (false, true, false) => format!("NOT {src} = (.) AND {src} < {}", Self::key(t)),
                (false, false, true) => format!("{src} >= {}", Self::key(f)),
                (false, false, false) => {
                    format!("{src} >= {} AND {src} < {}", Self::key(f), Self::key(t))
                }
            };
            o.push_str(&format!("IF {cond} THEN\n  ASSIGN {name} = {}\nEND\n", self.literal(v)));
        }
        if !self.otherwise.trim().is_empty() {
            o.push_str(&format!(
                "IF {name} = (.) AND NOT {src} = (.) THEN\n  ASSIGN {name} = {}\nEND\n",
                self.literal(&self.otherwise)
            ));
        }
        o
    }

    fn to_json(&self) -> String {
        serde_json::json!({ "how": self.how.key(), "name": self.name.trim(), "source": self.source.trim(), "expr": self.expr.trim(), "numeric": self.numeric, "otherwise": self.otherwise, "rows": self.rows.iter().map(|(f, t, v)| [f, t, v]).collect::<Vec<_>>() }).to_string()
    }

    fn from_json(t: &str) -> Option<Recode> {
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
        let how =
            How::ALL.into_iter().find(|h| Some(h.key()) == v["how"].as_str()).unwrap_or_default();
        Some(Recode {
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
            || !end.is_finite()
            || !step.is_finite()
            || step <= 0.0
            || end <= start
            || (end - start) / step > 200.0
        {
            return Err("ranges need start < end and a step that makes at most 200 rows".into());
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
                return Err("step is too small to distinguish adjacent boundaries".into());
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

/// What one card shows after a run.
#[derive(Debug, Clone, Default)]
pub struct CardOut {
    pub children: Vec<String>,
    pub frequencies: Vec<epi_analysis::report::FrequencyOutput>,
    pub text: String,
    pub graphs: Vec<epi_graph::Chart>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Results {
    /// Records read, and those the filter keeps.
    pub total: usize,
    pub shown: usize,
    pub cards: Vec<CardOut>,
    /// The data's variables, for the card pickers (recoded ones too).
    pub vars: Vec<String>,
    /// Per recode: why it could not run.
    pub recode_errors: Vec<Option<String>>,
}

impl Dashboard {
    fn read_line(&self) -> String {
        let f = self.form.trim();
        let plain = f.chars().all(|c| c.is_alphanumeric() || c == '_')
            && !f.starts_with(|c: char| c.is_ascii_digit());
        match (f.is_empty(), plain) {
            (true, _) => format!("READ {{{}}}", self.source.trim()),
            (false, true) => format!("READ {{{}}}:{f}", self.source.trim()),
            (false, false) => format!("READ {{{}}}:[{f}]", self.source.trim()),
        }
    }

    /// The dashboard as an Analysis program.
    pub fn to_program(&self) -> String {
        let mut p = String::from("* Epi Info dashboard: open in Dashboard, or run in Analysis\n");
        p.push_str(&self.read_line());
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
                    return Err(format!("{label}: enter one condition on one line"));
                }
            }
            Ok(())
        }
        check_filter("Dashboard filter", &self.filter)?;
        for (i, card) in self.cards.iter().enumerate() {
            if card.kind == Kind::Map
                && card.chart != "Points"
                && (!card.lat.is_empty() || !card.lon.is_empty() || !card.point_group.is_empty())
                && (card.lat.is_empty() || card.lon.is_empty())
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
        let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let mut draft = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
        draft
            .write_all(program.as_bytes())
            .and_then(|_| draft.as_file().sync_all())
            .map_err(|e| e.to_string())?;
        draft.persist(path).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Read a saved dashboard (or any program with READ and card commands).
    pub fn from_program(src: &str) -> Result<Dashboard, String> {
        let prog = parse(src).map_err(|e| e.to_string())?;
        let lines: Vec<&str> = src.lines().collect();
        let mut d = Dashboard::default();
        for l in &lines {
            if let Some(r) = l
                .trim()
                .strip_prefix(RECODE_MARK.trim_end())
                .and_then(|j| Recode::from_json(j.trim()))
            {
                d.recodes.push(r);
            }
        }
        // a SELECT under the card mark belongs to the next card; any other
        // is the dashboard's filter (set once, then restored after cards)
        let mut pending: Option<String> = None;
        for s in &prog {
            let card_filter = pending.take();
            match &s.stmt {
                Stmt::Read { path, what, .. } => {
                    d.source = path.clone();
                    d.form = what.clone().unwrap_or_default();
                }
                Stmt::Select(Some(_)) => {
                    let line = lines.get(s.line - 1).copied().unwrap_or("");
                    let cond = line.trim().get(6..).unwrap_or("").trim().to_string();
                    let marked = s.line >= 2
                        && lines.get(s.line - 2).is_some_and(|l| l.trim() == CARD_FILTER_MARK);
                    if marked {
                        pending = Some(cond);
                    } else if d.filter.is_empty() {
                        d.filter = cond;
                    }
                }
                st => {
                    if let Some(mut c) = Card::from_stmt(st) {
                        c.filter = card_filter.unwrap_or_default();
                        d.cards.push(c);
                    }
                }
            }
        }
        if d.source.is_empty() {
            return Err("this file has no READ, so it is not a dashboard".into());
        }
        Ok(d)
    }

    /// Read the data, apply the filter and run every card.
    pub fn run(&self, base: &Path) -> Result<Results, String> {
        let mut s = Session::new(base.to_path_buf());
        let read = parse(&self.read_line()).map_err(|e| e.to_string())?;
        s.run(&read).map_err(|e| e.message)?;
        let total = s.data.as_ref().map_or(0, |d| d.rows());
        // the recoded variables (one that cannot run is reported, not fatal)
        let mut recode_errors = Vec::new();
        for r in &self.recodes {
            let res = match r.problem() {
                Some(p) => Err(p),
                None => parse(&r.statements())
                    .map_err(|e| e.message)
                    .and_then(|p| s.run(&p).map_err(|e| e.message)),
            };
            recode_errors.push(res.err());
        }
        let vars: Vec<String> = s
            .data
            .as_ref()
            .map(|d| d.names().iter().map(|n| n.to_string()).collect())
            .unwrap_or_default();
        let canvas = self.filter.trim();
        let select = |s: &mut Session, cond: &str| -> Result<(), String> {
            let sel = parse(&format!("SELECT {cond}")).map_err(|e| e.message)?;
            s.run(&sel).map_err(|e| e.message)
        };
        if !canvas.is_empty() {
            select(&mut s, canvas).map_err(|e| format!("Filter: {e}"))?;
        }
        let shown = s.selected.as_ref().map_or(total, |v| v.iter().filter(|x| **x).count());
        let mut cards = Vec::new();
        for c in &self.cards {
            let children = if c.kind == Kind::Chart && c.chart == "Growth chart" {
                s.data
                    .as_ref()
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
            } else {
                Vec::new()
            };
            if let Some(p) = c.problem() {
                cards.push(CardOut {
                    children,
                    error: Some(format!("To show this card: {p}")),
                    ..Default::default()
                });
                continue;
            }
            let own = c.filter.trim();
            if !own.is_empty() {
                if let Err(e) = select(&mut s, own) {
                    cards.push(CardOut {
                        error: Some(format!("This card's filter: {e}")),
                        ..Default::default()
                    });
                    let _ = s.run(&parse("SELECT").unwrap_or_default());
                    if !canvas.is_empty() {
                        let _ = select(&mut s, canvas);
                    }
                    continue;
                }
            }
            s.frequency_output = Some(Vec::new());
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
                frequencies,
                text,
                graphs: s.graphs[graphs_before..].to_vec(),
                error: result.err(),
            });
            if !own.is_empty() {
                let _ = s.run(&parse("SELECT").unwrap_or_default());
                if !canvas.is_empty() {
                    let _ = select(&mut s, canvas);
                }
            }
        }
        Ok(Results { total, shown, cards, vars, recode_errors })
    }
}

fn c_empty(s: &str) -> bool {
    s.trim().is_empty()
}

/// A dashboard file's folder, for relative READ paths.
pub fn base_of(file: &str) -> PathBuf {
    let p = epi_data::resolve(&std::env::current_dir().unwrap_or_default(), file.trim());
    p.parent().map(Path::to_path_buf).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tests_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/epi-analysis/tests")
    }

    #[test]
    fn growth_chart_reopens_and_plots_only_the_selected_child() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("visits.csv"),
            "Child,Months,Kg,Cm\nAda,8,8.2,70\nBen,3,6.1,63\nAda,2,5.3,56\nAda,90,20,120\nAda,4,,63\n").unwrap();
        let source = r#"READ {visits.csv}
GRAPH Months Kg GRAPHTYPE="Growth chart" IDFIELD="Child" CHILD="Ada" REFERENCE="CDC 2000" INDICATOR="Infant weight (kg)" SEX="Girls""#;
        let dashboard = Dashboard::from_program(source).unwrap();
        let path = dir.path().join("visits.pgm");
        dashboard.save(&path).unwrap();
        let reopened = Dashboard::from_program(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(dashboard.cards, reopened.cards);
        let result = reopened.run(dir.path()).unwrap();
        let card = &result.cards[0];
        assert_eq!(card.children, ["Ada", "Ben"]);
        assert!(card.text.contains("2 omitted"), "{}", card.text);
        let chart = &card.graphs[0];
        let epi_graph::Kind::Growth { points, .. } = &chart.kind else { panic!() };
        assert_eq!(points, &[(2., 5.3), (8., 8.2)]);
        let by_size = source
            .replace("Months Kg ", "Months Kg Cm ")
            .replace("Infant weight (kg)", "Weight for length (kg)");
        let size_dashboard = Dashboard::from_program(&by_size).unwrap();
        let size_dashboard = Dashboard::from_program(&size_dashboard.to_program()).unwrap();
        let size_result = size_dashboard.run(dir.path()).unwrap();
        let size_chart = &size_result.cards[0].graphs[0];
        assert_eq!(size_chart.x_title, "Recumbent length (cm)");
        let epi_graph::Kind::Growth { points, .. } = &size_chart.kind else { panic!() };
        assert_eq!(points, &[(56., 5.3), (70., 8.2)]);
        for theme in [epi_graph::Theme::Light, epi_graph::Theme::Dark] {
            let svg = epi_graph::svg(chart, theme, 900., 480.);
            for text in [
                "5th percentile",
                "Median",
                "95th percentile",
                "Age (months)",
                "Infant weight (kg)",
            ] {
                assert!(svg.contains(text));
            }
            assert_eq!(svg.matches("<polyline").count(), 4);
        }
    }

    fn sample() -> Dashboard {
        let mut chart = Card::new(Kind::Chart);
        (chart.a, chart.chart) = ("ONSET".into(), "Epi Curve".into());
        Dashboard {
            source: "cases.csv".into(),
            form: String::new(),
            recodes: Vec::new(),
            filter: "AGE > 10".into(),
            cards: vec![
                Card { a: "ILL".into(), ..Card::new(Kind::Frequency) },
                Card { a: "VILLAGE".into(), b: "ILL".into(), ..Card::new(Kind::Table) },
                Card { a: "AGE".into(), b: "ILL".into(), ..Card::new(Kind::Means) },
                chart,
                Card { a: "NAME AGE".into(), ..Card::new(Kind::List) },
                Card::new(Kind::Frequency), // not filled in yet
            ],
        }
    }

    #[test]
    fn fractional_ranges_classify_decimal_boundaries() {
        let mut r = Recode { source: "Value".into(), name: "Bucket".into(), ..Default::default() };
        r.fill_ranges(0.0, 0.4, 0.1).unwrap();
        assert_eq!(r.rows[2].1, "0.3");
        assert_eq!(r.rows[3], ("0.3".into(), "0.4".into(), "0.3 to < 0.4".into()));
        // CDC Rule_Recode.cs visits every matching numeric row; the last wins.
        r.rows.push(("0.35".into(), "0.4".into(), "overlap".into()));
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("edges.csv"), "Value\n0.299999999999\n0.3\n0.36\n0.4\n")
            .unwrap();
        let d = Dashboard { source: "edges.csv".into(), recodes: vec![r], ..Default::default() };
        let mut session = Session::new(dir.path().to_owned());
        session.run(&parse(&d.to_program()).unwrap()).unwrap();
        let data = session.data.unwrap();
        let bucket = &data.column("Bucket").unwrap().data;
        for (i, expected) in ["0.2 to < 0.3", "0.3 to < 0.4", "overlap", "0.4+"].iter().enumerate()
        {
            assert_eq!(bucket.display(i).as_deref(), Some(*expected));
        }
    }

    #[test]
    fn unused_marked_filter_expires_after_one_command() {
        for command in ["SELECT", "DEFINE EXTRA NUMERIC"] {
            let p = format!(
                "READ {{cases.csv}}\n{CARD_FILTER_MARK}\nSELECT AGE > 50\n{command}\nFREQ ILL\n"
            );
            let d = Dashboard::from_program(&p).unwrap();
            assert_eq!(d.cards.len(), 1);
            assert!(d.cards[0].filter.is_empty());
            let results = d.run(&tests_dir()).unwrap();
            assert!(
                results.cards[0].text.contains("Total          4"),
                "{}",
                results.cards[0].text
            );
        }
    }

    #[test]
    fn bad_filter_preserves_saved_dashboard_and_draft() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dashboard.pgm");
        let mut d = Dashboard { source: "cases.csv".into(), ..Default::default() };
        d.save(&path).unwrap();
        let before = std::fs::read(&path).unwrap();
        d.filter = "AGE >".into();
        assert!(d.save(&path).unwrap_err().contains("Dashboard filter"));
        assert_eq!(d.filter, "AGE >");
        d.filter.clear();
        let mut card = Card::new(Kind::Map);
        card.filter = "AGE >".into();
        d.cards.push(card);
        assert!(d.save(&path).unwrap_err().contains("Card 1 filter"));
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    #[test]
    fn runs_every_card_on_the_filtered_records() {
        let r = sample().run(&tests_dir()).unwrap();
        assert_eq!((r.total, r.shown), (4, 3)); // Ko Aung (8) filtered out
        assert_eq!(r.cards.len(), 6);
        assert!(r.cards[0].text.contains("Yes") && r.cards[0].error.is_none(), "{:?}", r.cards[0]);
        assert!(r.cards[1].text.contains("Loikaw"));
        assert!(
            r.cards[2].text.contains("AGE") || r.cards[2].text.contains("Mean"),
            "{}",
            r.cards[2].text
        );
        assert_eq!(r.cards[3].graphs.len(), 1);
        assert!(!r.cards[3].text.contains("[graph"));
        assert!(r.cards[4].text.contains("Daw Mya") && !r.cards[4].text.contains("Ko Aung"));
        assert!(r.cards[5].error.as_deref().unwrap().contains("choose a variable"));
    }

    #[test]
    fn a_bad_card_or_filter_is_explained() {
        let mut d = sample();
        d.cards[0].a = "NOPE".into();
        let r = d.run(&tests_dir()).unwrap();
        assert!(r.cards[0].error.as_deref().unwrap().contains("NOPE"));
        assert!(r.cards[1].error.is_none()); // the others still show
        d.filter = "AGE >".into();
        assert!(d.run(&tests_dir()).unwrap_err().starts_with("Filter"));
        d.source = "nowhere.csv".into();
        assert!(d.run(&tests_dir()).is_err());
    }

    #[test]
    fn saved_as_an_analysis_program_and_read_back() {
        let mut d = sample();
        d.cards.pop();
        let p = d.to_program();
        assert!(p.contains("READ {cases.csv}\nSELECT AGE > 10\nFREQ ILL\nTABLES VILLAGE ILL\nMEANS AGE ILL\nGRAPH ONSET GRAPHTYPE=\"Epi Curve\"\nLIST NAME AGE\n"), "{p}");
        let back = Dashboard::from_program(&p).unwrap();
        assert_eq!(back, d);
        // Analysis runs it as it is
        let mut s = Session::new(tests_dir());
        s.run(&parse(&p).unwrap()).unwrap();
        assert!(Dashboard::from_program("FREQ ILL\n").is_err());
    }
}

#[cfg(test)]
mod recode_tests {
    use super::*;

    fn dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/epi-analysis/tests")
    }

    /// Age groups as Epi Info makes them (From up to, not including, To),
    /// a card filter on top of the dashboard's, and regression cards; all
    /// saved as an Analysis program and read back.
    #[test]
    fn recodes_card_filters_and_regressions() {
        let mut age =
            Recode { name: "AgeGroup".into(), source: "AGE".into(), ..Default::default() };
        age.fill_ranges(0.0, 20.0, 10.0).unwrap();
        assert_eq!(
            age.rows,
            [
                ("0".into(), "10".into(), "0-9".into()),
                ("10".into(), "20".into(), "10-19".into()),
                ("20".into(), "HIVALUE".into(), "20+".into())
            ]
        );
        let place = Recode {
            name: "Town".into(),
            source: "VILLAGE".into(),
            rows: vec![("Loikaw".into(), String::new(), "town".into())],
            otherwise: "rural".into(),
            numeric: false,
            ..Default::default()
        };
        let mut freq = Card { a: "AgeGroup".into(), ..Card::new(Kind::Frequency) };
        freq.filter = "ILL = (+)".into();
        let d = Dashboard {
            source: "cases.csv".into(),
            recodes: vec![age, place],
            filter: "AGE > 5".into(),
            cards: vec![freq, Card { a: "Town".into(), ..Card::new(Kind::Frequency) }],
            ..Default::default()
        };
        let r = d.run(&dir()).unwrap();
        assert_eq!(r.recode_errors, [None, None]);
        assert!(r.vars.contains(&"AgeGroup".to_string()) && r.vars.contains(&"Town".to_string()));
        // ill and over 5: Ma Hla 34, Daw Mya 61 → both 20+
        let t0 = &r.cards[0].text;
        assert!(t0.contains("20+") && !t0.contains("10-19") && !t0.contains("0-9"), "{t0}");
        // the next card is back to the dashboard's filter (all 4 are over
        // 5): town 3, rural 1 — not the card filter's 2 ill townspeople
        let t1 = &r.cards[1].text;
        assert!(t1.contains("rural") && t1.contains("Total          4"), "{t1}");

        let p = d.to_program();
        assert!(
            p.contains("IF AGE >= 10 AND AGE < 20 THEN\n  ASSIGN AgeGroup = \"10-19\"\nEND\n"),
            "{p}"
        );
        assert!(p.contains("IF AGE >= 20 THEN"), "{p}");
        assert!(p.contains("SELECT AGE > 5\n* For the next card only:\nSELECT ILL = (+)\nFREQ AgeGroup\nSELECT\nSELECT AGE > 5\nFREQ Town\n"), "{p}");
        // a card filter with no dashboard filter reads back as the card's
        let mut only = d.clone();
        only.filter.clear();
        assert_eq!(Dashboard::from_program(&only.to_program()).unwrap(), only);
        assert_eq!(Dashboard::from_program(&p).unwrap(), d);
        // Analysis runs it as it is
        let mut s = Session::new(dir());
        s.run(&parse(&p).unwrap()).unwrap();

        // a recode that cannot run is reported; the rest still runs
        let mut bad = d.clone();
        bad.recodes[0].source = "NOPE".into();
        let r = bad.run(&dir()).unwrap();
        assert!(r.recode_errors[0].is_some() && r.recode_errors[1].is_none());
        assert_eq!(
            Recode { name: "1x".into(), ..Default::default() }.problem().unwrap(),
            "give the new variable a name (letters, digits, _)"
        );
    }

    /// Expression and Conditional variables, saved and read back; an
    /// unfinished one keeps the file readable.
    #[test]
    fn expressions_and_conditions() {
        let months = Recode {
            how: How::Expression,
            name: "AgeMonths".into(),
            expr: "AGE * 12".into(),
            numeric: true,
            ..Default::default()
        };
        let band = Recode {
            how: How::Conditional,
            name: "Band".into(),
            rows: vec![
                ("AGE < 18".into(), String::new(), "child".into()),
                ("VILLAGE = \"Loikaw\"".into(), String::new(), "town adult".into()),
            ],
            otherwise: "other".into(),
            ..Default::default()
        };
        let unfinished = Recode {
            how: How::Expression,
            name: "X".into(),
            expr: "AGE *".into(),
            ..Default::default()
        };
        let d = Dashboard {
            source: "cases.csv".into(),
            recodes: vec![months, band, unfinished],
            cards: vec![
                Card { a: "Band".into(), ..Card::new(Kind::Frequency) },
                Card { a: "AgeMonths".into(), ..Card::new(Kind::Means) },
            ],
            ..Default::default()
        };
        let r = d.run(&dir()).unwrap();
        assert!(
            r.recode_errors[0].is_none()
                && r.recode_errors[1].is_none()
                && r.recode_errors[2].is_some()
        );
        // Ko Aung 8 and Mg Tun 19? only Ko Aung is under 18; the first rule wins
        let t = &r.cards[0].text;
        assert!(t.contains("child               1") && t.contains("town adult          3"), "{t}");
        assert!(!t.contains("other"), "{t}");
        assert!(r.cards[1].text.contains("366"), "{}", r.cards[1].text); // mean months: (34+8+61+19)*12/4
        let p = d.to_program();
        assert!(p.contains("ASSIGN AgeMonths = AGE * 12"), "{p}");
        assert!(p.contains("* (not run yet:"), "{p}");
        let back = Dashboard::from_program(&p).unwrap();
        assert_eq!(back.recodes, d.recodes);
        // a name that is a command word is refused
        assert!(Recode {
            how: How::Expression,
            name: "SELECT".into(),
            expr: "1".into(),
            ..Default::default()
        }
        .problem()
        .unwrap()
        .contains("word"));
    }

    #[test]
    fn area_and_scatter_charts() {
        let mut sc = Card { a: "Y".into(), b: "DOSE".into(), ..Card::new(Kind::Chart) };
        sc.chart = "Scatter".into();
        let mut ar = Card { a: "DOSE".into(), ..Card::new(Kind::Chart) };
        ar.chart = "Area".into();
        let d = Dashboard {
            source: "logistic_data.csv".into(),
            cards: vec![sc.clone(), ar],
            ..Default::default()
        };
        let p = d.to_program();
        assert!(p.contains("GRAPH Y DOSE GRAPHTYPE=\"Scatter\""), "{p}");
        let r = d.run(&dir()).unwrap();
        assert!(
            r.cards.iter().all(|c| c.error.is_none() && c.graphs.len() == 1),
            "{:?}",
            r.cards.iter().map(|c| &c.error).collect::<Vec<_>>()
        );
        assert_eq!(Dashboard::from_program(&p).unwrap().cards, d.cards);
        sc.b.clear();
        assert!(sc.problem().unwrap().contains("second number"));
    }

    #[test]
    fn regression_cards() {
        let d = Dashboard {
            source: "logistic_data.csv".into(),
            cards: vec![
                Card { a: "Y".into(), b: "DOSE (GROUP)".into(), ..Card::new(Kind::Logistic) },
                Card { a: "DOSE".into(), b: "Y".into(), ..Card::new(Kind::Linear) },
                Card { a: "Y".into(), ..Card::new(Kind::Logistic) },
            ],
            ..Default::default()
        };
        let p = d.to_program();
        assert!(p.contains("LOGISTIC Y = DOSE (GROUP)\nREGRESS DOSE = Y\n"), "{p}");
        let r = d.run(&dir()).unwrap();
        assert!(r.cards[0].error.is_none() && r.cards[0].text.contains("Odds"), "{:?}", r.cards[0]);
        assert!(
            r.cards[1].error.is_none() && r.cards[1].text.to_lowercase().contains("coefficient"),
            "{:?}",
            r.cards[1]
        );
        assert!(r.cards[2].error.as_deref().unwrap().contains("exposure"));
        // the unfinished card is left out of the file, which stays readable
        assert!(p.contains("* Logistic regression not saved: add at least one exposure"), "{p}");
        assert_eq!(Dashboard::from_program(&p).unwrap().cards, d.cards[..2]);
    }
}

#[cfg(test)]
mod map_tests {
    use super::*;

    #[test]
    fn sheet_names_with_spaces() {
        let d = Dashboard {
            source: "a.xls".into(),
            form: "Pct Uninsured by County".into(),
            ..Default::default()
        };
        let p = d.to_program();
        assert!(p.contains("READ {a.xls}:[Pct Uninsured by County]"), "{p}");
        assert_eq!(Dashboard::from_program(&p).unwrap().form, "Pct Uninsured by County");
        let q = parse("READ {a.xls}:\"Pct Uninsured\"\n").unwrap();
        assert!(matches!(&q[0].stmt, Stmt::Read { what: Some(w), .. } if w == "Pct Uninsured"));
    }

    #[test]
    fn country_card_reopens_offline() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/epi-analysis/tests");
        let saved =
            "READ {country_keys.csv}\nMAP COUNT(ID) place :: {builtin:countries} : country\n";
        let dashboard = Dashboard::from_program(saved).unwrap();
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("countries.pgm");
        dashboard.save(&file).unwrap();
        let reopened = Dashboard::from_program(&std::fs::read_to_string(file).unwrap()).unwrap();
        let result = reopened.run(&dir).unwrap();
        let epi_graph::Kind::Map(plot) = &result.cards[0].graphs[0].kind else { panic!() };
        assert!(plot.background.is_empty());
        assert_eq!(plot.areas.iter().filter(|a| a.class.is_some()).count(), 1);
    }

    #[test]
    fn map_cards_round_trip_and_run() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/epi-analysis/tests");
        let mut areas = Card::new(Kind::Map);
        (areas.a, areas.b, areas.file, areas.c, areas.background) =
            ("ID".into(), "VILLAGE".into(), "villages.geojson".into(), "name".into(), false);
        let mut pts = Card::new(Kind::Map);
        (pts.chart, pts.a, pts.b, pts.c) =
            ("Points".into(), "LAT".into(), "LON".into(), "ILL".into());
        assert!(!pts.background);
        pts.background = true; // the user enables tiles
        assert!(pts.command().ends_with(" BACKGROUND=STREETS"));
        pts.background = false; // tests stay offline
        let d = Dashboard {
            source: "cases_gps.csv".into(),
            cards: vec![areas.clone(), pts.clone()],
            ..Default::default()
        };
        let p = d.to_program();
        assert!(
            p.contains(
                "MAP COUNT(ID) VILLAGE :: {villages.geojson} : name\nMAP POINTS LAT LON * ILL\n"
            ),
            "{p}"
        );
        // layers and clusters
        let mut both = areas.clone();
        (both.lat, both.lon) = ("LAT".into(), "LON".into());
        let legacy = Dashboard::from_program("READ {cases_gps.csv}\nMAP COUNT(ID) VILLAGE :: {villages.geojson} : name POINTS LAT LON\n").unwrap();
        assert_eq!(legacy.cards[0], both);
        both.point_group = "ILL".into();
        let mut cl = pts.clone();
        cl.cluster = true;
        let d2 = Dashboard {
            source: "cases_gps.csv".into(),
            cards: vec![both, cl],
            ..Default::default()
        };
        let p2 = d2.to_program();
        assert!(p2.contains("MAP COUNT(ID) VILLAGE :: {villages.geojson} : name POINTS LAT LON * ILL\nMAP POINTS LAT LON * ILL CLUSTER\n"), "{p2}");
        assert_eq!(Dashboard::from_program(&p2).unwrap(), d2);
        let r2 = d2.run(&dir).unwrap();
        assert!(
            r2.cards.iter().all(|c| c.error.is_none() && c.graphs.len() == 1),
            "{:?}",
            r2.cards.iter().map(|c| &c.error).collect::<Vec<_>>()
        );
        match &r2.cards[0].graphs[0].kind {
            epi_graph::Kind::Map(m) => {
                assert_eq!(m.groups, ["Yes", "No"]);
                assert_eq!(m.points.iter().map(|p| p.count).sum::<usize>(), 4);
            }
            _ => panic!("not a map"),
        }
        assert_eq!(Dashboard::from_program(&p).unwrap(), d);
        let r = d.run(&dir).unwrap();
        assert!(
            r.cards.iter().all(|c| c.error.is_none() && c.graphs.len() == 1),
            "{:?}",
            r.cards.iter().map(|c| &c.error).collect::<Vec<_>>()
        );
        let mut half = Card::new(Kind::Map);
        half.a = "ID".into();
        assert_eq!(half.problem(), Some("choose the variable naming each area"));
    }
}
