//! Epi Info's Analysis command language: lexer, parser and interpreter.

pub mod interp;
pub mod lexer;
pub mod parser;

pub use interp::{eval, eval_with_notes, holds, Ask, AskKind, Asker, RunError, Session, TypeoutOutput, Val};
pub use parser::{parse, parse_expr, BinOp, DefineScope, DialogKind, Expr, Located, ParseError, RecodeFrom, Stmt, TypeoutStyle};

pub mod portable;

mod delete;
