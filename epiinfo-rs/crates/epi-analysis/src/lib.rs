//! Epi Info Analysis commands on datasets: FREQ first, then TABLES, MEANS,
//! and the rest (see the README's roadmap).

mod case_clusters;
pub mod checks;
pub mod codes;
pub mod combine;
pub mod complex;
mod correlate;
mod cox_checks;
pub mod coxph;
pub mod describe;
pub mod facilities;
pub mod freq;
pub mod graph;
pub mod hotspots;
pub mod kmsurvival;
pub mod logistic;
pub mod logistic_checks;
pub mod map;
pub mod map_extras;
pub mod matched;
pub mod means;
pub mod model;
pub mod program;
pub mod regress;
pub mod report;
mod residual_plots;
pub mod table1;
pub mod tables;
mod values;
pub mod weights;

pub use coxph::{coxph, coxph_extended, coxph_weighted, CoxOptions, CoxResult, TimeFunction};
pub use freq::{freq, FreqOptions, FreqRow, FreqTable};
pub use kmsurvival::{kmsurvival, KmResult};
pub use logistic::{
	logistic, logistic_matched, logistic_no_intercept, logistic_weighted, LogisticResult,
};
pub use means::{means, paired_means, MeansResult, PairedMeans};
pub use model::{ModelError, TermSpec};
pub use regress::{regress, regress_no_intercept, regress_weighted, RegressResult};
pub use tables::{crosstab, crosstab_strata, CrossTab, StratifiedTables, TableStats};

pub mod desktop;

pub mod stack;
