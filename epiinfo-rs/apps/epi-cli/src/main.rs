//! `epi` — Epi Info statistics from the command line.
//!
//!   epi tables 46 29 17 33            single 2x2 table (StatCalc "Tables 2x2")
//!   epi tables 46 29 17 33 --conf 0.99

use epi_analysis::report;
use epi_stats::TwoByTwo;
use std::process::ExitCode;

const USAGE: &str = "usage: epi tables <a> <b> <c> <d> [--conf 0.95]
       epi tables <file> [--form NAME] [--strata VAR] EXPOSURE OUTCOME
       epi freq <file> [--form NAME] [--missing] [--codes] VARIABLE...
       epi run <program.pgm>   (Epi Info Analysis commands)
       epi means <file> [--form NAME] VARIABLE [BY]
       epi means <file> [--form NAME] --hours FROM TO [BY]   (hours between two date-times)
       epi logistic <file> [--form NAME] [--conf 0.95] [--match SET] OUTCOME TERM...
             (--match: conditional logistic regression for matched sets)
       epi kmsurvival <file> [--form NAME] [--by GROUP] TIME STATUS FAILURE-VALUE
             e.g. epi kmsurvival Sample.mdb --form LEUKEM2 --by TREATMENT SURVTIME CENSORED 0
       epi coxph <file> [--form NAME] [--conf 0.95] [--strata VAR] TIME STATUS FAILURE-VALUE TERM...
             e.g. epi coxph Sample.mdb --form Addicts Survival_Time_Days Status 1 Clinic Prison_Record Methadone_dose__mg_day_
       epi graph <file> [--form NAME] [--type epicurve|column|stacked|bar|line|area|pie|scatter] [--by VAR]
                 [--interval '6 hours'] [--start '1940-04-18 18:00'] [--theme dark] [--out FILE.svg] VARIABLE
             (an epidemic curve by default; prints the counts and writes the SVG)
       epi write <file> [--form NAME] [--replace|--append] OUT.csv|OUT.db:TABLE [VARIABLE...]
             (save or convert data; all variables when none are named)
       epi import <old.mdb> <new.db>   (an Epi Info 7 project, ready for entry in Enter)
       epi regress <file> [--form NAME] [--conf 0.95] [--no-intercept] OUTCOME TERM...   (linear)
             terms: AGE, (AGEGROUP) for a number as categories, VANILLA*SEX

  complex samples: add --psu CLUSTER [--weight W] [--design-strata S] to
        freq, tables or means (Taylor-series SEs, as Epi Info's PSUVAR=).
  weights: --weight COUNT without --psu counts each record COUNT times
        (freq, tables, means, kmsurvival, logistic, regress, coxph).

  freq: file is .csv, .xlsx/.xls/.ods, .db (SQLite / Epi Info) or .mdb;
        --form picks the form, table or sheet; --missing counts (.) too;
        --codes shows stored codes instead of value labels (as Epi Info).

                Outcome+  Outcome-
    Exposed+       a         b
    Exposed-       c         d";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some(k @ ("tables" | "freq" | "means")) => match survey_options(&args[1..]) {
            (rest, Some(spec)) => survey_cmd(k, &rest, spec),
            (rest, None) => match k {
                "tables" => tables(&rest),
                "freq" => freq_cmd(&rest),
                _ => means_cmd(&rest),
            },
        },
        Some("run") => run_cmd(&args[1..]),
        Some("logistic") => model_cmd(&args[1..], false),
        Some("regress") => model_cmd(&args[1..], true),
        Some("kmsurvival") => km_cmd(&args[1..]),
        Some("coxph") => cox_cmd(&args[1..]),
        Some("graph") => graph_cmd(&args[1..]),
        Some("write") => write_cmd(&args[1..]),
        Some("import") => match &args[1..] {
            [from, to] => {
                let here = std::env::current_dir().unwrap_or_default();
                match epi_data::project::Project::import_mdb(
                    &epi_data::resolve(&here, from),
                    &epi_data::resolve(&here, to),
                ) {
                    Ok(p) => {
                        println!(
                            "  imported into {}: forms {}",
                            to,
                            p.form_names().unwrap_or_default().join(", ")
                        );
                        ExitCode::SUCCESS
                    }
                    Err(e) => {
                        eprintln!("{e}");
                        ExitCode::from(1)
                    }
                }
            }
            _ => {
                eprintln!("usage: epi import <old.mdb> <new.db>");
                ExitCode::from(2)
            }
        },
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn tables(args: &[String]) -> ExitCode {
    // A file name first: cross-tabulate two variables from data.
    if let Some(first) = args.first() {
        if first != "--conf" && first.parse::<f64>().is_err() {
            return tables_data(args);
        }
    }
    let mut conf = 0.95;
    let mut cells = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--conf" {
            match it.next().and_then(|v| v.parse::<f64>().ok()) {
                Some(v) if v > 0.0 && v < 1.0 => conf = v,
                _ => {
                    eprintln!("--conf needs a number between 0 and 1, e.g. 0.95");
                    return ExitCode::from(2);
                }
            }
        } else {
            match a.parse::<f64>() {
                Ok(v) if v >= 0.0 && v.fract() == 0.0 => cells.push(v),
                _ => {
                    eprintln!("cell counts must be whole numbers >= 0, got {a:?}");
                    return ExitCode::from(2);
                }
            }
        }
    }
    let [a, b, c, d] = cells[..] else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let r = TwoByTwo::new(a, b, c, d).analyze(conf);
    print!(
        "{}",
        report::cells(
            "Exposure",
            "Outcome",
            &["Exposed+".into(), "Exposed-".into()],
            &["Outcome+".into(), "Outcome-".into()],
            &[vec![a as u64, b as u64], vec![c as u64, d as u64]],
        )
    );
    print!("{}", report::two_by_two(&r));
    ExitCode::SUCCESS
}

fn tables_data(args: &[String]) -> ExitCode {
    let mut it = args.iter();
    let path = it.next().expect("checked by caller");
    let (mut form, mut strata, mut vars) = (None, None, Vec::new());
    while let Some(a) = it.next() {
        match a.as_str() {
            "--form" => form = it.next().cloned(),
            "--strata" => strata = it.next().cloned(),
            v => vars.push(v.to_string()),
        }
    }
    let [exposure, outcome] = &vars[..] else {
        eprintln!("name an exposure and an outcome, e.g. epi tables oswego.mdb VANILLA ILL");
        return ExitCode::from(2);
    };
    let data = match open_data(path, form.as_deref()) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    if let Some(sv) = strata {
        return tables_strata(&data, exposure, outcome, &sv);
    }
    let t = match epi_analysis::crosstab(&data, exposure, outcome, None) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    print!("{}", report::crosstab(&t));
    ExitCode::SUCCESS
}

/// Take --psu / --weight / --design-strata out of the arguments.
/// `--weight` without `--psu`: each record counts this many times (set once
/// from the command line, applied when the data are read).
static COUNT_WEIGHT: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Read the data; with a count weight, repeat each record by its weight.
fn open_data(path: &str, form: Option<&str>) -> Result<epi_data::Dataset, String> {
    let d = epi_data::open(std::path::Path::new(path), form).map_err(|e| e.to_string())?;
    match COUNT_WEIGHT.get() {
        None => Ok(d),
        Some(w) => {
            let e = epi_analysis::weights::expand(&d, w).map_err(|e| e.to_string())?;
            eprintln!("  (--weight {w}: {} rows counted as {} records)", d.rows(), e.rows());
            Ok(e)
        }
    }
}

fn survey_options(args: &[String]) -> (Vec<String>, Option<epi_analysis::complex::SurveySpec>) {
    let (mut rest, mut psu, mut weight, mut strata) = (Vec::new(), None, None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--psu" => psu = it.next().cloned(),
            "--weight" => weight = it.next().cloned(),
            "--design-strata" => strata = it.next().cloned(),
            _ => rest.push(a.clone()),
        }
    }
    if psu.is_none() {
        if let Some(w) = &weight {
            let _ = COUNT_WEIGHT.set(w.clone());
        }
    }
    (rest, psu.map(|psu| epi_analysis::complex::SurveySpec { psu, strata, weight }))
}

/// FREQ / TABLES / MEANS with a complex sample design.
fn survey_cmd(kind: &str, args: &[String], spec: epi_analysis::complex::SurveySpec) -> ExitCode {
    let mut it = args.iter();
    let Some(path) = it.next() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let (mut form, mut vars) = (None, Vec::new());
    while let Some(a) = it.next() {
        match a.as_str() {
            "--form" => form = it.next().cloned(),
            v => vars.push(v.to_string()),
        }
    }
    let data = match epi_data::open(std::path::Path::new(path), form.as_deref()) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    use epi_analysis::complex;
    let out = match (kind, &vars[..]) {
        ("freq", vs) if !vs.is_empty() => vs
            .iter()
            .map(|v| complex::cs_freq(&data, v, &spec, 0.95).map(|r| report::cs_freq(&r, 0.95)))
            .collect::<Result<String, _>>(),
        ("tables", [e, o]) => {
            complex::cs_tables(&data, e, o, &spec, 0.95).map(|r| report::cs_tables(&r, 0.95))
        }
        ("means", [v]) => {
            complex::cs_means(&data, v, None, &spec, 0.95).map(|r| report::cs_means(&r, 0.95))
        }
        ("means", [v, b]) => {
            complex::cs_means(&data, v, Some(b), &spec, 0.95).map(|r| report::cs_means(&r, 0.95))
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match out {
        Ok(t) => {
            print!("{t}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    }
}

fn freq_cmd(args: &[String]) -> ExitCode {
    let mut it = args.iter();
    let Some(path) = it.next() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let (mut form, mut vars) = (None, Vec::new());
    let mut opts = epi_analysis::FreqOptions::default();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--form" => form = it.next().cloned(),
            "--missing" => opts.include_missing = true,
            "--codes" => opts.codes = true,
            v => vars.push(v.to_string()),
        }
    }
    if vars.is_empty() {
        eprintln!("name at least one variable, e.g. epi freq data.csv ILL");
        return ExitCode::from(2);
    }
    let data = match open_data(path, form.as_deref()) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    println!("\n  {} records, {} variables", data.rows(), data.columns.len());
    for v in &vars {
        match epi_analysis::freq(&data, v, &opts) {
            Ok(t) => print!("{}", report::freq(&t)),
            Err(e) => eprintln!("\n  {e}"),
        }
    }
    println!();
    ExitCode::SUCCESS
}

fn tables_strata(
    data: &epi_data::Dataset,
    exposure: &str,
    outcome: &str,
    strata_var: &str,
) -> ExitCode {
    let st = match epi_analysis::crosstab_strata(data, exposure, outcome, strata_var) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    print!("{}", report::strata(&st));
    ExitCode::SUCCESS
}

fn means_cmd(args: &[String]) -> ExitCode {
    let mut it = args.iter();
    let Some(path) = it.next() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let (mut form, mut vars, mut hours) = (None, Vec::new(), None);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--form" => form = it.next().cloned(),
            "--hours" => {
                match (it.next(), it.next()) {
                    (Some(f), Some(t)) => hours = Some((f.clone(), t.clone())),
                    _ => {
                        eprintln!("--hours needs two date-time variables, e.g. --hours TIMESUPPER DATEONSET");
                        return ExitCode::from(2);
                    }
                }
            }
            v => vars.push(v.to_string()),
        }
    }
    if let Some((from, to)) = &hours {
        vars.insert(0, format!("HOURS({from},{to})"));
    }
    let (var, by) = match &vars[..] {
        [v] => (v, None),
        [v, b] => (v, Some(b.as_str())),
        _ => {
            eprintln!("name a numeric variable and, optionally, a grouping variable, e.g. epi means data.mdb AGE ILL");
            return ExitCode::from(2);
        }
    };
    let mut data = match open_data(path, form.as_deref()) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    if let Some((from, to)) = &hours {
        let col = |n: &str| data.column(n).map(|c| c.data.clone());
        let derived = match (col(from), col(to)) {
            (Some(a), Some(b)) => a.hours_until(&b),
            _ => {
                eprintln!("no variable called \"{from}\" or \"{to}\"");
                return ExitCode::from(1);
            }
        };
        let Some(h) = derived else {
            eprintln!("--hours needs date or date-time variables");
            return ExitCode::from(1);
        };
        data.set_column(epi_data::Column::new(var.clone(), h));
    }
    let m = match epi_analysis::means(&data, var, by) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    print!("{}", report::means(&m));
    ExitCode::SUCCESS
}

fn model_cmd(args: &[String], linear: bool) -> ExitCode {
    let mut it = args.iter();
    let Some(path) = it.next() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let (mut form, mut conf, mut vars, mut matched, mut weight, mut intercept) =
        (None, 0.95, Vec::new(), None, None, true);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--form" => form = it.next().cloned(),
            "--match" if !linear => matched = it.next().cloned(),
            "--no-intercept" if linear => intercept = false,
            "--weight" => weight = it.next().cloned(),
            "--conf" => match it.next().and_then(|v| v.parse::<f64>().ok()) {
                Some(v) if v > 0.0 && v < 1.0 => conf = v,
                _ => {
                    eprintln!("--conf needs a number between 0 and 1, e.g. 0.95");
                    return ExitCode::from(2);
                }
            },
            v => vars.push(v.to_string()),
        }
    }
    let Some((outcome, terms)) = vars.split_first() else {
        eprintln!("name an outcome and terms, e.g. epi logistic oswego.mdb ILL VANILLA AGE");
        return ExitCode::from(2);
    };
    let terms: Vec<epi_analysis::TermSpec> =
        terms.iter().map(|t| epi_analysis::TermSpec::parse(t)).collect();
    let data = match epi_data::open(std::path::Path::new(path), form.as_deref()) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    let out = if linear {
        let r = if intercept {
            epi_analysis::regress_weighted(&data, outcome, &terms, weight.as_deref(), conf)
        } else {
            epi_analysis::regress_no_intercept(&data, outcome, &terms, weight.as_deref(), conf)
        };
        r.map(|r| report::regress(&r, conf))
    } else if let Some(m) = &matched {
        if weight.is_some() {
            eprintln!("--match with --weight is not supported; use one or the other");
            return ExitCode::from(2);
        }
        epi_analysis::logistic_matched(&data, outcome, &terms, m, conf)
            .map(|r| report::logistic(&r, conf))
    } else {
        epi_analysis::logistic_weighted(&data, outcome, &terms, weight.as_deref(), conf)
            .map(|r| report::logistic(&r, conf))
    };
    match out {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    }
}

fn km_cmd(args: &[String]) -> ExitCode {
    let mut it = args.iter();
    let Some(path) = it.next() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let (mut form, mut by, mut vars) = (None, None, Vec::new());
    while let Some(a) = it.next() {
        match a.as_str() {
            "--form" => form = it.next().cloned(),
            "--by" => by = it.next().cloned(),
            "--weight" => {
                if let Some(w) = it.next() {
                    let _ = COUNT_WEIGHT.set(w.clone());
                }
            }
            v => vars.push(v.to_string()),
        }
    }
    let [time, status, failure] = &vars[..] else {
        eprintln!("name the time, the status variable and the value meaning failure, e.g. epi kmsurvival data.csv --by TREATMENT SURVTIME CENSORED 0");
        return ExitCode::from(2);
    };
    let data = match open_data(path, form.as_deref()) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    match epi_analysis::kmsurvival(&data, time, by.as_deref(), status, failure, 0.95) {
        Ok(r) => {
            print!("{}", report::kmsurvival(&r, 0.95));
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    }
}

fn cox_cmd(args: &[String]) -> ExitCode {
    let mut it = args.iter();
    let Some(path) = it.next() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let (mut form, mut conf, mut strata, mut vars, mut weight) =
        (None, 0.95, Vec::new(), Vec::new(), None);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--form" => form = it.next().cloned(),
            "--strata" => strata.extend(it.next().cloned()),
            "--weight" => weight = it.next().cloned(),
            "--conf" => match it.next().and_then(|v| v.parse::<f64>().ok()) {
                Some(v) if v > 0.0 && v < 1.0 => conf = v,
                _ => {
                    eprintln!("--conf needs a number between 0 and 1, e.g. 0.95");
                    return ExitCode::from(2);
                }
            },
            v => vars.push(v.to_string()),
        }
    }
    let [time, status, failure, terms @ ..] = &vars[..] else {
        eprintln!("name the time, the status variable, the value meaning failure, then the terms");
        return ExitCode::from(2);
    };
    let terms: Vec<epi_analysis::TermSpec> =
        terms.iter().map(|t| epi_analysis::TermSpec::parse(t)).collect();
    let data = match epi_data::open(std::path::Path::new(path), form.as_deref()) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    match epi_analysis::coxph_weighted(
        &data,
        time,
        &terms,
        status,
        failure,
        &strata,
        weight.as_deref(),
        conf,
    ) {
        Ok(r) => {
            print!("{}", report::coxph(&r, conf));
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    }
}

fn graph_cmd(args: &[String]) -> ExitCode {
    use epi_analysis::graph;
    let mut it = args.iter();
    let Some(path) = it.next() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let (mut form, mut kind, mut by, mut interval, mut start, mut out, mut dark, mut vars) =
        (None, "epicurve".to_string(), None, None, None, None, false, Vec::new());
    while let Some(a) = it.next() {
        match a.as_str() {
            "--form" => form = it.next().cloned(),
            "--type" => kind = it.next().cloned().unwrap_or_default().to_ascii_lowercase(),
            "--by" => by = it.next().cloned(),
            "--interval" => match it.next().and_then(|s| graph::Interval::parse(s)) {
                Some(i) => interval = Some(i),
                None => {
                    eprintln!("--interval needs a count and unit, e.g. \"6 hours\", \"1 day\", \"2 weeks\"");
                    return ExitCode::from(2);
                }
            },
            "--start" => start = it.next().cloned(),
            "--out" => out = it.next().cloned(),
            "--theme" => dark = it.next().is_some_and(|t| t == "dark"),
            v => vars.push(v.to_string()),
        }
    }
    let (var, y) = match &vars[..] {
        [v] => (v, None),
        [x, y] if kind == "scatter" => (x, Some(y.clone())),
        _ => {
            eprintln!("name one variable to graph (two for a scatter), e.g. epi graph Sample.mdb --form Oswego --by ILL DATEONSET");
            return ExitCode::from(2);
        }
    };
    let data = match epi_data::open(std::path::Path::new(path), form.as_deref()) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    use graph::CountChart as C;
    let g = match kind.as_str() {
        "epicurve" | "epi" => {
            graph::epi_curve(&data, var, by.as_deref(), interval, start.as_deref())
        }
        "column" => graph::counts(&data, var, by.as_deref(), C::Column),
        "stacked" => graph::counts(&data, var, by.as_deref(), C::StackedColumn),
        "bar" => graph::counts(&data, var, by.as_deref(), C::Bar),
        "line" => graph::counts(&data, var, by.as_deref(), C::Line),
        "area" => graph::counts(&data, var, by.as_deref(), C::Area),
        "pie" => graph::counts(&data, var, None, C::Pie),
        "scatter" => {
            let Some(y) = &y else {
                eprintln!("a scatter needs two variables: X Y");
                return ExitCode::from(2);
            };
            graph::scatter(&data, var, y).map(|(chart, missing)| graph::Graph {
                chart,
                labels: vec![],
                missing,
            })
        }
        other => {
            eprintln!("unknown --type {other:?}; use epicurve, column, stacked, bar, line, area, pie or scatter");
            return ExitCode::from(2);
        }
    };
    let g = match g {
        Ok(g) => g,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    print!("\n  {}\n{}", g.chart.title, graph::table(&g));
    let theme = if dark { epi_graph::Theme::Dark } else { epi_graph::Theme::Light };
    let file = out.unwrap_or_else(|| format!("{var}.svg"));
    if let Err(e) = std::fs::write(&file, epi_graph::svg(&g.chart, theme, 900.0, 480.0)) {
        eprintln!("{file}: {e}");
        return ExitCode::from(1);
    }
    println!("\n  graph written to {file}\n");
    ExitCode::SUCCESS
}

fn write_cmd(args: &[String]) -> ExitCode {
    use epi_data::write::{write_csv, write_sqlite, WriteMode};
    let mut it = args.iter();
    let Some(path) = it.next() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let (mut form, mut mode, mut rest) = (None, WriteMode::New, Vec::new());
    while let Some(a) = it.next() {
        match a.as_str() {
            "--form" => form = it.next().cloned(),
            "--replace" => mode = WriteMode::Replace,
            "--append" => mode = WriteMode::Append,
            v => rest.push(v.to_string()),
        }
    }
    let Some((target, vars)) = rest.split_first() else {
        eprintln!("name where to write, e.g. epi write Sample.mdb --form Oswego oswego.csv");
        return ExitCode::from(2);
    };
    let data = match open_data(path, form.as_deref()) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    let mut cols = Vec::new();
    for v in vars {
        match data.column(v) {
            Some(c) => cols.push(c.clone()),
            None => {
                eprintln!("there is no variable called \"{v}\"");
                return ExitCode::from(1);
            }
        }
    }
    let out = if cols.is_empty() { data } else { epi_data::Dataset { columns: cols } };
    let here = std::env::current_dir().unwrap_or_default();
    let written =
        match target.rsplit_once(':').filter(|(f, _)| f.ends_with(".db") || f.ends_with(".sqlite"))
        {
            Some((file, table)) => write_sqlite(&epi_data::resolve(&here, file), table, &out, mode),
            None => write_csv(&epi_data::resolve(&here, target), &out, mode),
        };
    match written {
        Ok(n) => {
            println!("  {n} records, {} variables written to {target}", out.columns.len());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    }
}

fn run_cmd(args: &[String]) -> ExitCode {
    let [path] = args else {
        eprintln!("usage: epi run <program.pgm>");
        return ExitCode::from(2);
    };
    let path = std::path::Path::new(path);
    let src = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{}: {e}", path.display());
            return ExitCode::from(1);
        }
    };
    let program = match epi_analysis::program::parse(&src) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{}: {e}", path.display());
            return ExitCode::from(1);
        }
    };
    let dir = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let mut session = epi_analysis::program::Session::new(dir.clone());
    let result = session.run(&program);
    print!("{}", session.output);
    // charts: <program>_graph1.svg, ... next to the program
    let stem =
        path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "epi".into());
    for (i, chart) in session.graphs.iter().enumerate() {
        let file = dir.join(format!("{stem}_graph{}.svg", i + 1));
        match std::fs::write(&file, epi_graph::svg(chart, epi_graph::Theme::Light, 900.0, 480.0)) {
            Ok(()) => println!("  graph {} written to {}", i + 1, file.display()),
            Err(e) => eprintln!("{}: {e}", file.display()),
        }
    }
    match result {
        Ok(()) => {
            println!();
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("\n{}: {e}", path.display());
            ExitCode::from(1)
        }
    }
}
