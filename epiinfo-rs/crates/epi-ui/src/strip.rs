//! A strip above or below the page, whose text comes and goes. egui cuts it to
//! the height it had the last time, so a new line stays cut off until the user
//! does something. This one is drawn once more when its height changed.

use eframe::egui;

pub fn show(ui: &mut egui::Ui, panel: egui::Panel, content: impl FnOnce(&mut egui::Ui)) {
	let strip = panel.show(ui, content).response;
	let height = strip.rect.height();
	let id = strip.id.with("last height");
	if ui.data(|d| d.get_temp(id)) != Some(height) {
		ui.data_mut(|d| d.insert_temp(id, height));
		ui.ctx().request_repaint();
	}
}

#[cfg(test)]
mod tests {
	use eframe::egui;

	const LATE: &str = "Records sent: 2";

	fn draw(ctx: &egui::Context, lines: &[&str]) -> egui::FullOutput {
		let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
			super::show(ui, egui::Panel::top("test"), |ui| {
				for line in lines {
					ui.label(*line);
				}
			});
		});
		out.textures_delta.clear(); // nothing uploads the fonts here
		out
	}

	/// Whether the late line can be read from top to bottom.
	fn is_whole(out: &egui::FullOutput) -> bool {
		out.shapes.iter().any(|s| match &s.shape {
			egui::Shape::Text(t) if t.galley.text() == LATE => {
				s.clip_rect.contains_rect(t.visual_bounding_rect())
			}
			_ => false,
		})
	}

	fn asks_again(out: &egui::FullOutput) -> bool {
		out.viewport_output.values().any(|v| v.repaint_delay.is_zero())
	}

	/// Nobody touches the mouse: it is drawn only as often as it asks for.
	#[test]
	fn a_new_line_is_not_left_cut_off() {
		let ctx = egui::Context::default();
		for _ in 0..5 {
			draw(&ctx, &["always"]);
		}
		let mut out = draw(&ctx, &["always", LATE]);
		assert!(!is_whole(&out), "egui grows by itself now: this file can go");
		for _ in 0..5 {
			if asks_again(&out) {
				out = draw(&ctx, &["always", LATE]);
			}
		}
		assert!(is_whole(&out));
	}
}
