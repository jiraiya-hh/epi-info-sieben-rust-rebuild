//! Share → Collect with phones: start and stop receiving, the code to scan,
//! and what has arrived.

use super::*;
use crate::phone::far::{Far, Key, Leads, Reach};
use crate::phone::receive::{Arrival, Target};
use crate::phone::server::{random_hex, Event, Login, Server as PhoneServer};
use epi_data::postgres_security::is_tailscale_ip;
use epi_ui::icons::{self, Icon};
use std::net::{IpAddr, Ipv4Addr};

const PORT: u16 = 8085;
/// Arrivals listed; older ones are only counted.
const LISTED: usize = 200;
/// The file window that saves the code.
pub(super) const CODE: &str = "phone-code";
/// The one that saves the form as a file.
pub(super) const FORM: &str = "phone-form";

pub struct Phones {
	target: Target,
	/// The project as shown: never with a password.
	project: String,
	left_out: Vec<String>,
	addresses: Vec<IpAddr>,
	address: String,
	settings: Settings,
	/// Phones send files: nothing is received over a network.
	by_file: bool,
	/// Start at once, without the button (`--receive`).
	pub start_now: bool,
	server: Option<PhoneServer>,
	/// The line for phones on other networks.
	far: Option<Far>,
	/// The codes to scan while receiving: for the original ODK Collect, and
	/// for every other device (not for phones far away, which cannot reach
	/// the page).
	odk_code: Option<Code>,
	page_code: Option<Code>,
	error: Option<String>,
	/// Phones know another address from last time.
	moved_from: Option<String>,
	received: usize,
	again: usize,
	/// The newest first: time, record.
	arrivals: Vec<(String, Arrival)>,
	/// Refusals (true) and small news, newest first.
	notes: Vec<(bool, String)>,
}

/// A code to scan: what it says, and its picture.
struct Code {
	text: String,
	picture: egui::TextureHandle,
}

impl Code {
	fn new(ctx: &egui::Context, text: String) -> Result<Code, String> {
		let picture = code_picture(&text)?;
		let look = egui::TextureOptions::NEAREST;
		Ok(Code { picture: ctx.load_texture("phone-code", picture, look), text })
	}
}

/// Kept between days, so that a code scanned once goes on working.
#[derive(Debug, Clone, PartialEq)]
struct Settings {
	login: Login,
	port: u16,
	address: Option<String>,
	/// Phones come from other networks, with the helper app.
	far: bool,
	/// The code for the original ODK Collect is shown, which reads only its
	/// own; all other devices use one code.
	odk: bool,
	key: Key,
}

impl Settings {
	fn file() -> Result<PathBuf, String> {
		let dir = epi_data::files::settings_dir().ok_or("There is no settings folder")?;
		Ok(dir.join("phones.json"))
	}

	/// The saved ones; new ones, with a new password and key, when there are
	/// none. Damaged ones are an error: with new ones made quietly, no phone
	/// could send any more, and nobody would know why.
	fn load(file: &Path) -> Result<Settings, String> {
		let damaged = |why: &str| {
			format!("The phone settings are damaged ({why}). Bring back {} from a copy, or delete it; then every phone must scan a new code", file.display())
		};
		let saved: serde_json::Value = match std::fs::read_to_string(file) {
			Ok(text) => {
				serde_json::from_str(&text).map_err(|e| damaged(&e.to_string()))?
			}
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => serde_json::json!({}),
			Err(e) => return Err(format!("The phone settings cannot be read: {e}")),
		};
		let text = |key: &str| saved[key].as_str().map(str::to_string);
		let port = saved["port"].as_u64().and_then(|p| u16::try_from(p).ok());
		Ok(Settings {
			login: Login {
				user: "field".into(),
				password: text("password").map_or_else(|| random_hex(6), Ok)?,
			},
			port: port.unwrap_or(PORT),
			address: text("address"),
			far: saved["far"].as_bool().unwrap_or(false),
			odk: saved["odk"].as_bool().unwrap_or(false),
			key: match text("key") {
				Some(key) => Key::read(&key).ok_or_else(|| damaged("the key"))?,
				None => Key::new(),
			},
		})
	}

	/// Whole or not at all, and readable by this user only (as every
	/// temporary file is): the password and the key are in it.
	fn save(&self, file: &Path) -> std::io::Result<()> {
		let text = serde_json::json!({
			"password": self.login.password,
			"port": self.port,
			"address": self.address,
			"far": self.far,
			"odk": self.odk,
			"key": self.key.secret(),
		});
		let folder = file.parent().unwrap_or(Path::new("."));
		std::fs::create_dir_all(folder)?;
		let new = tempfile::NamedTempFile::new_in(folder)?;
		std::fs::write(new.path(), text.to_string())?;
		new.persist(file)?;
		Ok(())
	}
}

/// What the code holds: Collect's own settings format. For phones on other
/// networks `line` is added, which Collect passes over and the helper reads.
fn code_text(
	url: &str,
	login: &Login,
	name: &str,
	line: Option<serde_json::Value>,
) -> Result<String, String> {
	use base64::Engine;
	use std::io::Write;
	let mut settings = serde_json::json!({
		"general": {"server_url": url, "username": login.user, "password": login.password},
		"admin": {},
		"project": {"name": name, "icon": "S", "color": "#2F6F8F"},
	});
	if let Some(line) = line {
		settings["sieben"] = line;
	}
	let mut zip = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
	let packed = zip.write_all(settings.to_string().as_bytes()).and_then(|()| zip.finish());
	let packed = packed.map_err(|e| e.to_string())?;
	Ok(base64::engine::general_purpose::STANDARD.encode(packed))
}

/// A QR code as a picture, one point per square, with its white edge.
fn code_picture(text: &str) -> Result<egui::ColorImage, String> {
	// the largest squares: a screen is clean, so little repair is needed
	let code = qrcode::QrCode::with_error_correction_level(text, qrcode::EcLevel::L);
	let code = code.map_err(|e| e.to_string())?;
	let (n, edge) = (code.width(), 4);
	let side = n + 2 * edge;
	let mut picture = egui::ColorImage::filled([side, side], egui::Color32::WHITE);
	for (k, square) in code.to_colors().into_iter().enumerate() {
		if square == qrcode::Color::Dark {
			let at = (k / n + edge) * side + k % n + edge;
			picture.pixels[at] = egui::Color32::BLACK;
		}
	}
	Ok(picture)
}

/// The code large enough to print or send as a picture.
fn save_code(text: &str, file: &Path) -> Result<(), String> {
	const LARGER: u32 = 8;
	let small = code_picture(text)?;
	let width = small.size[0];
	let side = width as u32 * LARGER;
	let large = image::GrayImage::from_fn(side, side, |x, y| {
		let at = (y / LARGER) as usize * width + (x / LARGER) as usize;
		image::Luma([small.pixels[at].r()])
	});
	large.save_with_format(file, image::ImageFormat::Png).map_err(|e| e.to_string())
}

/// About 250 points, with every square the same number of pixels, so that
/// a phone's camera reads it at once.
fn even_size(squares: usize, pixels_per_point: f32) -> egui::Vec2 {
	let squares = squares as f32;
	let pixels = (250.0 * pixels_per_point / squares).round().max(1.0);
	egui::Vec2::splat(squares * pixels / pixels_per_point)
}

impl Phones {
	fn new(target: Target, project: String) -> Result<Phones, String> {
		let form = target.phone_form()?;
		let settings = Settings::load(&Settings::file()?)?;
		let addresses = epi_data::project::base::local_addresses();
		let address = addresses.first().map(IpAddr::to_string).unwrap_or_default();
		Ok(Phones {
			target,
			project,
			left_out: form.left_out,
			addresses,
			address,
			settings,
			by_file: false,
			start_now: false,
			server: None,
			far: None,
			odk_code: None,
			page_code: None,
			error: None,
			moved_from: None,
			received: 0,
			again: 0,
			arrivals: Vec::new(),
			notes: Vec::new(),
		})
	}

	/// Where phones reach the server. For the line that is this computer
	/// itself, so nothing on the Wi-Fi can.
	fn place(&self) -> Result<(IpAddr, u16), String> {
		if self.settings.far {
			return Ok((Ipv4Addr::LOCALHOST.into(), self.settings.key.port()));
		}
		let ip = self.address.trim().parse().map_err(|_| {
			tr("Type this computer's address on the Wi-Fi, like 192.168.1.5")
				.to_string()
		})?;
		Ok((ip, self.settings.port))
	}

	/// Start receiving, and make the code to scan.
	fn start(&mut self, ctx: &egui::Context) -> Result<(), String> {
		let (ip, port) = self.place()?;
		let far = self.settings.far;
		let wake = ctx.clone();
		let server = PhoneServer::start(
			self.target.clone(),
			self.settings.login.clone(),
			ip,
			port,
			Box::new(move || wake.request_repaint()),
		)?;
		let url = server.url();
		let line = far.then(|| self.line_in_code());
		let text = code_text(&url, &self.settings.login, &self.project, line)?;
		if far {
			let to = Leads::Phones((ip, port).into());
			self.far = Some(Far::start(&self.settings.key, to, Reach::Internet)?);
		}
		self.odk_code = Some(Code::new(ctx, text)?);
		self.page_code = if far { None } else { Some(Code::new(ctx, server.page())?) };
		self.moved_from = self.settings.address.replace(url.clone()).filter(|a| *a != url);
		self.save_settings()?;
		self.server = Some(server);
		Ok(())
	}

	fn save_settings(&self) -> Result<(), String> {
		let saved = self.settings.save(&Settings::file()?);
		saved.map_err(|e| format!("The phone settings could not be saved: {e}"))
	}

	/// The code on screen now.
	fn code(&self) -> Option<&Code> {
		let page = self.page_code.as_ref().filter(|_| !self.settings.odk);
		page.or(self.odk_code.as_ref())
	}

	/// What the helper needs: the key, and where this computer is now, so
	/// that a phone on the same Wi-Fi finds it also without the internet.
	fn line_in_code(&self) -> serde_json::Value {
		let port = self.settings.key.port();
		let here: Vec<String> = self
			.addresses
			.iter()
			.filter(|ip| ip.is_ipv4() && !is_tailscale_ip(**ip))
			.take(2)
			.map(|ip| format!("{ip}:{port}"))
			.collect();
		serde_json::json!({"key": self.settings.key.public(), "at": here})
	}

	/// Start; what went wrong is shown, and nothing is left half open.
	fn try_start(&mut self, ctx: &egui::Context) {
		self.error = self.start(ctx).err();
		if self.error.is_some() {
			self.stop();
		}
	}

	fn stop(&mut self) {
		self.far = None;
		self.server = None;
		self.odk_code = None;
		self.page_code = None;
	}

	/// Take in what phones did since the last frame; true if a record came.
	fn take_events(&mut self) -> bool {
		let events = self.server.as_ref().map(PhoneServer::events).unwrap_or_default();
		let mut came = false;
		for event in events {
			let now = epi_data::DateTime::local_now().time();
			let now = format!("{:02}:{:02}", now.0, now.1);
			let refused = !matches!(event, Event::FormTaken);
			let note = match event {
				Event::FormTaken => tr("A phone took the form").to_string(),
				Event::WrongPassword => {
					tr("A phone has an old password: scan the code again on it")
						.into()
				}
				Event::Refused(why) => {
					format!(
						"{}: {why}",
						tr("Refused; the record is still on the phone")
					)
				}
				Event::Arrived(arrival) => {
					came = true;
					self.arrived(now, arrival);
					continue;
				}
			};
			self.notes.insert(0, (refused, format!("{now}  {note}")));
			self.notes.truncate(LISTED);
		}
		came
	}

	fn arrived(&mut self, now: String, arrival: Arrival) {
		if arrival.new {
			self.received += 1;
		} else {
			self.again += 1;
			// another piece of a record in the list: its latest state counts
			if let Some((_, known)) =
				self.arrivals.iter_mut().find(|(_, a)| a.id == arrival.id)
			{
				known.problems = arrival.problems;
				return;
			}
		}
		self.arrivals.insert(0, (now, arrival));
		self.arrivals.truncate(LISTED);
	}

	/// Before starting: what this does, and the address.
	fn ready_ui(&mut self, ui: &mut egui::Ui) {
		ui.label(tr("Phones scan one code to get this form. Android phones with the app EpiInfoSieben Collect fill it in without a network and send later. iPhones, iPads and others fill it in as a web page, on the same Wi-Fi."));
		ui.add_space(8.0);
		self.ways_ui(ui);
		ui.add_space(8.0);
		if self.by_file {
			file_steps(ui);
		} else if self.settings.far {
			ui.label(tr("Each phone needs two apps: ODK Collect and EpiInfoSieben Link. The records are encrypted on the way. While a phone takes the form or sends, it and this computer both need the internet, and this window must be receiving."));
			ui.add_space(4.0);
			ui.weak(tr("If there is no direct way, they pass, still encrypted, through a public relay of the iroh project."));
		} else {
			self.wifi_ui(ui);
		}
		self.left_out_ui(ui, true);
	}

	/// The three ways to choose from, each with its picture.
	fn ways_ui(&mut self, ui: &mut egui::Ui) {
		let ways = [
			(false, false, Icon::Wifi, tr("Same Wi-Fi")),
			(false, true, Icon::FileLock, tr("Far away, with a file")),
			(
				true,
				false,
				Icon::Globe,
				tr("Far away, straight over the internet (on trial)"),
			),
		];
		egui::Grid::new("phone-ways").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
			for (far, by_file, between, words) in ways {
				let chosen = (self.settings.far, self.by_file) == (far, by_file);
				if ui.radio(chosen, words).clicked() {
					(self.settings.far, self.by_file) = (far, by_file);
				}
				icons::way(ui, &[Icon::Smartphone, between, Icon::Laptop])
					.on_hover_text(tr("From the phone to this computer"));
				ui.end_row();
			}
		});
	}

	/// The address phones on this Wi-Fi send to.
	fn wifi_ui(&mut self, ui: &mut egui::Ui) {
		ui.horizontal(|ui| {
			ui.label(tr("This computer's address"));
			ui.add(egui::TextEdit::singleline(&mut self.address).desired_width(140.0));
		});
		self.other_addresses(ui);
		if self.addresses.is_empty() {
			ui.label(tr("No network was found. Connect to the Wi-Fi, or turn on this computer's hotspot, and open this window again."));
		}
		ui.add_space(8.0);
		ui.label(if self.tailscale() {
			tr("Tailscale: phones that are in your Tailscale network can send from anywhere with internet, encrypted. Keep this computer on and this window receiving.")
		} else {
			tr("EpiInfoSieben Collect locks its records on the way; web pages and ODK Collect do not. Use your own Wi-Fi with a password, or this computer's hotspot; never a public one.")
		});
	}

	/// A cable, a second Wi-Fi, Tailscale: the first address is nearly
	/// always the right one.
	fn other_addresses(&mut self, ui: &mut egui::Ui) {
		let mut others: Vec<IpAddr> = self.addresses.clone();
		others.retain(|a| a.to_string() != self.address);
		if others.is_empty() {
			return;
		}
		let mut chosen = None;
		ui.horizontal(|ui| {
			ui.weak(tr("Other networks here:"));
			for ip in others {
				let name = if is_tailscale_ip(ip) { " (Tailscale)" } else { "" };
				let clicked = ui.link(format!("{ip}{name}")).clicked();
				chosen = clicked.then_some(ip).or(chosen);
			}
		});
		if let Some(ip) = chosen {
			self.address = ip.to_string();
		}
	}

	/// Whether phones will come over Tailscale, not the Wi-Fi.
	fn tailscale(&self) -> bool {
		self.address.trim().parse().is_ok_and(is_tailscale_ip)
	}

	fn left_out_ui(&self, ui: &mut egui::Ui, open: bool) {
		if self.left_out.is_empty() {
			return;
		}
		ui.add_space(8.0);
		egui::CollapsingHeader::new(tr("What is different on the phone"))
			.default_open(open)
			.show(ui, |ui| {
				egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
					for line in &self.left_out {
						ui.label(format!("• {line}"));
					}
				});
			});
	}

	/// While receiving: the code, and how to go on.
	fn running_ui(&mut self, ui: &mut egui::Ui) {
		ui.horizontal_top(|ui| {
			if let Some(Code { picture, .. }) = self.code() {
				ui.add(egui::Image::new(picture)
					.fit_to_exact_size(even_size(
						picture.size()[0],
						ui.pixels_per_point(),
					))
					.alt_text(tr("The code to scan")));
			}
			ui.add_space(8.0);
			ui.vertical(|ui| self.steps_ui(ui));
		});
		self.left_out_ui(ui, false);
		if let Some(far) = &self.far {
			line_state(ui, far);
			ui.separator();
			return self.arrivals_ui(ui);
		}
		self.other_code_ui(ui);
		ui.collapsing(tr("If a phone cannot connect"), |ui| {
			ui.label(tr("Is it on the same Wi-Fi? Some guest networks keep phones and computers apart: use this computer's hotspot."));
			ui.label(tr("Windows asks once if Enter may use the network: allow private networks."));
			crate::computers::firewall::help_for_phones(ui);
		});
		ui.separator();
		self.arrivals_ui(ui);
	}

	/// The other code, for those who need it. Both work all the time.
	fn other_code_ui(&mut self, ui: &mut egui::Ui) {
		let words = if self.settings.odk {
			tr("Back to the code for all phones")
		} else {
			tr("Using the original ODK Collect?")
		};
		if ui.link(words).clicked() {
			self.settings.odk = !self.settings.odk;
			self.error = self.save_settings().err();
		}
	}

	/// How it goes with the one code.
	fn one_code_steps(&self, ui: &mut egui::Ui) {
		if let Some(old) = &self.moved_from {
			let text = tr("The address is new since last time ({old}). Each phone must scan this code again before it sends. Its records are safe.");
			let text = text.replace("{old}", old);
			ui.label(egui::RichText::new(text).color(ui.visuals().warn_fg_color));
			ui.add_space(4.0);
		}
		let first = if self.tailscale() {
			tr("1. Turn on Tailscale on the phone.")
		} else {
			tr("1. Put the phone on the same Wi-Fi.")
		};
		ui.label(first);
		ui.add_space(4.0);
		ui.label(tr("2. Scan this code."));
		ui.add_space(8.0);
		for (who, how) in [
			(
				tr("Android, with EpiInfoSieben Collect"),
				tr("Works without a network after this. Later, back on this Wi-Fi, press Send. Without the app, the camera shows how to get it."),
			),
			(
				tr("iPhone, iPad, computer"),
				tr("The camera opens the form as a page. Send each record at once: the device keeps no copy."),
			),
		] {
			ui.label(egui::RichText::new(who).strong());
			ui.label(how);
			ui.add_space(8.0);
		}
		if let Some(code) = &self.page_code {
			ui.add(egui::Label::new(&code.text).selectable(true));
		}
	}

	fn steps_ui(&self, ui: &mut egui::Ui) {
		if self.page_code.is_some() && !self.settings.odk {
			return self.one_code_steps(ui);
		}
		if let Some(old) = &self.moved_from {
			let text = tr("The address is new since last time ({old}). On each phone that has the form already: in ODK Collect, open Settings, Project Management, Reconfigure with QR code, and scan this code. Do not add a second project.")
				.replace("{old}", old);
			ui.label(egui::RichText::new(text).color(ui.visuals().warn_fg_color));
			ui.add_space(4.0);
		}
		if self.far.is_some() {
			return far_steps(ui);
		}
		for step in [
			if self.tailscale() {
				tr("1. Turn on Tailscale on the phone.")
			} else {
				tr("1. Put the phone on the same Wi-Fi.")
			},
			tr("2. In ODK Collect, add a project and scan this code (once for each phone)."),
			tr("3. Download the form. After that it works without a network."),
			tr("4. Back here, start receiving again and send the records."),
		] {
			ui.label(step);
			ui.add_space(4.0);
		}
		let Some(server) = &self.server else { return };
		egui::Grid::new("phone-by-hand").num_columns(2).show(ui, |ui| {
			for (name, value) in [
				(tr("Address"), server.url()),
				(tr("User"), self.settings.login.user.clone()),
				(tr("Password"), self.settings.login.password.clone()),
			] {
				ui.label(egui::RichText::new(name).weak());
				ui.add(egui::Label::new(value).selectable(true));
				ui.end_row();
			}
		});
	}

	fn arrivals_ui(&self, ui: &mut egui::Ui) {
		let wrong = self.arrivals.iter().filter(|(_, a)| !a.problems.is_empty()).count();
		let mut line =
			tr("Records received: {n}").replace("{n}", &self.received.to_string());
		if wrong > 0 {
			line.push_str(&format!(" · {}: {wrong}", tr("to look at")));
		}
		ui.label(egui::RichText::new(line).strong());
		egui::ScrollArea::vertical().max_height(180.0).auto_shrink([false, true]).show(
			ui,
			|ui| {
				for (refused, note) in &self.notes {
					let text = egui::RichText::new(note);
					ui.label(if *refused {
						text.color(ui.visuals().error_fg_color)
					} else {
						text.weak()
					});
				}
				for (time, a) in &self.arrivals {
					ui.label(format!("{time}  {}", record_name(a)));
					for problem in &a.problems {
						ui.label(egui::RichText::new(format!(
							"       {problem}"
						))
						.color(ui.visuals().error_fg_color));
					}
				}
			},
		);
	}
}

/// What was pressed at the foot of the window.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Press {
	Nothing,
	Start,
	SaveCode,
	SaveForm,
	Close,
}

fn foot_ui(ui: &mut egui::Ui, running: bool, by_file: bool) -> Press {
	let choices = if by_file {
		[(tr("Save the form for phones…"), Press::SaveForm), (tr("Close"), Press::Close)]
	} else if running {
		[
			(tr("Stop receiving"), Press::Close),
			(tr("Save the code as a picture…"), Press::SaveCode),
		]
	} else {
		[(tr("Start receiving"), Press::Start), (tr("Cancel"), Press::Close)]
	};
	let mut pressed = Press::Nothing;
	ui.horizontal(|ui| {
		for (words, press) in choices {
			if ui.button(words).clicked() {
				pressed = press;
			}
		}
	});
	pressed
}

/// How it goes with files.
fn file_steps(ui: &mut egui::Ui) {
	ui.label(tr("Each phone needs one free app: EpiInfoSieben Collect."));
	ui.add_space(8.0);
	for (icon, step) in [
		(Icon::Forms, tr("1. Save the form for phones, and send this file to them once, by any messenger. It holds no records.")),
		(Icon::Pencil, tr("2. They open it in EpiInfoSieben Collect, and fill in the form without a network.")),
		(Icon::FileLock, tr("3. They send you a locked file with their records. Only this project can open it: Share → Open a received file…")),
		(Icon::FileCheck, tr("4. You send back a receipt, so that they know what arrived.")),
	] {
		ui.horizontal_top(|ui| {
			ui.add(icons::image(ui, icon, icons::Size::Medium));
			ui.add_space(4.0);
			ui.vertical(|ui| ui.label(step));
		});
		ui.add_space(8.0);
	}
}

/// How to go on with phones on other networks.
fn far_steps(ui: &mut egui::Ui) {
	for step in [
		tr("1. Send this code to the phones, or let them scan it. Whoever has it can send records here: share it privately."),
		tr("2. On the phone, open EpiInfoSieben Link and add the code."),
		tr("3. In ODK Collect, add a project with the same code and download the form."),
		tr("4. Collect without a network. Later, turn on the internet and EpiInfoSieben Link, ask that this window is receiving, and send."),
	] {
		ui.label(step);
		ui.add_space(4.0);
	}
}

/// Whether phones on other networks can come in, and how many are here.
fn line_state(ui: &mut egui::Ui, far: &Far) {
	// nothing else wakes the window when this changes
	ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
	ui.add_space(4.0);
	if far.online() {
		let phones = far.guests().to_string();
		ui.label(tr("Ready for phones on any network. Connected now: {n}")
			.replace("{n}", &phones));
	} else {
		let text = tr("Looking for the internet: only phones on this Wi-Fi can send now");
		ui.label(egui::RichText::new(text).color(ui.visuals().warn_fg_color));
	}
}

/// The record by its first answer, and the start of its phone's ID.
fn record_name(a: &Arrival) -> String {
	let short = |id: &str, n: usize| id.chars().take(n).collect::<String>();
	let name = if a.title.is_empty() { short(&a.id, 8) } else { a.title.clone() };
	if a.phone.is_empty() {
		return name;
	}
	format!("{name}  ·  {}", tr("phone {id}").replace("{id}", &short(&a.phone, 24)))
}

impl App {
	/// More: the menu line. Records of a form opened from a parent record
	/// need that link, which a phone cannot give.
	pub(super) fn phone_item(&mut self, ui: &mut egui::Ui) {
		let can = self.entry.as_ref().is_some_and(|e| e.parent.is_none());
		if ui.add_enabled(can, egui::Button::new(tr("Collect with phones…")))
			.on_hover_text(tr("Fill in this form on phones and tablets, and receive the records here"))
			.clicked()
		{
			self.open_phones();
			ui.close();
		}
	}

	pub(super) fn open_phones(&mut self) {
		if self.phones.is_some() {
			return;
		}
		let Some(entry) = &self.entry else { return };
		let target = Target { project: self.resolved(), form: entry.form.name.clone() };
		let name = Path::new(&self.path)
			.file_stem()
			.map(|s| s.to_string_lossy().to_string())
			.unwrap_or_default();
		match Phones::new(target, name) {
			Ok(phones) => self.phones = Some(phones),
			Err(e) => self.notice = Some(e),
		}
	}

	pub(super) fn phones_window(&mut self, ctx: &egui::Context) {
		let Some(phones) = &mut self.phones else { return };
		let came = phones.take_events();
		let running = phones.server.is_some();
		let mut pressed = Press::Nothing;
		let title = format!("{}: {}", tr("Collect with phones"), phones.target.form);
		egui::Window::new(title)
			.id(egui::Id::unique("collect-with-phones"))
			.collapsible(running)
			.resizable(false)
			.default_width(620.0)
			.default_pos([220.0, 110.0])
			.show(ctx, |ui| {
				ui.set_width(620.0);
				if running {
					phones.running_ui(ui);
				} else {
					phones.ready_ui(ui);
				}
				if let Some(e) = &phones.error {
					ui.label(egui::RichText::new(e)
						.color(ui.visuals().error_fg_color));
				}
				ui.add_space(8.0);
				pressed = foot_ui(ui, running, phones.by_file);
			});
		if std::mem::take(&mut phones.start_now) {
			pressed = Press::Start;
		}
		match pressed {
			Press::Nothing => {}
			Press::Start => phones.try_start(ctx),
			Press::SaveCode => self.ask_where_to_save_code(ctx),
			Press::SaveForm => self.ask_form_file_for(ctx, crate::offline::For::Phones),
			Press::Close => self.close_phones(running),
		}
		if came {
			self.show_new_records();
		}
	}

	fn close_phones(&mut self, was_running: bool) {
		let Some(phones) = self.phones.take() else { return };
		if was_running {
			self.status = tr("Stopped. {n} records received into {form}.")
				.replace("{n}", &phones.received.to_string())
				.replace("{form}", &phones.target.form);
		}
	}

	fn ask_where_to_save_code(&mut self, ctx: &egui::Context) {
		let title = tr("Save the code as a picture…");
		let start = epi_ui::files::start_dir(&self.path);
		self.files.show(ctx, CODE, title, start, ("PNG", &["png"]), Some("phone-code.png"));
	}

	pub(super) fn ask_phone_form(&mut self, ctx: &egui::Context) {
		let Some(phones) = &self.phones else { return };
		let name = format!("{}-for-phones.sieben", phones.target.form);
		let start = epi_ui::files::start_dir("");
		let title = tr("Save the form for phones");
		self.files.show(ctx, FORM, title, start, epi_ui::files::LOCKED, Some(&name));
	}

	pub(super) fn save_phone_form(&mut self, file: &Path) {
		let Some(phones) = &self.phones else { return };
		let saved = phones.target.form_file().and_then(|form| {
			epi_data::project::offline::save_whole(file, &form)
				.map_err(|e| e.to_string())
		});
		self.notice = Some(match saved {
			Ok(()) => tr("Saved: {file}. Send it to the phones. They open it with the app EpiInfoSieben Collect.")
				.replace("{file}", &file.display().to_string()),
			Err(why) => why,
		});
	}

	/// The place for the code's picture is chosen.
	pub(super) fn save_phone_code(&mut self, file: &Path) {
		let Some(phones) = &self.phones else { return };
		let Some(code) = phones.code() else { return };
		self.status = match save_code(&code.text, file) {
			Ok(()) => tr("Saved. Whoever has this picture can send records here: share it privately.").into(),
			Err(e) => e,
		};
	}

	/// Count the records that came in, keeping the one on screen as it is.
	fn show_new_records(&mut self) {
		let full = self.resolved();
		let Some(entry) = &mut self.entry else { return };
		let here = self.phones.as_ref().is_some_and(|p| {
			p.target.project == full && p.target.form == entry.form.name
		});
		if here {
			self.status = match entry.refresh_records() {
				Ok(()) => tr("Records came in from a phone").into(),
				Err(e) => e.to_string(),
			};
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_code_scanned_once_goes_on_working() {
		let dir = tempfile::tempdir().unwrap();
		let file = dir.path().join("new/phones.json");
		let mut first = Settings::load(&file).unwrap();
		assert_eq!((first.port, first.login.password.len()), (PORT, 12));
		first.address = Some("http://10.0.0.2:8085".into());
		(first.far, first.odk) = (true, true);
		first.save(&file).unwrap();
		assert_eq!(Settings::load(&file).unwrap(), first);
	}

	/// New settings in the place of damaged ones would shut every phone out.
	#[test]
	fn damaged_settings_are_said_and_kept() {
		let dir = tempfile::tempdir().unwrap();
		let file = dir.path().join("phones.json");
		for text in ["", "{\"password\": \"abc", "{\"key\": \"12\"}"] {
			std::fs::write(&file, text).unwrap();
			assert!(Settings::load(&file).unwrap_err().contains("damaged"), "{text}");
			assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
		}
	}

	#[cfg(unix)]
	#[test]
	fn only_this_user_can_read_the_password() {
		use std::os::unix::fs::PermissionsExt;
		let dir = tempfile::tempdir().unwrap();
		let file = dir.path().join("phones.json");
		std::fs::write(&file, "{}").unwrap();
		Settings::load(&file).unwrap().save(&file).unwrap();
		let mode = std::fs::metadata(&file).unwrap().permissions().mode();
		assert_eq!(mode & 0o777, 0o600);
	}

	#[test]
	fn the_code_holds_the_address_and_password() {
		use base64::Engine;
		use std::io::Read;
		let login = Login { user: "field".into(), password: "abc".into() };
		let text = code_text("http://10.0.0.2:8085", &login, "Survey", None).unwrap();
		let packed = base64::engine::general_purpose::STANDARD.decode(&text).unwrap();
		let mut open = String::new();
		flate2::read::ZlibDecoder::new(&packed[..]).read_to_string(&mut open).unwrap();
		let v: serde_json::Value = serde_json::from_str(&open).unwrap();
		assert_eq!(v["general"]["server_url"], "http://10.0.0.2:8085");
		assert_eq!(v["general"]["password"], "abc");
		let picture = code_picture(&text).unwrap();
		assert_eq!(picture.pixels[0], egui::Color32::WHITE);
		assert_eq!(picture.pixels[4 * picture.size[0] + 4], egui::Color32::BLACK);

		// saved to send in a message: the same squares, larger
		let dir = tempfile::tempdir().unwrap();
		let file = dir.path().join("code.png");
		save_code(&text, &file).unwrap();
		let saved = image::open(&file).unwrap().to_luma8();
		assert_eq!(saved.width() as usize, picture.size[0] * 8);
		assert_eq!((saved.get_pixel(31, 31).0, saved.get_pixel(32, 32).0), ([255], [0]));
	}
}
