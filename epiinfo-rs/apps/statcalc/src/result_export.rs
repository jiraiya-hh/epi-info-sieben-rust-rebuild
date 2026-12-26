use base64::Engine;
use eframe::egui;
use epi_ui::lang::tr;
use image::ImageEncoder;
use std::io::Write;
use std::sync::mpsc::{self, Receiver};

#[derive(Clone, Copy)]
enum Action {
	Print,
	Save,
}

type Capture = Receiver<(Action, Result<Vec<u8>, String>)>;

#[derive(Default)]
pub struct ResultExport {
	pending: Option<Action>,
	capture: Option<Capture>,
	files: epi_ui::files::FileWindow,
	save_png: Option<Vec<u8>>,
	print_pages: Vec<tempfile::TempPath>,
	pub status: String,
}

impl ResultExport {
	/// Once a frame: when the picture of the result is ready, print it or ask where
	/// to save it, and write it when a file was chosen.
	pub fn poll(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
		self.files.set_parent(frame);
		if let Some((path, png)) = self
			.files
			.take()
			.and_then(|(_, path)| self.save_png.take().map(|png| (path, png)))
		{
			self.status = match std::fs::write(&path, png) {
				Ok(()) => format!("Saved {}", path.display()),
				Err(e) => format!("Could not save the picture: {e}"),
			};
		}
		let Some(capture) = &self.capture else { return };
		let (action, result) = match capture.try_recv() {
			Ok(result) => result,
			Err(mpsc::TryRecvError::Empty) => return,
			Err(mpsc::TryRecvError::Disconnected) => {
				self.capture = None;
				self.status = "Could not capture the result.".into();
				return;
			}
		};
		self.capture = None;
		match (action, result) {
			(_, Err(e)) => self.status = format!("Could not capture the result: {e}"),
			(Action::Print, Ok(png)) => {
				self.status = match print_page(&png) {
					Ok(page) => {
						let status =
							epi_ui::files::open_with_desktop(&page);
						self.print_pages.push(page);
						status
					}
					Err(e) => format!("Could not prepare the print page: {e}"),
				};
			}
			(Action::Save, Ok(png)) => {
				self.save_png = Some(png);
				self.files.show(
					ctx,
					"result-png",
					"Save as picture",
					epi_ui::files::start_dir(""),
					("PNG image", &["png"]),
					Some(&epi_ui::files::dated("statcalc-result", "png")),
				);
			}
		}
	}

	/// Print and Save as picture, in plain sight above the result (the
	/// right-click menu offers the same).
	pub fn buttons(&mut self, ui: &mut egui::Ui) {
		ui.horizontal(|ui| {
			ui.add_enabled_ui(self.capture.is_none(), |ui| {
				if ui.button(tr("Print")).clicked() {
					self.pending = Some(Action::Print);
				}
				if ui.button(tr("Save as picture…")).clicked() {
					self.pending = Some(Action::Save);
				}
			});
		});
	}

	/// The result's right-click menu, Print and Save as picture. A choice made in
	/// the frame before takes the picture of `rect` now, when the menu is gone.
	/// `example` shows the menu open, for the user guide's picture.
	pub fn menu(&mut self, response: &egui::Response, rect: egui::Rect, example: bool) {
		let ctx = &response.ctx;
		// The selected menu item closed the popup on the previous frame.
		if let Some(action) = self.pending.take() {
			let scale = ctx.pixels_per_point();
			let (tx, rx) = mpsc::channel();
			let wake = ctx.clone();
			self.capture = Some(rx);
			ctx.request_screenshot(move |image| {
				let result = result_png(&image, rect, scale);
				// fails only when StatCalc has closed: nobody is waiting
				if tx.send((action, result)).is_ok() {
					wake.request_repaint();
				}
			});
		}
		let mut items = |ui: &mut egui::Ui| {
			ui.add_enabled_ui(self.capture.is_none(), |ui| {
				let action = if ui.button(tr("Print")).clicked() {
					Some(Action::Print)
				} else if ui.button(tr("Save as picture…")).clicked() {
					Some(Action::Save)
				} else {
					None
				};
				if let Some(action) = action {
					self.pending = Some(action);
					ui.close();
					ctx.request_repaint();
				}
			});
		};
		if example {
			egui::Popup::menu(response)
				.at_position(rect.left_top() + egui::vec2(18.0, 85.0))
				.open(true)
				.show(items);
		} else {
			response.container_context_menu(&mut items);
		}
	}
}

fn result_png(image: &egui::ColorImage, rect: egui::Rect, scale: f32) -> Result<Vec<u8>, String> {
	let bounds = egui::Rect::from_min_size(
		egui::Pos2::ZERO,
		egui::vec2(image.width() as f32, image.height() as f32),
	);
	let pixels = egui::Rect::from_min_max(
		(rect.min.to_vec2() * scale).ceil().to_pos2(),
		(rect.max.to_vec2() * scale).floor().to_pos2(),
	)
	.intersect(bounds);
	if !pixels.is_positive() {
		return Err("the result area is empty".into());
	}
	let result = image.region(&pixels, None);
	let bytes: Vec<u8> = result.pixels.iter().flat_map(|pixel| pixel.to_array()).collect();
	let mut png = Vec::new();
	image::codecs::png::PngEncoder::new(&mut png)
		.write_image(
			&bytes,
			result.width() as u32,
			result.height() as u32,
			image::ExtendedColorType::Rgba8,
		)
		.map_err(|e| e.to_string())?;
	Ok(png)
}

fn print_page(png: &[u8]) -> std::io::Result<tempfile::TempPath> {
	let encoded = base64::engine::general_purpose::STANDARD.encode(png);
	let mut page = tempfile::Builder::new()
		.prefix("statcalc-print-")
		.suffix(".html")
		.tempfile_in(epi_data::pages::folder())?;
	write!(
		page,
		r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>StatCalc result</title>
<style>img {{ display: block; max-width: 100%; max-height: 90vh; object-fit: contain; }}</style>
</head><body onload="window.print()">
<img alt="StatCalc result" src="data:image/png;base64,{encoded}">
</body></html>"#
	)?;
	Ok(page.into_temp_path())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn result_png_crops_scaled_coordinates_to_the_viewport() {
		let mut image = egui::ColorImage::filled([6, 4], egui::Color32::WHITE);
		image[(2, 2)] = egui::Color32::RED;
		let rect = egui::Rect::from_min_max(egui::pos2(1.0, 1.0), egui::pos2(4.0, 3.0));
		let png = result_png(&image, rect, 2.0).unwrap();
		let decoded = image::load_from_memory(&png).unwrap().into_rgba8();
		assert_eq!(decoded.dimensions(), (4, 2));
		assert_eq!(decoded.get_pixel(0, 0).0, [255, 0, 0, 255]);
		assert_eq!(decoded.get_pixel(3, 1).0, [255, 255, 255, 255]);
		let page = print_page(&png).unwrap();
		let html = std::fs::read_to_string(&page).unwrap();
		assert!(html.contains("window.print()"));
		let encoded = base64::engine::general_purpose::STANDARD.encode(&png);
		assert!(html.contains(&format!("data:image/png;base64,{encoded}")));
	}
}
