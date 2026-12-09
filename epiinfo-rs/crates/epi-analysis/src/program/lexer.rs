//! Tokens of Epi Info's Analysis command language. Line breaks are kept:
//! they end statements (inside parentheses they are ignored).

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Ident(String),
    Num(f64),
    /// "text" (a doubled "" is a quote)
    Str(String),
    /// http://… , https://… or mailto:… (an unquoted web or mail address)
    Url(String),
    /// {C:\path\file.mdb} — Epi Info's file names
    Brace(String),
    /// #RRGGBB — a colour in TYPEOUT / HEADER TEXTFONT
    Hex(String),
    /// (.) missing, (+) yes, (-) no
    Missing,
    Yes,
    No,
    Op(&'static str),
    Newline,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub tok: Tok,
    /// 1-based source line
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LexError {
    pub line: usize,
    pub message: String,
}

const OPS: [&str; 17] =
    ["<>", "<=", ">=", "=", "<", ">", "+", "-", "*", "/", "^", "&", ",", ":", ";", "%", "!"];

/// The length of an unquoted URL scheme at `chars[i..]`, if one starts there.
fn url_scheme_len(chars: &[char], i: usize) -> Option<usize> {
    for scheme in ["http://", "https://", "mailto:"] {
        if scheme.len() > chars.len().saturating_sub(i) {
            continue;
        }
        let mut ok = true;
        for (k, c) in scheme.chars().enumerate() {
            if !chars[i + k].eq_ignore_ascii_case(&c) {
                ok = false;
                break;
            }
        }
        if ok {
            return Some(scheme.len());
        }
    }
    None
}

pub fn lex(src: &str) -> Result<Vec<Token>, LexError> {
    let chars: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let (mut i, mut line, mut depth) = (0usize, 1usize, 0i32);
    let mut at_line_start = true;
    let err = |line, m: &str| LexError { line, message: m.to_string() };
    while i < chars.len() {
        let c = chars[i];
        // comments: "*" first on a line, "//" to end of line, "/* ... */"
        if at_line_start && c == '*' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i < chars.len() && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                if chars[i] == '\n' {
                    line += 1;
                }
                i += 1;
            }
            if i >= chars.len() {
                return Err(err(line, "a /* comment is not closed"));
            }
            i += 2;
            continue;
        }
        if c == '\n' {
            if depth == 0 && out.last().is_some_and(|t: &Token| t.tok != Tok::Newline) {
                out.push(Token { tok: Tok::Newline, line });
            }
            line += 1;
            i += 1;
            at_line_start = true;
            continue;
        }
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        at_line_start = false;
        let start_line = line;
        let push = |out: &mut Vec<Token>, tok| out.push(Token { tok, line: start_line });
        // (.) (+) (-)
        if c == '(' && chars.get(i + 2) == Some(&')') {
            let lit = match chars[i + 1] {
                '.' => Some(Tok::Missing),
                '+' => Some(Tok::Yes),
                '-' => Some(Tok::No),
                _ => None,
            };
            if let Some(t) = lit {
                push(&mut out, t);
                i += 3;
                continue;
            }
        }
        if c == '(' {
            depth += 1;
            push(&mut out, Tok::Op("("));
            i += 1;
            continue;
        }
        if c == ')' {
            depth -= 1;
            push(&mut out, Tok::Op(")"));
            i += 1;
            continue;
        }
        if matches!(c, '"' | '\'') {
            let mut s = String::new();
            i += 1;
            loop {
                match chars.get(i) {
                    None | Some('\n') => {
                        return Err(err(start_line, "a text in quotes is not closed"))
                    }
                    Some(&q) if q == c && chars.get(i + 1) == Some(&c) => {
                        s.push(c);
                        i += 2;
                    }
                    Some(&q) if q == c => {
                        i += 1;
                        break;
                    }
                    Some(&ch) => {
                        s.push(ch);
                        i += 1;
                    }
                }
            }
            push(&mut out, Tok::Str(s));
            continue;
        }
        if c == '{' {
            let end = chars[i..]
                .iter()
                .position(|&ch| ch == '}')
                .ok_or_else(|| err(start_line, "a { file name } is not closed"))?;
            push(&mut out, Tok::Brace(chars[i + 1..i + end].iter().collect()));
            i += end + 1;
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && chars.get(i + 1).is_some_and(|d| d.is_ascii_digit()))
        {
            let j =
                i + chars[i..].iter().take_while(|ch| ch.is_ascii_digit() || **ch == '.').count();
            let text: String = chars[i..j].iter().collect();
            let n = text
                .parse()
                .map_err(|_| err(start_line, &format!("\"{text}\" is not a number")))?;
            push(&mut out, Tok::Num(n));
            i = j;
            continue;
        }
        if url_scheme_len(&chars, i).is_some() {
            let end =
                chars[i..].iter().position(|ch| ch.is_whitespace()).map_or(chars.len(), |k| i + k);
            push(&mut out, Tok::Url(chars[i..end].iter().collect()));
            i = end;
            continue;
        }
        if c.is_alphabetic() || c == '_' || c == '[' {
            // [Name With Spaces] or a plain identifier
            if c == '[' {
                let end = chars[i..]
                    .iter()
                    .position(|&ch| ch == ']')
                    .ok_or_else(|| err(start_line, "a [name] is not closed"))?;
                push(&mut out, Tok::Ident(chars[i + 1..i + end].iter().collect()));
                i += end + 1;
                continue;
            }
            let j = i + chars[i..]
                .iter()
                .take_while(|ch| ch.is_alphanumeric() || **ch == '_' || **ch == '.')
                .count();
            push(&mut out, Tok::Ident(chars[i..j].iter().collect()));
            i = j;
            continue;
        }
        if c == '#' {
            let j = i + 1 + chars[i + 1..].iter().take_while(|ch| ch.is_ascii_hexdigit()).count();
            if j > i + 1 {
                push(&mut out, Tok::Hex(chars[i..j].iter().collect()));
                i = j;
                continue;
            }
        }
        let rest: String = chars[i..chars.len().min(i + 2)].iter().collect();
        match OPS.iter().find(|op| rest.starts_with(**op)) {
            Some(op) => {
                push(&mut out, Tok::Op(op));
                i += op.len();
            }
            None => return Err(err(start_line, &format!("unexpected character '{c}'"))),
        }
    }
    if out.last().is_some_and(|t| t.tok != Tok::Newline) {
        out.push(Token { tok: Tok::Newline, line });
    }
    Ok(out)
}
