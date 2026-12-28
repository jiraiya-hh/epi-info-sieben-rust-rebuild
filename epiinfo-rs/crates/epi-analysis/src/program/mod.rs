//! Epi Info's Analysis command language: lexer, parser and interpreter.

/// Read a number exactly as TXTTONUM does, including in the dialog preview.
/// Rust also reads the words "nan" and "inf"; in a data file they are not
/// measurements, so they are missing here.
pub fn text_to_number(text: &str) -> Option<f64> {
	text.trim().parse().ok().filter(|n: &f64| n.is_finite())
}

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

/// A variable's name as a program writes it: `[With Spaces]` when it is more
/// than letters, digits and underscores.
pub fn name_ref(name: &str) -> String {
	let plain = name.chars().all(|c| c.is_alphanumeric() || c == '_')
		&& !name.starts_with(|c: char| c.is_ascii_digit());
	if plain {
		name.to_string()
	} else {
		format!("[{name}]")
	}
}
