//! Every example in docs/language.md runs, and each condition keeps the
//! people the manual says it keeps.

use epi_analysis::program::{parse, Session};
use epi_data::ColumnData;
use std::path::PathBuf;

const MANUAL: &str = include_str!("../../../docs/language.md");

fn run(program: &str) -> Session {
	let program = match program.contains("READ {") {
		true => program.to_string(),
		false => format!("READ {{people.csv}}\n{program}"),
	};
	let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/manual");
	let mut session = Session::new(folder);
	let parsed = parse(&program).unwrap_or_else(|e| panic!("{e}\n{program}"));
	session.run(&parsed).unwrap_or_else(|e| panic!("{e}\n{program}"));
	session
}

/// The IDs of the people a run has kept, as the manual writes them.
fn kept(session: &Session) -> String {
	let data = session.data.as_ref().unwrap();
	let ColumnData::Number(ids) = &data.column("ID").unwrap().data else {
		panic!("ID is a number")
	};
	let kept: Vec<String> = ids
		.iter()
		.zip(session.selection())
		.filter(|(_, keep)| *keep)
		.map(|(id, _)| id.unwrap().to_string())
		.collect();
	match kept.is_empty() {
		true => "none".into(),
		false => kept.join(", "),
	}
}

#[test]
fn every_program_runs() {
	let programs: Vec<&str> = MANUAL
		.split("```epi\n")
		.skip(1)
		.map(|rest| rest.split("```").next().unwrap())
		.collect();
	assert!(programs.len() >= 9);
	for program in programs {
		run(program);
	}
}

#[test]
fn every_condition_keeps_whom_it_says() {
	let mut checked = 0;
	for line in MANUAL.lines().filter(|l| l.starts_with("| `SELECT ")) {
		let mut cells = line.trim_matches('|').split(" | ").map(str::trim);
		let condition = cells.next().unwrap().trim_matches('`');
		let people = cells
			.find(|c| *c == "none" || c.split(", ").all(|n| n.parse::<u32>().is_ok()));
		let Some(people) = people else { continue };
		assert_eq!(kept(&run(condition)), people, "{condition}");
		checked += 1;
	}
	assert!(checked >= 20, "{checked}");
}

#[test]
fn every_listed_command_is_valid() {
	let list = MANUAL.split("## 8. All the commands").nth(1).unwrap();
	let list = list.split("## 9.").next().unwrap();
	let mut checked = 0;
	for row in list.lines().filter(|l| l.starts_with("| `")) {
		let commands = row[2..].split(" | ").next().unwrap();
		for command in commands.split('`').skip(1).step_by(2) {
			// "…" stands for lines left out
			if command.contains('…') {
				continue;
			}
			parse(command).unwrap_or_else(|e| panic!("{e}: {command}"));
			checked += 1;
		}
	}
	assert!(checked >= 45, "{checked}");
}
