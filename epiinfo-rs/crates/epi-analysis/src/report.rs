//! Text output for Analysis results, laid out as Epi Info prints them. Used
//! by the `epi` command line and by programs run with the command language.

use crate::complex::{CsFreq, CsMeans, CsTables, DesignInfo};
use crate::coxph::CoxResult;
use crate::kmsurvival::KmResult;
use crate::logistic::LogisticResult;
use crate::means::MeansResult;
use crate::regress::RegressResult;
use crate::tables::{CrossTab, StratifiedTables, TableStats};
use crate::FreqTable;
use epi_stats::table2x2::Estimate;
use std::fmt::Write;

pub fn cells(
    row_var: &str,
    col_var: &str,
    rows: &[String],
    cols: &[String],
    counts: &[Vec<u64>],
) -> String {
    cells_with(row_var, col_var, rows, cols, counts, false)
}

/// The detail levels of `SET STATISTICS`, as CDC names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatisticsLevel {
    None,
    Minimal,
    Intermediate,
    Complete,
}

impl StatisticsLevel {
    /// Whether FREQ limits and TABLES statistics are shown at all.
    pub fn enabled(self) -> bool {
        self != StatisticsLevel::None
    }

    /// The command spelling.
    pub fn name(self) -> &'static str {
        match self {
            StatisticsLevel::None => "NONE",
            StatisticsLevel::Minimal => "MINIMAL",
            StatisticsLevel::Intermediate => "INTERMEDIATE",
            StatisticsLevel::Complete => "COMPLETE",
        }
    }
}

/// How tables are printed (Analysis SET PERCENTS / STATISTICS).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Show {
    /// Row and column percents under each row of counts.
    pub percents: bool,
    /// Confidence limits and tests (STATISTICS=NONE leaves them out).
    pub statistics: bool,
    /// How much 2 x 2 detail to show (the SET STATISTICS level).
    pub level: StatisticsLevel,
}

impl Default for Show {
    fn default() -> Show {
        Show { percents: false, statistics: true, level: StatisticsLevel::Complete }
    }
}

/// [`cells`], with row and column percents under each row if asked.
pub fn cells_with(
    row_var: &str,
    col_var: &str,
    rows: &[String],
    cols: &[String],
    counts: &[Vec<u64>],
    percents: bool,
) -> String {
    let mut o = String::new();
    let w0 =
        rows.iter().map(|r| r.chars().count()).max().unwrap_or(0).max(row_var.len()).max(5) + 2;
    let wc = cols.iter().map(|c| c.chars().count()).max().unwrap_or(0).max(6) + 2;
    writeln!(o).unwrap();
    writeln!(o, "  {:<w0$}{}", "", col_var).unwrap();
    write!(o, "  {:<w0$}", row_var).unwrap();
    for c in cols {
        write!(o, "{c:>wc$}").unwrap();
    }
    writeln!(o, "{:>wc$}", "Total").unwrap();
    let mut col_tot = vec![0u64; cols.len()];
    for (r, row) in rows.iter().zip(counts) {
        write!(o, "  {:<w0$}", r).unwrap();
        for (j, x) in row.iter().enumerate() {
            write!(o, "{x:>wc$}").unwrap();
            col_tot[j] += x;
        }
        writeln!(o, "{:>wc$}", row.iter().sum::<u64>()).unwrap();
        if percents {
            let n: u64 = row.iter().sum();
            let pct = |a: u64, b: u64| {
                if b == 0 {
                    "-".to_string()
                } else {
                    format!("{:.2}", 100.0 * a as f64 / b as f64)
                }
            };
            write!(o, "  {:<w0$}", "  Row %").unwrap();
            for x in row {
                write!(o, "{:>wc$}", pct(*x, n)).unwrap();
            }
            writeln!(o, "{:>wc$}", if n > 0 { "100.00" } else { "-" }).unwrap();
            write!(o, "  {:<w0$}", "  Col %").unwrap();
            let col_n: Vec<u64> =
                (0..row.len()).map(|j| counts.iter().map(|r| r[j]).sum()).collect();
            for (j, x) in row.iter().enumerate() {
                write!(o, "{:>wc$}", pct(*x, col_n[j])).unwrap();
            }
            writeln!(o, "{:>wc$}", pct(n, col_n.iter().sum())).unwrap();
        }
    }
    write!(o, "  {:<w0$}", "Total").unwrap();
    for x in &col_tot {
        write!(o, "{x:>wc$}").unwrap();
    }
    writeln!(o, "{:>wc$}", col_tot.iter().sum::<u64>()).unwrap();
    writeln!(o).unwrap();
    o
}

pub fn two_by_two(r: &epi_stats::TwoByTwoResults) -> String {
    two_by_two_with(r, StatisticsLevel::Complete)
}

fn two_by_two_with(r: &epi_stats::TwoByTwoResults, level: StatisticsLevel) -> String {
    let mut o = String::new();
    let pct = (r.confidence * 100.0).round();
    writeln!(o, "  {:<32}{:>10}  {:>10}  {:>10}", "", "Estimate", "Lower", "Upper").unwrap();
    writeln!(o, "  {:<32}{:>34}", "", format!("{pct}% confidence interval")).unwrap();
    match level {
        StatisticsLevel::Minimal => {
            row(&mut o, "Odds ratio (cross product)", &r.odds_ratio, "T");
            row(&mut o, "Risk ratio (RR)", &r.risk_ratio, "T");
        }
        StatisticsLevel::Intermediate => {
            row(&mut o, "Odds ratio (cross product)", &r.odds_ratio, "T");
            row(&mut o, "Risk ratio (RR)", &r.risk_ratio, "T");
            row(&mut o, "Risk difference (RD%)", &r.risk_difference, "T");
        }
        StatisticsLevel::Complete => {
            row(&mut o, "Odds ratio (cross product)", &r.odds_ratio, "T");
            if let Some(e) = r.exact {
                row(
                    &mut o,
                    "Odds ratio (MLE)",
                    &Estimate {
                        value: Some(e.cmle),
                        lower: Some(e.midp_lower),
                        upper: Some(e.midp_upper),
                    },
                    "M",
                );
                row(
                    &mut o,
                    "",
                    &Estimate {
                        value: None,
                        lower: Some(e.fisher_lower),
                        upper: Some(e.fisher_upper),
                    },
                    "F",
                );
            }
            row(&mut o, "Risk ratio (RR)", &r.risk_ratio, "T");
            row(&mut o, "Risk difference (RD%)", &r.risk_difference, "T");
            writeln!(o, "  (T = Taylor series; M = mid-p; F = Fisher exact)").unwrap();
        }
        StatisticsLevel::None => {}
    }
    writeln!(o).unwrap();
    writeln!(
        o,
        "  {:<32}{:>10}  {:>12}  {:>12}",
        "Statistical tests", "Chi-square", "1-tailed p", "2-tailed p"
    )
    .unwrap();
    match level {
        StatisticsLevel::Minimal => {
            writeln!(
                o,
                "  {:<32}{:>10}  {:>12}  {:>12}",
                "Chi-square, Mantel-Haenszel",
                num(r.chi_mantel_haenszel.value),
                "",
                p(r.chi_mantel_haenszel.p)
            )
            .unwrap();
            fisher_row(&mut o, r);
        }
        StatisticsLevel::Intermediate => {
            for (name, x) in [
                ("Chi-square, uncorrected", r.chi_uncorrected),
                ("Chi-square, Mantel-Haenszel", r.chi_mantel_haenszel),
                ("Chi-square, corrected (Yates)", r.chi_yates),
            ] {
                writeln!(o, "  {:<32}{:>10}  {:>12}  {:>12}", name, num(x.value), "", p(x.p))
                    .unwrap();
            }
            fisher_row(&mut o, r);
        }
        StatisticsLevel::Complete => {
            for (name, x) in [
                ("Chi-square, uncorrected", r.chi_uncorrected),
                ("Chi-square, Mantel-Haenszel", r.chi_mantel_haenszel),
                ("Chi-square, corrected (Yates)", r.chi_yates),
            ] {
                writeln!(o, "  {:<32}{:>10}  {:>12}  {:>12}", name, num(x.value), "", p(x.p))
                    .unwrap();
            }
            if let Some(e) = r.exact {
                writeln!(
                    o,
                    "  {:<32}{:>10}  {:>12}  {:>12}",
                    "Mid-p exact",
                    "",
                    p(e.midp_one_tailed()),
                    ""
                )
                .unwrap();
                writeln!(
                    o,
                    "  {:<32}{:>10}  {:>12}  {:>12}",
                    "Fisher exact",
                    "",
                    p(e.fisher_p_one_tailed()),
                    p(e.fisher_p_two_tailed)
                )
                .unwrap();
            } else {
                writeln!(o, "  Exact tests: not computed (a row or column is empty)").unwrap();
            }
        }
        StatisticsLevel::None => {}
    }
    if r.lowest_expected < 5.0 {
        writeln!(o).unwrap();
        writeln!(
            o,
            "  Note: an expected cell count is {:.2} (< 5); use the exact results.",
            r.lowest_expected
        )
        .unwrap();
    }
    writeln!(o).unwrap();
    o
}

fn fisher_row(o: &mut String, r: &epi_stats::TwoByTwoResults) {
    if let Some(e) = r.exact {
        writeln!(
            o,
            "  {:<32}{:>10}  {:>12}  {:>12}",
            "Fisher exact",
            "",
            p(e.fisher_p_one_tailed()),
            p(e.fisher_p_two_tailed)
        )
        .unwrap();
    } else {
        writeln!(o, "  Exact tests: not computed (a row or column is empty)").unwrap();
    }
}

pub fn crosstab(t: &CrossTab) -> String {
    crosstab_with(t, Show::default())
}

pub fn crosstab_with(t: &CrossTab, show: Show) -> String {
    let mut o = String::new();
    o.push_str(&cells_with(
        &t.exposure,
        &t.outcome,
        &t.row_labels,
        &t.col_labels,
        &t.counts,
        show.percents,
    ));
    if t.missing > 0 {
        writeln!(o, "  ({} records with a missing value left out)\n", t.missing).unwrap();
    }
    if !show.statistics {
        return o;
    }
    match t.stats(0.95) {
        Ok(TableStats::TwoByTwo(r)) => o.push_str(&two_by_two_with(&r, show.level)),
        Ok(TableStats::Larger { pearson, fisher }) => {
            writeln!(o, "  {:<24}{:>10}  {:>4}  {:>12}", "", "Chi-square", "df", "p").unwrap();
            writeln!(
                o,
                "  {:<24}{:>10}  {:>4}  {:>12}",
                "Pearson chi-square",
                num(pearson.chi_square),
                pearson.df,
                p(pearson.p)
            )
            .unwrap();
            let how = match fisher.method {
                epi_stats::mxn::FisherMethod::Exact => "Fisher exact".to_string(),
                epi_stats::mxn::FisherMethod::Simulated { tables } => {
                    format!("Fisher (simulated, {tables} tables)")
                }
            };
            writeln!(o, "  {:<24}{:>10}  {:>4}  {:>12}", how, "", "", p(fisher.p)).unwrap();
            if pearson.min_expected < 5.0 {
                writeln!(
                    o,
                    "\n  An expected value is < {}. Chi-square may not be a valid test.",
                    if pearson.min_expected < 1.0 { 1 } else { 5 }
                )
                .unwrap();
            }
            writeln!(o).unwrap();
        }
        Err(e) => writeln!(o, "  {e}").unwrap(),
    }
    o
}

pub fn strata(st: &StratifiedTables) -> String {
    strata_with(st, Show::default())
}

pub fn strata_with(st: &StratifiedTables, show: Show) -> String {
    let mut o = String::new();
    for (label, t) in &st.strata {
        writeln!(o, "\n  {} = {}", st.strata_var, label).unwrap();
        o.push_str(&cells_with(
            &t.exposure,
            &t.outcome,
            &t.row_labels,
            &t.col_labels,
            &t.counts,
            show.percents,
        ));
        if t.is_two_by_two() && show.statistics {
            if let Ok(TableStats::TwoByTwo(r)) = t.stats(0.95) {
                let f = |e: &Estimate| {
                    let g = |v: Option<f64>| v.map(num).unwrap_or_else(|| "Undefined".into());
                    format!("{} ({} - {})", g(e.value), g(e.lower), g(e.upper))
                };
                writeln!(o, "  Odds ratio {}    Risk ratio {}", f(&r.odds_ratio), f(&r.risk_ratio))
                    .unwrap();
            }
        }
    }
    if st.strata_missing > 0 {
        writeln!(o, "\n  ({} records with {} missing left out)", st.strata_missing, st.strata_var)
            .unwrap();
    }
    if !show.statistics {
        return o;
    }
    let Some(r) = st.summary(0.95) else {
        writeln!(o, "\n  (Summary statistics need every stratum to be 2 x 2.)\n").unwrap();
        return o;
    };
    writeln!(o, "\n  SUMMARY: crude and adjusted ({} strata)", st.strata.len()).unwrap();
    writeln!(o, "  {:<34}{:>10}  {:>10}  {:>10}", "", "Estimate", "Lower", "Upper").unwrap();
    row(&mut o, "Crude odds ratio (cross product)", &r.crude.odds_ratio, "T");
    row(&mut o, "Adjusted odds ratio (MH)", &r.mh_odds_ratio, "RGB");
    if let Some(e) = r.exact {
        row(
            &mut o,
            "Adjusted odds ratio (MLE)",
            &Estimate {
                value: Some(e.cmle),
                lower: Some(e.fisher_lower),
                upper: Some(e.fisher_upper),
            },
            "exact",
        );
    }
    row(&mut o, "Crude risk ratio", &r.crude.risk_ratio, "T");
    row(&mut o, "Adjusted risk ratio (MH)", &r.mh_risk_ratio, "GR");
    writeln!(o, "\n  {:<44}{:>10}  {:>3}  {:>12}", "", "Chi-square", "df", "p").unwrap();
    writeln!(
        o,
        "  {:<44}{:>10}  {:>3}  {:>12}",
        "Mantel-Haenszel summary, uncorrected",
        num(r.mh_chi.value),
        1,
        p(r.mh_chi.p)
    )
    .unwrap();
    writeln!(
        o,
        "  {:<44}{:>10}  {:>3}  {:>12}",
        "Mantel-Haenszel summary, corrected",
        num(r.mh_chi_corrected.value),
        1,
        p(r.mh_chi_corrected.p)
    )
    .unwrap();
    let h = &r.homogeneity;
    for (name, x) in [
        ("Homogeneity of OR: Breslow-Day-Tarone", h.breslow_day),
        ("Homogeneity of OR: Woolf", h.woolf_odds_ratio),
        ("Homogeneity of RR: Woolf", h.woolf_risk_ratio),
    ] {
        writeln!(o, "  {:<44}{:>10}  {:>3}  {:>12}", name, num(x.value), x.df, p(x.p)).unwrap();
    }
    writeln!(o).unwrap();
    o
}

pub fn freq(t: &FreqTable) -> String {
    freq_with(t, Show::default())
}

/// Tabular display of a FREQ result. The text report retains the classic limits.
#[derive(Clone, Debug)]
pub struct FrequencyOutput {
    pub range: std::ops::Range<usize>,
    pub rows: Vec<Vec<String>>,
    pub missing: u64,
}

impl FrequencyOutput {
    pub fn new(range: std::ops::Range<usize>, table: &FreqTable, limits: bool) -> Self {
        let mut header = vec![
            table.variable.clone(),
            "Frequency".into(),
            "Percent".into(),
            "Cum. percent".into(),
        ];
        if limits {
            header.extend(["Exact 95% lower".into(), "Exact 95% upper".into()]);
        }
        let mut rows = vec![header];
        for r in &table.rows {
            let mut row = vec![
                r.label.clone(),
                r.count.to_string(),
                format!("{:.2}%", r.percent),
                format!("{:.2}%", r.cum_percent),
            ];
            if limits {
                let (lo, hi) = if table.method == epi_stats::freq::LimitMethod::Exact {
                    (r.lower, r.upper)
                } else {
                    let (lo, hi) = epi_stats::binomial::clopper_pearson(table.total, r.count, 0.95);
                    (100.0 * lo, 100.0 * hi)
                };
                row.extend([format!("{lo:.2}%"), format!("{hi:.2}%")]);
            }
            rows.push(row);
        }
        let mut total =
            vec!["Total".into(), table.total.to_string(), "100.00%".into(), "100.00%".into()];
        total.resize(rows[0].len(), String::new());
        rows.push(total);
        Self { range, rows, missing: table.missing }
    }
}

pub fn freq_with(t: &FreqTable, show: Show) -> String {
    let mut o = String::new();
    let w = t
        .rows
        .iter()
        .map(|r| r.label.chars().count())
        .max()
        .unwrap_or(0)
        .max(t.variable.len())
        .max(5);
    writeln!(
        o,
        "\n  {:<w$}  {:>9}  {:>8}  {:>12}",
        t.variable, "Frequency", "Percent", "Cum. Percent"
    )
    .unwrap();
    for r in &t.rows {
        writeln!(
            o,
            "  {:<w$}  {:>9}  {:>7.2}%  {:>11.2}%",
            r.label, r.count, r.percent, r.cum_percent
        )
        .unwrap();
    }
    writeln!(o, "  {:<w$}  {:>9}  {:>7.2}%  {:>11.2}%", "Total", t.total, 100.0, 100.0).unwrap();
    if !show.statistics {
        if t.missing > 0 {
            writeln!(o, "  ({} missing, not counted)", t.missing).unwrap();
        }
        return o;
    }
    let method = match t.method {
        epi_stats::freq::LimitMethod::Exact => "Exact",
        epi_stats::freq::LimitMethod::Wilson => "Wilson",
    };
    writeln!(o, "\n  {method} 95% Conf Limits").unwrap();
    for r in &t.rows {
        writeln!(o, "  {:<w$}  {:>7.2}%  {:>7.2}%", r.label, r.lower, r.upper).unwrap();
    }
    if t.missing > 0 {
        writeln!(o, "  ({} missing, not counted)", t.missing).unwrap();
    }
    o
}

pub fn means(m: &MeansResult) -> String {
    let mut o = String::new();
    let w = m
        .groups
        .iter()
        .map(|(l, _)| l.chars().count())
        .max()
        .unwrap_or(0)
        .max(m.by.as_deref().unwrap_or("").len())
        .max(4)
        + 2;
    let head = m.by.clone().unwrap_or_default();
    writeln!(
        o,
        "\n  {} {}",
        m.variable,
        m.by.as_deref().map(|b| format!("by {b}")).unwrap_or_default()
    )
    .unwrap();
    writeln!(
        o,
        "\n  {:<w$}{:>8} {:>12} {:>12} {:>12} {:>12}",
        head, "Obs", "Total", "Mean", "Variance", "Std Dev"
    )
    .unwrap();
    for (l, d) in &m.groups {
        writeln!(
            o,
            "  {:<w$}{:>8} {:>12.4} {:>12.4} {:>12.4} {:>12.4}",
            l, d.obs, d.total, d.mean, d.variance, d.std_dev
        )
        .unwrap();
    }
    writeln!(
        o,
        "\n  {:<w$}{:>10}{:>10}{:>10}{:>10}{:>10}{:>10}",
        head, "Minimum", "25%", "Median", "75%", "Maximum", "Mode"
    )
    .unwrap();
    for (l, d) in &m.groups {
        let tie = if d.mode_tied { " (multiple)" } else { "" };
        writeln!(
            o,
            "  {:<w$}{:>10}{:>10}{:>10}{:>10}{:>10}{:>10}{tie}",
            l, d.min, d.p25, d.median, d.p75, d.max, d.mode
        )
        .unwrap();
    }
    if m.missing > 0 {
        writeln!(o, "  ({} records with a missing value left out)", m.missing).unwrap();
    }
    let Some(t) = m.tests else {
        let d = &m.groups[0].1;
        writeln!(
            o,
            "\n  T statistic (mean = 0) = {}, df = {}, p = {}\n",
            num(d.t_zero),
            d.obs - 1.0,
            p(d.t_zero_p)
        )
        .unwrap();
        return o;
    };
    if let Some((pooled, welch)) = t.t_tests {
        writeln!(o, "\n  T-test (difference in means, first group minus second)").unwrap();
        writeln!(
            o,
            "  {:<15}{:>10}{:>12}{:>12}{:>10}{:>9}{:>14}",
            "Method", "Mean", "LCL 95%", "UCL 95%", "t", "df", "p"
        )
        .unwrap();
        for (name, x) in [("Pooled", pooled), ("Satterthwaite", welch)] {
            writeln!(
                o,
                "  {:<15}{:>10.4}{:>12.4}{:>12.4}{:>10.4}{:>9.2}{:>14}",
                name,
                x.diff,
                x.lower,
                x.upper,
                x.t,
                x.df,
                p(x.p)
            )
            .unwrap();
        }
    }
    let a = t.anova;
    writeln!(o, "\n  ANOVA, a parametric test for inequality of population means").unwrap();
    writeln!(o, "  {:<10}{:>14}{:>6}{:>14}{:>12}{:>14}", "Variation", "SS", "df", "MS", "F", "p")
        .unwrap();
    writeln!(
        o,
        "  {:<10}{:>14.4}{:>6}{:>14.4}{:>12.4}{:>14}",
        "Between",
        a.ss_between,
        a.df_between,
        a.ms_between,
        a.f,
        p(a.p)
    )
    .unwrap();
    writeln!(o, "  {:<10}{:>14.4}{:>6}{:>14.4}", "Within", a.ss_within, a.df_within, a.ms_within)
        .unwrap();
    writeln!(
        o,
        "  {:<10}{:>14.4}{:>6}",
        "Total",
        a.ss_between + a.ss_within,
        a.df_between + a.df_within
    )
    .unwrap();
    writeln!(o, "\n  Bartlett's test for inequality of population variances").unwrap();
    writeln!(
        o,
        "  chi-square = {}, df = {}, p = {}",
        num(t.bartlett.statistic),
        t.bartlett.df,
        p(t.bartlett.p)
    )
    .unwrap();
    let kw = if m.groups.len() == 2 {
        "Mann-Whitney/Wilcoxon two-sample test (Kruskal-Wallis for two groups)"
    } else {
        "Kruskal-Wallis test for inequality of population means"
    };
    writeln!(o, "\n  {kw}").unwrap();
    writeln!(
        o,
        "  H = {}, df = {}, p = {}\n",
        num(t.kruskal_wallis.statistic),
        t.kruskal_wallis.df,
        p(t.kruskal_wallis.p)
    )
    .unwrap();
    o
}

/// LOGISTIC output: the odds-ratio table, convergence, and the score and
/// likelihood-ratio tests, as in Epi Info's "Unconditional Logistic Regression".
pub fn logistic(r: &LogisticResult, confidence: f64) -> String {
    let title = match &r.matched {
        Some(m) => format!("Conditional Logistic Regression: {} (matched sets: {m})", r.outcome),
        None => format!("Unconditional Logistic Regression: {}", r.outcome),
    };
    let mut notes = Vec::new();
    if r.matched.is_some() {
        notes.push("(records in matched sets with both cases and controls)".to_string());
    }
    ratio_fit(&title, "Odds Ratio", &r.fit, confidence, &notes, r.missing, r.note.as_deref())
}

/// COXPH output, as Epi Info's: hazard ratios, convergence, and the score
/// and likelihood-ratio tests.
pub fn coxph(r: &CoxResult, confidence: f64) -> String {
    let mut title = format!("Cox Proportional Hazards: {} * {}", r.time, r.status);
    if !r.strata.is_empty() {
        title.push_str(&format!(" (stratified by {})", r.strata.join(", ")));
    }
    let notes = vec![format!("Failures: {}", r.failures), "(ties: Breslow)".to_string()];
    ratio_fit(&title, "Hazard Ratio", &r.fit, confidence, &notes, r.missing, None)
}

/// The table shared by LOGISTIC and COXPH: ratio with limits, coefficient,
/// S.E., Z and p per term; convergence; score and likelihood-ratio tests.
fn ratio_fit(
    title: &str,
    ratio: &str,
    f: &epi_stats::logistic::LogisticFit,
    confidence: f64,
    notes: &[String],
    missing: u64,
    note: Option<&str>,
) -> String {
    let mut o = String::new();
    let w = f.terms.iter().map(|t| t.name.chars().count()).max().unwrap_or(4).max(8) + 2;
    let pct = format!("{:.0}%", confidence * 100.0);
    writeln!(o, "\n  {title}").unwrap();
    writeln!(
        o,
        "\n  {:<w$}{:>13}{:>11}{:>11}{:>13}{:>10}{:>13}{:>14}",
        "Term",
        ratio,
        format!("{pct} C.I."),
        "",
        "Coefficient",
        "S. E.",
        "Z-Statistic",
        "P-Value"
    )
    .unwrap();
    for t in &f.terms {
        let or = |v: f64| if v.is_nan() { "*".to_string() } else { num(v) };
        writeln!(
            o,
            "  {:<w$}{:>13}{:>11}{:>11}{:>13}{:>10}{:>13}{:>14}",
            t.name,
            or(t.odds_ratio),
            or(t.lower),
            or(t.upper),
            num(t.coef),
            num(t.se),
            num(t.z),
            p(t.p)
        )
        .unwrap();
    }
    if let Some(n) = note {
        writeln!(o, "  {n}").unwrap();
    }
    writeln!(o, "\n  {:<26}{}", "Convergence:", if f.converged { "Converged" } else { "Not converged (estimates are unreliable: check for a term that predicts the outcome perfectly)" }).unwrap();
    writeln!(o, "  {:<26}{}", "Iterations:", f.iterations).unwrap();
    writeln!(o, "  {:<26}{}", "Final -2*Log-Likelihood:", num(-2.0 * f.log_likelihood)).unwrap();
    writeln!(o, "  {:<26}{}", "Cases included:", f.n).unwrap();
    for n in notes {
        writeln!(o, "  {n}").unwrap();
    }
    if missing > 0 {
        writeln!(o, "  ({missing} records with a missing value left out)").unwrap();
    }
    writeln!(o, "\n  {:<20}{:>12}{:>6}{:>14}", "Test", "Statistic", "D.F.", "P-Value").unwrap();
    for (name, (s, df, pv)) in [("Score", f.score), ("Likelihood Ratio", f.likelihood_ratio)] {
        writeln!(o, "  {:<20}{:>12}{:>6}{:>14}", name, num(s), df, p(pv)).unwrap();
    }
    o.push('\n');
    o
}

/// REGRESS output, as Epi Info's "Linear Regression": coefficients, r²,
/// the analysis-of-variance table, and correlations for one predictor.
pub fn regress(r: &RegressResult, confidence: f64) -> String {
    let mut o = String::new();
    let f = &r.fit;
    let w = f.terms.iter().map(|t| t.name.chars().count()).max().unwrap_or(4).max(8) + 2;
    let pct = format!("{:.0}%", confidence * 100.0);
    writeln!(o, "\n  Linear Regression: {}", r.outcome).unwrap();
    writeln!(
        o,
        "\n  {:<w$}{:>13}{:>12}{:>12}{:>12}{:>12}{:>14}",
        "Variable",
        "Coefficient",
        format!("{pct} LCL"),
        format!("{pct} UCL"),
        "Std Error",
        "F-test",
        "P-Value"
    )
    .unwrap();
    for t in &f.terms {
        writeln!(
            o,
            "  {:<w$}{:>13}{:>12}{:>12}{:>12}{:>12}{:>14}",
            t.name,
            num(t.coef),
            num(t.lower),
            num(t.upper),
            num(t.se),
            num(t.f),
            p(t.p)
        )
        .unwrap();
    }
    if let Some(n) = &r.note {
        writeln!(o, "  {n}").unwrap();
    }
    writeln!(o, "\n  R-squared = {:.4}", f.r_squared).unwrap();
    writeln!(
        o,
        "\n  {:<12}{:>6}{:>18}{:>16}{:>14}{:>14}",
        "Source", "df", "Sum of Squares", "Mean Square", "F-statistic", "P-Value"
    )
    .unwrap();
    writeln!(
        o,
        "  {:<12}{:>6}{:>18.4}{:>16.4}{:>14}{:>14}",
        "Regression",
        f.regression_df,
        f.regression_ss,
        f.regression_ms,
        num(f.f),
        p(f.f_p)
    )
    .unwrap();
    writeln!(
        o,
        "  {:<12}{:>6}{:>18.4}{:>16.4}",
        "Residuals", f.residual_df, f.residual_ss, f.residual_ms
    )
    .unwrap();
    writeln!(o, "  {:<12}{:>6}{:>18.4}", "Total", f.total_df, f.total_ss).unwrap();
    if let (Some(pe), Some(sp)) = (f.pearson, f.spearman) {
        writeln!(o, "\n  {:<30}{:>12}{:>12}{:>14}", "Correlation", "Coefficient", "t", "P-Value")
            .unwrap();
        for (name, c) in [("Pearson", pe), ("Spearman (ranks)", sp)] {
            writeln!(o, "  {:<30}{:>12}{:>12}{:>14}", name, num(c.r), num(c.t), p(c.p)).unwrap();
        }
    }
    writeln!(o, "\n  Cases included: {}", f.n).unwrap();
    if r.missing > 0 {
        writeln!(o, "  ({} records with a missing value left out)", r.missing).unwrap();
    }
    o.push('\n');
    o
}

/// KMSURVIVAL output: a survival table per group, median survival, then the
/// log-rank and Wilcoxon tests.
pub fn kmsurvival(r: &KmResult, confidence: f64) -> String {
    let mut o = String::new();
    let pct = format!("{:.0}%", confidence * 100.0);
    let by = r.group.as_deref().map(|g| format!(" by {g}")).unwrap_or_default();
    writeln!(o, "\n  Kaplan-Meier Survival: {}{by}", r.time).unwrap();
    let f = |v: f64| if v.is_nan() { "-".to_string() } else { format!("{v:.4}") };
    for (label, c) in &r.groups {
        if let Some(g) = &r.group {
            writeln!(o, "\n  {g} = {label}").unwrap();
        }
        writeln!(
            o,
            "\n  {:>10}{:>9}{:>10}{:>10}{:>10}{:>10}{:>10}",
            "Time",
            "At risk",
            "Failures",
            "Censored",
            "Survival",
            format!("{pct} LCL"),
            format!("{pct} UCL")
        )
        .unwrap();
        for k in &c.rows {
            writeln!(
                o,
                "  {:>10}{:>9}{:>10}{:>10}{:>10}{:>10}{:>10}",
                k.time,
                k.at_risk,
                k.failures,
                k.censored,
                f(k.survival),
                f(k.lower),
                f(k.upper)
            )
            .unwrap();
        }
        let med = c.median.map_or("not reached".to_string(), |m| m.to_string());
        writeln!(o, "  {} records, {} failures; median survival {med}", c.n, c.failures).unwrap();
    }
    if r.missing > 0 {
        writeln!(o, "  ({} records with a missing value left out)", r.missing).unwrap();
    }
    if let Some((lr, wil)) = r.tests {
        writeln!(o, "\n  {:<20}{:>12}{:>6}{:>14}", "Test", "Statistic", "D.F.", "P-Value").unwrap();
        for (name, t) in [("Log-Rank", lr), ("Wilcoxon", wil)] {
            writeln!(o, "  {:<20}{:>12}{:>6}{:>14}", name, num(t.statistic), t.df, p(t.p)).unwrap();
        }
    }
    o.push('\n');
    o
}

/// The design line shown with complex-sample results.
fn design_line(o: &mut String, d: &DesignInfo, confidence: f64) {
    let mut parts = vec![format!("PSU = {}", d.spec.psu)];
    if let Some(s) = &d.spec.strata {
        parts.push(format!("strata = {s}"));
    }
    if let Some(w) = &d.spec.weight {
        parts.push(format!("weight = {w}"));
    }
    writeln!(
        o,
        "  Design: {}; {} records, {} PSUs, {} strata; df = {}, {:.0}% limits use {:.4}",
        parts.join(", "),
        d.records,
        d.psus,
        d.strata,
        d.df,
        confidence * 100.0,
        d.multiplier
    )
    .unwrap();
    if d.excluded > 0 {
        writeln!(
            o,
            "  ({} records left out: PSU, stratum or weight missing, or weight not above 0)",
            d.excluded
        )
        .unwrap();
    }
}

/// FREQ ... PSUVAR=: weighted percents with SE, limits and design effect.
pub fn cs_freq(r: &CsFreq, confidence: f64) -> String {
    let mut o = String::new();
    let pct = format!("{:.0}%", confidence * 100.0);
    writeln!(o, "\n  Complex sample frequencies: {}", r.variable).unwrap();
    design_line(&mut o, &r.design, confidence);
    let w = r
        .rows
        .iter()
        .map(|(l, _)| l.chars().count())
        .max()
        .unwrap_or(5)
        .max(r.variable.chars().count())
        .max(5)
        + 2;
    writeln!(
        o,
        "\n  {:<w$}{:>8}{:>20}{:>10}{:>10}{:>10}{:>10}{:>9}",
        r.variable,
        "Count",
        "Weighted",
        "Percent",
        "Std Err",
        format!("{pct} LCL"),
        format!("{pct} UCL"),
        "Deff"
    )
    .unwrap();
    for (l, f) in &r.rows {
        writeln!(
            o,
            "  {:<w$}{:>8}{:>20.2}{:>10.4}{:>10.4}{:>10.4}{:>10.4}{:>9}",
            l,
            f.count,
            f.weighted,
            f.percent.value,
            f.percent.se,
            f.percent.lower,
            f.percent.upper,
            if f.deff.is_nan() { "-".into() } else { format!("{:.4}", f.deff) }
        )
        .unwrap();
    }
    let (n, tw): (usize, f64) =
        r.rows.iter().fold((0, 0.0), |(n, t), (_, f)| (n + f.count, t + f.weighted));
    writeln!(o, "  {:<w$}{:>8}{:>20.2}{:>10.4}", "Total", n, tw, 100.0).unwrap();
    if r.missing > 0 {
        writeln!(o, "  ({} records with {} missing left out)", r.missing, r.variable).unwrap();
    }
    o.push('\n');
    o
}

/// TABLES ... PSUVAR=: row percents by exposure with SE and limits, then
/// OR, RR and RD for a 2 x 2 table.
pub fn cs_tables(r: &CsTables, confidence: f64) -> String {
    let mut o = String::new();
    let pct = format!("{:.0}%", confidence * 100.0);
    writeln!(o, "\n  Complex sample tables: {} by {}", r.exposure, r.outcome).unwrap();
    design_line(&mut o, &r.design, confidence);
    let lw = r
        .rows
        .iter()
        .map(|(l, _)| l.chars().count())
        .max()
        .unwrap_or(5)
        .max(r.exposure.chars().count())
        .max(8)
        + 2;
    let cw = r.outcome_levels.iter().map(|l| l.chars().count()).max().unwrap_or(5).max(10) + 2;
    write!(o, "\n  {:<lw$}{:<10}", r.exposure, "").unwrap();
    for l in &r.outcome_levels {
        write!(o, "{l:>cw$}").unwrap();
    }
    writeln!(o, "{:>cw$}", "Total").unwrap();
    for (label, cells) in &r.rows {
        let total: usize = cells.iter().map(|c| c.count).sum();
        let line = |o: &mut String,
                    name: &str,
                    f: &dyn Fn(&epi_stats::survey::FreqRow) -> String,
                    tot: String| {
            write!(o, "  {:<lw$}{:<10}", if name == "Count" { label.as_str() } else { "" }, name)
                .unwrap();
            for c in cells {
                write!(o, "{:>cw$}", f(c)).unwrap();
            }
            writeln!(o, "{tot:>cw$}").unwrap();
        };
        line(&mut o, "Count", &|c| c.count.to_string(), total.to_string());
        line(&mut o, "Row %", &|c| format!("{:.3}", c.percent.value), "100.000".into());
        line(&mut o, "SE %", &|c| format!("{:.3}", c.percent.se), String::new());
        line(&mut o, &format!("{pct} LCL"), &|c| format!("{:.3}", c.percent.lower), String::new());
        line(&mut o, &format!("{pct} UCL"), &|c| format!("{:.3}", c.percent.upper), String::new());
        line(
            &mut o,
            "Deff",
            &|c| if c.deff.is_nan() { "-".into() } else { format!("{:.3}", c.deff) },
            String::new(),
        );
        o.push('\n');
    }
    if let Some(t) = &r.two_by_two {
        writeln!(
            o,
            "  {:<28}{:>12}{:>12}{:>12}{:>12}",
            "",
            "Estimate",
            "Std Err",
            format!("{pct} LCL"),
            format!("{pct} UCL")
        )
        .unwrap();
        for (name, e) in [
            ("Odds ratio (OR)", t.odds_ratio),
            ("Risk ratio (RR)", t.risk_ratio),
            ("Risk difference (RD%)", t.risk_difference),
        ] {
            match e {
                Some(e) => writeln!(
                    o,
                    "  {:<28}{:>12.4}{:>12.4}{:>12.4}{:>12.4}",
                    name, e.value, e.se, e.lower, e.upper
                )
                .unwrap(),
                None => writeln!(o, "  {:<28}{:>12}", name, "Undefined").unwrap(),
            }
        }
        writeln!(
            o,
            "  (exposed = {} {}, ill = {} {})",
            r.exposure, r.rows[0].0, r.outcome, r.outcome_levels[0]
        )
        .unwrap();
    }
    if r.missing > 0 {
        writeln!(o, "  ({} records with a missing value left out)", r.missing).unwrap();
    }
    o.push('\n');
    o
}

/// MEANS ... PSUVAR=: weighted means with SE and limits, by group, and the
/// difference of two groups.
pub fn cs_means(r: &CsMeans, confidence: f64) -> String {
    let mut o = String::new();
    let pct = format!("{:.0}%", confidence * 100.0);
    let title = match &r.by {
        Some(b) => format!("{} by {b}", r.variable),
        None => r.variable.clone(),
    };
    writeln!(o, "\n  Complex sample means: {title}").unwrap();
    design_line(&mut o, &r.design, confidence);
    let w = r.rows.iter().map(|x| x.label.chars().count()).max().unwrap_or(5).max(10) + 2;
    writeln!(
        o,
        "\n  {:<w$}{:>8}{:>12}{:>11}{:>11}{:>11}{:>11}{:>11}",
        r.by.as_deref().unwrap_or(""),
        "Count",
        "Mean",
        "Std Err",
        format!("{pct} LCL"),
        format!("{pct} UCL"),
        "Min",
        "Max"
    )
    .unwrap();
    for x in &r.rows {
        writeln!(
            o,
            "  {:<w$}{:>8}{:>12.4}{:>11.4}{:>11.4}{:>11.4}{:>11}{:>11}",
            x.label, x.count, x.mean.value, x.mean.se, x.mean.lower, x.mean.upper, x.min, x.max
        )
        .unwrap();
    }
    if let Some(e) = r.difference {
        writeln!(
            o,
            "  {:<w$}{:>8}{:>12.4}{:>11.4}{:>11.4}{:>11.4}",
            "Difference", "", e.value, e.se, e.lower, e.upper
        )
        .unwrap();
    }
    if r.missing > 0 {
        writeln!(o, "  ({} records with a missing value left out)", r.missing).unwrap();
    }
    o.push('\n');
    o
}

fn row(o: &mut String, name: &str, e: &Estimate, method: &str) {
    let f = |v: Option<f64>| v.map(num).unwrap_or_else(|| "Undefined".into());
    let value = if name.is_empty() { String::new() } else { f(e.value) };
    writeln!(*o, "  {:<32}{:>10}  {:>10}  {:>10}  ({method})", name, value, f(e.lower), f(e.upper))
        .unwrap();
}

/// A number with 4 decimals; Infinity / Undefined.
pub fn num(v: f64) -> String {
    if v.is_infinite() {
        "Infinity".into()
    } else if v.is_nan() {
        "Undefined".into()
    } else {
        format!("{v:.4}")
    }
}

/// A p-value with 10 decimals (scientific below 1e-10); Undefined for NaN.
pub fn p(v: f64) -> String {
    if v.is_nan() {
        return "Undefined".into();
    }
    if v < 1e-10 {
        format!("{v:.2e}")
    } else {
        format!("{v:.10}")
    }
}

/// MATCH: the sets, the pair table (1:1), MH and conditional odds ratios.
pub fn matched(r: &crate::matched::MatchResult) -> String {
    let mut o = String::new();
    writeln!(
        o,
        "\n  MATCHED ANALYSIS  exposure {}, outcome {} (cases = Yes), sets by {}",
        r.exposure,
        r.outcome,
        r.match_vars.join(", ")
    )
    .unwrap();
    writeln!(
        o,
        "  {} matched sets: {} cases, {} controls; matching {}",
        r.sets, r.cases, r.controls, r.ratio
    )
    .unwrap();
    if r.uninformative > 0 {
        writeln!(o, "  ({} set(s) with only cases or only controls left out)", r.uninformative)
            .unwrap();
    }
    if r.missing > 0 {
        writeln!(o, "  ({} record(s) with a missing value left out)", r.missing).unwrap();
    }
    let g = |v: f64| if v.is_finite() { num(v) } else { "Undefined".into() };
    if let Some((t, a)) = &r.pairs {
        writeln!(o, "\n  {:<22}{:>18}{:>20}", "", "Control exposed", "Control unexposed").unwrap();
        writeln!(o, "  {:<22}{:>18}{:>20}", "Case exposed", t[0], t[1]).unwrap();
        writeln!(o, "  {:<22}{:>18}{:>20}", "Case unexposed", t[2], t[3]).unwrap();
        match a {
            Some(a) => {
                writeln!(o, "\n  {:<34}{:>10}  {:>10}  {:>10}", "", "Estimate", "Lower", "Upper")
                    .unwrap();
                let (tl, tu) = a
                    .taylor
                    .map_or(("Undefined".to_string(), "Undefined".to_string()), |(l, u)| {
                        (num(l), num(u))
                    });
                writeln!(
                    o,
                    "  {:<34}{:>10}  {:>10}  {:>10}  (Taylor)",
                    "Odds ratio (pairs X / Y)",
                    g(a.odds_ratio),
                    tl,
                    tu
                )
                .unwrap();
                writeln!(
                    o,
                    "  {:<34}{:>10}  {:>10}  {:>10}  (exact)",
                    "",
                    "",
                    g(a.exact.0),
                    g(a.exact.1)
                )
                .unwrap();
                writeln!(o, "\n  {:<34}{:>10}  {:>12}", "", "Chi-square", "p").unwrap();
                writeln!(
                    o,
                    "  {:<34}{:>10}  {:>12}",
                    "McNemar, uncorrected",
                    num(a.mcnemar),
                    p(a.mcnemar_p)
                )
                .unwrap();
                writeln!(
                    o,
                    "  {:<34}{:>10}  {:>12}",
                    "McNemar, corrected",
                    num(a.mcnemar_corrected),
                    p(a.mcnemar_corrected_p)
                )
                .unwrap();
                writeln!(o, "  {:<34}{:>10}  {:>12}", "Fisher exact", "", p(a.exact_p_two_tailed))
                    .unwrap();
                writeln!(o, "  {:<34}{:>10}  {:>12}", "Mid-p exact", "", p(a.mid_p_two_tailed))
                    .unwrap();
            }
            None => writeln!(o, "\n  No discordant pairs: nothing to estimate.").unwrap(),
        }
    }
    writeln!(o, "\n  {:<34}{:>10}  {:>10}  {:>10}", "", "Estimate", "Lower", "Upper").unwrap();
    match &r.mh {
        Some((or, ci)) => {
            let (l, u) = ci.map_or(("Undefined".to_string(), "Undefined".to_string()), |(l, u)| {
                (num(l), num(u))
            });
            writeln!(
                o,
                "  {:<34}{:>10}  {:>10}  {:>10}",
                "Mantel-Haenszel odds ratio",
                g(*or),
                l,
                u
            )
            .unwrap();
        }
        None => writeln!(o, "  {:<34}{:>10}", "Mantel-Haenszel odds ratio", "Undefined").unwrap(),
    }
    match &r.conditional {
        Ok(t) => writeln!(
            o,
            "  {:<34}{:>10}  {:>10}  {:>10}  p = {}",
            "Conditional MLE odds ratio",
            g(t.odds_ratio),
            g(t.lower),
            g(t.upper),
            p(t.p)
        )
        .unwrap(),
        Err(e) => writeln!(o, "  Conditional MLE odds ratio: {e}").unwrap(),
    }
    writeln!(o).unwrap();
    o
}

#[cfg(test)]
#[test]
fn displayed_frequency_limits_are_exact_above_the_classic_cutoff() {
    let data = epi_data::Dataset {
        columns: vec![epi_data::Column::new(
            "Case",
            epi_data::ColumnData::Number(
                (0..300).map(|i| Some(if i == 0 { 1.0 } else { 0.0 })).collect(),
            ),
        )],
    };
    let table = crate::freq(&data, "Case", &Default::default()).unwrap();
    assert_eq!(table.method, epi_stats::freq::LimitMethod::Wilson);
    let display = FrequencyOutput::new(0..0, &table, true);
    // R: 100 * binom.test(1, 300)$conf.int.
    assert_eq!(display.rows[2][4..], ["0.01%", "1.84%"]);
    assert_eq!(FrequencyOutput::new(0..0, &table, false).rows[0].len(), 4);
}
