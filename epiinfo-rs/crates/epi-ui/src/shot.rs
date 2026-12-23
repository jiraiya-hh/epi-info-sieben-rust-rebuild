//! `--screenshot out.png`: save the window as a PNG, then close it.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use eframe::egui;

pub struct Shot {
	path: PathBuf,
	frames: u32,
	requested: bool,
	done: Arc<AtomicBool>,
}

impl Shot {
	pub fn new(path: PathBuf) -> Shot {
		Shot { path, frames: 0, requested: false, done: Arc::new(AtomicBool::new(false)) }
	}

	/// Frames drawn so far.
	pub fn frames(&self) -> u32 {
		self.frames
	}

	/// Call once per frame. The picture is taken after `settle` frames (the
	/// layout and the graphs need a few), once `ready`.
	pub fn step(&mut self, ctx: &egui::Context, settle: u32, ready: bool) {
		if self.done.load(Ordering::SeqCst) {
			ctx.send_viewport_cmd(egui::ViewportCommand::Close);
			return;
		}
		self.frames += 1;
		if self.frames >= settle && !self.requested && ready {
			self.requested = true;
			self.request(ctx);
		}
		ctx.request_repaint();
	}

	fn request(&self, ctx: &egui::Context) {
		let (path, done, wake) = (self.path.clone(), self.done.clone(), ctx.clone());
		ctx.request_screenshot(move |img| {
			match save(&path, &img) {
				Ok(()) => eprintln!("saved {}", path.display()),
				Err(e) => eprintln!("could not save {}: {e}", path.display()),
			}
			done.store(true, Ordering::SeqCst);
			wake.request_repaint();
		});
	}
}

fn save(path: &std::path::Path, img: &egui::ColorImage) -> image::ImageResult<()> {
	let [w, h] = img.size;
	let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
	image::save_buffer(path, &bytes, w as u32, h as u32, image::ColorType::Rgba8)
}
