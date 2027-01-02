//! Expressions.

use super::*;

impl Parser {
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

	pub(super) fn and(&mut self) -> Result<Expr, ParseError> {
		let mut l = self.not()?;
		while self.is_kw("AND") {
			self.pos += 1;
			l = Expr::Bin(BinOp::And, Box::new(l), Box::new(self.not()?));
		}
		Ok(l)
	}

	pub(super) fn not(&mut self) -> Result<Expr, ParseError> {
		if self.is_kw("NOT") {
			self.pos += 1;
			return Ok(Expr::Not(Box::new(self.not()?)));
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
			l = Expr::Bin(op, Box::new(l), Box::new(self.pow()?));
		}
	}

	pub(super) fn pow(&mut self) -> Result<Expr, ParseError> {
		let base = self.unary()?;
		if self.is_op("^") {
			self.pos += 1;
			return Ok(Expr::Bin(BinOp::Pow, Box::new(base), Box::new(self.pow()?)));
		}
		Ok(base)
	}

	pub(super) fn unary(&mut self) -> Result<Expr, ParseError> {
		if self.is_op("-") {
			self.pos += 1;
			return Ok(Expr::Neg(Box::new(self.unary()?)));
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
