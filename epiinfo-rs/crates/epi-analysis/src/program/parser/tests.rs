use super::*;

#[test]
fn parses_table1_and_rejects_bad_options() {
	let program = parse("TABLE1 Age (Sex) BY Ill STATISTIC=MEDIAN").unwrap();
	assert!(
		matches!(&program[0].stmt, Stmt::Table1 { vars, by: Some(by), median: true, pvalue: false }
			if vars == &[("Age".to_string(), false), ("Sex".to_string(), true)] && by == "Ill")
	);
	for source in [
		"TABLE1 Age BY Ill PVALUE STATISTIC=MEDIAN",
		"TABLE1 Age BY Ill STATISTIC=MEDIAN PVALUE",
	] {
		assert!(matches!(
			parse(source).unwrap()[0].stmt,
			Stmt::Table1 { median: true, pvalue: true, .. }
		));
	}
	for bad in [
		"TABLE1",
		"TABLE1 BY Ill",
		"TABLE1 Age BY",
		"TABLE1 Age STATISTIC=MODE",
		"TABLE1 Age STATISTIC MEDIAN",
		"TABLE1 *",
		"TABLE1 ()",
		"TABLE1 (A B)",
		"TABLE1 (A",
	] {
		assert!(parse(bad).is_err(), "{bad}");
	}
}

#[test]
fn angle_brackets_around_names() {
	for (src, name) in [
		("DEFINE <x> NUMERIC", "x"),
		("ASSIGN <x> = 1", "x"),
		("ASSIGN Hello = <[Age]> * 2", "Age"),
	] {
		assert_eq!(
			parse(src).unwrap_err().message,
			format!("remove the < > around {name}: they mark where to type a name")
		);
	}
	parse("SELECT Age < 5").unwrap();
	parse("SELECT Age > 5").unwrap();
}

#[test]
fn select_with_two_names() {
	let err = parse("LIST A\nSELECT A [Second field]").unwrap_err();
	assert_eq!(err.line, 2);
	assert_eq!(
		err.message,
		r#"SELECT needs a condition, such as SELECT SEX = "Female". To show variables, use LIST."#
	);
}

#[test]
fn parses_a_typical_program() {
	let src = r#"
* Oswego outbreak
READ {Sample.mdb}:Oswego
DEFINE Incubation NUMERIC
ASSIGN Incubation = HOURS(TIMESUPPER, DATEONSET)   // hours
IF AGE < 18 THEN
    ASSIGN Group = "Child"
ELSE
    ASSIGN Group = "Adult"
END
RECODE AGE TO AgeGroup
    LOVALUE - 17 = "0-17"
    18 - HIVALUE = "18+"
    ELSE = (.)
END
SELECT ILL = (+) AND NOT (SEX = "Male")
FREQ ILL SEX STRATAVAR=SEX
TABLES VANILLA ILL
MEANS AGE ILL
MISSINGCOMMAND /* not yet */
TYPEOUT "Done"
CORRELATE A B C
"#;
	let p = parse(src).unwrap();
	assert_eq!(p.len(), 12);
	assert!(matches!(&p[11].stmt, Stmt::Correlate(v) if v.len() == 3));
	assert!(
		matches!(&p[0].stmt, Stmt::Read { path, what: Some(w), .. } if path == "Sample.mdb" && w == "Oswego")
	);
	assert!(
		matches!(&p[2].stmt, Stmt::Assign { name, expr: Expr::Call(f, a) } if name == "Incubation" && f == "HOURS" && a.len() == 2)
	);
	assert!(
		matches!(&p[3].stmt, Stmt::If { then, otherwise, .. } if then.len() == 1 && otherwise.len() == 1)
	);
	assert!(
		matches!(&p[4].stmt, Stmt::Recode { rules, .. } if rules.len() == 3 && rules[0].0 == RecodeFrom::Range(None, Some(Expr::Num(17.0))))
	);
	assert!(
		matches!(&p[6].stmt, Stmt::Freq { vars, strata: Some(s), .. } if vars.len() == 2 && s == "SEX")
	);
	assert!(
		matches!(&p[9].stmt, Stmt::Unsupported { command, line: 20 } if command == "MISSINGCOMMAND")
	);
}

#[test]
fn precedence_and_errors() {
	let p = parse("ASSIGN x = 1 + 2 * 3 ^ 2\n").unwrap();
	let Stmt::Assign { expr, .. } = &p[0].stmt else { panic!() };
	// 1 + (2 * (3 ^ 2))
	assert!(
		matches!(expr, Expr::Bin(BinOp::Add, _, r) if matches!(**r, Expr::Bin(BinOp::Mul, _, _)))
	);
	let e = parse("IF x > 1 THEN\n  ASSIGN y = 2\n").unwrap_err();
	assert_eq!((e.line, e.message.as_str()), (1, "IF ... THEN has no END"));
	assert_eq!(
		parse("ASSIGN y = (1 + \n").unwrap_err().to_string(),
		"line 2: expected a value, found end of line"
	);
}

#[test]
fn parses_define_scopes() {
	let p = parse("DEFINE X GLOBAL NUMERIC\nDEFINE Y PERMANENT TEXTINPUT\nDEFINE Z STANDARD NUMERIC\nDEFINE W NUMERIC\n").unwrap();
	assert!(
		matches!(&p[0].stmt, Stmt::Define { name, kind: Some(k), scope: DefineScope::Global, .. } if name == "X" && k == "NUMERIC")
	);
	assert!(
		matches!(&p[1].stmt, Stmt::Define { name, kind: Some(k), scope: DefineScope::Permanent, .. } if name == "Y" && k == "TEXTINPUT")
	);
	assert!(
		matches!(&p[2].stmt, Stmt::Define { name, kind: Some(k), scope: DefineScope::Standard, .. } if name == "Z" && k == "NUMERIC")
	);
	assert!(
		matches!(&p[3].stmt, Stmt::Define { name, kind: Some(k), scope: DefineScope::Standard, .. } if name == "W" && k == "NUMERIC")
	);
}

#[test]
fn parses_typeout_formatting_options() {
	let p = parse("TYPEOUT \"Hi\"\n\
			 TYPEOUT \"Hi\" (BOLD, ITALIC, UNDERLINE)\n\
			 TYPEOUT \"Hi\" TEXTFONT RED 12\n\
			 TYPEOUT \"Hi\" (BOLD) TEXTFONT #FF0000 +2\n\
			 TYPEOUT \"Hi\" (STRIKEOUT)\n\
			 TYPEOUT {note.txt} (ITALIC) TEXTFONT BLUE -1\n")
	.unwrap();
	fn effects(s: &TypeoutStyle) -> Vec<&str> {
		s.effects.iter().map(String::as_str).collect()
	}
	assert!(
		matches!(&p[0].stmt, Stmt::Typeout { text, style } if text == "Hi" && effects(style).is_empty() && style.color.is_none() && style.size.is_none())
	);
	assert!(
		matches!(&p[1].stmt, Stmt::Typeout { text, style } if text == "Hi" && effects(style) == ["BOLD", "ITALIC", "UNDERLINE"])
	);
	assert!(
		matches!(&p[2].stmt, Stmt::Typeout { text, style } if text == "Hi" && style.color.as_deref() == Some("RED") && style.size.as_deref() == Some("12"))
	);
	assert!(
		matches!(&p[3].stmt, Stmt::Typeout { text, style } if text == "Hi" && effects(style) == ["BOLD"] && style.color.as_deref() == Some("#FF0000") && style.size.as_deref() == Some("+2"))
	);
	assert!(
		matches!(&p[4].stmt, Stmt::Typeout { text, style } if text == "Hi" && effects(style).is_empty() && style.notes == ["STRIKEOUT is not a TYPEOUT effect; ignored".to_string()])
	);
	assert!(
		matches!(&p[5].stmt, Stmt::TypeoutFile { path, style } if path == "note.txt" && effects(style) == ["ITALIC"] && style.color.as_deref() == Some("BLUE") && style.size.as_deref() == Some("-1"))
	);
}

#[test]
fn a_name_in_brackets_may_have_brackets_or_a_line_break() {
	let names = |source: &str| match &parse(source).unwrap()[0].stmt {
		Stmt::List { vars, .. } => vars.clone(),
		other => panic!("{other:?}"),
	};
	assert_eq!(
		names("LIST [Weight [kg]] [First Name] AGE"),
		["Weight [kg]", "First Name", "AGE"]
	);
	assert_eq!(names("LIST [GPS\nLat]"), ["GPS Lat"]);
	assert_eq!(names("LIST [a[b] AGE"), ["a[b", "AGE"]);
	for name in ["AGE", "GPS Lat", "Weight [kg]", "2nd dose", "Tested Yr."] {
		assert_eq!(names(&format!("LIST {}", crate::program::name_ref(name))), [name]);
	}
}

#[test]
fn logistic_pvalue_still_accepts_a_percent_sign() {
	let program = parse("LOGISTIC Ill = Age PVALUE=95%").unwrap();
	assert!(matches!(&program[0].stmt, Stmt::Logistic(spec) if spec.confidence == 0.95));
}

/// The levels of an expression, counted without recursion.
fn height(e: &Expr) -> usize {
	let (mut most, mut open) = (0, vec![(e, 1)]);
	while let Some((e, level)) = open.pop() {
		most = most.max(level);
		match e {
			Expr::Neg(x) | Expr::Not(x) => open.push((x, level + 1)),
			Expr::Bin(_, l, r) => open.extend([(&**l, level + 1), (&**r, level + 1)]),
			Expr::Call(_, args) => open.extend(args.iter().map(|a| (a, level + 1))),
			_ => {}
		}
	}
	most
}

/// Run on the stack a program has (Windows gives a test thread less).
fn with_room(test: fn()) {
	std::thread::Builder::new().stack_size(16 << 20).spawn(test).unwrap().join().unwrap();
}

#[test]
fn a_long_list_of_conditions_makes_a_low_tree() {
	with_room(|| {
		for word in ["OR", "AND"] {
			let list: Vec<_> = (0..20_000).map(|i| format!("AGE = {i}")).collect();
			let e = parse_expr(&list.join(&format!(" {word} "))).unwrap();
			assert!(height(&e) < 80, "{word}: {}", height(&e));
			// every condition is still there, in order
			let (mut seen, mut open) = (Vec::new(), vec![&e]);
			while let Some(e) = open.pop() {
				match e {
					Expr::Bin(BinOp::Eq, _, n) => seen.push((**n).clone()),
					Expr::Bin(_, l, r) => open.extend([&**r, &**l]),
					other => panic!("{other:?}"),
				}
			}
			assert!(seen.into_iter().eq((0..20_000).map(|i| Expr::Num(f64::from(i)))));
		}
	});
}

#[test]
fn a_short_list_of_conditions_keeps_its_shape() {
	let e = parse_expr("A OR B OR C XOR D OR E").unwrap();
	let v = |s: &str| Box::new(Expr::Var(s.into()));
	let or = |l, r| Box::new(Expr::Bin(BinOp::Or, l, r));
	let left = Box::new(Expr::Bin(BinOp::Xor, or(or(v("A"), v("B")), v("C")), v("D")));
	assert_eq!(e, *or(left, v("E")));
}

#[test]
fn a_wild_program_gets_a_message_and_no_crash() {
	with_room(|| {
		let nested = |n: usize, open: &str, close: &str| {
			format!("SELECT {}AGE{} > 0", open.repeat(n), close.repeat(n))
		};
		let ifs = |n: usize| {
			format!("{}X = 1\n{}", "IF AGE > 0 THEN\n".repeat(n), "END\n".repeat(n))
		};
		let sum = |n: usize| format!("X = 1{}", " + 1".repeat(n));
		for good in [
			nested(250, "(", ")"),
			nested(250, "ABS(", ")"),
			nested(250, "-", ""),
			ifs(250),
			sum(1000),
		] {
			parse(&good).unwrap();
		}
		for (bad, says) in [
			(nested(251, "(", ")"), "250 brackets"),
			(nested(100_000, "(", ")"), "250 brackets"),
			(nested(100_000, "ABS(", ")"), "250 brackets"),
			(nested(100_000, "-", ""), "250 brackets"),
			(nested(100_000, "NOT ", ""), "250 brackets"),
			(format!("X = 2{}", " ^ 2".repeat(100_000)), "250 brackets"),
			(ifs(251), "250 IF blocks"),
			(ifs(100_000), "250 IF blocks"),
			(sum(1001), "1000 values"),
			(sum(100_000), "1000 values"),
		] {
			let error = parse(&bad).unwrap_err().message;
			assert!(error.contains(says), "{error}");
		}
	});
}
