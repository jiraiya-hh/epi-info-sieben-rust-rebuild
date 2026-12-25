//! Sieben Link on a computer, to try the line without a phone:
//! `sieben-link TEXT [--here | --relay] [--port N]`, or `sieben-link --grey FILE WIDTH` for a
//! picture as grey bytes. The app itself is in android/.

use sieben_link::code::{read_picture, Base};
use sieben_link::{Link, Reach};

fn code(args: &[String]) -> Result<String, String> {
	let first = args.first().ok_or("Give the text of the code")?;
	if first != "--grey" {
		return Ok(first.clone());
	}
	let [_, file, width, ..] = args else { return Err("--grey FILE WIDTH".into()) };
	let grey = std::fs::read(file).map_err(|e| e.to_string())?;
	let width = width.parse().map_err(|_| "The width is not a number")?;
	read_picture(&grey, width).ok_or_else(|| "No code in this picture".into())
}

fn main() -> Result<(), String> {
	let args: Vec<String> = std::env::args().skip(1).collect();
	let text = code(&args)?;
	let has = |option: &str| args.iter().any(|a| a == option);
	let reach = match (has("--here"), has("--relay")) {
		(true, _) => Reach::Here,
		(_, true) => Reach::Relay,
		_ => Reach::Internet,
	};
	let mut base = Base::read(&text)?;
	// another place, when the computer itself is this one
	if let Some(at) = args.iter().position(|a| a == "--port") {
		let port = args.get(at + 1).and_then(|p| p.parse().ok());
		base.port = port.ok_or("--port NUMBER")?;
	}
	println!("{}: http://127.0.0.1:{}", base.name, base.port);
	let link = Link::start(reach)?;
	link.add(base)?;
	link.try_all();
	let mut before = String::new();
	loop {
		let now = link.state().to_string();
		if now != before {
			println!("{now}");
			before = now;
		}
		std::thread::sleep(std::time::Duration::from_millis(200));
	}
}
