//! The command text each dialog writes.

use super::*;

/// A failure value as written in brackets: (1), ("dead"), (+).
pub(super) fn value_lit(v: &str) -> String {
	let v = v.trim();
	match v.to_ascii_lowercase().as_str() {
		"yes" | "(+)" | "+" => "(+)".into(),
		"no" | "(-)" | "-" => "(-)".into(),
		_ if v.parse::<f64>().is_ok() => format!("({v})"),
		_ => format!("(\"{}\")", v.replace('"', "\"\"")),
	}
}

pub(super) fn need(v: &str, what: &str) -> Result<(), String> {
	if v.trim().is_empty() {
		Err(format!("choose {what}"))
	} else {
		Ok(())
	}
}

pub(super) fn opt_strata(s: &str) -> String {
	if s.is_empty() {
		String::new()
	} else {
		format!(" STRATAVAR={}", q(s))
	}
}

pub(super) fn freq_command(d: &FreqD) -> Result<String, String> {
	if d.vars.is_empty() && !d.all_except {
		return Err("choose at least one variable".into());
	}
	let names = d.vars.iter().map(|v| q(v)).collect::<Vec<_>>().join(" ");
	let fields = match (d.all_except, names.is_empty()) {
		(true, true) => "*".into(),
		(true, false) => format!("* EXCEPT {names}"),
		_ => names,
	};
	Ok(format!("FREQ {fields}{}{}", opt_strata(&d.strata), d.survey.options()))
}

pub(super) fn tables_command(d: &TablesD) -> Result<String, String> {
	if d.exposures.is_empty() {
		return Err("choose the exposure".into());
	}
	need(&d.outcome, "the outcome")?;
	let survey = !d.survey.psu.is_empty();
	if survey && d.exposures.len() > 1 {
		return Err("choose one exposure only: a survey design (PSU) takes one".into());
	}
	let exposures = d.exposures.iter().map(|e| q(e)).collect::<Vec<_>>().join(" ");
	let exact = if d.force_exact && !d.strata.is_empty() && !survey { " EXACT=ON" } else { "" };
	Ok(format!(
		"TABLES {exposures} {}{}{}{exact}",
		q(&d.outcome),
		opt_strata(&d.strata),
		d.survey.options()
	))
}

pub(super) fn means_command(d: &MeansD) -> Result<String, String> {
	need(&d.var, "a numeric variable")?;
	let base = if d.by.is_empty() {
		format!("MEANS {}", q(&d.var))
	} else {
		format!("MEANS {} {}", q(&d.var), q(&d.by))
	};
	let plain = d.survey.psu.is_empty();
	let strata = if plain { String::new() } else { opt_strata(&d.strata) };
	let checks = if d.checks && plain && !d.by.is_empty() { " CHECKS=ON" } else { "" };
	Ok(format!("{base}{strata}{}{checks}", d.survey.options()))
}

fn model_term(name: &str, cat: bool, refs: &References) -> String {
	epi_analysis::model::ModelVar {
		name: name.into(),
		discrete: cat,
		reference: refs.get(name).cloned(),
	}
	.command()
}

pub(super) fn model_command(cmd: &str, d: &ModelD) -> Result<String, String> {
	need(&d.outcome, "the outcome")?;
	let mut terms: Vec<String> =
		d.terms.iter().map(|(v, cat)| model_term(v, *cat, &d.references)).collect();
	terms.extend(d.extra.split_whitespace().map(str::to_string));
	if terms.is_empty() {
		return Err("choose at least one term".into());
	}
	let mut s = format!("{cmd} {} = {}", q(&d.outcome), terms.join(" "));
	if cmd == "LOGISTIC" && !d.match_var.is_empty() {
		s.push_str(&format!(" MATCHVAR={}", q(&d.match_var)));
	}
	if d.checks && d.weight.is_empty() && (cmd == "REGRESS" || d.match_var.is_empty()) {
		s.push_str(" CHECKS=ON");
	} else if cmd == "REGRESS" && d.residuals {
		s.push_str(" RESIDUALS");
	}
	if !d.weight.is_empty() {
		s.push_str(&format!(" WEIGHTVAR={}", q(&d.weight)));
	}
	if d.confidence != 95 && d.confidence > 0 {
		s.push_str(&format!(" PVALUE={}%", d.confidence));
	}
	Ok(s)
}

pub(super) fn km_command(d: &SurvD) -> Result<String, String> {
	need(&d.time, "the time variable")?;
	need(&d.group, "the group variable")?;
	need(&d.status, "the status variable")?;
	need(&d.failure, "the value that means failure")?;
	let w = if d.weight.is_empty() {
		String::new()
	} else {
		format!(" WEIGHTVAR={}", q(&d.weight))
	};
	Ok(format!(
		"KMSURVIVAL {} = {} * {} {}{w}",
		q(&d.time),
		q(&d.group),
		q(&d.status),
		value_lit(&d.failure)
	))
}

pub(super) fn cox_command(d: &SurvD) -> Result<String, String> {
	need(&d.time, "the time variable")?;
	need(&d.status, "the status variable")?;
	need(&d.failure, "the value that means failure")?;
	if d.terms.is_empty() && d.extended.is_empty() {
		return Err("choose at least one term".into());
	}
	let var = |v: &str, cat: bool| model_term(v, cat, &d.references);
	let mut terms: Vec<String> = d.terms.iter().map(|(v, cat)| var(v, *cat)).collect();
	terms.extend(d.extended.iter().map(|(v, cat, f)| format!("{} :{f}:", var(v, *cat))));
	let w = if d.weight.is_empty() {
		String::new()
	} else {
		format!(" WEIGHTVAR={}", q(&d.weight))
	};
	let checks = if d.checks && d.weight.is_empty() && d.extended.is_empty() {
		" CHECKS=ON"
	} else {
		""
	};
	Ok(format!(
		"COXPH {} = {} * {} {}{}{w}{checks}",
		q(&d.time),
		terms.join(" "),
		q(&d.status),
		value_lit(&d.failure),
		opt_strata(&d.strata)
	))
}

pub(super) fn graph_command(d: &GraphD) -> Result<String, String> {
	need(&d.var, "the variable to graph")?;
	let mut s = format!("GRAPH {}", q(&d.var));
	if d.kind == "Scatter" {
		need(&d.second, "the variable for the vertical axis")?;
		s.push_str(&format!(" {}", q(&d.second)));
	} else if !d.second.is_empty() && d.kind != "Pie" {
		s.push_str(&format!(" * {}", q(&d.second)));
	}
	s.push_str(&format!(" GRAPHTYPE=\"{}\"", d.kind));
	if d.kind == "Epi Curve" {
		s.push_str(&format!(" INTERVAL=\"{} {}\"", d.interval_n.max(1), d.interval_unit));
		if d.interval_unit == "Weeks" && !d.week_start.is_empty() {
			s.push_str(&format!(" STARTFROM=\"{}\"", d.week_start));
		}
	}
	s.push_str(&opt_strata(&d.strata));
	if !d.title.trim().is_empty() {
		s.push_str(&format!(" TITLETEXT=\"{}\"", d.title.trim().replace('"', "'")));
	}
	for (key, text) in [("XTITLE", &d.x_title), ("YTITLE", &d.y_title)] {
		if d.kind != "Pie" && !text.trim().is_empty() {
			s.push_str(&format!(" {key}=\"{}\"", text.trim().replace('"', "'")));
		}
	}
	Ok(s)
}

pub(super) fn write_command(d: &WriteD) -> Result<String, String> {
	need(&d.path, "the file")?;
	let database = d.kind == WriteAs::Database;
	if database {
		need(&d.table, "the table name")?;
	}
	let mode = if d.mode.is_empty() { String::new() } else { format!("{} ", d.mode) };
	let target = if database {
		format!("{{{}}}:{}", d.path.trim(), q(&d.table))
	} else {
		format!("{{{}}}", d.path.trim())
	};
	let vars = if d.vars.is_empty() {
		"*".to_string()
	} else {
		d.vars.iter().map(|v| q(v)).collect::<Vec<_>>().join(" ")
	};
	let format = match d.kind {
		WriteAs::Csv => "Text",
		WriteAs::Excel => "Excel",
		WriteAs::Database => "Epi7",
	};
	Ok(format!("WRITE {mode}\"{format}\" {target} {vars}"))
}

/// HEADER, TYPEOUT, RUNPGM, DIALOG and SET: the command text.
pub(super) fn output_command(d: &Dialog) -> Result<String, String> {
	match d {
		Dialog::Header { level, text } => {
			need(text, "the heading")?;
			Ok(format!("HEADER {level} \"{}\"", quoted(text)))
		}
		Dialog::Typeout(text) => {
			need(text, "the text")?;
			// one command for each paragraph
			let paragraphs = text.lines().filter(|l| !l.trim().is_empty());
			Ok(paragraphs
				.map(|p| format!("TYPEOUT \"{}\"", quoted(p)))
				.collect::<Vec<_>>()
				.join("\n"))
		}
		Dialog::RunPgm { path, .. } => {
			need(path, "the program file")?;
			Ok(format!("RUNPGM {{{}}}", path.trim()))
		}
		Dialog::Ask(d) => {
			need(&d.question, "the question")?;
			let ask = format!("DIALOG \"{}\"", quoted(&d.question));
			Ok(if d.var.trim().is_empty() {
				ask
			} else {
				format!("{ask} {} {}", d.var.trim(), d.kind)
			})
		}
		Dialog::Set(d) => {
			let on = |b: bool| if b { "ON" } else { "OFF" };
			Ok(format!(
				"SET PROCESS = {} MISSING = {} PERCENTS = {} STATISTICS = {}",
				d.process,
				on(d.missing),
				on(d.percents),
				d.statistics
			))
		}
		_ => Err("this window writes no command".into()),
	}
}

/// A quoted text: its own quotes become single ones.
pub(super) fn quoted(text: &str) -> String {
	text.trim().replace('"', "'")
}
