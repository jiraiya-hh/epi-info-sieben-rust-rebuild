use epi_analysis::program::{eval, parse_expr, Val};
use epi_data::Dataset;

#[test]
fn nutrition_expressions() {
    let d = Dataset { columns: vec![] };
    let run = |s: &str| eval(&parse_expr(s).unwrap(), &d, 0);
    assert!(matches!(
        run(r#"PFROMZ(FORMAT(ZSCORE("CDC 2000","BMI",15.84488121173907,73,1),"Fixed"))"#),
        Ok(Val::Num(63.31))
    ));
    assert!(matches!(run("PFROMZ(9)"), Ok(Val::Num(99.99))));
    assert!(
        matches!(run(r#"ZSCORE("CDC 2000","WtLgth",85,14,1)"#),Ok(Val::Num(z)) if (z-2.00158703041266).abs()<1e-8)
    );
    assert!(matches!(run(r#"ZSCORE("CDC 2000","WtLgth",30,14,1)"#), Ok(Val::Missing)));
    assert!(matches!(run(r#"ZSCORE("WHO CGS","WtHt",12,85,1)"#), Ok(Val::Num(_))));
    assert!(matches!(run(r#"ZSCORE("NCHS 1977","BMI",16,73,1)"#), Ok(Val::Missing)));
    assert!(matches!(run(r#"ZSCORE("WHO 1978","WtHt",7.5,65,1)"#), Ok(Val::Num(0.0))));
}

#[test]
fn missing_score_explains_the_reference_boundary() {
    use epi_analysis::program::eval_with_notes;
    for (expr, expected) in [
        (r#"ZSCORE("WHO 2007","BMI",14,60,1)"#, "WHO 2006"),
        (r#"ZSCORE("CDC 2000","WtLgth",30,14,1)"#, "reference range"),
    ] {
        let mut message = String::new();
        let value = eval_with_notes(
            &parse_expr(expr).unwrap(),
            &Dataset { columns: vec![] },
            0,
            &mut |s| message.push_str(s),
        )
        .unwrap();
        assert!(matches!(value, Val::Missing));
        assert!(message.contains(expected));
    }
}
