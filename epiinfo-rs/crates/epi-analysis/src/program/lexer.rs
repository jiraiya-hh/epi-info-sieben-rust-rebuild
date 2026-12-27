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
	lex_with_joins(src, &mut Vec::new())
}

/// Record whether each token touches a preceding word, bracketed name or asterisk.
pub(super) fn lex_with_joins(src: &str, joins: &mut Vec<bool>) -> Result<Vec<Token>, LexError> {
	let mut lexer = Lexer {
		chars: src.chars().collect(),
		i: 0,
		line: 1,
		depth: 0,
		at_line_start: true,
		joined: false,
		out: Vec::new(),
		joins,
	};
	while let Some(c) = lexer.peek(0) {
		if !lexer.space_or_comment(c)? {
			lexer.token(c)?;
		}
	}
	lexer.end_statement();
	Ok(lexer.out)
}

/// The program's text and how far it has been read.
struct Lexer<'a> {
	chars: Vec<char>,
	/// The next character to read
	i: usize,
	line: usize,
	/// Open parentheses: inside them a line break does not end a statement
	depth: i32,
	at_line_start: bool,
	/// The token being read touches the word before it
	joined: bool,
	out: Vec<Token>,
	joins: &'a mut Vec<bool>,
}

impl Lexer<'_> {
	fn peek(&self, ahead: usize) -> Option<char> {
		self.chars.get(self.i + ahead).copied()
	}

	fn err(&self, message: &str) -> LexError {
		LexError { line: self.line, message: message.to_string() }
	}

	fn push(&mut self, tok: Tok) {
		self.out.push(Token { tok, line: self.line });
		self.joins.push(self.joined);
	}

	/// The text of the next `len` characters, read past.
	fn take(&mut self, len: usize) -> String {
		let text = self.chars[self.i..self.i + len].iter().collect();
		self.i += len;
		text
	}

	/// How many characters from `ahead` on fit.
	fn count(&self, ahead: usize, fits: impl Fn(char) -> bool) -> usize {
		self.chars[self.i + ahead..].iter().take_while(|c| fits(**c)).count()
	}

	/// The text between the character here and `close`, read past both.
	fn enclosed(&mut self, close: char, unclosed: &str) -> Result<String, LexError> {
		let len = self.count(1, |c| c != close);
		if self.peek(1 + len).is_none() {
			return Err(self.err(unclosed));
		}
		self.i += 1;
		let text = self.take(len);
		self.i += 1;
		Ok(text)
	}

	/// The name in [ ], which may hold a pair of its own: [Weight [kg]]. An
	/// older program may have a line break in it, as the file's heading had.
	fn name_in_brackets(&mut self) -> Result<String, LexError> {
		let mut open = 0;
		let line = self.chars[self.i..].iter().take_while(|c| **c != '\n');
		let pair = line.enumerate().find_map(|(at, c)| {
			open += i32::from(*c == '[') - i32::from(*c == ']');
			(open == 0).then_some(at)
		});
		if let Some(end) = pair {
			self.i += 1;
			let name = self.take(end - 1);
			self.i += 1;
			return Ok(name);
		}
		let name = self.enclosed(']', "a [name] is not closed")?;
		self.line += name.matches('\n').count();
		Ok(epi_data::heading::one_line(&name))
	}

	/// End the statement, unless it is empty.
	fn end_statement(&mut self) {
		if self.out.last().is_some_and(|t| t.tok != Tok::Newline) {
			self.joined = false;
			self.push(Tok::Newline);
		}
	}

	/// Skip a comment, a line break or a space. False: a token starts here.
	/// Comments are an asterisk first on a line, two slashes to the end of
	/// the line, or a slash and asterisk to the matching pair.
	fn space_or_comment(&mut self, c: char) -> Result<bool, LexError> {
		let next = self.peek(1);
		if (self.at_line_start && c == '*') || (c == '/' && next == Some('/')) {
			self.i += self.count(0, |c| c != '\n');
		} else if c == '/' && next == Some('*') {
			self.block_comment()?;
		} else if c == '\n' {
			if self.depth == 0 {
				self.end_statement();
			}
			self.line += 1;
			self.i += 1;
			self.at_line_start = true;
		} else if c.is_whitespace() {
			self.i += 1;
		} else {
			return Ok(false);
		}
		Ok(true)
	}

	fn block_comment(&mut self) -> Result<(), LexError> {
		self.i += 2;
		while let Some(c) = self.peek(0) {
			if c == '*' && self.peek(1) == Some('/') {
				self.i += 2;
				return Ok(());
			}
			self.line += usize::from(c == '\n');
			self.i += 1;
		}
		Err(self.err("a /* comment is not closed"))
	}

	/// Read one token, which starts with `c`.
	fn token(&mut self, c: char) -> Result<(), LexError> {
		self.at_line_start = false;
		self.joined = self.i > 0 && {
			let before = self.chars[self.i - 1];
			before.is_alphanumeric() || matches!(before, '_' | '.' | ']' | '*')
		};
		if matches!(c, '(' | ')') {
			self.parenthesis(c);
		} else if matches!(c, '"' | '\'') {
			self.quoted(c)?;
		} else if c == '{' {
			let file = self.enclosed('}', "a { file name } is not closed")?;
			self.push(Tok::Brace(file));
		} else if let Some(len) = date_literal_len(&self.chars[self.i..]) {
			self.date(len);
		} else if c.is_ascii_digit()
			|| (c == '.' && self.peek(1).is_some_and(|d| d.is_ascii_digit()))
		{
			self.number()?;
		} else if url_scheme_len(&self.chars, self.i).is_some() {
			let len = self.count(0, |c| !c.is_whitespace());
			let url = self.take(len);
			self.push(Tok::Url(url));
		} else if c == '[' {
			let name = self.name_in_brackets()?;
			self.push(Tok::Ident(name));
		} else if c.is_alphabetic() || c == '_' {
			let len = self.count(0, |c| c.is_alphanumeric() || c == '_' || c == '.');
			let name = self.take(len);
			self.push(Tok::Ident(name));
		} else {
			self.colour_or_operator(c)?;
		}
		Ok(())
	}

	/// (.) (+) (-), or a parenthesis by itself
	fn parenthesis(&mut self, c: char) {
		if c == ')' {
			self.depth -= 1;
			self.push(Tok::Op(")"));
			self.i += 1;
			return;
		}
		let literal = match (self.peek(1), self.peek(2)) {
			(Some('.'), Some(')')) => Some(Tok::Missing),
			(Some('+'), Some(')')) => Some(Tok::Yes),
			(Some('-'), Some(')')) => Some(Tok::No),
			_ => None,
		};
		if let Some(literal) = literal {
			self.push(literal);
			self.i += 3;
		} else {
			self.depth += 1;
			self.push(Tok::Op("("));
			self.i += 1;
		}
	}

	/// Text in quotes, on one line; a doubled quote is a quote.
	fn quoted(&mut self, quote: char) -> Result<(), LexError> {
		let mut text = String::new();
		self.i += 1;
		loop {
			match self.peek(0) {
				None | Some('\n') => {
					return Err(self.err("a text in quotes is not closed"))
				}
				Some(c) if c == quote && self.peek(1) != Some(quote) => break,
				Some(c) => {
					text.push(c);
					self.i += if c == quote { 2 } else { 1 };
				}
			}
		}
		self.i += 1;
		self.push(Tok::Str(text));
		Ok(())
	}

	/// 31/01/2025 in SELECT or IF (Epi Info 7 takes written dates): read as
	/// TXTTODATE("31/01/2025"), so it follows the date order.
	fn date(&mut self, len: usize) {
		let text = self.take(len);
		self.push(Tok::Ident("TXTTODATE".into()));
		self.push(Tok::Op("("));
		self.push(Tok::Str(text));
		self.push(Tok::Op(")"));
	}

	fn number(&mut self) -> Result<(), LexError> {
		let len = self.count(0, |c| c.is_ascii_digit() || c == '.');
		let text = self.take(len);
		let n = text
			.parse()
			.map_err(|_| self.err(&format!("\"{text}\" is not a number")))?;
		self.push(Tok::Num(n));
		Ok(())
	}

	/// #RRGGBB, or one of the operators
	fn colour_or_operator(&mut self, c: char) -> Result<(), LexError> {
		let digits = self.count(1, |c| c.is_ascii_hexdigit());
		if c == '#' && digits > 0 {
			let colour = self.take(1 + digits);
			self.push(Tok::Hex(colour));
			return Ok(());
		}
		let here: String = [Some(c), self.peek(1)].into_iter().flatten().collect();
		let Some(op) = OPS.iter().find(|op| here.starts_with(**op)) else {
			return Err(self.err(&format!("unexpected character '{c}'")));
		};
		self.push(Tok::Op(op));
		self.i += op.len();
		Ok(())
	}
}

/// The length of a date such as 2026-12-01 at the start. Always two digits for
/// month and day: 2026-1-5 stays a subtraction.
fn iso_date_len(chars: &[char]) -> Option<usize> {
	const LEN: usize = 10;
	let text: String = chars.iter().take(LEN).collect();
	let written = text.len() == LEN && epi_data::Date::parse(&text)?.to_string() == text;
	let more = |c: &char| c.is_alphanumeric() || matches!(c, '-' | '.' | '_');
	(written && !chars.get(LEN).is_some_and(more)).then_some(LEN)
}

/// The length of a written date at the start: 1-2 digits / 1-2 digits /
/// 4 digits (31/01/2025, 1/8/2024), not followed by a digit or a slash, so
/// a division such as 10/2/1000 / 2 is still arithmetic only when spaced.
fn date_literal_len(chars: &[char]) -> Option<usize> {
	if let Some(len) = iso_date_len(chars) {
		return Some(len);
	}
	let digits = |from: usize| chars[from..].iter().take_while(|c| c.is_ascii_digit()).count();
	let a = digits(0);
	if !(1..=2).contains(&a) || chars.get(a) != Some(&'/') {
		return None;
	}
	let b = digits(a + 1);
	if !(1..=2).contains(&b) || chars.get(a + 1 + b) != Some(&'/') {
		return None;
	}
	let start = a + 2 + b;
	let y = digits(start);
	let end = start + y;
	(y == 4 && !matches!(chars.get(end), Some('/' | '.'))).then_some(end)
}
