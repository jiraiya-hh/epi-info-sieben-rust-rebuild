//! LOGISTIC on data: dummy coding, Yes/No terms, missing values and
//! interactions, checked against R glm(binomial).

use epi_analysis::{logistic, TermSpec};
use std::path::PathBuf;

fn close(got: f64, want: f64, what: &str) {
    assert!((got - want).abs() < 1e-7 * want.abs().max(1.0), "{what}: got {got}, R {want}");
}

/// (name, coefficient, SE) for each term, predictors then CONSTANT
fn check(fit: &epi_stats::logistic::LogisticFit, want: &[(&str, f64, f64)]) {
    let got: Vec<&str> = fit.terms.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(got, want.iter().map(|w| w.0).collect::<Vec<_>>());
    for (t, (name, b, se)) in fit.terms.iter().zip(want) {
        close(t.coef, *b, &format!("{name} coef"));
        close(t.se, *se, &format!("{name} se"));
    }
}

fn fixture() -> epi_data::Dataset {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/logistic_data.csv");
    epi_data::open(&path, None).unwrap()
}

/// Text with three values: two dummies against the lowest ("city"); one
/// record with DOSE missing is left out.
#[test]
fn text_dummies_and_yes_no() {
    let d = fixture();
    let terms: Vec<TermSpec> = ["GROUP", "DOSE", "SMOKER"].map(TermSpec::parse).into();
    let r = logistic(&d, "Y", &terms, 0.95).unwrap();
    assert_eq!((r.fit.n, r.missing), (79, 1));
    check(
        &r.fit,
        &[
            ("GROUP (rural/city)", -2.328246169589, 0.836987633930),
            ("GROUP (town/city)", -1.375717319187, 0.769875767626),
            ("DOSE", 0.366820946813, 0.123944357257),
            ("SMOKER (Yes/No)", 2.093846390889, 0.649784542689),
            ("CONSTANT", -0.817643041761, 0.864987910070),
        ],
    );
    close(-2.0 * r.fit.log_likelihood, 77.6477249644, "-2LL");
}

/// (DOSE) in parentheses: a number made categorical, reference = 1.
#[test]
fn number_in_parentheses_is_categorical() {
    let d = fixture();
    let r = logistic(&d, "Y", &[TermSpec::parse("(DOSE)")], 0.95).unwrap();
    assert_eq!(r.fit.terms.len(), 9); // 8 dummies + constant
    check(
        &epi_stats::logistic::LogisticFit { terms: r.fit.terms[..2].to_vec(), ..r.fit.clone() },
        &[
            ("DOSE (2/1)", 1.070441411701, 0.962387903182),
            ("DOSE (3/1)", -0.287682072452, 0.991631652043),
        ],
    );
    close(r.fit.terms[8].coef, -0.223143551314, "constant");
}

#[test]
fn errors() {
    let d = fixture();
    let t = [TermSpec::parse("DOSE")];
    assert!(logistic(&d, "GROUP", &t, 0.95).unwrap_err().to_string().contains("Yes/No"));
    assert!(logistic(&d, "Y", &[TermSpec::parse("NOPE")], 0.95).is_err());
    assert!(logistic(&d, "Y", &[], 0.95).is_err());
}

fn oswego() -> Option<epi_data::Dataset> {
    let dir = PathBuf::from(std::env::var_os("EPI_SAMPLES")?);
    Some(epi_data::open(&dir.join("Sample/Sample.mdb"), Some("Oswego")).unwrap())
}

/// CDC's Oswego data: ILL on VANILLA, CHOCOLATE, AGE and SEX; one record
/// has CHOCOLATE missing. Then VANILLA with a VANILLA*SEX interaction.
#[test]
fn oswego_models() {
    let Some(d) = oswego() else { return };
    let terms: Vec<TermSpec> = ["VANILLA", "CHOCOLATE", "AGE", "SEX"].map(TermSpec::parse).into();
    let r = logistic(&d, "ILL", &terms, 0.95).unwrap();
    assert_eq!(r.fit.n, 74);
    check(
        &r.fit,
        &[
            ("VANILLA (Yes/No)", 3.42662005930132, 0.8111461041503),
            ("CHOCOLATE (Yes/No)", -0.01182067359358, 0.6836878193705),
            ("AGE", 0.00499319907551, 0.0143626962409),
            ("SEX (Male/Female)", -1.37692430994931, 0.6660435150822),
            ("CONSTANT", -1.56332570024678, 1.0658702235391),
        ],
    );
    close(-2.0 * r.fit.log_likelihood, 66.4312270839, "-2LL");
    close(r.fit.likelihood_ratio.0, 32.6676244918, "LR");

    let r =
        logistic(&d, "ILL", &[TermSpec::parse("VANILLA"), TermSpec::parse("VANILLA * SEX")], 0.95)
            .unwrap();
    assert_eq!(r.fit.n, 75);
    check(
        &r.fit,
        &[
            ("VANILLA (Yes/No)", 3.70130197411, 0.822147143718),
            ("VANILLA (Yes/No) * SEX (Male/Female)", -1.08286393170, 0.701708044625),
            ("CONSTANT", -1.79175946923, 0.623609564462),
        ],
    );
    print!("{}", epi_analysis::report::logistic(&r, 0.95));
}

/// MATCHVAR: conditional logistic regression with a text set id, a text
/// exposure (reference "meat") and Yes/No outcome; one record has no set
/// id and is left out. Against R clogit(method = "exact").
#[test]
fn matched_sets() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/matched_data.csv");
    let d = epi_data::open(&path, None).unwrap();
    let terms: Vec<TermSpec> = ["DIET", "WEIGHT"].map(TermSpec::parse).into();
    let r = epi_analysis::logistic_matched(&d, "CASE", &terms, "PAIR", 0.95).unwrap();
    assert_eq!(r.missing, 1);
    check(
        &r.fit,
        &[
            ("DIET (mixed/meat)", -0.9804512583296, 0.4543478013962),
            ("DIET (veg/meat)", -1.3333090798942, 0.4742727026329),
            ("WEIGHT", 0.0612969308815, 0.0193171124576),
        ],
    );
    close(r.fit.log_likelihood_null, -69.1719210860, "null logLik");
    close(r.fit.log_likelihood, -57.0842237782, "logLik");
    let text = epi_analysis::report::logistic(&r, 0.95);
    assert!(text.contains("Conditional Logistic Regression: CASE (matched sets: PAIR)"));
    assert!(!text.contains("CONSTANT"));
}

/// LOGISTIC … NOINTERCEPT matches R's glm(Y ~ DOSE - 1, binomial):
/// coefficient 0.1432822449, SE 0.0455351547; LR = null deviance − deviance
/// = 109.517255 − 98.217402 on 1 df (null model: every p = 0.5).
#[test]
fn no_intercept_matches_r() {
    use epi_analysis::program::{parse, Session, Stmt};
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
    let p = parse("READ {logistic_data.csv}\nLOGISTIC Y = DOSE NOINTERCEPT\n").unwrap();
    assert!(matches!(&p[1].stmt, Stmt::Logistic { intercept: false, .. }));
    let d = epi_data::open(&dir.join("logistic_data.csv"), None).unwrap();
    let t = vec![epi_analysis::TermSpec::parse("DOSE")];
    let r = epi_analysis::logistic_no_intercept(&d, "Y", &t, None, 0.95).unwrap();
    assert_eq!(r.fit.terms.len(), 1, "no CONSTANT row");
    assert!((r.fit.terms[0].coef - 0.1432822449).abs() < 1e-7, "{}", r.fit.terms[0].coef);
    assert!((r.fit.terms[0].se - 0.0455351547).abs() < 1e-7, "{}", r.fit.terms[0].se);
    let (lr, df, _) = r.fit.likelihood_ratio;
    assert!((lr - (109.517255 - 98.217402)).abs() < 1e-5, "{lr}");
    assert_eq!(df, 1.0);
    let mut s = Session::new(dir);
    s.run(&p).unwrap();
    assert!(!s.output.contains("CONSTANT"), "{}", s.output);
}

/// LOGISTIC … NOINTERCEPT with a text predictor: R's `glm(ILL ~ G - 1,
/// binomial)` cell-means coding gives one coefficient per level —
/// logit(0.25), logit(0.5), logit(0.75).
#[test]
fn no_intercept_categorical_matches_r() {
    use epi_data::{Column, ColumnData, Dataset};
    let d = Dataset {
        columns: vec![
            Column::new(
                "ILL",
                ColumnData::YesNo(vec![
                    Some(true),
                    Some(false),
                    Some(false),
                    Some(false),
                    Some(true),
                    Some(true),
                    Some(false),
                    Some(false),
                    Some(true),
                    Some(true),
                    Some(true),
                    Some(false),
                ]),
            ),
            Column::new(
                "G",
                ColumnData::Text(vec![
                    Some("a".into()),
                    Some("a".into()),
                    Some("a".into()),
                    Some("a".into()),
                    Some("b".into()),
                    Some("b".into()),
                    Some("b".into()),
                    Some("b".into()),
                    Some("c".into()),
                    Some("c".into()),
                    Some("c".into()),
                    Some("c".into()),
                ]),
            ),
        ],
    };
    let r = epi_analysis::logistic_no_intercept(&d, "ILL", &[TermSpec::parse("G")], None, 0.95)
        .unwrap();
    let got: Vec<&str> = r.fit.terms.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(got, vec!["G (a)", "G (b)", "G (c)"]);
    let want = [-1.0986122887, 0.0, 1.0986122887];
    for (t, w) in r.fit.terms.iter().zip(want) {
        assert!((t.coef - w).abs() < 1e-6, "{w}: got {}", t.coef);
    }
}
