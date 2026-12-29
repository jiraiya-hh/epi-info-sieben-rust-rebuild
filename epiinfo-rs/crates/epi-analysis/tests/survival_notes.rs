use epi_analysis::program::{parse, Session};

fn sample() -> Session {
	let csv = "subject_id,days,arm,event\n\
		11,1,0,1\n12,2,1,1\n13,3,0,0\n14,4,1,1\n\
		15,5,0,1\n16,6,1,0\n17,7,1,1\n18,8,0,1\n";
	let mut s = Session::default();
	s.data = Some(epi_data::csv_reader::read_csv(csv.as_bytes()).unwrap());
	s
}

fn output(command: &str) -> String {
	let mut s = sample();
	s.run(&parse(command).unwrap()).unwrap();
	s.output
}

#[test]
fn one_record_per_group_suggests_checking_the_id() {
	let text = output("KMSURVIVAL days = subject_id * event (1)");
	let note = "Each group has only one record. Is subject_id an ID?";
	assert!(text.split_once("Kaplan-Meier Survival").unwrap().0.contains(note));
	let mut s = sample();
	let command = "COXPH days = arm * event (1) STRATAVAR=subject_id";
	// There is no within-stratum comparison to fit.
	assert!(s.run(&parse(command).unwrap()).is_err());
	assert!(s.output.contains(note), "{}", s.output);
}

#[test]
fn event_weights_warn_before_results_and_normal_runs_do_not() {
	for (cmd, title, effect) in [
		("KMSURVIVAL", "Kaplan-Meier Survival", "Records with 0 are left out"),
		("COXPH", "Cox Proportional Hazards", "Records with 0 have no weight"),
	] {
		let normal = format!("{cmd} days = arm * event (1)");
		let text = output(&normal);
		assert!(text.contains(title) && !text.contains("Note:"), "{text}");
		let weighted = output(&format!("{normal} WEIGHTVAR=EVENT"));
		let before = weighted.split_once(title).unwrap().0;
		assert!(before.contains("event is both the event and the weight"), "{weighted}");
		assert!(before.contains(effect));
	}
}
