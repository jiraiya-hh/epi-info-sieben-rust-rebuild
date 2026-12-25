//! More → Collect with phones: start and stop receiving, the code to scan,
//! and what has arrived.

use super::*;
use crate::phone::receive::{Arrival, Target};
use crate::phone::server::{random_hex, Event, Login, Server as PhoneServer};
use epi_data::postgres_security::is_tailscale_ip;
use std::net::IpAddr;

const PORT: u16 = 8085;
/// Arrivals listed; older ones are only counted.
const LISTED: usize = 200;

pub struct Phones {
	target: Target,
	/// The project as shown: never with a password.
	project: String,
	left_out: Vec<String>,
	addresses: Vec<IpAddr>,
	address: String,
	settings: Settings,
	/// Start at once, without the button (`--receive`).
	pub start_now: bool,
	server: Option<PhoneServer>,
	code: Option<egui::TextureHandle>,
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

/// Kept between days, so that a code scanned once goes on working.
#[derive(Debug, Clone, PartialEq)]
struct Settings {
	login: Login,
	port: u16,
	address: Option<String>,
}

impl Settings {
	fn file() -> Result<PathBuf, String> {
		let dir = epi_data::files::settings_dir().ok_or("There is no settings folder")?;
		Ok(dir.join("phones.json"))
	}

	/// The saved ones; new ones, with a new password, when there are none.
	fn load(file: &Path) -> Result<Settings, String> {
		let saved = std::fs::read_to_string(file)
			.ok()
			.and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
		let text = |key: &str| Some(saved.as_ref()?.get(key)?.as_str()?.to_string());
		let port = saved.as_ref().and_then(|s| s.get("port")?.as_u64());
		let password = match text("password").filter(|p| p.len() >= 8) {
			Some(password) => password,
			None => random_hex(6)?,
		};
		Ok(Settings {
			login: Login { user: "field".into(), password },
			port: port.and_then(|p| u16::try_from(p).ok()).unwrap_or(PORT),
			address: text("address"),
		})
	}

	/// Readable by this user only: the password is in it.
	fn save(&self, file: &Path) -> std::io::Result<()> {
		let text = serde_json::json!({
			"password": self.login.password,
			"port": self.port,
			"address": self.address,
		});
		epi_data::files::write_file(file, "")?;
		#[cfg(unix)]
		{
			use std::os::unix::fs::PermissionsExt;
			std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o600))?;
		}
		epi_data::files::write_file(file, text.to_string())
	}
}

/// What the code holds: Collect's own settings format.
fn code_text(url: &str, login: &Login, name: &str) -> Result<String, String> {
	use base64::Engine;
	use std::io::Write;
	let settings = serde_json::json!({
		"general": {"server_url": url, "username": login.user, "password": login.password},
		"admin": {},
		"project": {"name": name, "icon": "S", "color": "#2F6F8F"},
	});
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
			start_now: false,
			server: None,
			code: None,
			error: None,
			moved_from: None,
			received: 0,
			again: 0,
			arrivals: Vec::new(),
			notes: Vec::new(),
		})
	}

	fn start(&mut self, ctx: &egui::Context) -> Result<(), String> {
		let ip: IpAddr = self.address.trim().parse().map_err(|_| {
			tr("Type this computer's address on the Wi-Fi, like 192.168.1.5")
				.to_string()
		})?;
		let wake = ctx.clone();
		let server = PhoneServer::start(
			self.target.clone(),
			self.settings.login.clone(),
			ip,
			self.settings.port,
			Box::new(move || wake.request_repaint()),
		)?;
		let url = server.url();
		let text = code_text(&url, &self.settings.login, &self.project)?;
		self.code = Some(ctx.load_texture(
			"phone-code",
			code_picture(&text)?,
			egui::TextureOptions::NEAREST,
		));
		self.moved_from = self.settings.address.replace(url.clone()).filter(|a| *a != url);
		self.settings
			.save(&Settings::file()?)
			.map_err(|e| format!("The phone settings could not be saved: {e}"))?;
		self.server = Some(server);
		Ok(())
	}

	fn stop(&mut self) {
		self.server = None;
		self.code = None;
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
		ui.label(tr("Phones fill in this form with the free app ODK Collect, also without a network. They send the records to this computer over the same Wi-Fi."));
		ui.add_space(8.0);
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
			tr("The records are not encrypted on the way. Use your own Wi-Fi with a password, or this computer's hotspot; never a public one.")
		});
		self.left_out_ui(ui, true);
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
			if let Some(code) = &self.code {
				ui.add(egui::Image::new(code)
					.fit_to_exact_size(even_size(
						code.size()[0],
						ui.pixels_per_point(),
					))
					.alt_text(tr("The code to scan")));
			}
			ui.add_space(8.0);
			ui.vertical(|ui| self.steps_ui(ui));
		});
		self.left_out_ui(ui, false);
		ui.collapsing(tr("If a phone cannot connect"), |ui| {
			ui.label(tr("Is it on the same Wi-Fi? Some guest networks keep phones and computers apart: use this computer's hotspot."));
			ui.label(tr("Windows asks once if Enter may use the network: allow private networks."));
		});
		ui.separator();
		self.arrivals_ui(ui);
	}

	fn steps_ui(&self, ui: &mut egui::Ui) {
		if let Some(old) = &self.moved_from {
			let text = tr("The address is new since last time ({old}). On each phone that has the form already: in ODK Collect, open Settings, Project Management, Reconfigure with QR code, and scan this code. Do not add a second project.")
				.replace("{old}", old);
			ui.label(egui::RichText::new(text).color(ui.visuals().warn_fg_color));
			ui.add_space(4.0);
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

fn record_name(a: &Arrival) -> String {
	if a.title.is_empty() {
		a.id.chars().take(8).collect()
	} else {
		a.title.clone()
	}
}

impl App {
	/// More: the menu line. Records of a form opened from a parent record
	/// need that link, which a phone cannot give.
	pub(super) fn phone_item(&mut self, ui: &mut egui::Ui) {
		let can = self.entry.as_ref().is_some_and(|e| e.parent.is_none());
		if ui.add_enabled(can, egui::Button::new(tr("Collect with phones…")))
			.on_hover_text(tr("Fill in this form on Android phones and receive the records over Wi-Fi"))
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
		let mut start = std::mem::take(&mut phones.start_now);
		let mut close = false;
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
				ui.horizontal(|ui| {
					if running {
						close = ui.button(tr("Stop receiving")).clicked();
					} else {
						start |= ui.button(tr("Start receiving")).clicked();
						close = ui.button(tr("Cancel")).clicked();
					}
				});
			});
		if start {
			phones.error = phones.start(ctx).err();
		}
		if close {
			phones.stop();
			let (n, form) = (phones.received, phones.target.form.clone());
			self.phones = None;
			if running {
				self.status = tr("Stopped. {n} records received into {form}.")
					.replace("{n}", &n.to_string())
					.replace("{form}", &form);
			}
		}
		if came {
			self.show_new_records();
		}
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
		first.save(&file).unwrap();
		assert_eq!(Settings::load(&file).unwrap(), first);
	}

	#[test]
	fn the_code_holds_the_address_and_password() {
		use base64::Engine;
		use std::io::Read;
		let login = Login { user: "field".into(), password: "abc".into() };
		let text = code_text("http://10.0.0.2:8085", &login, "Survey").unwrap();
		let packed = base64::engine::general_purpose::STANDARD.decode(&text).unwrap();
		let mut open = String::new();
		flate2::read::ZlibDecoder::new(&packed[..]).read_to_string(&mut open).unwrap();
		let v: serde_json::Value = serde_json::from_str(&open).unwrap();
		assert_eq!(v["general"]["server_url"], "http://10.0.0.2:8085");
		assert_eq!(v["general"]["password"], "abc");
		let picture = code_picture(&text).unwrap();
		assert_eq!(picture.pixels[0], egui::Color32::WHITE);
		assert_eq!(picture.pixels[4 * picture.size[0] + 4], egui::Color32::BLACK);
	}
}
