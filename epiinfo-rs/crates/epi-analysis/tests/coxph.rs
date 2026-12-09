//! COXPH on CDC's Addicts sample (methadone clinics): Status 1 = left
//! treatment, Survival_Time_Days. Checked against R coxph(ties = "breslow").

use epi_analysis::{coxph, coxph_extended, program::parse_expr, TermSpec, TimeFunction};
use std::path::PathBuf;

fn close(got: f64, want: f64, what: &str) {
    assert!((got - want).abs() < 1e-8 * want.abs().max(1.0), "{what}: got {got}, R {want}");
}

fn addicts() -> Option<epi_data::Dataset> {
    let dir = PathBuf::from(std::env::var_os("EPI_SAMPLES")?);
    Some(epi_data::open(&dir.join("Sample/Sample.mdb"), Some("Addicts")).unwrap())
}

#[test]
fn addicts_models() {
    let Some(d) = addicts() else { return };
    let terms: Vec<TermSpec> =
        ["(Clinic)", "Prison_Record", "Methadone_dose__mg_day_"].map(TermSpec::parse).into();
    let r = coxph(&d, "Survival_Time_Days", &terms, "Status", "1", &[], 0.95).unwrap();
    assert_eq!((r.fit.n, r.failures), (238, 150));
    let want = [
        ("Clinic (2/1)", -0.9878581079082, 0.21145232748380),
        ("Prison_Record (1/0)", 0.3261332358585, 0.16794445007009),
        ("Methadone_dose__mg_day_", -0.0350450856796, 0.00640912494351),
    ];
    for (t, (name, b, se)) in r.fit.terms.iter().zip(want) {
        assert_eq!(t.name, name);
        close(t.coef, b, name);
        close(t.se, se, name);
    }
    close(-2.0 * r.fit.log_likelihood, 1347.2014976450, "-2LL");
    close(r.fit.score.0, 54.9130503101, "score");

    // stratified by clinic (separate baseline hazards)
    let terms: Vec<TermSpec> =
        ["Prison_Record", "Methadone_dose__mg_day_"].map(TermSpec::parse).into();
    let r =
        coxph(&d, "Survival_Time_Days", &terms, "Status", "1", &["Clinic".into()], 0.95).unwrap();
    close(r.fit.terms[0].coef, 0.3874425207248, "prison");
    close(r.fit.terms[0].se, 0.16983822682496, "prison se");
    close(r.fit.terms[1].coef, -0.0343994979482, "dose");
    close(-2.0 * r.fit.log_likelihood, 1194.2702502780, "-2LL stratified");
    assert!(epi_analysis::report::coxph(&r, 0.95).contains("stratified by Clinic"));
}

/// Without the samples: the leukaemia fixture, treatment as the only term
/// (Gehan's data less one record; R coxph Breslow).
#[test]
fn leukaemia_fixture() {
    let d =
        epi_data::open(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/km_data.csv"), None)
            .unwrap();
    let r =
        coxph(&d, "SURVTIME", &[TermSpec::parse("TREATMENT")], "CENSORED", "0", &[], 0.95).unwrap();
    assert_eq!(r.fit.terms[0].name, "TREATMENT (Placebo/6-MP)");
    close(r.fit.terms[0].coef, 1.62179654572, "treatment");
    close(r.fit.terms[0].se, 0.427774432642, "treatment se");
    assert!(coxph(&d, "SURVTIME", &[TermSpec::parse("TREATMENT")], "CENSORED", "9", &[], 0.95)
        .unwrap_err()
        .to_string()
        .contains("no failures"));
}

fn tf(text: &str) -> Option<TimeFunction> {
    Some(TimeFunction { expr: parse_expr(text).unwrap(), text: text.into() })
}

/// Extended Cox (time functions). Epi Info 7 parses `:time function:` but
/// never uses it, so R is the reference:
/// coxph(Surv(t, d) ~ x + tt(x), tt = function(x, t, ...) x * g(t), ties = "breslow").
#[test]
fn time_functions_fixture() {
    let d =
        epi_data::open(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/km_data.csv"), None)
            .unwrap();
    let terms = [TermSpec::parse("TREATMENT"), TermSpec::parse("TREATMENT")];
    let r = coxph_extended(
        &d,
        "SURVTIME",
        &terms,
        &[None, tf("LN(SURVTIME)")],
        "CENSORED",
        "0",
        &[],
        None,
        0.95,
    )
    .unwrap();
    assert_eq!(r.fit.terms[1].name, "TREATMENT (Placebo/6-MP) × LN(SURVTIME)");
    close(r.fit.terms[0].coef, 2.5556119246402, "treatment");
    close(r.fit.terms[0].se, 1.4650677625529, "treatment se");
    close(r.fit.terms[1].coef, -0.4241173331688, "treatment × ln t");
    close(r.fit.terms[1].se, 0.6180523894902, "treatment × ln t se");
    close(-2.0 * r.fit.log_likelihood, 163.2788036757, "-2LL");
    close(-2.0 * r.fit.log_likelihood_null, 180.3774552222, "-2LL null");
    let e = coxph_extended(
        &d,
        "SURVTIME",
        &terms,
        &[None, tf("RELAPSE")],
        "CENSORED",
        "0",
        &[],
        None,
        0.95,
    )
    .unwrap_err();
    assert!(e.to_string().contains("only the time variable"), "{e}");
}

/// Kleinbaum & Klein's addicts examples: Prison x ln(t), and clinic as a
/// step function (Heaviside) before / after one year.
#[test]
fn time_functions_addicts() {
    let Some(d) = addicts() else { return };
    let p = |s: &str| TermSpec::parse(s);
    let terms =
        [p("(Clinic)"), p("Prison_Record"), p("Methadone_dose__mg_day_"), p("Prison_Record")];
    let fns = [None, None, None, tf("LN(Survival_Time_Days)")];
    let r = coxph_extended(&d, "Survival_Time_Days", &terms, &fns, "Status", "1", &[], None, 0.95)
        .unwrap();
    let want = [
        (-0.97454312643352, 0.212652488752324),
        (0.80079186696247, 0.927122670150536),
        (-0.03518836117747, 0.006422544454948),
        (-0.08712247309145, 0.167348624256416),
    ];
    for (t, (b, se)) in r.fit.terms.iter().zip(want) {
        close(t.coef, b, &t.name);
        close(t.se, se, &t.name);
    }
    close(-2.0 * r.fit.log_likelihood, 1346.928775730, "-2LL");
    close(r.fit.score.0, 55.30604152808, "score");

    let terms = [p("Prison_Record"), p("Methadone_dose__mg_day_"), p("(Clinic)"), p("(Clinic)")];
    let fns = [None, None, tf("Survival_Time_Days < 365"), tf("Survival_Time_Days >= 365")];
    let r = coxph_extended(&d, "Survival_Time_Days", &terms, &fns, "Status", "1", &[], None, 0.95)
        .unwrap();
    let want = [
        (0.37813844283266, 0.169316837312047),
        (-0.03491941080646, 0.006464265041394),
        (-0.46529744284521, 0.251138189079098),
        (-1.79955325078763, 0.384636602842561),
    ];
    for (t, (b, se)) in r.fit.terms.iter().zip(want) {
        close(t.coef, b, &t.name);
        close(t.se, se, &t.name);
    }
    close(-2.0 * r.fit.log_likelihood, 1337.830391306, "-2LL heaviside");
}
