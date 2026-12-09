//! Parse Analysis programs (.pgm / .pgm7 text) into statements.
//!
//! Follows `Epi.Core.Interpreter/grammar/EpiInfo.Analysis.Grammar.grm` for the
//! commands supported so far; any other command becomes
//! [`Stmt::Unsupported`] so the rest of a program still runs.

use super::lexer::{lex, LexError, Tok, Token};

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Num(f64),
    Str(String),
    Missing,
    Yes,
    No,
    Var(String),
    Neg(Box<Expr>),
    Not(Box<Expr>),
    Bin(BinOp, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Mod,
    Concat,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    /// Text matching a pattern: `*` any letters, `?` one (Epi Info's LIKE).
    Like,
    And,
    Or,
    Xor,
}

/// One RECODE rule: a value or a range (LOVALUE / HIVALUE allowed), or ELSE.
#[derive(Debug, Clone, PartialEq)]
pub enum RecodeFrom {
    Value(Expr),
    /// lo - hi; `None` = LOVALUE / HIVALUE
    Range(Option<Expr>, Option<Expr>),
    Else,
}

/// A statement with the source line it starts on.
/// What a DIALOG asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum DialogKind {
    /// Just a message (no variable).
    Message,
    Number,
    Text,
    YesNo,
    Date,
    DateTime,
    Time,
    /// One of these.
    Choice(Vec<String>),
    /// One of a variable's values in a table or form (DBVALUES table variable).
    Values {
        table: String,
        variable: String,
    },
    /// A variable's name (DBVARIABLES).
    Variables,
    /// A form of the project read (DBVIEWS).
    Forms,
    /// A file to read (READ, DATABASES) or write (WRITE), with the file
    /// picker's extensions (DATABASES defaults to data/project files).
    File {
        write: bool,
        extensions: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Located {
    pub line: usize,
    pub stmt: Stmt,
}

/// DEFINE's lifetime: a working variable of the current data, one value for
/// the whole run, or one stored on disk between runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefineScope {
    Standard,
    Global,
    Permanent,
}

/// TYPEOUT's formatting: the effect words and an optional TEXTFONT colour/size.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TypeoutStyle {
    /// Recognised effects in the order written: BOLD, ITALIC, UNDERLINE.
    pub effects: Vec<String>,
    /// The colour as written (a name such as RED, or #RRGGBB).
    pub color: Option<String>,
    /// The size as written (12, +2, -2), only when it is a whole number.
    pub size: Option<String>,
    /// Options EI7 does not style; shown as a note, not an error.
    pub notes: Vec<String>,
}

/// Which variables `DISPLAY DBVARIABLES` lists.
#[derive(Debug, Clone, PartialEq)]
pub enum DisplayFilter {
    /// Everything the current data has: fields plus variables made here.
    All,
    /// DEFINEd, GLOBAL and PERMANENT variables only.
    Define,
    /// The source's data fields only.
    FieldVar,
    /// The named variables (`LIST ids` or bare ids).
    List(Vec<String>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    /// READ {file}:form   (`what` = form, table or sheet)
    Read {
        path: String,
        what: Option<String>,
        line: usize,
    },
    /// SELECT expr; SELECT alone cancels the selection
    Select(Option<Expr>),
    Execute(crate::desktop::Launch),
    DeleteFile(String, bool),
    DeleteTable {
        path: Option<String>,
        name: String,
        silent: bool,
        keep: bool,
    },
    PrintOut(Option<String>),
    Beep,
    DefineGroup {
        name: String,
        fields: Vec<String>,
    },
    DefineObject {
        name: String,
        class: String,
    },
    Define {
        name: String,
        kind: Option<String>,
        scope: DefineScope,
        expr: Option<Expr>,
    },
    Assign {
        name: String,
        expr: Expr,
    },
    If {
        cond: Expr,
        then: Vec<Located>,
        otherwise: Vec<Located>,
    },
    Recode {
        from: String,
        to: String,
        rules: Vec<(RecodeFrom, Expr)>,
    },
    /// `weight`: WEIGHTVAR without PSUVAR (frequency weights)
    Freq {
        vars: Vec<String>,
        except: Vec<String>,
        strata: Option<String>,
        weight: Option<String>,
    },
    /// `more`: further exposures (TABLES A B C OUTCOME gives one table each).
    Tables {
        exposure: String,
        outcome: String,
        strata: Option<String>,
        weight: Option<String>,
        more: Vec<String>,
    },
    /// `strata`: MEANS … STRATAVAR=, one report per stratum.
    Means {
        var: String,
        by: Option<String>,
        weight: Option<String>,
        strata: Option<String>,
        out: Option<String>,
    },
    /// FREQ with PSUVAR=: complex sample frequencies
    CsFreq {
        vars: Vec<String>,
        except: Vec<String>,
        design: crate::complex::SurveySpec,
    },
    /// TABLES with PSUVAR=
    CsTables {
        exposure: String,
        outcome: String,
        design: crate::complex::SurveySpec,
    },
    /// MEANS with PSUVAR=
    CsMeans {
        var: String,
        by: Option<String>,
        design: crate::complex::SurveySpec,
    },
    /// LOGISTIC outcome = terms [PVALUE=95%] [MATCHVAR=set]
    /// `intercept: false` with NOINTERCEPT.
    Logistic {
        outcome: String,
        terms: Vec<crate::TermSpec>,
        confidence: f64,
        match_var: Option<String>,
        weight: Option<String>,
        intercept: bool,
    },
    /// KMSURVIVAL time = group * status (failure value)
    KmSurvival {
        time: String,
        group: String,
        status: String,
        failure: String,
        weight: Option<String>,
        out: Option<String>,
    },
    /// GRAPH var [* by] GRAPHTYPE="Epi Curve" [STRATAVAR=x] [INTERVAL="6 Hours"] ...
    Graph(GraphSpec),
    /// DISPLAY DBVARIABLES [DEFINE | FIELDVAR | LIST ids | ids]
    /// | DISPLAY DBVIEWS [file] | DISPLAY TABLES [file]   [OUTTABLE=name]
    Display {
        what: String,
        filter: DisplayFilter,
        file: Option<String>,
        out_table: Option<String>,
    },
    /// UNDEFINE name | UNDEFINE *
    Undefine(Vec<String>),
    /// HIDE / UNHIDE vars, or * EXCEPT vars
    Hide {
        vars: Vec<String>,
        except: bool,
        hide: bool,
    },
    /// MAP COUNT(var) KEY :: {areas} : FEATUREKEY [DENOMINATOR = var] [TITLETEXT = ""]
    /// `points`: the records on top, a second layer (lat, lon, colour by).
    MapAreas {
        agg: String,
        var: String,
        key: String,
        shapes: String,
        feature_key: String,
        denominator: Option<String>,
        title: Option<String>,
        background: bool,
        points: Option<(String, String, Option<String>)>,
    },
    /// MAP POINTS LAT LON [* GROUP] [:: {areas}] [TITLETEXT = ""]
    /// `cluster`: nearby records as one circle with their number.
    MapPoints {
        lat: String,
        lon: String,
        group: Option<String>,
        shapes: Option<String>,
        title: Option<String>,
        background: bool,
        cluster: bool,
    },
    /// MATCH exposure outcome MATCHVAR = set variable(s)
    Match {
        exposure: String,
        outcome: String,
        match_vars: Vec<String>,
    },
    /// SET option = value [, value...] ...; none: show the settings.
    Set(Vec<(String, Vec<String>)>),
    /// DIALOG "prompt" [variable kind] [TITLETEXT="..."]: a message, or a
    /// question whose answer goes into the variable.
    Dialog {
        prompt: String,
        var: Option<String>,
        kind: DialogKind,
        title: Option<String>,
    },
    /// ROUTEOUT {file} [REPLACE|APPEND]
    RouteOut {
        path: String,
        append: bool,
    },
    CloseOut,
    /// HEADER n "text"
    Header {
        level: u32,
        text: String,
    },
    /// TYPEOUT {file} [(BOLD, ITALIC, UNDERLINE)] [TEXTFONT colour size]
    TypeoutFile {
        path: String,
        style: TypeoutStyle,
    },
    /// RUNPGM {file}; RUNPGM "name" (a program saved in the open project);
    /// RUNPGM {project}:name (a program saved in another project).
    RunPgm(RunPgm),
    Quit,
    CancelSort,
    /// DELETE * | DELETE condition [PERMANENT] [RUNSILENT] [SAVEDATA]
    Delete {
        cond: Option<Expr>,
        permanent: bool,
        silent: bool,
        savedata: bool,
    },
    /// UNDELETE * | UNDELETE condition
    Undelete(Option<Expr>),
    /// READ TableName: a table made in this session (SUMMARIZE ... TO)
    ReadTable(String),
    /// SUMMARIZE name::FUNC(var), ... TO table [STRATAVAR=...] [WEIGHTVAR=w]
    Summarize {
        aggs: Vec<crate::combine::Aggregate>,
        to: String,
        strata: Vec<String>,
        weight: Option<String>,
    },
    /// MERGE source KEY::KEY [AND ...] [APPEND|UPDATE]
    Merge {
        source: Source,
        keys: Vec<(String, String)>,
        mode: crate::combine::MergeMode,
    },
    /// RELATE source KEY::KEY [AND ...] [ALL|MATCHING]
    Relate {
        source: Source,
        keys: Vec<(String, String)>,
        all: bool,
    },
    /// WRITE [REPLACE|APPEND] "Text"|"Epi7" {file}[:table] * [EXCEPT vars] | vars
    Write {
        mode: Option<String>,
        format: String,
        path: String,
        table: Option<String>,
        vars: Vec<String>,
        except: Vec<String>,
    },
    /// COXPH time = terms * status (failure value) [STRATAVAR=...]
    CoxPh {
        time: String,
        terms: Vec<crate::TermSpec>,
        time_fns: Vec<Option<crate::TimeFunction>>,
        status: String,
        failure: String,
        strata: Vec<String>,
        confidence: f64,
        weight: Option<String>,
    },
    /// REGRESS outcome = terms [PVALUE=95%]
    /// `intercept: false` with NOINTERCEPT.
    Regress {
        outcome: String,
        terms: Vec<crate::TermSpec>,
        confidence: f64,
        weight: Option<String>,
        intercept: bool,
    },
    List {
        vars: Vec<String>,
        except: Vec<String>,
    },
    Sort {
        keys: Vec<(String, bool)>,
    },
    /// TYPEOUT "text" [(BOLD, ITALIC, UNDERLINE)] [TEXTFONT colour size]
    Typeout {
        text: String,
        style: TypeoutStyle,
    },
    /// A command this rebuild does not run yet (kept so the rest runs).
    Unsupported {
        command: String,
        line: usize,
    },
}

/// Where a RUNPGM takes its program from.
#[derive(Debug, Clone, PartialEq)]
pub enum RunPgm {
    /// RUNPGM {file}: a program file on disk (also "file" with the
    /// file's name; Analysis tries the file first, then the open project).
    File(String),
    /// RUNPGM {project}:name: the program `name` saved in another project.
    Project { project: String, name: String },
}

/// Where MERGE / RELATE take records from: a file ({path}[:table]) or a
/// table made in this session (a bare name).
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub path: String,
    pub what: Option<String>,
    /// false: `path` names a session table
    pub file: bool,
}

/// A GRAPH command's settings.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GraphSpec {
    pub growth: GrowthSettings,
    pub var: String,
    /// Further main variables (a scatter's y).
    pub more: Vec<String>,
    /// `* VAR`: split each bar (stacked parts / side-by-side columns).
    pub by: Option<String>,
    /// As written: "Epi Curve", "Column", "Bar", "Pie", ...
    pub kind: String,
    /// One graph per value.
    pub strata: Option<String>,
    pub title: Option<String>,
    pub x_title: Option<String>,
    pub y_title: Option<String>,
    pub interval: Option<String>,
    pub start: Option<String>,
    /// WEIGHTVAR=: each record counts as many times as its weight.
    pub weight: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GrowthSettings {
    pub reference: String,
    pub indicator: String,
    pub sex: String,
    pub child: String,
    pub id_field: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
    pub line: usize,
    pub message: String,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl From<LexError> for ParseError {
    fn from(e: LexError) -> Self {
        ParseError { line: e.line, message: e.message }
    }
}

pub fn parse(src: &str) -> Result<Vec<Located>, ParseError> {
    let toks = lex(src)?;
    let mut p = Parser { toks, pos: 0 };
    let stmts = p.statements(&[])?;
    if let Some(t) = p.peek() {
        return Err(p.err_at(t.line, format!("unexpected {}", describe(&t.tok))));
    }
    Ok(stmts)
}

/// Parse a single condition or value, e.g. `Ill = (+) AND Age >= 12`
/// (check code's show-if rules use this).
pub fn parse_expr(src: &str) -> Result<Expr, ParseError> {
    let toks = lex(src)?;
    let mut p = Parser { toks, pos: 0 };
    let e = p.expr()?;
    p.skip_newlines();
    if let Some(t) = p.peek() {
        return Err(
            p.err_at(t.line, format!("unexpected {} after the condition", describe(&t.tok)))
        );
    }
    Ok(e)
}

fn describe(t: &Tok) -> String {
    match t {
        Tok::Ident(s) => format!("\"{s}\""),
        Tok::Num(n) => n.to_string(),
        Tok::Str(s) => format!("\"{s}\""),
        Tok::Url(s) => s.clone(),
        Tok::Brace(s) => format!("{{{s}}}"),
        Tok::Hex(s) => s.clone(),
        Tok::Missing => "(.)".into(),
        Tok::Yes => "(+)".into(),
        Tok::No => "(-)".into(),
        Tok::Op(o) => format!("'{o}'"),
        Tok::Newline => "end of line".into(),
    }
}

/// The extensions a DIALOG READ / WRITE filter names: `*.csv`, `*.csv;*.txt`
/// or a Windows filter such as `CSV files (*.csv)|*.csv`. The result is
/// lower-cased and deduplicated.
fn file_extensions(filter: &str) -> Vec<String> {
    let mut exts: Vec<String> = Vec::new();
    let mut add = |e: &str| {
        let e = e.trim().trim_start_matches('.').to_ascii_lowercase();
        if !e.is_empty()
            && !e.contains(|c: char| !(c.is_ascii_alphanumeric()))
            && !exts.iter().any(|x| x == &e)
        {
            exts.push(e);
        }
    };
    for part in filter.split(|c: char| matches!(c, ';' | '|' | ',')) {
        for word in part.split_whitespace() {
            let word = word.trim_matches(|c: char| c == '(' || c == ')' || c == '"');
            if let Some(rest) = word.strip_prefix("*.") {
                add(rest);
            } else if let Some(dot) = word.rfind('.') {
                let (head, tail) = word.split_at(dot);
                if head.is_empty() || head == "*" {
                    add(&tail[1..]);
                }
            }
        }
    }
    exts
}

struct Parser {
    toks: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.toks.get(self.pos)
    }
    fn line(&self) -> usize {
        self.peek().map_or_else(|| self.toks.last().map_or(1, |t| t.line), |t| t.line)
    }
    fn err_at(&self, line: usize, message: String) -> ParseError {
        ParseError { line, message }
    }
    fn err(&self, message: impl Into<String>) -> ParseError {
        self.err_at(self.line(), message.into())
    }
    fn next(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.pos).map(|t| t.tok.clone());
        self.pos += 1;
        t
    }
    fn is_kw(&self, kw: &str) -> bool {
        matches!(self.peek(), Some(Token { tok: Tok::Ident(s), .. }) if s.eq_ignore_ascii_case(kw))
    }
    fn is_op(&self, op: &str) -> bool {
        matches!(self.peek(), Some(Token { tok: Tok::Op(o), .. }) if *o == op)
    }
    fn at_eol(&self) -> bool {
        matches!(self.peek(), None | Some(Token { tok: Tok::Newline, .. }))
    }
    fn skip_newlines(&mut self) {
        while matches!(self.peek(), Some(Token { tok: Tok::Newline, .. })) {
            self.pos += 1;
        }
    }
    fn expect_op(&mut self, op: &str) -> Result<(), ParseError> {
        if self.is_op(op) {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.err(format!("expected '{op}'")))
        }
    }
    fn ident(&mut self, what: &str) -> Result<String, ParseError> {
        match self.next() {
            Some(Tok::Ident(s)) => Ok(s),
            _ => {
                self.pos -= 1;
                Err(self.err(format!("expected {what}")))
            }
        }
    }
    fn end_line(&mut self) -> Result<(), ParseError> {
        if self.at_eol() {
            self.skip_newlines();
            Ok(())
        } else {
            if self.is_kw("ELSE") || self.is_kw("END") {
                return Err(self.err("put ELSE and END on separate lines"));
            }
            let t = self.peek().expect("not eol");
            Err(self.err_at(t.line, format!("unexpected {} at end of command", describe(&t.tok))))
        }
    }
    /// LOGISTIC ILL = VANILLA (AGEGROUP) VANILLA*SEX PVALUE=95%, and
    /// REGRESS with the same terms and options
    fn model(&mut self, line: usize, cmd: &str) -> Result<Stmt, ParseError> {
        let outcome = self.ident("the outcome variable")?;
        self.expect_op("=")?;
        let (mut terms, mut confidence, mut match_var, mut weight, mut intercept) =
            (Vec::new(), 0.95, None, None, true);
        while !self.at_eol() {
            let opt = ["PVALUE", "NOINTERCEPT", "MATCHVAR", "WEIGHTVAR", "TITLETEXT", "OUTTABLE"]
                .into_iter()
                .find(|o| {
                    self.is_kw(o)
                        && (*o == "NOINTERCEPT"
                            || matches!(
                                self.toks.get(self.pos + 1),
                                Some(Token { tok: Tok::Op("="), .. })
                            ))
                });
            match opt {
                Some("NOINTERCEPT") if matches!(cmd, "LOGISTIC" | "REGRESS") => {
                    self.pos += 1;
                    intercept = false;
                }
                Some("PVALUE") => {
                    self.pos += 2;
                    let Some(Tok::Num(v)) = self.next() else {
                        return Err(self.err("PVALUE needs a confidence level, e.g. PVALUE=95%"));
                    };
                    let pct = self.is_op("%");
                    if pct {
                        self.pos += 1;
                    }
                    confidence = if pct || v > 1.0 { v / 100.0 } else { v };
                    if !(confidence > 0.0 && confidence < 1.0) {
                        return Err(self.err("PVALUE must be between 0 and 100%"));
                    }
                }
                Some("MATCHVAR") if cmd == "LOGISTIC" => {
                    self.pos += 2;
                    match_var = Some(self.ident("the match variable, e.g. MATCHVAR=PAIR")?);
                }
                Some("WEIGHTVAR") => {
                    self.pos += 2;
                    weight = Some(self.ident("the weight variable, e.g. WEIGHTVAR=COUNT")?);
                }
                Some("TITLETEXT") => {
                    self.pos += 2;
                    self.next();
                }
                Some(o) => {
                    // not run yet: skipped with a note, like other commands
                    self.rest_of_line();
                    return Ok(Stmt::Unsupported { command: format!("{cmd} with {o}"), line });
                }
                None => {
                    let mut parts = vec![self.base_term()?];
                    while self.is_op("*") {
                        self.pos += 1;
                        parts.push(self.base_term()?);
                    }
                    terms.push(crate::TermSpec { vars: parts });
                }
            }
        }
        self.skip_newlines();
        if terms.is_empty() {
            return Err(self.err_at(
                line,
                format!("{cmd} needs terms after the =, e.g. {cmd} ILL = VANILLA AGE"),
            ));
        }
        Ok(if cmd == "REGRESS" {
            Stmt::Regress { outcome, terms, confidence, weight, intercept }
        } else {
            Stmt::Logistic { outcome, terms, confidence, match_var, weight, intercept }
        })
    }
    /// The failure value after a status variable: (1), ("dead"), (+), (-)
    fn failure_value(&mut self, cmd: &str) -> Result<String, ParseError> {
        Ok(match self.next() {
            Some(Tok::Yes) => "(+)".to_string(),
            Some(Tok::No) => "(-)".to_string(),
            Some(Tok::Op("(")) => {
                let v = match self.next() {
                    Some(Tok::Num(n)) => n.to_string(),
                    Some(Tok::Str(s)) | Some(Tok::Ident(s)) => s,
                    Some(Tok::Op("-")) => match self.next() {
                        Some(Tok::Num(n)) => (-n).to_string(),
                        _ => return Err(self.err("expected the failure value, e.g. (1)")),
                    },
                    _ => return Err(self.err("expected the failure value, e.g. (1)")),
                };
                self.expect_op(")")?;
                v
            }
            _ => return Err(self.err(format!("{cmd} needs the failure value in brackets after the status variable, e.g. CENSORED (0)"))),
        })
    }

    /// GRAPH DATEONSET * ILL GRAPHTYPE="Epi Curve" INTERVAL="1 Hours" STRATAVAR=SEX TITLETEXT="..."
    fn graph(&mut self, line: usize) -> Result<Stmt, ParseError> {
        let mut g = GraphSpec { var: self.ident("the variable to graph")?, ..Default::default() };
        // further main variables (GRAPH AGE DOSE GRAPHTYPE="Scatter")
        while let Some(Token { tok: Tok::Ident(s), .. }) = self.peek() {
            if matches!(self.toks.get(self.pos + 1), Some(Token { tok: Tok::Op("="), .. })) {
                break;
            }
            g.more.push(s.clone());
            self.pos += 1;
        }
        if self.is_op("*") {
            self.pos += 1;
            g.by = Some(self.ident("the variable after '*'")?);
        }
        while !self.at_eol() {
            let name = match self.next() {
                Some(Tok::Ident(s)) => s.to_ascii_uppercase(),
                Some(t) => return Err(self.err(format!("unexpected {} in GRAPH", describe(&t)))),
                None => break,
            };
            if !self.is_op("=") {
                continue; // flags such as THREED alone
            }
            self.pos += 1;
            let value = match self.next() {
                Some(Tok::Str(s)) | Some(Tok::Ident(s)) => s,
                Some(Tok::Num(n)) => n.to_string(),
                Some(Tok::Yes) => "(+)".into(),
                Some(Tok::No) => "(-)".into(),
                _ => return Err(self.err(format!("{name} needs a value"))),
            };
            match name.as_str() {
                "REFERENCE" => g.growth.reference = value,
                "INDICATOR" => g.growth.indicator = value,
                "SEX" => g.growth.sex = value,
                "CHILD" => g.growth.child = value,
                "IDFIELD" => g.growth.id_field = value,
                "GRAPHTYPE" => g.kind = value,
                "STRATAVAR" => g.strata = Some(value),
                "TITLETEXT" => g.title = Some(value),
                "XTITLE" => g.x_title = Some(value),
                "YTITLE" => g.y_title = Some(value),
                "INTERVAL" => g.interval = Some(value),
                "STARTFROM" => g.start = Some(value),
                "WEIGHTVAR" => g.weight = Some(value),
                _ => {} // DATEFORMAT, THREED, TEMPLATE, ...: display only
            }
        }
        self.skip_newlines();
        if g.kind.is_empty() {
            return Err(
                self.err_at(line, "GRAPH needs GRAPHTYPE, e.g. GRAPHTYPE=\"Epi Curve\"".into())
            );
        }
        Ok(Stmt::Graph(g))
    }

    /// `::` (two ':' tokens)
    fn double_colon(&mut self) -> Result<(), ParseError> {
        self.expect_op(":")?;
        self.expect_op(":")
    }

    /// SUMMARIZE N::COUNT(), MeanAge::AVG(AGE) TO ByVillage STRATAVAR=VILLAGE
    fn summarize(&mut self, line: usize) -> Result<Stmt, ParseError> {
        let mut aggs = Vec::new();
        while !self.is_kw("TO") {
            if self.at_eol() {
                return Err(self.err_at(
                    line,
                    "SUMMARIZE needs TO and a table name, e.g. SUMMARIZE N::COUNT() TO Counts"
                        .into(),
                ));
            }
            if self.is_op(",") {
                self.pos += 1;
                continue;
            }
            let name = self.ident("a name for the result, e.g. N::COUNT()")?;
            self.double_colon()?;
            let func =
                self.ident("a function: COUNT, SUM, AVG, MIN, MAX, FIRST, LAST, STDEV, VAR")?;
            self.expect_op("(")?;
            let var = if self.is_op(")") { None } else { Some(self.ident("a variable")?) };
            self.expect_op(")")?;
            aggs.push(crate::combine::Aggregate { name, func, var });
        }
        self.pos += 1; // TO
        let to = self.ident("the table name after TO")?;
        let (mut strata, mut weight) = (Vec::new(), None);
        while !self.at_eol() {
            if self.is_kw("STRATAVAR") {
                self.pos += 1;
                self.expect_op("=")?;
                while matches!(self.peek(), Some(Token { tok: Tok::Ident(_), .. }))
                    && !self.is_kw("WEIGHTVAR")
                {
                    strata.push(self.ident("a variable")?);
                }
            } else if self.is_kw("WEIGHTVAR") {
                self.pos += 1;
                self.expect_op("=")?;
                weight = Some(self.ident("the weight variable")?);
            } else {
                return Err(self.err("expected STRATAVAR= or WEIGHTVAR= after the table name"));
            }
        }
        self.skip_newlines();
        if aggs.is_empty() {
            return Err(
                self.err_at(line, "SUMMARIZE needs at least one result, e.g. N::COUNT()".into())
            );
        }
        Ok(Stmt::Summarize { aggs, to, strata, weight })
    }

    /// MERGE {file}[:table] ID::ID [AND K::K] [APPEND|UPDATE];
    /// RELATE {file}[:table] ID::CASEID [ALL|MATCHING]
    fn merge_relate(&mut self, line: usize, merge: bool) -> Result<Stmt, ParseError> {
        let cmd = if merge { "MERGE" } else { "RELATE" };
        let source = match self.next() {
            Some(Tok::Brace(p)) | Some(Tok::Str(p)) => {
                let what = if self.is_op(":")
                    && !matches!(self.toks.get(self.pos + 1), Some(Token { tok: Tok::Op(":"), .. }))
                {
                    self.pos += 1;
                    Some(self.ident("a form or table name after ':'")?)
                } else {
                    None
                };
                Source { path: p, what, file: true }
            }
            Some(Tok::Ident(t)) => Source { path: t, what: None, file: false },
            _ => {
                return Err(
                    self.err_at(line, format!("{cmd} needs a file, e.g. {cmd} {{lab.csv}} ID::ID"))
                )
            }
        };
        let mut keys = Vec::new();
        let (mut mode, mut all) = (crate::combine::MergeMode::Both, true);
        while !self.at_eol() {
            if self.is_kw("AND") {
                self.pos += 1;
                continue;
            }
            if merge && (self.is_kw("APPEND") || self.is_kw("UPDATE")) {
                mode = if self.is_kw("APPEND") {
                    crate::combine::MergeMode::Append
                } else {
                    crate::combine::MergeMode::Update
                };
                self.pos += 1;
                continue;
            }
            if !merge && (self.is_kw("ALL") || self.is_kw("MATCHING")) {
                all = self.is_kw("ALL");
                self.pos += 1;
                continue;
            }
            let a = self.ident("a key: CURRENTFIELD::OTHERFIELD")?;
            self.double_colon()?;
            let b = self.ident("the other file's key field after ::")?;
            keys.push((a, b));
        }
        self.skip_newlines();
        // RELATE Members: a related form of the project read (Epi Info 7),
        // linked by the parent's GlobalRecordId and the child's FKEY
        if keys.is_empty() && !merge && !source.file {
            keys.push(("GlobalRecordId".to_string(), "FKEY".to_string()));
        }
        if keys.is_empty() {
            return Err(self
                .err_at(line, format!("{cmd} needs the key that links the records, e.g. ID::ID")));
        }
        Ok(if merge {
            Stmt::Merge { source, keys, mode }
        } else {
            Stmt::Relate { source, keys, all }
        })
    }

    /// WRITE REPLACE "Text" {out.csv} *
    /// WRITE APPEND "Epi7" {project.db}:Cases AGE SEX ILL
    /// WRITE "Text" {out.csv} * EXCEPT NAME
    fn write(&mut self, line: usize) -> Result<Stmt, ParseError> {
        let mode = if self.is_kw("REPLACE") || self.is_kw("APPEND") {
            match self.next() {
                Some(Tok::Ident(m)) => Some(m.to_ascii_uppercase()),
                _ => None,
            }
        } else {
            None
        };
        let format = match self.next() {
            Some(Tok::Str(f)) => f,
            _ => {
                return Err(self.err_at(
                    line,
                    "WRITE needs the format in quotes, e.g. WRITE REPLACE \"Text\" {out.csv} *"
                        .into(),
                ))
            }
        };
        let path = match self.next() {
            Some(Tok::Brace(p)) | Some(Tok::Str(p)) => p,
            _ => {
                return Err(
                    self.err_at(line, "WRITE needs the file in braces, e.g. {out.csv}".into())
                )
            }
        };
        let table = if self.is_op(":") {
            self.pos += 1;
            Some(self.ident("the table name after ':'")?)
        } else {
            None
        };
        let (mut vars, mut except) = (Vec::new(), Vec::new());
        let mut in_except = false;
        while !self.at_eol() {
            if self.is_op("*") {
                self.pos += 1;
                vars.push("*".to_string());
            } else if self.is_kw("EXCEPT") {
                self.pos += 1;
                in_except = true;
            } else {
                let v = self.ident("a variable to write")?;
                if in_except {
                    except.push(v)
                } else {
                    vars.push(v)
                }
            }
        }
        self.skip_newlines();
        if vars.is_empty() {
            return Err(self.err_at(line, "WRITE needs the variables, or * for all".into()));
        }
        Ok(Stmt::Write { mode, format, path, table, vars, except })
    }

    /// COXPH SURVIVAL_TIME = CLINIC (DOSE) PRISON * STATUS (1) [STRATAVAR=CLINIC] [PVALUE=95%]
    fn coxph(&mut self, line: usize) -> Result<Stmt, ParseError> {
        let time = self.ident("the survival time variable")?;
        self.expect_op("=")?;
        let (mut terms, mut time_fns) = (Vec::new(), Vec::new());
        while !self.is_op("*") {
            if self.at_eol() {
                return Err(self.err("COXPH needs '*' and the status variable after the terms, e.g. COXPH TIME = AGE * DIED (1)"));
            }
            terms.push(crate::TermSpec { vars: vec![self.base_term()?] });
            // AGE :LN(STIME): — a time function (extended Cox model)
            time_fns.push(if self.is_op(":") {
                self.pos += 1;
                let start = self.pos;
                let expr = self.expr()?;
                let text = tokens_text(&self.toks[start..self.pos]);
                if !self.is_op(":") {
                    return Err(
                        self.err("a COXPH time function ends with ':', e.g. AGE :LN(STIME):")
                    );
                }
                self.pos += 1;
                Some(crate::TimeFunction { expr, text })
            } else {
                None
            });
        }
        self.pos += 1; // '*'
        let status = self.ident("the status (censoring) variable")?;
        let failure = self.failure_value("COXPH")?;
        let (mut strata, mut confidence, mut weight) = (Vec::new(), 0.95, None);
        const OPTS: [&str; 9] = [
            "STRATAVAR",
            "PVALUE",
            "WEIGHTVAR",
            "TIMEUNIT",
            "GRAPHTYPE",
            "OUTTABLE",
            "GRAPH",
            "DIALOG",
            "SHOWOBSERVED",
        ];
        while !self.at_eol() {
            if self.is_kw("STRATAVAR") {
                self.pos += 1;
                self.expect_op("=")?;
                while !self.at_eol() && !OPTS.iter().any(|o| self.is_kw(o)) {
                    strata.push(self.ident("a stratum variable")?);
                }
            } else if self.is_kw("PVALUE") {
                self.pos += 2;
                let Some(Tok::Num(v)) = self.next() else {
                    return Err(self.err("PVALUE needs a confidence level, e.g. PVALUE=95%"));
                };
                let pct = self.is_op("%");
                if pct {
                    self.pos += 1;
                }
                confidence = if pct || v > 1.0 { v / 100.0 } else { v };
            } else if self.is_kw("WEIGHTVAR") {
                self.pos += 1;
                self.expect_op("=")?;
                weight = Some(self.ident("the weight variable")?);
            } else {
                self.pos += 1; // display options
            }
        }
        self.skip_newlines();
        if terms.is_empty() {
            return Err(self.err_at(line, "COXPH needs at least one term".into()));
        }
        Ok(Stmt::CoxPh { time, terms, time_fns, status, failure, strata, confidence, weight })
    }

    /// KMSURVIVAL SURVTIME = TREATMENT * CENSORED (0) [TIMEUNIT="weeks"] ...
    fn kmsurvival(&mut self, _line: usize) -> Result<Stmt, ParseError> {
        let time = self.ident("the survival time variable")?;
        self.expect_op("=")?;
        let group = self.ident("the group variable")?;
        self.expect_op("*")?;
        let status = self.ident("the status (censoring) variable")?;
        let failure = self.failure_value("KMSURVIVAL")?;
        // options: TIMEUNIT, GRAPHTYPE, TITLETEXT only change the display;
        let (mut weight, mut out) = (None, None);
        while !self.at_eol() {
            if self.is_kw("OUTTABLE")
                && matches!(self.toks.get(self.pos + 1), Some(Token { tok: Tok::Op("="), .. }))
            {
                self.pos += 2;
                out = Some(self.ident("the output table name")?);
                continue;
            }
            if self.is_kw("WEIGHTVAR")
                && matches!(self.toks.get(self.pos + 1), Some(Token { tok: Tok::Op("="), .. }))
            {
                self.pos += 2;
                weight = Some(self.ident("the weight variable")?);
                continue;
            }
            self.pos += 1;
        }
        self.skip_newlines();
        Ok(Stmt::KmSurvival { time, group, status, failure, weight, out })
    }

    /// VAR, or (VAR) to treat a number as categorical
    fn base_term(&mut self) -> Result<(String, bool), ParseError> {
        if self.is_op("(") {
            self.pos += 1;
            let v = self.ident("a variable")?;
            self.expect_op(")")?;
            Ok((v, true))
        } else {
            Ok((self.ident("a term (variable)")?, false))
        }
    }

    /// Skip the rest of the line (for unsupported commands and options).
    fn rest_of_line(&mut self) {
        while !self.at_eol() {
            self.pos += 1;
        }
        self.skip_newlines();
    }

    /// TYPEOUT's optional `(BOLD, ITALIC, UNDERLINE)` effects and
    /// `TEXTFONT colour size`. Anything else is kept as a note.
    fn typeout_style(&mut self) -> TypeoutStyle {
        let mut style = TypeoutStyle::default();
        while !self.at_eol() {
            if self.is_op("(") {
                self.pos += 1;
                while !self.at_eol() {
                    if self.is_op(",") {
                        self.pos += 1;
                        continue;
                    }
                    if self.is_op(")") {
                        self.pos += 1;
                        break;
                    }
                    match self.next() {
                        Some(Tok::Ident(word)) => {
                            let upper = word.to_ascii_uppercase();
                            match upper.as_str() {
                                "BOLD" | "ITALIC" | "UNDERLINE" => style.effects.push(upper),
                                _ => style
                                    .notes
                                    .push(format!("{word} is not a TYPEOUT effect; ignored")),
                            }
                        }
                        Some(t) => style
                            .notes
                            .push(format!("{} is not a TYPEOUT effect; ignored", describe(&t))),
                        None => break,
                    }
                }
            } else if self.is_kw("TEXTFONT") {
                self.pos += 1;
                let mut got = false;
                if matches!(self.peek().map(|t| &t.tok), Some(Tok::Ident(_) | Tok::Hex(_))) {
                    if let Some(Tok::Ident(s) | Tok::Hex(s)) = self.next() {
                        style.color = Some(s);
                        got = true;
                    }
                }
                if let Some(size) = self.typeout_size() {
                    style.size = Some(size);
                    got = true;
                }
                if !got {
                    style.notes.push("TEXTFONT needs a colour or a size".into());
                }
            } else {
                if let Some(t) = self.next() {
                    style.notes.push(format!("{} is not a TYPEOUT option; ignored", describe(&t)));
                }
            }
        }
        style
    }

    /// A whole-number font size, as written: 12, +2, -2.
    fn typeout_size(&mut self) -> Option<String> {
        let sign = match self.peek().map(|t| &t.tok) {
            Some(Tok::Op("+")) => {
                self.pos += 1;
                "+"
            }
            Some(Tok::Op("-")) => {
                self.pos += 1;
                "-"
            }
            _ => "",
        };
        match self.peek().map(|t| t.tok.clone()) {
            Some(Tok::Num(n)) if n.fract() == 0.0 => {
                self.pos += 1;
                Some(format!("{sign}{}", n as i64))
            }
            _ => {
                if !sign.is_empty() {
                    self.pos -= 1;
                }
                None
            }
        }
    }

    /// Statements until one of `stop` (e.g. ELSE, END) or the end.
    fn statements(&mut self, stop: &[&str]) -> Result<Vec<Located>, ParseError> {
        let mut out = Vec::new();
        self.skip_newlines();
        while self.peek().is_some() && !stop.iter().any(|s| self.is_kw(s)) {
            let line = self.line();
            out.push(Located { line, stmt: self.statement()? });
            self.skip_newlines();
        }
        Ok(out)
    }

    fn statement(&mut self) -> Result<Stmt, ParseError> {
        let line = self.line();
        let cmd = self.ident("a command")?;
        match cmd.to_ascii_uppercase().as_str() {
            "READ" if matches!(self.peek(), Some(Token { tok: Tok::Ident(_), .. })) => {
                let name = self.ident("a table name")?;
                self.rest_of_line();
                Ok(Stmt::ReadTable(name))
            }
            "EXECUTE" => {
                let wait = self.is_kw("WAITFOREXIT");
                if wait || self.is_kw("NOWAITFOREXIT") {
                    self.pos += 1;
                }
                let mut targets = Vec::new();
                let mut args = Vec::new();
                while !self.at_eol() {
                    match self.next() {
                        Some(Tok::Str(v) | Tok::Brace(v) | Tok::Ident(v) | Tok::Url(v)) => {
                            args.push(v)
                        }
                        Some(Tok::Num(v)) => args.push(v.to_string()),
                        Some(Tok::Op(";")) if !args.is_empty() => {
                            targets.push(std::mem::take(&mut args))
                        }
                        _ => return Err(self.err("Quote each path or program argument")),
                    }
                }
                if args.is_empty() {
                    return Err(self.err("EXECUTE needs a file or program"));
                }
                targets.push(args);
                self.skip_newlines();
                Ok(Stmt::Execute(crate::desktop::Launch { targets, wait }))
            }
            "PRINTOUT" => {
                let path = if self.at_eol() {
                    None
                } else {
                    match self.next() {
                        Some(Tok::Str(path) | Tok::Brace(path) | Tok::Ident(path)) => Some(path),
                        _ => return Err(self.err("Expected a report file name")),
                    }
                };
                self.end_line()?;
                Ok(Stmt::PrintOut(path))
            }
            "BEEP" => {
                self.end_line()?;
                Ok(Stmt::Beep)
            }
            "SUMMARIZE" => self.summarize(line),
            "DISPLAY" => {
                let what = self.ident("DBVARIABLES, TABLES or DBVIEWS")?.to_ascii_uppercase();
                if !matches!(what.as_str(), "DBVARIABLES" | "TABLES" | "DBVIEWS") {
                    return Err(
                        self.err_at(line, "DISPLAY needs DBVARIABLES, TABLES or DBVIEWS".into())
                    );
                }
                let is_outtable = |p: &Parser| {
                    p.is_kw("OUTTABLE")
                        && matches!(p.toks.get(p.pos + 1).map(|t| &t.tok), Some(Tok::Op("=")))
                };
                let mut filter = DisplayFilter::All;
                let mut file = None;
                if what == "DBVARIABLES" {
                    if self.is_kw("DEFINE") {
                        self.pos += 1;
                        filter = DisplayFilter::Define;
                    } else if self.is_kw("FIELDVAR") {
                        self.pos += 1;
                        filter = DisplayFilter::FieldVar;
                    } else if self.is_kw("LIST") {
                        self.pos += 1;
                        let mut vars = Vec::new();
                        while !self.at_eol() && !is_outtable(self) {
                            match self.next() {
                                Some(Tok::Ident(v)) => vars.push(v),
                                Some(t) => {
                                    return Err(self.err_at(
                                        line,
                                        format!("unexpected {} after LIST", describe(&t)),
                                    ))
                                }
                                None => break,
                            }
                        }
                        filter = DisplayFilter::List(vars);
                    } else {
                        let mut vars = Vec::new();
                        while !self.at_eol() && !is_outtable(self) {
                            match self.next() {
                                Some(Tok::Ident(v)) => vars.push(v),
                                Some(t) => {
                                    return Err(self.err_at(
                                        line,
                                        format!(
                                            "unexpected {} in DISPLAY DBVARIABLES",
                                            describe(&t)
                                        ),
                                    ))
                                }
                                None => break,
                            }
                        }
                        if !vars.is_empty() {
                            filter = DisplayFilter::List(vars);
                        }
                    }
                } else if !self.at_eol() && !is_outtable(self) {
                    match self.next() {
                        Some(Tok::Brace(p)) | Some(Tok::Str(p)) | Some(Tok::Ident(p)) => {
                            file = Some(p)
                        }
                        Some(t) => {
                            return Err(self.err_at(
                                line,
                                format!("unexpected {} in DISPLAY {what}", describe(&t)),
                            ))
                        }
                        None => {}
                    }
                }
                let mut out_table = None;
                if is_outtable(self) {
                    self.pos += 2;
                    out_table = Some(self.ident("the output table name")?);
                }
                self.end_line()?;
                Ok(Stmt::Display { what, filter, file, out_table })
            }
            "UNDEFINE" => {
                let names = if self.is_op("*") {
                    self.pos += 1;
                    vec!["*".to_string()]
                } else {
                    vec![self.ident("a variable to undefine")?]
                };
                self.rest_of_line();
                Ok(Stmt::Undefine(names))
            }
            "HIDE" | "UNHIDE" => {
                let hide = cmd.eq_ignore_ascii_case("HIDE");
                let mut except = false;
                if self.is_op("*") {
                    self.pos += 1;
                    if self.is_kw("EXCEPT") {
                        self.pos += 1;
                        except = true;
                    } else {
                        except = true; // * alone: all (except nothing)
                    }
                }
                let mut vars = Vec::new();
                while !self.at_eol() {
                    vars.push(self.ident("a variable")?);
                }
                self.skip_newlines();
                Ok(Stmt::Hide { vars, except, hide })
            }
            "MAP" => {
                let file = |p: &mut Self| -> Result<String, ParseError> {
                    match p.next() {
                        Some(Tok::Brace(f)) | Some(Tok::Str(f)) => Ok(f),
                        _ => Err(p.err_at(
                            line,
                            "MAP needs the map file in braces, e.g. :: {counties.kml}".into(),
                        )),
                    }
                };
                let stmt = if self.is_kw("POINTS") {
                    self.pos += 1;
                    let lat =
                        self.ident("the latitude variable, e.g. MAP POINTS LATITUDE LONGITUDE")?;
                    let lon = self.ident("the longitude variable after the latitude")?;
                    let mut group = None;
                    if self.is_op("*") {
                        self.pos += 1;
                        group = Some(self.ident("a variable to colour the points by")?);
                    }
                    let mut shapes = None;
                    if self.is_op(":") {
                        self.double_colon()?;
                        shapes = Some(file(self)?);
                    }
                    Stmt::MapPoints {
                        lat,
                        lon,
                        group,
                        shapes,
                        title: None,
                        background: false,
                        cluster: false,
                    }
                } else {
                    let agg = self.ident("COUNT, SUM, AVG, MIN or MAX, e.g. MAP COUNT(ID) COUNTY :: {counties.kml} : NAME")?;
                    if crate::map::Agg::parse(&agg).is_none() {
                        return Err(self.err_at(
                            line,
                            format!("MAP {agg}: use COUNT, SUM, AVG, MIN, MAX, or POINTS"),
                        ));
                    }
                    self.expect_op("(")?;
                    let var = if self.is_op("*") {
                        self.pos += 1;
                        "*".to_string()
                    } else {
                        self.ident("the variable inside the brackets")?
                    };
                    self.expect_op(")")?;
                    let key = self.ident("the variable naming each area, e.g. COUNTY")?;
                    self.double_colon()?;
                    let shapes = file(self)?;
                    self.expect_op(":")?;
                    let feature_key = match self.next() {
                        Some(Tok::Ident(k)) | Some(Tok::Str(k)) => k,
                        _ => return Err(self.err_at(line, "after the map file: the areas' attribute that matches the key, e.g. : NAME".into())),
                    };
                    let var = if var == "*" { key.clone() } else { var };
                    // the records on top: POINTS lat lon [* group]
                    let mut points = None;
                    if self.is_kw("POINTS") {
                        self.pos += 1;
                        let lat = self.ident("the latitude variable after POINTS")?;
                        let lon = self.ident("the longitude variable after the latitude")?;
                        let mut g = None;
                        if self.is_op("*") {
                            self.pos += 1;
                            g = Some(self.ident("a variable to colour the points by")?);
                        }
                        points = Some((lat, lon, g));
                    }
                    Stmt::MapAreas {
                        agg: agg.to_ascii_uppercase(),
                        var,
                        key,
                        shapes,
                        feature_key,
                        denominator: None,
                        title: None,
                        background: false,
                        points,
                    }
                };
                let (mut den, mut ttl, mut bg, mut cl) = (None, None, false, false);
                while !self.at_eol() {
                    let k = self.ident("an option (DENOMINATOR = var, TITLETEXT = \"...\", BACKGROUND = STREETS, CLUSTER)")?.to_ascii_uppercase();
                    if k == "RUNSILENT" {
                        continue;
                    }
                    if k == "CLUSTER" {
                        cl = true;
                        continue;
                    }
                    self.expect_op("=")?;
                    match (k.as_str(), self.next()) {
                        ("DENOMINATOR", Some(Tok::Ident(v))) => den = Some(v),
                        ("TITLETEXT", Some(Tok::Str(t))) => ttl = Some(t),
                        ("BACKGROUND", Some(Tok::Ident(v) | Tok::Str(v))) => {
                            bg = match v.to_ascii_uppercase().as_str() {
                                "STREETS" | "OPENSTREETMAP" | "OSM" | "ON" | "YES" => true,
                                "NONE" | "OFF" | "NO" => false,
                                _ => return Err(self.err_at(line, "BACKGROUND is STREETS (OpenStreetMap) or NONE".into())),
                            }
                        }
                        ("OUTTABLE" | "TEMPLATE", Some(_)) => {}
                        (k, _) => return Err(self.err_at(line, format!("MAP: {k} is not an option here (DENOMINATOR = var, TITLETEXT = \"...\")"))),
                    }
                }
                self.skip_newlines();
                Ok(match stmt {
                    Stmt::MapAreas { agg, var, key, shapes, feature_key, points, .. } => {
                        if cl && points.is_none() {
                            return Err(self.err_at(line, "CLUSTER goes with points (MAP POINTS …, or POINTS after a shaded map)".into()));
                        }
                        Stmt::MapAreas {
                            agg,
                            var,
                            key,
                            shapes,
                            feature_key,
                            denominator: den,
                            title: ttl,
                            background: bg,
                            points,
                        }
                    }
                    Stmt::MapPoints { lat, lon, group, shapes, .. } => {
                        if den.is_some() {
                            return Err(self.err_at(
                                line,
                                "DENOMINATOR goes with shaded areas, not points".into(),
                            ));
                        }
                        Stmt::MapPoints {
                            lat,
                            lon,
                            group,
                            shapes,
                            title: ttl,
                            background: bg,
                            cluster: cl,
                        }
                    }
                    other => other,
                })
            }
            "MATCH" => {
                let exposure =
                    self.ident("an exposure, e.g. MATCH EXPOSED CASE MATCHVAR = SETID")?;
                let outcome = self
                    .ident("an outcome (cases = Yes), e.g. MATCH EXPOSED CASE MATCHVAR = SETID")?;
                let mut match_vars = Vec::new();
                while !self.at_eol() {
                    if self.is_kw("MATCHVAR") {
                        self.pos += 1;
                        if self.is_op("=") {
                            self.pos += 1;
                        }
                        while !self.at_eol() && !self.is_kw("WEIGHTVAR") {
                            match_vars.push(self.ident("a matching variable")?);
                        }
                    } else if self.is_kw("WEIGHTVAR") {
                        return Err(self.err_at(
                            line,
                            "MATCH does not take WEIGHTVAR (each record is one person)".into(),
                        ));
                    } else {
                        return Err(self.err_at(
                            line,
                            "MATCH: after the outcome comes MATCHVAR = the set variable".into(),
                        ));
                    }
                }
                self.skip_newlines();
                if match_vars.is_empty() {
                    return Err(self.err_at(
                        line,
                        "MATCH needs MATCHVAR = the variable naming each matched set".into(),
                    ));
                }
                Ok(Stmt::Match { exposure, outcome, match_vars })
            }
            "DIALOG" => {
                let prompt =
                    match self.next() {
                        Some(Tok::Str(t)) => t,
                        _ => return Err(self.err_at(
                            line,
                            "DIALOG needs a message in quotes, e.g. DIALOG \"Year?\" YEAR NUMERIC"
                                .into(),
                        )),
                    };
                let mut title = None;
                let mut var = None;
                let mut kind = DialogKind::Message;
                if let Some(Token { tok: Tok::Ident(v), .. }) = self.peek() {
                    if !v.eq_ignore_ascii_case("TITLETEXT") {
                        var = Some(v.clone());
                        self.pos += 1;
                        kind = DialogKind::Number; // a variable alone: a number, as in Epi Info
                        let word = match self.peek() {
                            Some(Token { tok: Tok::Ident(w), .. })
                                if !w.eq_ignore_ascii_case("TITLETEXT") =>
                            {
                                Some(w.to_ascii_uppercase())
                            }
                            _ => None,
                        };
                        if let Some(w) = word {
                            self.pos += 1;
                            let word = w.to_ascii_uppercase();
                            kind = match word.as_str() {
                                "NUMERIC" => DialogKind::Number,
                                "TEXTINPUT" => DialogKind::Text,
                                "YN" => DialogKind::YesNo,
                                "DATEFORMAT" => DialogKind::Date,
                                "DATETIMEFORMAT" => DialogKind::DateTime,
                                "TIMEFORMAT" => DialogKind::Time,
                                "DBVARIABLES" => DialogKind::Variables,
                                "DBVIEWS" => DialogKind::Forms,
                                "DATABASES" | "READ" => DialogKind::File { write: false, extensions: Vec::new() },
                                "WRITE" => DialogKind::File { write: true, extensions: Vec::new() },
                                "DBVALUES" => {
                                    // DBVALUES table variable: the variable's values
                                    let a = self.ident("a table and a variable after DBVALUES")?;
                                    let b = match self.peek() {
                                        Some(Token { tok: Tok::Ident(b), .. }) if !b.eq_ignore_ascii_case("TITLETEXT") => {
                                            let b = b.clone();
                                            self.pos += 1;
                                            b
                                        }
                                        _ => a.clone(),
                                    };
                                    DialogKind::Values { table: a, variable: b }
                                }
                                _ => return Err(self.err_at(line, format!("DIALOG: unknown kind {word} (NUMERIC, TEXTINPUT, YN, DATEFORMAT, DBVALUES, DBVARIABLES, READ, WRITE or a list of \"choices\")"))),
                            };
                            // a mask or file filter in quotes
                            let filter = match self.peek() {
                                Some(Token { tok: Tok::Str(f), .. }) => {
                                    let f = f.clone();
                                    self.pos += 1;
                                    f
                                }
                                _ => String::new(),
                            };
                            if let DialogKind::File { write, .. } = &kind {
                                let extensions = if word == "DATABASES" {
                                    ["db", "sqlite", "mdb", "accdb", "prj"]
                                        .into_iter()
                                        .map(str::to_string)
                                        .collect()
                                } else {
                                    file_extensions(&filter)
                                };
                                kind = DialogKind::File { write: *write, extensions };
                            }
                        } else if let Some(Token { tok: Tok::Str(_), .. }) = self.peek() {
                            let mut choices = Vec::new();
                            while let Some(Token { tok: Tok::Str(c), .. }) = self.peek() {
                                choices.push(c.clone());
                                self.pos += 1;
                                if self.is_op(",") {
                                    self.pos += 1;
                                }
                            }
                            kind = DialogKind::Choice(choices);
                        }
                    }
                }
                if self.is_kw("TITLETEXT") {
                    self.pos += 1;
                    if self.is_op("=") {
                        self.pos += 1;
                    }
                    match self.next() {
                        Some(Tok::Str(t)) => title = Some(t),
                        _ => {
                            return Err(
                                self.err_at(line, "TITLETEXT needs a title in quotes".into())
                            )
                        }
                    }
                }
                self.skip_newlines();
                Ok(Stmt::Dialog { prompt, var, kind, title })
            }
            "SET" => {
                let mut opts = Vec::new();
                while !self.at_eol() {
                    let key = match self.next() {
                        Some(Tok::Ident(k)) => k.to_ascii_uppercase(),
                        Some(Tok::Yes) => "(+)".into(),
                        Some(Tok::No) => "(-)".into(),
                        Some(Tok::Missing) => "(.)".into(),
                        _ => {
                            return Err(self.err_at(
                                line,
                                "SET needs option = value, e.g. SET MISSING = ON".into(),
                            ))
                        }
                    };
                    if !self.is_op("=") {
                        return Err(self.err_at(
                            line,
                            format!("SET {key} needs = and a value, e.g. SET {key} = ON"),
                        ));
                    }
                    self.pos += 1;
                    let mut vals = Vec::new();
                    loop {
                        match self.next() {
                            Some(Tok::Ident(v)) | Some(Tok::Str(v)) => vals.push(v),
                            Some(Tok::Num(n)) => vals.push(n.to_string()),
                            _ => {
                                return Err(self.err_at(line, format!("SET {key} = needs a value")))
                            }
                        }
                        if self.is_op(",") {
                            self.pos += 1;
                        } else {
                            break;
                        }
                    }
                    opts.push((key, vals));
                }
                self.skip_newlines();
                Ok(Stmt::Set(opts))
            }
            "ROUTEOUT" => {
                let path = match self.next() {
                    Some(Tok::Brace(p)) | Some(Tok::Str(p)) => p,
                    _ => {
                        return Err(self.err_at(
                            line,
                            "ROUTEOUT needs a file, e.g. ROUTEOUT {results.html}".into(),
                        ))
                    }
                };
                let append = self.is_kw("APPEND");
                self.rest_of_line();
                Ok(Stmt::RouteOut { path, append })
            }
            "CLOSEOUT" => {
                self.rest_of_line();
                Ok(Stmt::CloseOut)
            }
            "HEADER" => {
                let level = match self.next() {
                    Some(Tok::Num(n)) => n as u32,
                    _ => {
                        return Err(self.err_at(
                            line,
                            "HEADER needs a level and text, e.g. HEADER 1 \"Outbreak report\""
                                .into(),
                        ))
                    }
                };
                let text = match self.next() {
                    Some(Tok::Str(t)) => t,
                    _ => return Err(self.err_at(line, "HEADER needs \"text\"".into())),
                };
                self.rest_of_line();
                Ok(Stmt::Header { level, text })
            }
            "RUNPGM" | "RUN" => {
                let first = match self.next() {
                    Some(Tok::Brace(p)) | Some(Tok::Str(p)) => p,
                    _ => return Err(self.err_at(line, "RUNPGM needs a program file or name, e.g. RUNPGM {clean.pgm} or RUNPGM \"Clean\"".into())),
                };
                // RUNPGM {project}:name runs a program saved in a project
                let which = if self.is_op(":") {
                    self.pos += 1;
                    let name = match self.next() {
                        Some(Tok::Str(n)) | Some(Tok::Ident(n)) | Some(Tok::Brace(n)) => n,
                        _ => return Err(self.err("expected the program name after ':'")),
                    };
                    RunPgm::Project { project: first, name }
                } else {
                    RunPgm::File(first)
                };
                self.rest_of_line();
                Ok(Stmt::RunPgm(which))
            }
            "QUIT" => {
                self.rest_of_line();
                Ok(Stmt::Quit)
            }
            "CANCEL" if self.is_kw("SORT") => {
                self.pos += 1;
                self.end_line()?;
                Ok(Stmt::CancelSort)
            }
            "DELETE" if self.is_kw("TABLES") => {
                self.pos += 1;
                let file_or_table = |p: &mut Self| match p.next() {
                    Some(Tok::Ident(v) | Tok::Str(v) | Tok::Brace(v)) => Ok(v),
                    _ => Err(p.err("Expected a file or table name")),
                };
                let first = file_or_table(self)?;
                let (path, name) = if self.is_op(":") {
                    self.pos += 1;
                    (Some(first), file_or_table(self)?)
                } else {
                    (None, first)
                };
                let silent = self.is_kw("RUNSILENT");
                let keep = self.is_kw("SAVEDATA");
                if silent || keep {
                    self.pos += 1;
                }
                self.end_line()?;
                Ok(Stmt::DeleteTable { path, name, silent, keep })
            }
            "DELETE"
                if matches!(self.peek().map(|t| &t.tok), Some(Tok::Str(_) | Tok::Brace(_)))
                    || (self.is_kw("FILE")
                        && matches!(
                            self.toks.get(self.pos + 1).map(|t| &t.tok),
                            Some(Tok::Brace(_) | Tok::Str(_) | Tok::Ident(_))
                        ))
                    || (matches!(self.peek().map(|t| &t.tok), Some(Tok::Ident(name)) if name.contains('.'))
                        && matches!(
                            self.toks.get(self.pos + 1).map(|t| &t.tok),
                            None | Some(Tok::Newline) | Some(Tok::Ident(_))
                        )) =>
            {
                if self.is_kw("FILE") {
                    self.pos += 1;
                }
                let Some(Tok::Str(file) | Tok::Brace(file) | Tok::Ident(file)) = self.next() else {
                    return Err(self.err("Quote the file name or pattern"));
                };
                let silent = self.is_kw("RUNSILENT");
                if silent {
                    self.pos += 1;
                }
                self.end_line()?;
                Ok(Stmt::DeleteFile(file, silent))
            }
            "DELETE" | "UNDELETE" => {
                let del = cmd.eq_ignore_ascii_case("DELETE");
                let cond = if self.is_op("*") {
                    self.pos += 1;
                    None
                } else {
                    Some(self.expr()?)
                };
                let (mut permanent, mut silent, mut savedata) = (false, false, false);
                while !self.at_eol() {
                    if self.is_kw("PERMANENT") {
                        permanent = true;
                    } else if self.is_kw("RUNSILENT") {
                        silent = true;
                    } else if self.is_kw("SAVEDATA") {
                        savedata = true;
                    }
                    self.pos += 1;
                }
                self.skip_newlines();
                Ok(if del {
                    Stmt::Delete { cond, permanent, silent, savedata }
                } else {
                    Stmt::Undelete(cond)
                })
            }
            "MERGE" | "RELATE" => self.merge_relate(line, cmd.eq_ignore_ascii_case("MERGE")),
            "READ" => {
                let path = match self.next() {
                    Some(Tok::Brace(s)) | Some(Tok::Str(s)) => s,
                    _ => {
                        return Err(self.err_at(
                            line,
                            "READ needs a file, e.g. READ {Sample.mdb}:Oswego".into(),
                        ))
                    }
                };
                let what = if self.is_op(":") {
                    self.pos += 1;
                    // a name with spaces: [Pct Uninsured] or "Pct Uninsured"
                    if let Some(Token { tok: Tok::Str(s), .. }) = self.peek() {
                        let s = s.clone();
                        self.pos += 1;
                        Some(s)
                    } else {
                        Some(self.ident("a form or table name after ':'")?)
                    }
                } else {
                    None
                };
                self.rest_of_line(); // e.g. file options
                Ok(Stmt::Read { path, what, line })
            }
            "SELECT" => {
                let e = if self.at_eol() { None } else { Some(self.expr()?) };
                self.end_line()?;
                Ok(Stmt::Select(e))
            }
            "CANCEL" if self.is_kw("SELECT") => {
                self.pos += 1;
                self.end_line()?;
                Ok(Stmt::Select(None))
            }
            "DEFINE" => {
                let name = self.ident("a variable name")?;
                if self.is_kw("GROUPVAR") {
                    self.pos += 1;
                    let mut fields = vec![self.ident("a group member")?];
                    while !self.at_eol() {
                        fields.push(self.ident("a group member")?);
                    }
                    self.skip_newlines();
                    return Ok(Stmt::DefineGroup { name, fields });
                }
                if self.is_kw("DLLOBJECT") {
                    self.pos += 1;
                    let Some(Tok::Str(class)) = self.next() else {
                        return Err(self.err("Expected a quoted object name"));
                    };
                    self.end_line()?;
                    return Ok(Stmt::DefineObject { name, class });
                }
                // optional scope, then type; then either an optional prompt
                // ("text" or (text)) or an expression after '='.
                let scope = if self.is_kw("STANDARD") {
                    self.pos += 1;
                    DefineScope::Standard
                } else if self.is_kw("GLOBAL") {
                    self.pos += 1;
                    DefineScope::Global
                } else if self.is_kw("PERMANENT") {
                    self.pos += 1;
                    DefineScope::Permanent
                } else {
                    DefineScope::Standard
                };
                let kind = match self.peek() {
                    Some(Token { tok: Tok::Ident(s), .. }) => Some(s.to_ascii_uppercase()),
                    _ => None,
                };
                if kind.is_some() {
                    self.pos += 1;
                }
                // optional prompt after the type
                if matches!(self.peek(), Some(Token { tok: Tok::Str(_), .. })) {
                    self.pos += 1;
                } else if self.is_op("(") {
                    while !self.at_eol() {
                        if matches!(self.next(), Some(Tok::Op(")"))) {
                            break;
                        }
                    }
                }
                if self.is_op("=") {
                    self.pos += 1;
                    let expr = self.expr()?;
                    self.end_line()?;
                    Ok(Stmt::Define { name, kind, scope, expr: Some(expr) })
                } else {
                    self.rest_of_line();
                    Ok(Stmt::Define { name, kind, scope, expr: None })
                }
            }
            "ASSIGN" | "LET" => {
                let name = self.ident("a variable name")?;
                self.expect_op("=")?;
                let expr = self.expr()?;
                self.end_line()?;
                Ok(Stmt::Assign { name, expr })
            }
            "IF" => {
                let cond = self.expr()?;
                if !self.is_kw("THEN") {
                    return Err(self.err("expected THEN"));
                }
                self.pos += 1;
                let then = self.statements(&["ELSE", "END"])?;
                let otherwise = if self.is_kw("ELSE") {
                    self.pos += 1;
                    self.statements(&["END"])?
                } else {
                    Vec::new()
                };
                if !self.is_kw("END") {
                    return Err(self.err_at(line, "IF ... THEN has no END".into()));
                }
                self.pos += 1;
                if self.is_kw("IF") {
                    self.pos += 1; // tolerate "END IF"
                }
                self.end_line()?;
                Ok(Stmt::If { cond, then, otherwise })
            }
            "RECODE" => {
                let from = self.ident("the variable to recode")?;
                if !self.is_kw("TO") {
                    return Err(self.err("expected TO"));
                }
                self.pos += 1;
                let to = self.ident("the new variable")?;
                self.skip_newlines();
                let mut rules = Vec::new();
                while !self.is_kw("END") {
                    if self.peek().is_none() {
                        return Err(self.err_at(line, "RECODE has no END".into()));
                    }
                    let lhs = if self.is_kw("ELSE") {
                        self.pos += 1;
                        RecodeFrom::Else
                    } else {
                        let lo = self.recode_bound("LOVALUE")?;
                        if self.is_op("-") {
                            self.pos += 1;
                            let hi = self.recode_bound("HIVALUE")?;
                            RecodeFrom::Range(lo, hi)
                        } else {
                            RecodeFrom::Value(lo.ok_or_else(|| {
                                self.err("LOVALUE needs a range, e.g. LOVALUE - 10")
                            })?)
                        }
                    };
                    self.expect_op("=")?;
                    rules.push((lhs, self.expr()?));
                    self.end_line()?;
                }
                self.pos += 1; // END
                self.end_line()?;
                Ok(Stmt::Recode { from, to, rules })
            }
            "FREQ" => self.analysis(line, "FREQ"),
            "TABLES" => self.analysis(line, "TABLES"),
            "MEANS" => self.analysis(line, "MEANS"),
            "LOGISTIC" => self.model(line, "LOGISTIC"),
            "REGRESS" => self.model(line, "REGRESS"),
            "KMSURVIVAL" => self.kmsurvival(line),
            "COXPH" => self.coxph(line),
            "WRITE" => self.write(line),
            "GRAPH" => self.graph(line),
            "LIST" => {
                let (mut vars, _opts) = self.vars_and_options()?;
                vars.retain(|v| !v.eq_ignore_ascii_case("GRIDTABLE"));
                let mut except = Vec::new();
                if let Some(i) = vars.iter().position(|v| v.eq_ignore_ascii_case("EXCEPT")) {
                    if i != 1 || vars[0] != "*" || vars.len() < 3 {
                        return Err(self
                            .err_at(line, "use LIST * EXCEPT followed by variable names".into()));
                    }
                    except = vars.split_off(2);
                    vars.pop();
                }
                Ok(Stmt::List { vars, except })
            }
            "SORT" => {
                let mut keys = Vec::new();
                while !self.at_eol() {
                    let name = self.ident("a variable to sort by")?;
                    let desc = self.is_kw("DESCENDING") || self.is_kw("DESC");
                    if desc || self.is_kw("ASCENDING") || self.is_kw("ASC") {
                        self.pos += 1;
                    }
                    keys.push((name, desc));
                }
                self.skip_newlines();
                Ok(Stmt::Sort { keys })
            }
            "TYPEOUT" => {
                let stmt = match self.next() {
                    Some(Tok::Brace(p)) => {
                        let style = self.typeout_style();
                        Stmt::TypeoutFile { path: p, style }
                    }
                    Some(Tok::Str(text)) => {
                        let style = self.typeout_style();
                        Stmt::Typeout { text, style }
                    }
                    _ => return Err(self.err_at(line, "TYPEOUT needs \"text\" or {file}".into())),
                };
                self.skip_newlines();
                Ok(stmt)
            }
            _ => {
                self.rest_of_line();
                // block commands of unsupported kinds would need their END; none in the first set
                Ok(Stmt::Unsupported { command: cmd.to_ascii_uppercase(), line })
            }
        }
    }

    fn recode_bound(&mut self, open_kw: &str) -> Result<Option<Expr>, ParseError> {
        if self.is_kw(open_kw) {
            self.pos += 1;
            return Ok(None);
        }
        Ok(Some(self.unary()?))
    }

    /// Variable names, with STRATAVAR=x (other NAME=value options ignored).
    /// Variables, then NAME=value options (names upper-cased).
    fn vars_and_options(&mut self) -> Result<(Vec<String>, Vec<(String, String)>), ParseError> {
        let (mut vars, mut opts) = (Vec::new(), Vec::new());
        while !self.at_eol() {
            if self.is_op("*") {
                self.pos += 1;
                vars.push("*".into());
                continue;
            }
            let name = self.ident("a variable name")?;
            if self.is_op("=") {
                self.pos += 1;
                let value = match self.next() {
                    Some(Tok::Ident(s)) | Some(Tok::Str(s)) | Some(Tok::Brace(s)) => s,
                    Some(Tok::Num(n)) => n.to_string(),
                    _ => return Err(self.err(format!("expected a value after {name}="))),
                };
                opts.push((name.to_ascii_uppercase(), value));
            } else {
                vars.push(name);
            }
        }
        self.skip_newlines();
        Ok((vars, opts))
    }

    /// FREQ / TABLES / MEANS: the plain statement, its complex-sample form
    /// (PSUVAR=), or a note for weights alone (not run yet).
    fn analysis(&mut self, line: usize, cmd: &str) -> Result<Stmt, ParseError> {
        let (vars, opts) = self.vars_and_options()?;
        let opt = |n: &str| opts.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone());
        let (strata, weight, psu) = (opt("STRATAVAR"), opt("WEIGHTVAR"), opt("PSUVAR"));
        let design = psu.map(|psu| crate::complex::SurveySpec {
            psu,
            strata: strata.clone(),
            weight: weight.clone(),
        });
        // without PSUVAR, WEIGHTVAR counts records (frequency weights)
        let fweight = if design.is_none() { weight.clone() } else { None };
        match cmd {
            "FREQ" => {
                let mut vars = vars;
                let mut except = Vec::new();
                if let Some(i) = vars.iter().position(|v| v.eq_ignore_ascii_case("EXCEPT")) {
                    if i != 1 || vars[0] != "*" || vars.len() < 3 {
                        return Err(self
                            .err_at(line, "use FREQ * EXCEPT followed by variable names".into()));
                    }
                    except = vars.split_off(2);
                    vars.pop();
                }
                Ok(match design {
                    Some(d) => Stmt::CsFreq { vars, except, design: d },
                    None => Stmt::Freq { vars, except, strata, weight: fweight },
                })
            }
            "TABLES" => match (&vars[..], design) {
                ([e, o], Some(d)) => {
                    Ok(Stmt::CsTables { exposure: e.clone(), outcome: o.clone(), design: d })
                }
                (_, Some(_)) => Err(self
                    .err_at(line, "TABLES with PSUVAR takes one exposure and one outcome".into())),
                // the last variable is the outcome; each one before it is an exposure
                ([e, rest @ .., o], None) => Ok(Stmt::Tables {
                    exposure: e.clone(),
                    outcome: o.clone(),
                    strata,
                    weight: fweight,
                    more: rest.to_vec(),
                }),
                _ => Err(self.err_at(line, "TABLES needs an exposure and an outcome".into())),
            },
            _ => {
                let (var, by) = match &vars[..] {
                    [v] => (v.clone(), None),
                    [v, b] => (v.clone(), Some(b.clone())),
                    _ => {
                        return Err(self.err_at(
                            line,
                            "MEANS needs a variable and, optionally, a grouping variable".into(),
                        ))
                    }
                };
                Ok(match design {
                    Some(d) => Stmt::CsMeans { var, by, design: d },
                    None => Stmt::Means { var, by, weight: fweight, strata, out: opt("OUTTABLE") },
                })
            }
        }
    }

    // Expressions, lowest precedence first: OR/XOR, AND, NOT, comparison, &,
    // + -, * / MOD, ^, unary minus, atoms.
    pub fn expr(&mut self) -> Result<Expr, ParseError> {
        let mut l = self.and()?;
        loop {
            let op = if self.is_kw("OR") {
                BinOp::Or
            } else if self.is_kw("XOR") {
                BinOp::Xor
            } else {
                return Ok(l);
            };
            self.pos += 1;
            l = Expr::Bin(op, Box::new(l), Box::new(self.and()?));
        }
    }
    fn and(&mut self) -> Result<Expr, ParseError> {
        let mut l = self.not()?;
        while self.is_kw("AND") {
            self.pos += 1;
            l = Expr::Bin(BinOp::And, Box::new(l), Box::new(self.not()?));
        }
        Ok(l)
    }
    fn not(&mut self) -> Result<Expr, ParseError> {
        if self.is_kw("NOT") {
            self.pos += 1;
            return Ok(Expr::Not(Box::new(self.not()?)));
        }
        self.compare()
    }
    fn compare(&mut self) -> Result<Expr, ParseError> {
        let l = self.concat()?;
        let op = match self.peek().map(|t| &t.tok) {
            Some(Tok::Op("=")) => BinOp::Eq,
            Some(Tok::Op("<>")) => BinOp::Ne,
            Some(Tok::Op("<")) => BinOp::Lt,
            Some(Tok::Op("<=")) => BinOp::Le,
            Some(Tok::Op(">")) => BinOp::Gt,
            Some(Tok::Op(">=")) => BinOp::Ge,
            _ if self.is_kw("LIKE") => BinOp::Like,
            _ => return Ok(l),
        };
        self.pos += 1;
        Ok(Expr::Bin(op, Box::new(l), Box::new(self.concat()?)))
    }
    fn concat(&mut self) -> Result<Expr, ParseError> {
        let mut l = self.add()?;
        while self.is_op("&") {
            self.pos += 1;
            l = Expr::Bin(BinOp::Concat, Box::new(l), Box::new(self.add()?));
        }
        Ok(l)
    }
    fn add(&mut self) -> Result<Expr, ParseError> {
        let mut l = self.mul()?;
        loop {
            let op = if self.is_op("+") {
                BinOp::Add
            } else if self.is_op("-") {
                BinOp::Sub
            } else {
                return Ok(l);
            };
            self.pos += 1;
            l = Expr::Bin(op, Box::new(l), Box::new(self.mul()?));
        }
    }
    fn mul(&mut self) -> Result<Expr, ParseError> {
        let mut l = self.pow()?;
        loop {
            let op = if self.is_op("*") {
                BinOp::Mul
            } else if self.is_op("/") {
                BinOp::Div
            } else if self.is_kw("MOD") {
                BinOp::Mod
            } else {
                return Ok(l);
            };
            self.pos += 1;
            l = Expr::Bin(op, Box::new(l), Box::new(self.pow()?));
        }
    }
    fn pow(&mut self) -> Result<Expr, ParseError> {
        let base = self.unary()?;
        if self.is_op("^") {
            self.pos += 1;
            return Ok(Expr::Bin(BinOp::Pow, Box::new(base), Box::new(self.pow()?)));
        }
        Ok(base)
    }
    fn unary(&mut self) -> Result<Expr, ParseError> {
        if self.is_op("-") {
            self.pos += 1;
            return Ok(Expr::Neg(Box::new(self.unary()?)));
        }
        if self.is_op("+") {
            self.pos += 1;
        }
        self.atom()
    }
    fn atom(&mut self) -> Result<Expr, ParseError> {
        match self.next() {
            Some(Tok::Num(n)) => Ok(Expr::Num(n)),
            Some(Tok::Str(s)) => Ok(Expr::Str(s)),
            Some(Tok::Missing) => Ok(Expr::Missing),
            Some(Tok::Yes) => Ok(Expr::Yes),
            Some(Tok::No) => Ok(Expr::No),
            Some(Tok::Op("(")) => {
                let e = self.expr()?;
                self.expect_op(")")?;
                Ok(e)
            }
            Some(Tok::Ident(mut name)) => {
                if self.is_op("!") {
                    self.pos += 1;
                    name = format!("{name}!{}", self.ident("an object method")?);
                    if !self.is_op("(") {
                        return Ok(Expr::Call(name.to_ascii_uppercase(), Vec::new()));
                    }
                }
                if self.is_op("(") {
                    self.pos += 1;
                    let mut args = Vec::new();
                    if !self.is_op(")") {
                        loop {
                            args.push(self.expr()?);
                            if self.is_op(",") {
                                self.pos += 1;
                            } else {
                                break;
                            }
                        }
                    }
                    self.expect_op(")")?;
                    Ok(Expr::Call(name.to_ascii_uppercase(), args))
                } else {
                    Ok(Expr::Var(name))
                }
            }
            other => {
                self.pos -= 1;
                Err(self.err(match other {
                    Some(t) => format!("expected a value, found {}", describe(&t)),
                    None => "expected a value, found the end of the program".into(),
                }))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_typical_program() {
        let src = r#"
* Oswego outbreak
READ {Sample.mdb}:Oswego
DEFINE Incubation NUMERIC
ASSIGN Incubation = HOURS(TIMESUPPER, DATEONSET)   // hours
IF AGE < 18 THEN
    ASSIGN Group = "Child"
ELSE
    ASSIGN Group = "Adult"
END
RECODE AGE TO AgeGroup
    LOVALUE - 17 = "0-17"
    18 - HIVALUE = "18+"
    ELSE = (.)
END
SELECT ILL = (+) AND NOT (SEX = "Male")
FREQ ILL SEX STRATAVAR=SEX
TABLES VANILLA ILL
MEANS AGE ILL
MISSINGCOMMAND /* not yet */
TYPEOUT "Done"
"#;
        let p = parse(src).unwrap();
        assert_eq!(p.len(), 11);
        assert!(
            matches!(&p[0].stmt, Stmt::Read { path, what: Some(w), .. } if path == "Sample.mdb" && w == "Oswego")
        );
        assert!(
            matches!(&p[2].stmt, Stmt::Assign { name, expr: Expr::Call(f, a) } if name == "Incubation" && f == "HOURS" && a.len() == 2)
        );
        assert!(
            matches!(&p[3].stmt, Stmt::If { then, otherwise, .. } if then.len() == 1 && otherwise.len() == 1)
        );
        assert!(
            matches!(&p[4].stmt, Stmt::Recode { rules, .. } if rules.len() == 3 && rules[0].0 == RecodeFrom::Range(None, Some(Expr::Num(17.0))))
        );
        assert!(
            matches!(&p[6].stmt, Stmt::Freq { vars, strata: Some(s), .. } if vars.len() == 2 && s == "SEX")
        );
        assert!(
            matches!(&p[9].stmt, Stmt::Unsupported { command, line: 20 } if command == "MISSINGCOMMAND")
        );
    }

    #[test]
    fn precedence_and_errors() {
        let p = parse("ASSIGN x = 1 + 2 * 3 ^ 2\n").unwrap();
        let Stmt::Assign { expr, .. } = &p[0].stmt else { panic!() };
        // 1 + (2 * (3 ^ 2))
        assert!(
            matches!(expr, Expr::Bin(BinOp::Add, _, r) if matches!(**r, Expr::Bin(BinOp::Mul, _, _)))
        );
        let e = parse("IF x > 1 THEN\n  ASSIGN y = 2\n").unwrap_err();
        assert_eq!((e.line, e.message.as_str()), (1, "IF ... THEN has no END"));
        assert_eq!(
            parse("ASSIGN y = (1 + \n").unwrap_err().to_string(),
            "line 2: expected a value, found end of line"
        );
    }

    #[test]
    fn parses_define_scopes() {
        let p = parse("DEFINE X GLOBAL NUMERIC\nDEFINE Y PERMANENT TEXTINPUT\nDEFINE Z STANDARD NUMERIC\nDEFINE W NUMERIC\n").unwrap();
        assert!(
            matches!(&p[0].stmt, Stmt::Define { name, kind: Some(k), scope: DefineScope::Global, .. } if name == "X" && k == "NUMERIC")
        );
        assert!(
            matches!(&p[1].stmt, Stmt::Define { name, kind: Some(k), scope: DefineScope::Permanent, .. } if name == "Y" && k == "TEXTINPUT")
        );
        assert!(
            matches!(&p[2].stmt, Stmt::Define { name, kind: Some(k), scope: DefineScope::Standard, .. } if name == "Z" && k == "NUMERIC")
        );
        assert!(
            matches!(&p[3].stmt, Stmt::Define { name, kind: Some(k), scope: DefineScope::Standard, .. } if name == "W" && k == "NUMERIC")
        );
    }

    #[test]
    fn parses_typeout_formatting_options() {
        let p = parse(
            "TYPEOUT \"Hi\"\n\
             TYPEOUT \"Hi\" (BOLD, ITALIC, UNDERLINE)\n\
             TYPEOUT \"Hi\" TEXTFONT RED 12\n\
             TYPEOUT \"Hi\" (BOLD) TEXTFONT #FF0000 +2\n\
             TYPEOUT \"Hi\" (STRIKEOUT)\n\
             TYPEOUT {note.txt} (ITALIC) TEXTFONT BLUE -1\n",
        )
        .unwrap();
        fn effects(s: &TypeoutStyle) -> Vec<&str> {
            s.effects.iter().map(String::as_str).collect()
        }
        assert!(
            matches!(&p[0].stmt, Stmt::Typeout { text, style } if text == "Hi" && effects(style).is_empty() && style.color.is_none() && style.size.is_none())
        );
        assert!(
            matches!(&p[1].stmt, Stmt::Typeout { text, style } if text == "Hi" && effects(style) == ["BOLD", "ITALIC", "UNDERLINE"])
        );
        assert!(
            matches!(&p[2].stmt, Stmt::Typeout { text, style } if text == "Hi" && style.color.as_deref() == Some("RED") && style.size.as_deref() == Some("12"))
        );
        assert!(
            matches!(&p[3].stmt, Stmt::Typeout { text, style } if text == "Hi" && effects(style) == ["BOLD"] && style.color.as_deref() == Some("#FF0000") && style.size.as_deref() == Some("+2"))
        );
        assert!(
            matches!(&p[4].stmt, Stmt::Typeout { text, style } if text == "Hi" && effects(style).is_empty() && style.notes == ["STRIKEOUT is not a TYPEOUT effect; ignored".to_string()])
        );
        assert!(
            matches!(&p[5].stmt, Stmt::TypeoutFile { path, style } if path == "note.txt" && effects(style) == ["ITALIC"] && style.color.as_deref() == Some("BLUE") && style.size.as_deref() == Some("-1"))
        );
    }
}

/// Source text of a token run, for output labels: `LN(STIME)`, `STIME - 10`.
fn tokens_text(toks: &[Token]) -> String {
    let mut out = String::new();
    for t in toks {
        match &t.tok {
            Tok::Op(o @ ("(" | ")")) => out.push_str(o),
            Tok::Op(",") => out.push_str(", "),
            Tok::Op(o) => out.push_str(&format!(" {o} ")),
            Tok::Ident(v) => out.push_str(v),
            Tok::Num(v) => out.push_str(&v.to_string()),
            other => out.push_str(&describe(other)),
        }
    }
    out.trim().to_string()
}
