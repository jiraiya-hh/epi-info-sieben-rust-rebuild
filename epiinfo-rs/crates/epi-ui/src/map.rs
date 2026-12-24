//! Hover labels for charts and maps displayed as rasterized SVG images.

use eframe::egui;

/// What is under the pointer in a chart image: a facility's name on a map, the
/// interval and its count on an epidemic curve.
pub fn chart_hover(response: egui::Response, chart: &epi_graph::Chart) {
	let Some(pointer) = response.hover_pos() else { return };
	let rect = response.rect;
	let x = f64::from((pointer.x - rect.left()) / rect.width()) * 900.0;
	let y = f64::from((pointer.y - rect.top()) / rect.height()) * 480.0;
	let size = (900.0, 480.0);
	let facility = epi_graph::facility_at(chart, size, (x, y)).map(str::to_owned);
	if let Some(text) = facility.or_else(|| epi_graph::bar_at(chart, size, (x, y))) {
		response.on_hover_text_at_pointer(text);
	}
}
