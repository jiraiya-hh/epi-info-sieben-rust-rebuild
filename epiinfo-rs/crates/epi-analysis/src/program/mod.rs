//! Epi Info's Analysis command language: lexer, parser and interpreter.

mod age;
mod clean;
pub mod interp;
pub mod lexer;
pub mod parser;
pub mod permanent;

pub use interp::{
	elapsed_seconds, eval, eval_with_notes, holds, Ask, AskKind, Asker, Progress, RunError,
	Session, TypeoutOutput, Val,
};
pub use parser::{
	parse, parse_expr, BinOp, ClustersSpec, CoxPhSpec, DefineScope, DialogKind, Expr,
	KmSurvivalSpec, Located, LogisticSpec, MapAreasSpec, MapPointsSpec, NearestSpec,
	ParseError, RecodeFrom, Stmt, TablesSpec, TypeoutStyle, WriteSpec,
};
pub use permanent::{load_permanents, permanent_file, save_permanent_file, settings_dir};

pub mod portable;

mod delete;

mod reshape;

pub mod tidy;
