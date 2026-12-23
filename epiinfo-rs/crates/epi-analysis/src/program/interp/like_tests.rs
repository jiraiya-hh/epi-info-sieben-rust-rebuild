	use super::*;

	#[test]
	fn like_matches_as_epi_info() {
		assert!(like("hepatitis a", "hep*"));
		assert!(like("hep", "hep*"));
		assert!(!like("chep", "hep*"));
		assert!(like("chronic heart failure", "*heart*"));
		assert!(like("a1", "a?"));
		assert!(!like("a12", "a?"));
		assert!(like("abcbc", "*bc"));
		let d = Dataset {
			columns: vec![epi_data::Column::new(
				"Disease",
				epi_data::ColumnData::Text(vec![Some("Hepatitis B".to_string())]),
			)],
		};
		let e = crate::program::parse_expr("Disease LIKE \"HEP*\"").unwrap();
		assert_eq!(eval(&e, &d, 0), Ok(Val::Bool(true)));
		let e = crate::program::parse_expr("NOT Disease LIKE \"MEAS*\"").unwrap();
		assert_eq!(eval(&e, &d, 0), Ok(Val::Bool(true)));
	}
