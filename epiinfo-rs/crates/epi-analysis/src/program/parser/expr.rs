//! Expressions.

use super::*;

/// How many values one expression may join with & + - * /: each makes the tree
/// one level deeper (see `MAX_LEVELS`).
const MAX_LINKS: usize = 1000;

/// AND and OR lists up to this length keep their written shape, left to right.
const SHORT: usize = 16;

/// Join conditions with AND or OR. In a long list, groups of `SHORT` are joined
/// first, then the groups: thousands of conditions make a tree only some dozens
/// of levels deep. The answer is the same, as AND and OR work out every part.
fn join(op: BinOp, mut parts: Vec<Expr>) -> Option<Expr> {
	while parts.len() > 1 {
		let mut groups = Vec::with_capacity(parts.len().div_ceil(SHORT));
		let mut rest = parts.into_iter();
		while let Some(first) = rest.next() {
			groups.push(rest
				.by_ref()
				.take(SHORT - 1)
				.fold(first, |l, r| Expr::Bin(op, Box::new(l), Box::new(r))));
		}
		parts = groups;
	}
	parts.pop()
}

impl Parser {
	// Expressions, lowest precedence first: OR/XOR, AND, NOT, comparison, &,
	// + -, * / MOD, ^, unary minus, atoms.
	pub fn expr(&mut self) -> Result<Expr, ParseError> {
		if self.levels == 0 {
			self.links = 0;
		}
		self.deeper(Self::or)
	}

	/// Read a part that lies one level further in, up to `MAX_LEVELS`.
	fn deeper(
		&mut self,
		part: fn(&mut Self) -> Result<Expr, ParseError>,
	) -> Result<Expr, ParseError> {
		// the expression itself is the first level
		if self.levels > MAX_LEVELS {
			return Err(self.err(format!(
				"more than {MAX_LEVELS} brackets inside each other. Work out a part first with ASSIGN."
			)));
		}
		self.levels += 1;
		let e = part(self);
		self.levels -= 1;
		e
	}

	/// Count one more value joined to an expression, up to `MAX_LINKS`.
	fn link(&mut self) -> Result<(), ParseError> {
		self.links += 1;
		if self.links > MAX_LINKS {
			return Err(self.err(format!(
				"more than {MAX_LINKS} values joined in one expression. Work out a part first with ASSIGN."
			)));
		}
		Ok(())
	}

	/// OR and XOR, from left to right. Each run of ORs is one list.
	fn or(&mut self) -> Result<Expr, ParseError> {
		let mut l = self.and()?;
		loop {
			if self.is_kw("OR") {
				let mut parts = vec![l];
				while self.is_kw("OR") {
					self.pos += 1;
					parts.push(self.and()?);
				}
				l = self.joined(BinOp::Or, parts)?;
			} else if self.is_kw("XOR") {
				self.pos += 1;
				self.link()?;
				l = Expr::Bin(BinOp::Xor, Box::new(l), Box::new(self.and()?));
			} else {
				return Ok(l);
			}
		}
	}

	/// The list of conditions as one; a list has at least one.
	fn joined(&self, op: BinOp, parts: Vec<Expr>) -> Result<Expr, ParseError> {
		join(op, parts).ok_or_else(|| self.err("expected a condition"))
	}

	pub(super) fn and(&mut self) -> Result<Expr, ParseError> {
		let mut parts = vec![self.not()?];
		while self.is_kw("AND") {
			self.pos += 1;
			parts.push(self.not()?);
		}
		self.joined(BinOp::And, parts)
	}

	pub(super) fn not(&mut self) -> Result<Expr, ParseError> {
		if self.is_kw("NOT") {
			self.pos += 1;
			return Ok(Expr::Not(Box::new(self.deeper(Self::not)?)));
		}
		self.compare()
	}

	pub(super) fn compare(&mut self) -> Result<Expr, ParseError> {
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

	pub(super) fn concat(&mut self) -> Result<Expr, ParseError> {
		let mut l = self.add()?;
		while self.is_op("&") {
			self.pos += 1;
			self.link()?;
			l = Expr::Bin(BinOp::Concat, Box::new(l), Box::new(self.add()?));
		}
		Ok(l)
	}

	pub(super) fn add(&mut self) -> Result<Expr, ParseError> {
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
			self.link()?;
			l = Expr::Bin(op, Box::new(l), Box::new(self.mul()?));
		}
	}

	pub(super) fn mul(&mut self) -> Result<Expr, ParseError> {
		let mut l = self.pow()?;
		loop {
			let op = if self.is_op("*") {
				BinOp::Mul
			} else if self.is_op("/") {
				BinOp::Div
			} else if self.is_kw("MOD") || self.is_op("%") {
				BinOp::Mod
			} else {
				return Ok(l);
			};
			self.pos += 1;
			self.link()?;
			l = Expr::Bin(op, Box::new(l), Box::new(self.pow()?));
		}
	}

	pub(super) fn pow(&mut self) -> Result<Expr, ParseError> {
		let base = self.unary()?;
		if self.is_op("^") {
			self.pos += 1;
			let power = self.deeper(Self::pow)?;
			return Ok(Expr::Bin(BinOp::Pow, Box::new(base), Box::new(power)));
		}
		Ok(base)
	}

	pub(super) fn unary(&mut self) -> Result<Expr, ParseError> {
		if self.is_op("-") {
			self.pos += 1;
			return Ok(Expr::Neg(Box::new(self.deeper(Self::unary)?)));
		}
		if self.is_op("+") {
			self.pos += 1;
		}
		self.atom()
	}

	/// A function's arguments after its "(", up to and including ")".
	pub(super) fn call_args(&mut self) -> Result<Vec<Expr>, ParseError> {
		let mut args = Vec::new();
		if !self.is_op(")") {
			loop {
				args.push(self.expr()?);
				if !self.is_op(",") {
					break;
				}
				self.pos += 1;
			}
		}
		self.expect_op(")")?;
		Ok(args)
	}

	/// The smallest part of an expression: a value, a variable, a function call or
	/// something in parentheses.
	pub(super) fn atom(&mut self) -> Result<Expr, ParseError> {
		self.check_placeholder()?;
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
					name = format!(
						"{name}!{}",
						self.ident("an object method")?
					);
					if !self.is_op("(") {
						return Ok(Expr::Call(
							name.to_ascii_uppercase(),
							Vec::new(),
						));
					}
				}
				if self.is_op("(") {
					self.pos += 1;
					let args = self.call_args()?;
					Ok(Expr::Call(name.to_ascii_uppercase(), args))
				} else {
					Ok(Expr::Var(name))
				}
			}
			other => {
				self.pos -= 1;
				Err(self.err(match other {
					Some(t) => {
						format!("expected a value, found {}", describe(&t))
					}
					None => "expected a value, found the end of the program"
						.into(),
				}))
			}
		}
	}
}
