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
//! DISABLE, HIDE, UNHIDE, HIGHLIGHT, UNHIGHLIGHT, GOTO, DIALOG (a message or
//! a question), DEFINE, SET-REQUIRED, SET-NOT-REQUIRED, AUTOSEARCH, NEWRECORD,
//! BEEP and QUIT. Other commands (GEOCODE) are listed,
//! not run, so the designer can say what is missing. Expressions are the
//! Analysis language's (same functions, `(+)` `(-)` `(.)`).
//!
//! Rules made in our own designer are written to check code too
//! (`Project::write_check_code`), but Enter runs them from `metaRules`;
//! this module runs only code that is not ours.

mod parse;
mod run;

pub use parse::*;
pub use run::*;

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
	SetRequired(Vec<String>, bool),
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

	/// The block for `scope` and `when`. Written twice, the last one counts,
	/// as in Epi Info 7 (each later block replaces the earlier one).
	fn block(&self, scope: &Scope, when: When) -> Option<&Block> {
		self.blocks.iter().rev().find(|b| b.when == when && same_scope(&b.scope, scope))
	}
}

#[cfg(test)]
mod tests;
