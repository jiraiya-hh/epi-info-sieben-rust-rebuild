//! Epi Info 7's check code, run during entry (user guide, ch. 3;
//! `Epi.Core.EnterInterpreter`). Projects made in Epi Info carry it in
//! `metaViews.CheckCode`; this reads it and runs it as Epi Info does:
//!
//! - `Record Before` when a record opens, `Record After` when it is saved;
//! - `Page Before` / `After` when a page is shown / left;
//! - `Field Before` / `After` when the cursor enters / leaves a field, and
//!   `Click` when a box, option or list is chosen.
//!
//! Commands run: IF … THEN … ELSE … END(-IF), ASSIGN, CLEAR, ENABLE,
//! DISABLE, HIDE, UNHIDE, HIGHLIGHT, UNHIGHLIGHT, GOTO, DIALOG (a message or a question),
//! DEFINE and QUIT. Anything else (GEOCODE) is listed,
//! not run, so the designer can say what is missing. Expressions are the
//! Analysis language's (same functions, `(+)` `(-)` `(.)`).
//!
//! Rules made in our own designer are written to check code too
//! (`Project::write_check_code`), but Enter runs them from `metaRules`;
//! this module runs only code that is not ours.

use epi_analysis::program::{eval, parse_expr, DefineScope, Expr, Val};
use epi_data::{Column, ColumnData, Dataset};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    Before,
    After,
    Click,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    /// The form, when it opens (`Form` / `View` Before).
    Form,
    Record,
    /// A subroutine (`Sub name`), run by CALL.
    Sub(String),
    /// A page by name.
    Page(String),
    Field(String),
}

#[derive(Debug, Clone)]
pub struct Define {
    pub name: String,
    pub scope: DefineScope,
    pub kind: Option<String>,
    pub expr: Option<Expr>,
}

#[derive(Debug, Clone)]
pub enum Stmt {
    If {
        cond: Expr,
        then: Vec<Stmt>,
        otherwise: Vec<Stmt>,
    },
    Assign {
        field: String,
        expr: Expr,
    },
    Define(Define),
    Execute(epi_analysis::desktop::Launch),
    Beep,
    AutoSearch(Vec<String>),
    Clear(Vec<String>),
    Enable(Vec<String>, bool),
    Hide(Vec<String>, bool),
    Highlight(Vec<String>, bool),
    /// A field, or a page (`[Page name]` or its number).
    Goto(String),
    Dialog {
        text: String,
        title: String,
    },
    /// DIALOG asking for a value: the block waits for the answer.
    Ask(Ask),
    /// QUIT: close the form the way closing the window does.
    Quit,
    /// Run a subroutine.
    Call(String),
    /// NEWRECORD, SAVE-RECORD, GOTOFORM name: done by Enter after the block.
    NewRecord,
    SaveRecord,
    GotoForm(String),
    /// A command this rebuild does not run yet (its first word).
    Skipped(String),
}

/// A DIALOG question (CDC's GuiMediator.Dialog with a variable).
#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    /// The field or DEFINEd variable that gets the answer.
    pub var: String,
    pub prompt: String,
    pub title: String,
    pub kind: AskKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AskKind {
    Text,
    Number,
    YesNo,
    Date,
    /// Pick one of these.
    Choice(Vec<String>),
}

/// A question waiting for its answer, and the statements to run after it.
#[derive(Debug, Clone)]
pub struct Pending {
    pub ask: Ask,
    pub rest: Vec<Stmt>,
}

impl PartialEq for Pending {
    fn eq(&self, other: &Self) -> bool {
        self.ask == other.ask
    }
}

#[derive(Debug, Clone)]
pub struct Block {
    pub scope: Scope,
    pub when: When,
    pub body: Vec<Stmt>,
}

#[derive(Debug, Clone, Default)]
pub struct Program {
    pub objects: epi_analysis::program::portable::Objects,
    pub blocks: Vec<Block>,
    /// Variables made by DEFINE (they hold values, not stored).
    pub defines: Vec<Define>,
    /// Lines that could not be read (line, why).
    pub problems: Vec<String>,
}

impl Program {
    /// The commands not run, once each, e.g. ["GEOCODE"].
    pub fn skipped(&self) -> Vec<String> {
        fn walk(b: &[Stmt], out: &mut Vec<String>) {
            for s in b {
                match s {
                    Stmt::Skipped(w) if !out.contains(w) => out.push(w.clone()),
                    Stmt::If { then, otherwise, .. } => {
                        walk(then, out);
                        walk(otherwise, out);
                    }
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        for b in &self.blocks {
            walk(&b.body, &mut out);
        }
        out
    }

    fn block(&self, scope: &Scope, when: When) -> Option<&Block> {
        self.blocks.iter().find(|b| b.when == when && same_scope(&b.scope, scope))
    }
}

fn same_scope(a: &Scope, b: &Scope) -> bool {
    match (a, b) {
        (Scope::Record, Scope::Record) | (Scope::Form, Scope::Form) => true,
        (Scope::Page(x), Scope::Page(y))
        | (Scope::Field(x), Scope::Field(y))
        | (Scope::Sub(x), Scope::Sub(y)) => x.eq_ignore_ascii_case(y),
        _ => false,
    }
}

/// Drop a `//` comment (not inside quotes).
fn strip_comment(line: &str) -> &str {
    let mut quoted = false;
    let b = line.as_bytes();
    for k in 0..b.len() {
        match b[k] {
            b'"' => quoted = !quoted,
            // `//` starts a comment, except in an unquoted web address (http://…)
            b'/' if !quoted && b.get(k + 1) == Some(&b'/') && !(k > 0 && b[k - 1] == b':') => {
                return &line[..k]
            }
            _ => {}
        }
    }
    line
}

/// `[Page name]` or `Name` → the name.
fn unbracket(s: &str) -> String {
    s.trim().trim_start_matches('[').trim_end_matches(']').trim().to_string()
}

/// Field names after a command: spaces or commas, brackets allowed.
fn names(rest: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_br = false;
    for ch in rest.chars() {
        match ch {
            '[' => in_br = true,
            ']' => in_br = false,
            ' ' | '\t' | ',' if !in_br => {
                if !cur.trim().is_empty() {
                    out.push(cur.trim().to_string());
                }
                cur.clear();
            }
            c => cur.push(c),
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim().to_string());
    }
    out
}

/// Epi Info writes dates bare (`DOB < 01/01/1898`) and names in brackets;
/// make them the Analysis language's (quoted date, plain name).
fn tidy_expr(src: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = src.chars().collect();
    let mut k = 0;
    let mut quoted = false;
    while k < chars.len() {
        let c = chars[k];
        if c == '"' {
            quoted = !quoted;
            out.push(c);
            k += 1;
            continue;
        }
        if !quoted
            && c.is_ascii_digit()
            && (k == 0
                || !(chars[k - 1].is_alphanumeric() || chars[k - 1] == '_' || chars[k - 1] == '.'))
        {
            // d{1,2}/d{1,2}/d{4}
            let rest: String = chars[k..].iter().take(10).collect();
            let parts: Vec<&str> = rest.splitn(3, '/').collect();
            if parts.len() == 3 {
                let y: String = parts[2].chars().take_while(|c| c.is_ascii_digit()).collect();
                if (1..=2).contains(&parts[0].len())
                    && (1..=2).contains(&parts[1].len())
                    && parts[0].chars().all(|c| c.is_ascii_digit())
                    && parts[1].chars().all(|c| c.is_ascii_digit())
                    && y.len() == 4
                {
                    let lit = format!("{}/{}/{}", parts[0], parts[1], y);
                    out.push_str(&format!("\"{lit}\""));
                    k += lit.chars().count();
                    continue;
                }
            }
        }
        if !quoted && c == '[' {
            if let Some(end) = chars[k..].iter().position(|&x| x == ']') {
                let inner: String = chars[k + 1..k + end].iter().collect();
                out.push_str(&inner.replace(' ', "_"));
                k += end + 1;
                continue;
            }
        }
        out.push(c);
        k += 1;
    }
    out
}

/// `Form.Field` → `Field` when Form is this form; other forms' fields are
/// left as they are (and so are not found, which skips the statement).
fn own(name: &str, form: &str) -> String {
    match name.split_once('.') {
        Some((f, n)) if f.eq_ignore_ascii_case(form) => n.to_string(),
        _ => name.to_string(),
    }
}

/// Read a form's check code. `form`: its name, for `Form.Field`.
pub fn parse(code: &str, form: &str) -> Program {
    let mut p = Program::default();
    // (scope, when, statements so far); IF nesting: stack of (cond, then, else, in_else)
    let mut scope: Option<Scope> = None;
    let mut when: Option<When> = None;
    let mut stack: Vec<(Expr, Vec<Stmt>, Vec<Stmt>, bool)> = Vec::new();
    let mut problem_start = 0;
    let mut body: Vec<Stmt> = Vec::new();

    fn push(stack: &mut [(Expr, Vec<Stmt>, Vec<Stmt>, bool)], body: &mut Vec<Stmt>, s: Stmt) {
        match stack.last_mut() {
            Some((_, t, e, in_else)) => {
                if *in_else {
                    e.push(s)
                } else {
                    t.push(s)
                }
            }
            None => body.push(s),
        }
    }

    let raw: Vec<String> =
        drop_block_comments(code).lines().map(|l| strip_comment(l).trim().to_string()).collect();
    let lines = one_per_line(&raw);

    for line in lines.iter().filter(|l| !l.is_empty()) {
        let up = line.to_ascii_uppercase();
        let word = up.split_whitespace().next().unwrap_or("").to_string();
        let rest = line[word.len().min(line.len())..].trim();
        match word.as_str() {
            "FIELD" if when.is_none() => scope = Some(Scope::Field(own(&unbracket(rest), form))),
            "PAGE" if when.is_none() => scope = Some(Scope::Page(unbracket(rest))),
            "RECORD" if when.is_none() => scope = Some(Scope::Record),
            "FORM" | "VIEW" if when.is_none() => scope = Some(Scope::Form),
            // a subroutine: its body runs when CALLed
            "SUB" if when.is_none() => {
                scope = Some(Scope::Sub(rest.trim().to_string()));
                problem_start = p.problems.len();
                when = Some(When::Before);
            }
            "END-SUB" => {
                while let Some((c, t, e, _)) = stack.pop() {
                    p.problems.push(format!("an IF in {} has no END", describe(&scope)));
                    push(&mut stack, &mut body, Stmt::If { cond: c, then: t, otherwise: e });
                }
                if let Some(problem) = p.problems.get(problem_start) {
                    body = vec![Stmt::Skipped(format!("{} block: {problem}", describe(&scope)))];
                }
                if let Some(s) = scope.take() {
                    p.blocks.push(Block {
                        scope: s,
                        when: When::Before,
                        body: std::mem::take(&mut body),
                    });
                }
                when = None;
            }
            "DEFINEVARIABLES"
            | "END-DEFINEVARIABLES"
            | "END-DEFINITIONS"
            | "DEFINITIONS"
            | "END-VIEW"
            | "END-FORM"
                if when.is_none() => {}
            "END-FIELD" | "END-PAGE" | "END-RECORD" => scope = None,
            "BEFORE" if scope.is_some() && when.is_none() => {
                problem_start = p.problems.len();
                when = Some(When::Before);
            }
            "AFTER" if scope.is_some() && when.is_none() => {
                problem_start = p.problems.len();
                when = Some(When::After);
            }
            "CLICK" if scope.is_some() && when.is_none() => {
                problem_start = p.problems.len();
                when = Some(When::Click);
            }
            "END-BEFORE" | "END-AFTER" | "END-CLICK" => {
                // close any IF left open, as Epi Info's reader forgives
                while let Some((c, t, e, _)) = stack.pop() {
                    p.problems.push(format!("an IF in {} has no END", describe(&scope)));
                    push(&mut stack, &mut body, Stmt::If { cond: c, then: t, otherwise: e });
                }
                if let Some(problem) = p.problems.get(problem_start) {
                    body = vec![Stmt::Skipped(format!("{} block: {problem}", describe(&scope)))];
                }
                if let (Some(s), Some(w)) = (scope.clone(), when) {
                    p.blocks.push(Block { scope: s, when: w, body: std::mem::take(&mut body) });
                }
                body.clear();
                when = None;
            }
            "IF" => {
                let cond_src = match then_at(&up) {
                    Some(at) => line[2..at].trim(),
                    None => rest,
                };
                match parse_expr(&tidy_expr(&own_all(cond_src, form))) {
                    Ok(c) => stack.push((c, Vec::new(), Vec::new(), false)),
                    Err(err) => {
                        p.problems.push(format!("IF {cond_src}: {}", err.message));
                        // keep the shape: an IF that is never true
                        stack.push((Expr::No, Vec::new(), Vec::new(), false));
                    }
                }
            }
            "ELSE" => {
                if let Some(top) = stack.last_mut() {
                    top.3 = true;
                }
            }
            "END" | "END-IF" | "ENDIF" => {
                if let Some((c, t, e, _)) = stack.pop() {
                    push(&mut stack, &mut body, Stmt::If { cond: c, then: t, otherwise: e });
                }
            }
            "DEFINE" => {
                let declaration = names(rest);
                if declaration.get(1).is_some_and(|kind| kind.eq_ignore_ascii_case("DLLOBJECT")) {
                    let class = rest.split_once('"').and_then(|(_, tail)| tail.strip_suffix('"'));
                    if let Err(err) = class
                        .ok_or_else(|| "Expected a quoted object name".to_string())
                        .and_then(|class| p.objects.define(&declaration[0], class))
                    {
                        p.problems.push(err);
                    }
                    continue;
                }
                match parse_define(rest, form) {
                    Ok(d) => {
                        if !p.defines.iter().any(|x| x.name.eq_ignore_ascii_case(&d.name)) {
                            p.defines.push(d.clone());
                        }
                        if when.is_some() {
                            push(&mut stack, &mut body, Stmt::Define(d));
                        }
                    }
                    Err(err) => p.problems.push(format!("{line}: {err}")),
                }
            }
            _ if when.is_none() => {
                if !line.is_empty() {
                    p.problems.push(format!("outside a block: {line}"));
                }
            }
            "ASSIGN" | "LET" => match rest.split_once('=') {
                Some((f, e)) => match parse_expr(&tidy_expr(&own_all(e.trim(), form))) {
                    Ok(x) => push(
                        &mut stack,
                        &mut body,
                        Stmt::Assign { field: own(&unbracket(f), form), expr: x },
                    ),
                    Err(err) => p.problems.push(format!("{line}: {}", err.message)),
                },
                None => p.problems.push(format!("{line}: no '='")),
            },
            "EXECUTE" => match epi_analysis::program::parse(line) {
                Ok(v) => {
                    if let [epi_analysis::program::parser::Located {
                        stmt: epi_analysis::program::Stmt::Execute(launch),
                        ..
                    }] = v.as_slice()
                    {
                        push(&mut stack, &mut body, Stmt::Execute(launch.clone()));
                    }
                }
                Err(err) => p.problems.push(err.to_string()),
            },
            "BEEP" => push(&mut stack, &mut body, Stmt::Beep),
            "AUTOSEARCH" => push(&mut stack, &mut body, Stmt::AutoSearch(names(rest))),
            "CLEAR" => push(
                &mut stack,
                &mut body,
                Stmt::Clear(names(rest).iter().map(|n| own(n, form)).collect()),
            ),
            "ENABLE" | "DISABLE" => push(
                &mut stack,
                &mut body,
                Stmt::Enable(names(rest).iter().map(|n| own(n, form)).collect(), word == "ENABLE"),
            ),
            "HIDE" | "UNHIDE" => push(
                &mut stack,
                &mut body,
                Stmt::Hide(names(rest).iter().map(|n| own(n, form)).collect(), word == "HIDE"),
            ),
            "HIGHLIGHT" | "UNHIGHLIGHT" => push(
                &mut stack,
                &mut body,
                Stmt::Highlight(
                    names(rest).iter().map(|n| own(n, form)).collect(),
                    word == "HIGHLIGHT",
                ),
            ),
            "GOTO" => push(&mut stack, &mut body, Stmt::Goto(own(&unbracket(rest), form))),
            "DIALOG" => match dialog(rest) {
                Some((text, title)) => push(&mut stack, &mut body, Stmt::Dialog { text, title }),
                None => match dialog_ask(rest) {
                    Some(ask) => push(&mut stack, &mut body, Stmt::Ask(ask)),
                    None => push(
                        &mut stack,
                        &mut body,
                        Stmt::Skipped("DIALOG (this form of it)".into()),
                    ),
                },
            },
            "CALL" => push(&mut stack, &mut body, Stmt::Call(rest.trim().to_string())),
            "QUIT" => push(&mut stack, &mut body, Stmt::Quit),
            "NEWRECORD" => push(&mut stack, &mut body, Stmt::NewRecord),
            "SAVE-RECORD" | "SAVERECORD" => push(&mut stack, &mut body, Stmt::SaveRecord),
            "GOTOFORM" => push(&mut stack, &mut body, Stmt::GotoForm(unbracket(rest))),
            // Epi Info also takes "Field = value" without ASSIGN
            _ if implicit_assign(line) => {
                let (f, e) = line.split_once('=').expect("checked");
                match parse_expr(&tidy_expr(&own_all(e.trim(), form))) {
                    Ok(x) => push(
                        &mut stack,
                        &mut body,
                        Stmt::Assign { field: own(&unbracket(f), form), expr: x },
                    ),
                    Err(err) => p.problems.push(format!("{line}: {}", err.message)),
                }
            }
            _ => push(&mut stack, &mut body, Stmt::Skipped(word)),
        }
    }
    p
}

/// Epi Info does not need line breaks between IF, THEN, ELSE and END:
/// `IF a THEN ASSIGN b = 1 END`, `ELSE ASSIGN c = 2`, and THEN alone on
/// the next line are all valid. Split (and join) so each line holds one
/// part: `IF … THEN`, a statement, `ELSE`, or `END`.
fn one_per_line(raw: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in raw {
        let mut rest = line.trim().to_string();
        // THEN alone (or starting a line) belongs to the IF above
        if word_at(&rest, 0, "THEN") {
            let after = rest[4..].trim().to_string();
            if let Some(last) = out.last_mut().filter(|l| l.to_ascii_uppercase().starts_with("IF "))
            {
                last.push_str(" THEN");
                rest = after;
            }
        }
        while !rest.is_empty() {
            let up = rest.to_ascii_uppercase();
            // ELSE first on the line, with a statement after it
            if word_at(&rest, 0, "ELSE") && rest.len() > 4 {
                out.push("ELSE".into());
                rest = rest[4..].trim().to_string();
                continue;
            }
            // IF … THEN statement…: split after THEN
            if up.starts_with("IF ") {
                if let Some(at) = find_word(&rest, "THEN", 3) {
                    let after = rest[at + 4..].trim().to_string();
                    out.push(rest[..at + 4].trim().to_string());
                    rest = after;
                    continue;
                }
            }
            // a statement followed by ELSE / END / END-IF on the same line
            let cut = ["END-IF", "ENDIF", "ELSE", "END"]
                .iter()
                .filter_map(|w| find_word(&rest, w, 1).map(|at| (at, *w)))
                .min();
            let is_block_end = [
                "END-FIELD",
                "END-PAGE",
                "END-RECORD",
                "END-BEFORE",
                "END-AFTER",
                "END-CLICK",
                "END-SUB",
                "END-VIEW",
                "END-FORM",
                "END-DEFINEVARIABLES",
            ]
            .iter()
            .any(|w| up.starts_with(w));
            match cut {
                Some((at, _)) if !is_block_end => {
                    out.push(rest[..at].trim().to_string());
                    rest = rest[at..].trim().to_string();
                }
                _ => {
                    out.push(rest);
                    rest = String::new();
                }
            }
        }
    }
    out.into_iter().filter(|l| !l.is_empty()).collect()
}

/// `word` (any case) as a whole word at byte `at`, outside nothing else.
fn word_at(s: &str, at: usize, word: &str) -> bool {
    let end = at + word.len();
    s.get(at..end).is_some_and(|w| w.eq_ignore_ascii_case(word))
        && (at == 0 || !s[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '-'))
        && !s[end..].starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '-')
}

/// The first whole-word `word` at or after byte `from`, outside quotes.
fn find_word(s: &str, word: &str, from: usize) -> Option<usize> {
    let mut closing = None;
    for (at, c) in s.char_indices() {
        if let Some(end) = closing {
            if c == end {
                closing = None;
            }
            continue;
        }
        if matches!(c, '"' | '[') {
            closing = Some(if c == '[' { ']' } else { '"' });
            continue;
        }
        if at >= from && word_at(s, at, word) {
            return Some(at);
        }
    }
    None
}

/// Where THEN ends an IF line ("…= (+)THEN" has no space before it).
fn then_at(up: &str) -> Option<usize> {
    let t = up.trim_end();
    if !t.ends_with("THEN") || t.len() < 4 {
        return None;
    }
    let at = t.len() - 4;
    match t[..at].chars().last() {
        Some(c) if c.is_alphanumeric() || c == '_' => None,
        _ => Some(at),
    }
}

/// `Name = expr`: a field name, then '=' (not '==' or a comparison).
fn implicit_assign(line: &str) -> bool {
    let Some((f, _)) = line.split_once('=') else { return false };
    let f = f.trim();
    !f.is_empty()
        && !f.ends_with(['<', '>', '!'])
        && f.chars().all(|c| {
            c.is_alphanumeric() || c == '_' || c == '.' || c == '[' || c == ']' || c == ' '
        })
        && !f.contains(' ')
        || (f.starts_with('[') && f.ends_with(']'))
}

/// Drop `/* … */` comments (not inside quotes), keeping line breaks.
fn drop_block_comments(code: &str) -> String {
    let mut out = String::with_capacity(code.len());
    let mut chars = code.chars().peekable();
    let (mut quoted, mut inside) = (false, false);
    while let Some(c) = chars.next() {
        if inside {
            if c == '*' && chars.peek() == Some(&'/') {
                chars.next();
                inside = false;
            } else if c == '\n' {
                out.push('\n');
            }
            continue;
        }
        if c == '"' {
            quoted = !quoted;
        } else if c == '\n' {
            quoted = false;
        } else if !quoted && c == '/' && chars.peek() == Some(&'*') {
            chars.next();
            inside = true;
            continue;
        }
        out.push(c);
    }
    out
}

fn describe(s: &Option<Scope>) -> String {
    match s {
        Some(Scope::Field(f)) => format!("field {f}"),
        Some(Scope::Page(pg)) => format!("page {pg}"),
        Some(Scope::Record) => "the record".into(),
        Some(Scope::Form) => "the form".into(),
        Some(Scope::Sub(n)) => format!("Sub {n}"),
        None => "the code".into(),
    }
}

/// Strip this form's `Form.` prefixes inside an expression.
fn own_all(src: &str, form: &str) -> String {
    let pre = format!("{form}.");
    let mut out = String::new();
    let mut k = 0;
    while k < src.len() {
        let rest = &src[k..];
        if rest.get(..pre.len()).is_some_and(|prefix| prefix.eq_ignore_ascii_case(&pre))
            && !src[..k].ends_with(|c: char| c.is_alphanumeric() || c == '_')
        {
            k += pre.len();
            continue;
        }
        let c = rest.chars().next().unwrap();
        out.push(c);
        k += c.len_utf8();
    }
    out
}

/// `DIALOG "text" TITLETEXT="title"`: a message. Other forms (asking for
/// a value) → None.
fn dialog(rest: &str) -> Option<(String, String)> {
    let rest = rest.trim();
    let r = rest.strip_prefix('"')?;
    let end = r.find('"')?;
    let text = r[..end].to_string();
    let after = r[end + 1..].trim();
    if after.is_empty() {
        return Some((text, String::new()));
    }
    let up = after.to_ascii_uppercase();
    let t = up.strip_prefix("TITLETEXT")?;
    let t = t.trim_start().strip_prefix('=')?.trim();
    let title = after[after.len() - t.len()..].trim().trim_matches('"').to_string();
    Some((text, title))
}

/// `DIALOG "prompt" Var [TEXTINPUT|NUMERIC|YN|DATEFORMAT|"a","b",...]
/// [TITLETEXT="title"]` (the Enter grammar's Dialog with a variable). A bare
/// variable is a number, as in CDC.
fn dialog_ask(rest: &str) -> Option<Ask> {
    let r = rest.trim().strip_prefix('"')?;
    let end = r.find('"')?;
    let prompt = r[..end].to_string();
    let mut after = r[end + 1..].trim().to_string();
    let mut title = String::new();
    if let Some(i) = after.to_ascii_uppercase().find("TITLETEXT") {
        let t = after[i + 9..].trim_start().strip_prefix('=')?.trim().trim_matches('"').to_string();
        title = t;
        after.truncate(i);
    }
    let (var, kind_text) = match define_name(&after) {
        Some((v, k)) => (v, k.trim().to_string()),
        None => return None,
    };
    let up = kind_text.to_ascii_uppercase();
    let first = up.split_whitespace().next().unwrap_or("");
    let kind = match first {
        "" | "NUMERIC" => AskKind::Number,
        "TEXTINPUT" => AskKind::Text,
        "YN" => AskKind::YesNo,
        "DATEFORMAT" | "DATETIMEFORMAT" => AskKind::Date,
        _ if kind_text.starts_with('"') => AskKind::Choice(
            kind_text
                .split(',')
                .map(|c| c.trim().trim_matches('"').to_string())
                .filter(|c| !c.is_empty())
                .collect(),
        ),
        _ => return None,
    };
    Some(Ask { var, prompt, title, kind })
}

/// A DEFINE's name: a plain identifier or `[Name With Spaces]`.
fn define_name(s: &str) -> Option<(String, &str)> {
    let s = s.trim_start();
    if let Some(rest) = s.strip_prefix('[') {
        let end = rest.find(']')?;
        return Some((rest[..end].trim().to_string(), rest[end + 1..].trim_start()));
    }
    let end = s.find(|c: char| c.is_whitespace() || c == '=').unwrap_or(s.len());
    if end == 0 {
        return None;
    }
    let name = &s[..end];
    if !name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.') {
        return None;
    }
    Some((name.to_string(), s[end..].trim_start()))
}

/// The optional STANDARD / GLOBAL / PERMANENT word, and the text after it.
fn take_scope(s: &str) -> (Option<DefineScope>, &str) {
    for (kw, sc) in [
        ("STANDARD", DefineScope::Standard),
        ("GLOBAL", DefineScope::Global),
        ("PERMANENT", DefineScope::Permanent),
    ] {
        if word_at(s, 0, kw) {
            return (Some(sc), s[kw.len()..].trim_start());
        }
    }
    (None, s)
}

/// A plain type word (NUMERIC, TEXTINPUT, …), and the text after it.
fn take_plain_word(s: &str) -> (String, &str) {
    let s = s.trim_start();
    let end = s.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.')).unwrap_or(s.len());
    (s[..end].to_string(), s[end..].trim_start())
}

fn skip_quoted_prompt(s: &str) -> &str {
    let s = s.trim_start();
    if let Some(rest) = s.strip_prefix('"') {
        if let Some(end) = rest.find('"') {
            return rest[end + 1..].trim_start();
        }
    }
    s
}

fn skip_paren_prompt(s: &str) -> &str {
    let s = s.trim_start();
    if let Some(rest) = s.strip_prefix('(') {
        if let Some(end) = rest.find(')') {
            return rest[end + 1..].trim_start();
        }
    }
    s
}

/// `DEFINE name [SCOPE] [TYPE] [prompt] [= expression]` (Epi Info 7's two
/// DEFINE forms put together: the declaration form, or the value form with
/// an expression where the type may be left out).
fn parse_define(rest: &str, form: &str) -> Result<Define, String> {
    let s = rest.trim();
    let (name, mut tail) =
        define_name(s).ok_or_else(|| "DEFINE needs a variable name".to_string())?;
    let (scope, after_scope) = take_scope(tail);
    tail = after_scope;
    let scope = scope.unwrap_or(DefineScope::Standard);
    let kind = if tail.is_empty()
        || tail.starts_with('=')
        || tail.starts_with('"')
        || tail.starts_with('(')
    {
        None
    } else {
        let (word, after_type) = take_plain_word(tail);
        tail = after_type;
        Some(word.to_ascii_uppercase())
    };
    if tail.starts_with('"') {
        tail = skip_quoted_prompt(tail);
    } else if tail.starts_with('(') {
        tail = skip_paren_prompt(tail);
    }
    let expr = if tail.starts_with('=') {
        let e = tail[1..].trim();
        if e.is_empty() {
            return Err(format!("DEFINE {name}: expected an expression after '='"));
        }
        Some(parse_expr(&tidy_expr(&own_all(e, form))).map_err(|err| err.message)?)
    } else if tail.is_empty() {
        None
    } else {
        return Err(format!("DEFINE {name}: expected '=' or end of line after {tail}"));
    };
    Ok(Define { name, scope, kind, expr })
}

/// What running a block changed, for Enter to show.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Effects {
    /// Field name → enabled (true) or disabled (false), as last set.
    pub enabled: Vec<(String, bool)>,
    pub hidden: Vec<(String, bool)>,
    pub highlighted: Vec<(String, bool)>,
    /// Field or page to go to.
    pub goto: Option<String>,
    /// Messages to show (title, text).
    pub dialogs: Vec<(String, String)>,
    /// NEWRECORD, SAVE-RECORD, GOTOFORM: for Enter to do after the block.
    pub launches: Vec<epi_analysis::desktop::Launch>,
    pub beep: bool,
    pub auto_search: Option<Vec<String>>,
    pub new_record: bool,
    pub save_record: bool,
    pub goto_form: Option<String>,
    /// A calculated missing value can carry a reference-range explanation.
    pub notes: Vec<String>,
    /// Statements that could not run (why).
    pub problems: Vec<String>,
    /// A DIALOG question: Enter asks, then calls [`resume`] with the answer.
    pub pending: Option<Pending>,
    /// QUIT: close the form as closing the window does (saving first).
    pub quit: bool,
}

/// The record being entered, as the runner sees it.
pub struct Record<'a> {
    pub form: &'a epi_data::project::Form,
    pub buf: &'a mut Vec<String>,
    /// DEFINE'd variables and their values (text).
    pub vars: &'a mut Vec<(String, String)>,
    /// Records saved in the form, for RECORDCOUNT (CDC asks Enter the same).
    pub record_count: usize,
    /// ISUNIQUE: whether no other saved record has these (field, value)s.
    pub is_unique: Option<&'a dyn Fn(&[(usize, String)]) -> Result<bool, String>>,
}

impl Record<'_> {
    fn field(&self, name: &str) -> Option<usize> {
        self.form.fields.iter().position(|f| f.def.name.eq_ignore_ascii_case(name))
    }

    /// Replace each ISUNIQUE(field, ...) with Yes or No for the values on
    /// screen (CDC's GuiMediator.IsUnique searches the form's records).
    fn resolve_unique(&self, e: &Expr) -> Result<Expr, String> {
        Ok(match e {
            Expr::Call(f, args) if f.eq_ignore_ascii_case("ISUNIQUE") => {
                let mut keys = Vec::new();
                for a in args {
                    let Expr::Var(name) = a else {
                        return Err("ISUNIQUE takes field names".into());
                    };
                    let k = self
                        .field(name)
                        .ok_or_else(|| format!("ISUNIQUE: no field called {name} on this form"))?;
                    keys.push((k, self.buf[k].clone()));
                }
                let check = self.is_unique.ok_or("ISUNIQUE needs the form's saved records")?;
                if check(&keys)? {
                    Expr::Yes
                } else {
                    Expr::No
                }
            }
            Expr::Call(f, args) => Expr::Call(
                f.clone(),
                args.iter().map(|a| self.resolve_unique(a)).collect::<Result<_, _>>()?,
            ),
            Expr::Neg(x) => Expr::Neg(Box::new(self.resolve_unique(x)?)),
            Expr::Not(x) => Expr::Not(Box::new(self.resolve_unique(x)?)),
            Expr::Bin(op, a, b) => {
                Expr::Bin(*op, Box::new(self.resolve_unique(a)?), Box::new(self.resolve_unique(b)?))
            }
            other => other.clone(),
        })
    }

    fn dataset(&self) -> Dataset {
        let mut d = crate::model::record_dataset(self.form, self.buf);
        for (n, v) in self.vars.iter() {
            let col = match v.parse::<f64>() {
                Ok(x) => ColumnData::Number(vec![Some(x)]),
                Err(_) if v.is_empty() => ColumnData::Text(vec![None]),
                Err(_) => ColumnData::Text(vec![Some(v.clone())]),
            };
            d.columns.push(Column::new(n.clone(), col));
        }
        if d.column("RECORDCOUNT").is_none() {
            d.columns.push(Column::new(
                "RECORDCOUNT",
                ColumnData::Number(vec![Some(self.record_count as f64)]),
            ));
        }
        d
    }
}

/// Run the block for `scope` and `when`, if the form has one.
pub fn run(p: &Program, scope: &Scope, when: When, rec: &mut Record) -> Effects {
    let mut fx = Effects::default();
    if let Some(b) = p.block(scope, when) {
        if let Some(rest) = exec(p, &b.body, rec, &mut fx, 0) {
            if let Some(pending) = &mut fx.pending {
                pending.rest = rest;
            }
        }
    }
    fx
}

/// Put a DIALOG answer in its field or variable (None = Cancel: left as it
/// was) and run the statements after the question.
pub fn resume(p: &Program, pending: Pending, answer: Option<String>, rec: &mut Record) -> Effects {
    if let Some(a) = answer {
        match rec.field(&pending.ask.var) {
            Some(i) => rec.buf[i] = a,
            None => set_cc_var(rec, &pending.ask.var, a),
        }
    }
    let mut fx = Effects::default();
    if let Some(rest) = exec(p, &pending.rest, rec, &mut fx, 0) {
        if let Some(next) = &mut fx.pending {
            next.rest = rest;
        }
    }
    fx
}

fn set_cc_var(rec: &mut Record, name: &str, value: String) {
    if let Some(slot) = rec.vars.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
        slot.1 = value;
    } else {
        rec.vars.push((name.to_string(), value));
    }
}

fn define_scope_of(p: &Program, name: &str) -> Option<DefineScope> {
    p.defines.iter().find(|d| d.name.eq_ignore_ascii_case(name)).map(|d| d.scope)
}

fn define_kind_of(p: &Program, name: &str) -> Option<String> {
    p.defines.iter().find(|d| d.name.eq_ignore_ascii_case(name)).and_then(|d| d.kind.clone())
}

/// Put one PERMANENT value into the shared file (the other permanents stay).
fn save_permanent_value(p: &Program, name: &str, value: &Val) -> Result<(), String> {
    let mut map = epi_analysis::program::load_permanents();
    map.retain(|n, _| !n.eq_ignore_ascii_case(name));
    map.insert(name.to_string(), (define_kind_of(p, name), value.clone()));
    epi_analysis::program::save_permanent_file(&map)
}

/// Declare a missing PERMANENT variable, unless it is already on disk.
fn ensure_permanent_value(name: &str, kind: Option<&str>) -> Result<(), String> {
    let mut map = epi_analysis::program::load_permanents();
    if map.keys().any(|n| n.eq_ignore_ascii_case(name)) {
        return Ok(());
    }
    map.insert(name.to_string(), (kind.map(str::to_string), Val::Missing));
    epi_analysis::program::save_permanent_file(&map)
}

fn set(list: &mut Vec<(String, bool)>, names: &[String], on: bool) {
    for n in names {
        list.retain(|(x, _)| !x.eq_ignore_ascii_case(n));
        list.push((n.clone(), on));
    }
}

/// Run statements. A DIALOG question stops here: the result is what is left
/// to run after the answer (this body's remaining statements after those of
/// the IF or Sub it is inside).
fn exec(
    p: &Program,
    body: &[Stmt],
    rec: &mut Record,
    fx: &mut Effects,
    depth: usize,
) -> Option<Vec<Stmt>> {
    if depth > 32 {
        return None;
    }
    for (k, s) in body.iter().enumerate() {
        if fx.quit {
            return None;
        }
        let after = || body[k + 1..].to_vec();
        match s {
            Stmt::If { cond, then, otherwise } => {
                let d = rec.dataset();
                let yes = match rec.resolve_unique(cond).and_then(|c| eval(&c, &d, 0)) {
                    Ok(Val::Bool(b)) => b,
                    Ok(Val::Num(x)) => x != 0.0,
                    Ok(_) => false,
                    Err(e) => {
                        fx.problems.push(e);
                        false
                    }
                };
                if let Some(mut rest) =
                    exec(p, if yes { then } else { otherwise }, rec, fx, depth + 1)
                {
                    rest.extend(after());
                    return Some(rest);
                }
            }
            Stmt::Assign { field, expr } => {
                let d = rec.dataset();
                let mut expr = match rec.resolve_unique(expr) {
                    Ok(e) => e,
                    Err(e) => {
                        fx.problems.push(format!("ASSIGN {field}: {e}"));
                        continue;
                    }
                };
                match p.objects.bind(&mut expr).and_then(|()| {
                    epi_analysis::program::eval_with_notes(&expr, &d, 0, &mut |s| {
                        fx.notes.push(format!("{field}: {s}"))
                    })
                }) {
                    Ok(v) => {
                        if let Some(i) = rec.field(field) {
                            let kind = rec.form.fields[i].def.kind;
                            rec.buf[i] = crate::model::val_text(kind, &v);
                        } else if rec.vars.iter().any(|(n, _)| n.eq_ignore_ascii_case(field)) {
                            if let Some(slot) =
                                rec.vars.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(field))
                            {
                                slot.1 =
                                    crate::model::val_text(epi_data::project::FieldType::Text, &v);
                            }
                            if define_scope_of(p, field) == Some(DefineScope::Permanent) {
                                if let Err(e) = save_permanent_value(p, field, &v) {
                                    fx.problems.push(format!("ASSIGN {field}: {e}"));
                                }
                            }
                        } else {
                            fx.problems.push(format!("ASSIGN {field}: no such field on this form"));
                        }
                    }
                    Err(e) => fx.problems.push(format!("ASSIGN {field}: {e}")),
                }
            }
            Stmt::Define(d) => match &d.expr {
                Some(e) => {
                    let mut expr = match rec.resolve_unique(e) {
                        Ok(e) => e,
                        Err(e) => {
                            fx.problems.push(format!("DEFINE {}: {e}", d.name));
                            continue;
                        }
                    };
                    match p.objects.bind(&mut expr).and_then(|()| {
                        epi_analysis::program::eval_with_notes(&expr, &rec.dataset(), 0, &mut |s| {
                            fx.notes.push(format!("{}: {s}", d.name))
                        })
                    }) {
                        Ok(v) => {
                            set_cc_var(
                                rec,
                                &d.name,
                                crate::model::val_text(epi_data::project::FieldType::Text, &v),
                            );
                            if d.scope == DefineScope::Permanent {
                                if let Err(e) = save_permanent_value(p, &d.name, &v) {
                                    fx.problems.push(format!("DEFINE {}: {e}", d.name));
                                }
                            }
                        }
                        Err(e) => fx.problems.push(format!("DEFINE {}: {e}", d.name)),
                    }
                }
                None => match d.scope {
                    DefineScope::Standard => set_cc_var(rec, &d.name, String::new()),
                    DefineScope::Global => {
                        if !rec.vars.iter().any(|(n, _)| n.eq_ignore_ascii_case(&d.name)) {
                            rec.vars.push((d.name.clone(), String::new()));
                        }
                    }
                    DefineScope::Permanent => {
                        set_cc_var(rec, &d.name, String::new());
                        if let Err(e) = ensure_permanent_value(&d.name, d.kind.as_deref()) {
                            fx.problems.push(format!("DEFINE {}: {e}", d.name));
                        }
                    }
                },
            },
            Stmt::Clear(ns) => {
                for n in ns {
                    if let Some(i) = rec.field(n) {
                        rec.buf[i].clear();
                    }
                }
            }
            Stmt::Enable(ns, on) => set(&mut fx.enabled, ns, *on),
            Stmt::Hide(ns, on) => set(&mut fx.hidden, ns, *on),
            Stmt::Highlight(ns, on) => set(&mut fx.highlighted, ns, *on),
            Stmt::Goto(t) => fx.goto = Some(t.clone()),
            Stmt::Dialog { text, title } => fx.dialogs.push((title.clone(), text.clone())),
            Stmt::Call(name) => match p.block(&Scope::Sub(name.clone()), When::Before) {
                Some(b) => {
                    if let Some(mut rest) = exec(p, &b.body, rec, fx, depth + 1) {
                        rest.extend(after());
                        return Some(rest);
                    }
                }
                None => fx.problems.push(format!("CALL {name}: no Sub {name}")),
            },
            Stmt::Ask(ask) => {
                fx.pending = Some(Pending { ask: ask.clone(), rest: Vec::new() });
                return Some(after());
            }
            Stmt::Quit => {
                fx.quit = true;
                return None;
            }
            Stmt::Execute(launch) => fx.launches.push(launch.clone()),
            Stmt::Beep => fx.beep = true,
            Stmt::AutoSearch(fields) => fx.auto_search = Some(fields.clone()),
            Stmt::NewRecord => fx.new_record = true,
            Stmt::SaveRecord => fx.save_record = true,
            Stmt::GotoForm(f) => fx.goto_form = Some(f.clone()),
            Stmt::Skipped(_) => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use epi_data::project::{FieldDef, FieldType, Form, Page, StoredField};

    fn form(fields: &[(&str, FieldType)]) -> Form {
        Form {
            view_id: 1,
            name: "Case".into(),
            pages: vec![Page { page_id: 1, name: "One".into(), position: 0 }],
            fields: fields
                .iter()
                .enumerate()
                .map(|(k, (n, t))| StoredField {
                    field_id: k as i64 + 1,
                    page_id: 1,
                    tab_index: k as i64,
                    def: FieldDef::new(n, n, *t),
                })
                .collect(),
        }
    }

    const CODE: &str = r#"
Page [General Demographics]
	Before
		IF Sex = "2" THEN
			ENABLE Pregnant PregWeeks
		ELSE
			DISABLE Pregnant PregWeeks
		END-IF
		HIDE CountyFIPS
	End-Before
End-Page

Field DOB
	After
		// the age from the dates
		ASSIGN Case.AGE = YEARS(DOB, Interview)
		IF DOB< 01/01/1898 THEN
		      DIALOG "Date of Birth cannot be before 1898."  TITLETEXT="Verify Answer"
		GOTO DOB
		END
	End-After
End-Field

Field Ill
	Click
	If Ill=(+) THEN
		ASSIGN Well=(-)
	END
	End-Click
End-Field

Field Address
	After
		GEOCODE Address, Lat, Lon
		autosearch Address
	End-After
End-Field
"#;

    #[test]
    fn malformed_if_disables_its_block_only() {
        let p = parse("Field Age\nAfter\nASSIGN A = 10\nIF Age > 1 THEN ASSIGN A = 20\nEnd-After\nEnd-Field\nField B\nAfter\nASSIGN C = 1\nEnd-After\nEnd-Field", "F");
        assert_eq!(p.problems.len(), 1);
        assert!(matches!(p.blocks[0].body.as_slice(), [Stmt::Skipped(_)]));
        assert!(matches!(p.blocks[1].body.as_slice(), [Stmt::Assign { .. }]));
        assert_eq!(one_per_line(&["ASSIGN [Week End] = 1".into()]), ["ASSIGN [Week End] = 1"]);
    }

    #[test]
    fn recordcount_is_the_forms_record_count() {
        // CDC's Rule_RecordCount asks Enter for the form's record count
        let f = form(&[("Ill", FieldType::YesNo)]);
        let mut buf = vec![String::new(); f.fields.len()];
        let mut vars = Vec::new();
        let rec =
            Record { form: &f, buf: &mut buf, vars: &mut vars, record_count: 7, is_unique: None };
        let d = rec.dataset();
        let e = epi_analysis::program::parse_expr("RECORDCOUNT + 1").unwrap();
        assert_eq!(eval(&e, &d, 0), Ok(Val::Num(8.0)));
    }

    #[test]
    fn reads_and_runs_epi_info_check_code() {
        let f = form(&[
            ("Sex", FieldType::Text),
            ("Pregnant", FieldType::YesNo),
            ("PregWeeks", FieldType::Number),
            ("CountyFIPS", FieldType::Text),
            ("DOB", FieldType::Date),
            ("Interview", FieldType::Date),
            ("AGE", FieldType::Number),
            ("Ill", FieldType::YesNo),
            ("Well", FieldType::YesNo),
            ("Address", FieldType::Text),
        ]);
        let p = parse(CODE, "Case");
        assert!(p.problems.is_empty(), "{:?}", p.problems);
        assert_eq!(p.blocks.len(), 4);
        assert_eq!(p.skipped(), ["GEOCODE"]);

        let mut buf = vec![String::new(); f.fields.len()];
        let mut vars = Vec::new();
        let page = Scope::Page("General Demographics".into());
        buf[0] = "1".into();
        let fx = run(
            &p,
            &page,
            When::Before,
            &mut Record {
                form: &f,
                buf: &mut buf,
                vars: &mut vars,
                record_count: 0,
                is_unique: None,
            },
        );
        assert_eq!(fx.enabled, [("Pregnant".to_string(), false), ("PregWeeks".to_string(), false)]);
        assert_eq!(fx.hidden, [("CountyFIPS".to_string(), true)]);
        buf[0] = "2".into();
        let fx = run(
            &p,
            &page,
            When::Before,
            &mut Record {
                form: &f,
                buf: &mut buf,
                vars: &mut vars,
                record_count: 0,
                is_unique: None,
            },
        );
        assert_eq!(fx.enabled[0], ("Pregnant".to_string(), true));

        // ASSIGN with a function, the form's own prefix; a bare old date
        buf[4] = "1990-06-15".into();
        buf[5] = "2026-12-01".into();
        let dob = Scope::Field("dob".into());
        let fx = run(
            &p,
            &dob,
            When::After,
            &mut Record {
                form: &f,
                buf: &mut buf,
                vars: &mut vars,
                record_count: 0,
                is_unique: None,
            },
        );
        assert_eq!(buf[6], "36");
        assert!(fx.dialogs.is_empty() && fx.goto.is_none(), "{fx:?}");
        buf[4] = "1890-01-01".into();
        let fx = run(
            &p,
            &dob,
            When::After,
            &mut Record {
                form: &f,
                buf: &mut buf,
                vars: &mut vars,
                record_count: 0,
                is_unique: None,
            },
        );
        assert_eq!(
            fx.dialogs,
            [("Verify Answer".to_string(), "Date of Birth cannot be before 1898.".to_string())]
        );
        assert_eq!(fx.goto.as_deref(), Some("DOB"));

        // Click with (+) (-)
        buf[7] = "Yes".into();
        buf[8] = "Yes".into();
        run(
            &p,
            &Scope::Field("Ill".into()),
            When::Click,
            &mut Record {
                form: &f,
                buf: &mut buf,
                vars: &mut vars,
                record_count: 0,
                is_unique: None,
            },
        );
        assert_eq!(buf[8], "No");

        // no block: nothing happens
        let fx = run(
            &p,
            &Scope::Record,
            When::Before,
            &mut Record {
                form: &f,
                buf: &mut buf,
                vars: &mut vars,
                record_count: 0,
                is_unique: None,
            },
        );
        assert_eq!(fx, Effects::default());
    }

    #[test]
    fn reads_and_runs_utf8_check_code() {
        let f = form(&[
            ("Village", FieldType::Text),
            ("Note", FieldType::Text),
            ("เมือง", FieldType::Text),
        ]);
        let p = parse(
            r#"
Field Village
    After
        // စစ်ဆေး
        IF Village = "ဘ" THEN
            ASSIGN Case.Note = "မြို့" // หมายเหตุ
        END
        DIALOG "ကျေးရွာ ကို စစ်ပါ" TITLETEXT="စစ်ဆေး"
        /* Commentaire
           หมายเหตุ */
        IF [Case.Note] = "မြို့" THEN [เมือง] = "กรุงเทพ"
        END
    End-After
End-Field
"#,
            &f.name,
        );
        assert!(p.problems.is_empty(), "{:?}", p.problems);
        assert!(p.skipped().is_empty(), "{:?}", p.skipped());

        let mut buf = vec!["ဘ".into(), String::new(), String::new()];
        let mut vars = Vec::new();
        let scope = Scope::Field("Village".into());
        let fx = run(
            &p,
            &scope,
            When::After,
            &mut Record {
                form: &f,
                buf: &mut buf,
                vars: &mut vars,
                record_count: 0,
                is_unique: None,
            },
        );
        assert!(fx.problems.is_empty(), "{:?}", fx.problems);
        assert_eq!(buf, ["ဘ", "မြို့", "กรุงเทพ"]);
        assert_eq!(fx.dialogs, [("စစ်ဆေး".to_string(), "ကျေးရွာ ကို စစ်ပါ".to_string())]);

        buf = vec!["က".into(), String::new(), String::new()];
        let fx = run(
            &p,
            &scope,
            When::After,
            &mut Record {
                form: &f,
                buf: &mut buf,
                vars: &mut vars,
                record_count: 0,
                is_unique: None,
            },
        );
        assert!(fx.problems.is_empty(), "{:?}", fx.problems);
        assert_eq!(buf, ["က", "", ""]);
    }

    #[test]
    fn parse_does_not_panic_on_mixed_utf8_lines() {
        for text in ["aé", "aဘ", "aไทย", "a🧪", "ae\u{301}", "a\u{2003}é"] {
            let lines = [
                format!("IF [Case.{text}] = 1 THEN"),
                format!("IF Village = \"{text}\" THEN ASSIGN Case.Note = \"{text}\""),
                format!("ASSIGN Case.Note = \"{text}\" // {text}"),
                format!("[{text}] = /* {text} */ \"{text}\""),
                format!("DIALOG \"{text}\" TITLETEXT=\u{2003}\"{text}\""),
                format!("IF \"{text}"),
                format!("{text} UNKNOWN"),
            ];
            for line in lines {
                let code = format!("Field [{text}]\nAfter\n{line}\nEnd-After\nEnd-Field");
                parse(&code, "Case");
            }
        }
    }

    /// Every form in CDC's sample projects (EPI_SAMPLES): its check code
    /// reads, and each statement either runs here or is listed as not run.
    #[test]
    fn cdc_samples_check_code() {
        let Some(dir) = std::env::var_os("EPI_SAMPLES").map(std::path::PathBuf::from) else {
            return;
        };
        let out = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp-enter-tests/cc");
        std::fs::create_dir_all(&out).unwrap();
        let (mut forms, mut blocks, mut problems) = (0, 0, Vec::new());
        let mut skipped: Vec<String> = Vec::new();
        let mut mdbs: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .flat_map(|d| std::fs::read_dir(d.path()).into_iter().flatten().flatten())
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("mdb")))
            .collect();
        mdbs.sort();
        for m in mdbs {
            let db = out.join(format!("{}.db", m.file_stem().unwrap().to_string_lossy()));
            let _ = std::fs::remove_file(&db);
            let Ok(pr) = epi_data::project::Project::import_mdb(&m, &db) else { continue };
            for name in pr.form_names().unwrap() {
                let f = pr.form(&name).unwrap();
                let code = pr.foreign_check_code(&f).unwrap();
                if code.trim().is_empty() {
                    continue;
                }
                forms += 1;
                let prog = parse(&code, &f.name);
                blocks += prog.blocks.len();
                problems.extend(prog.problems.iter().map(|x| format!("{name}: {x}")));
                for w in prog.skipped() {
                    if !skipped.contains(&w) {
                        skipped.push(w);
                    }
                }
            }
        }
        eprintln!(
            "{forms} forms, {blocks} blocks; not run: {skipped:?}; unreadable: {}",
            problems.len()
        );
        for x in &problems {
            eprintln!("  {x}");
        }
        assert!(forms >= 20, "{forms}");
    }

    /// IF, THEN, ELSE and END need no line breaks between them.
    #[test]
    fn if_parts_on_any_line() {
        let f = form(&[
            ("A", FieldType::Number),
            ("B", FieldType::Number),
            ("C", FieldType::Number),
            ("Note", FieldType::Text),
        ]);
        let run_a = |code: &str, a: &str| {
            let p = parse(code, "Case");
            assert!(
                p.problems.is_empty() && p.skipped().is_empty(),
                "{code}: {:?} {:?}",
                p.problems,
                p.skipped()
            );
            let mut buf = vec![a.to_string(), String::new(), String::new(), String::new()];
            let mut vars = Vec::new();
            run(
                &p,
                &Scope::Field("A".into()),
                When::After,
                &mut Record {
                    form: &f,
                    buf: &mut buf,
                    vars: &mut vars,
                    record_count: 0,
                    is_unique: None,
                },
            );
            buf
        };
        let wrap = |body: &str| format!("Field A\nAfter\n{body}\nEnd-After\nEnd-Field");
        // all on one line
        assert_eq!(run_a(&wrap("IF A = 1 THEN ASSIGN B = 2 END"), "1")[1], "2");
        assert_eq!(
            run_a(&wrap("IF A = 1 THEN ASSIGN B = 2 ELSE ASSIGN B = 3 END-IF"), "5")[1],
            "3"
        );
        // ELSE with its statement
        let code = wrap("IF A = 1 THEN\nASSIGN B = 2\nELSE ASSIGN B = 3\nASSIGN C = 4\nEND");
        let b = run_a(&code, "9");
        assert_eq!((b[1].as_str(), b[2].as_str()), ("3", "4"));
        // THEN on its own line
        assert_eq!(run_a(&wrap("IF A = 1\nTHEN\nASSIGN B = 2\nEND"), "1")[1], "2");
        // the words inside quotes stay text
        assert_eq!(
            run_a(&wrap("IF A = 1 THEN ASSIGN Note = \"IF THEN ELSE END\" END"), "1")[3],
            "IF THEN ELSE END"
        );
        // nested, one line each
        assert_eq!(
            run_a(&wrap("IF A > 0 THEN IF A > 5 THEN ASSIGN B = 2 ELSE ASSIGN B = 1 END END"), "3")
                [1],
            "1"
        );
    }

    #[test]
    fn permanent_written_by_enter_is_read_by_an_analysis_session() {
        let lock = std::sync::Mutex::new(());
        let _guard = lock.lock().unwrap();
        let home = std::env::temp_dir().join(format!("epi-enter-perm-home-{}", std::process::id()));
        let data = std::env::temp_dir().join(format!("epi-enter-perm-data-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join("a.csv"), "ID\n1\n2\n").unwrap();
        let old = std::env::var("EPIINFO_HOME").ok();
        std::env::set_var("EPIINFO_HOME", &home);

        let f = form(&[]);
        let p = parse(
            "Record\nBefore\nDEFINE Saved PERMANENT NUMERIC = 99\nEnd-Before\nEnd-Record",
            "Case",
        );
        assert!(p.problems.is_empty(), "{:?}", p.problems);
        let mut buf = Vec::new();
        let mut vars = Vec::new();
        let fx = run(
            &p,
            &Scope::Record,
            When::Before,
            &mut Record {
                form: &f,
                buf: &mut buf,
                vars: &mut vars,
                record_count: 0,
                is_unique: None,
            },
        );
        assert!(fx.problems.is_empty(), "{:?}", fx.problems);
        assert_eq!(vars.iter().find(|(n, _)| n == "Saved").map(|(_, v)| v.as_str()), Some("99"));

        let mut s = epi_analysis::program::Session::new(&data);
        s.run(&epi_analysis::program::parse("READ {a.csv}\n").unwrap()).unwrap();
        let saved = s.data.as_ref().unwrap().column("Saved").unwrap();
        assert_eq!(saved.data.display(0).as_deref(), Some("99"));
        assert_eq!(saved.data.display(1).as_deref(), Some("99"));

        match old {
            Some(v) => std::env::set_var("EPIINFO_HOME", v),
            None => std::env::remove_var("EPIINFO_HOME"),
        }
    }

    #[test]
    fn small_syntax_points() {
        assert_eq!(
            tidy_expr("DOB < 01/01/1898 AND X = \"1/2/2000\""),
            "DOB < \"01/01/1898\" AND X = \"1/2/2000\""
        );
        assert_eq!(tidy_expr("[Date of Onset] > 3"), "Date_of_Onset > 3");
        assert_eq!(
            names("Pregnant, PregWeeks  [Other One]"),
            ["Pregnant", "PregWeeks", "Other One"]
        );
        assert_eq!(
            dialog("\"Check it\"  TITLETEXT=\"Verify\""),
            Some(("Check it".into(), "Verify".into()))
        );
        assert_eq!(dialog("\"Age?\" Age"), None);
        assert_eq!(strip_comment("ASSIGN A = \"http://x\" // note"), "ASSIGN A = \"http://x\" ");
        assert_eq!(
            strip_comment("EXECUTE http://www.cdc.gov/flu/ // CDC"),
            "EXECUTE http://www.cdc.gov/flu/ "
        );
        let p = parse("Field A\nAfter\nIF A = 1 THEN ASSIGN B = 2\nEND\nEnd-After\nEnd-Field", "F");
        assert!(p.problems.is_empty(), "{:?}", p.problems);
        assert!(matches!(&p.blocks[0].body[0], Stmt::If { then, .. } if then.len() == 1));
    }
}
