//! Match the checks to the original record numbers and terms of COXPH.
use crate::model::{term_names, Design, TermSpec};
use epi_graph::{Chart, Kind, ResidualMarks};
use epi_stats::survival::cox_checks::Model;

pub(crate) struct Output {
	pub text: String,
	pub plots: Vec<Chart>,
}

fn unavailable(reason: &str) -> Output {
	Output { text: format!("\n  Cox checks not done. {reason}\n"), plots: Vec::new() }
}

pub(crate) fn calculate(
	data: &epi_data::Dataset,
	terms: &[TermSpec],
	d: &Design<'_>,
	model: Model<'_>,
	weighted: bool,
	extended: bool,
) -> Output {
	if weighted || extended {
		return unavailable("Use a model without WEIGHTVAR or time-dependent terms.");
	}
	if !model.fit.converged || model.fit.terms.iter().any(|t| !t.coef.is_finite()) {
		return unavailable("The fit did not converge or a coefficient may be infinite.");
	}
	let Some(stats) = model.checks(&d.numeric_terms(data, terms)) else {
		return unavailable("Could not estimate the effects separately.");
	};
	let names = term_names(terms);
	let text = crate::report::cox_checks(&stats, &names, d);
	let plots = stats
		.plots
		.into_iter()
		.map(|(i, plot)| Chart {
			title: format!("Scaled Schoenfeld residuals for {}", names[i]),
			x_title:
				"Transformed time (1 − Kaplan–Meier survival just before the event)"
					.into(),
			y_title: format!("Beta(t) for {}", names[i]),
			kind: Kind::Residuals {
				points: plot.points,
				line: None,
				marks: ResidualMarks { smooth: plot.smooth, ..Default::default() },
			},
		})
		.collect();
	Output { text, plots }
}
