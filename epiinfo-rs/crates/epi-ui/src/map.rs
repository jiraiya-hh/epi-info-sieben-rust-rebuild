//! Hover labels for maps displayed as rasterized SVG images.

use eframe::egui;

/// Show the facility name over its square in a chart image.
pub fn facility_hover(response: egui::Response, chart: &epi_graph::Chart) {
	let Some(pointer) = response.hover_pos() else { return };
	let rect = response.rect;
	let x = f64::from((pointer.x - rect.left()) / rect.width()) * 900.0;
	let y = f64::from((pointer.y - rect.top()) / rect.height()) * 480.0;
	if let Some(name) = epi_graph::facility_at(chart, (900.0, 480.0), (x, y)) {
		response.on_hover_text_at_pointer(name);
	}
}
