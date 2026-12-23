	#[test]
	fn times() {
		use super::parse_time as t;
		assert_eq!(t("9:5").as_deref(), Some("09:05"));
		assert_eq!(t("0905").as_deref(), Some("09:05"));
		assert_eq!(t("21.30").as_deref(), Some("21:30"));
		assert_eq!(t("9:05 pm").as_deref(), Some("21:05"));
		assert_eq!(t("12:10am").as_deref(), Some("00:10"));
		assert_eq!(t("12 pm").as_deref(), Some("12:00"));
		assert_eq!(t("14").as_deref(), Some("14:00"));
		assert_eq!(t("25:00"), None);
		assert_eq!(t("13 pm"), None);
		assert_eq!(t("noon"), None);
	}
