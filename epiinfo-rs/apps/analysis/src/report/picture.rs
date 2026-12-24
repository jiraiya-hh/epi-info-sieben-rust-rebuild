//! Graphs as PNG pictures, for files that cannot hold a drawing.

use epi_graph::{Chart, Theme};
use resvg::{tiny_skia, usvg};

/// A graph's size in the report, before `SCALE`.
pub(super) const SIZE: (f64, f64) = (900.0, 480.0);
/// Twice the size, so print is sharp.
const SCALE: f32 = 2.0;

/// The charts as pictures on white. Labels are drawn with our own fonts, and
/// with the computer's for scripts those lack.
pub(super) fn png(charts: &[&Chart]) -> Result<Vec<Vec<u8>>, String> {
	if charts.is_empty() {
		return Ok(Vec::new());
	}
	let mut options = usvg::Options::default();
	let fonts = options.fontdb_mut();
	fonts.load_system_fonts();
	for (_, bytes) in epi_ui::fonts::NOTO {
		fonts.load_font_data(bytes.to_vec());
	}
	charts.iter().map(|chart| draw(chart, &options)).collect()
}

fn draw(chart: &Chart, options: &usvg::Options) -> Result<Vec<u8>, String> {
	let failed = |e: String| format!("the graph \"{}\": {e}", chart.title);
	// the screen's off-white would show as a box on white paper
	let svg = epi_graph::svg(chart, Theme::Light, SIZE.0, SIZE.1).replace("#fcfcfb", "#ffffff");
	let tree = usvg::Tree::from_str(&svg, options).map_err(|e| failed(e.to_string()))?;
	let (width, height) = (SIZE.0 as f32 * SCALE, SIZE.1 as f32 * SCALE);
	let mut page = tiny_skia::Pixmap::new(width as u32, height as u32)
		.ok_or_else(|| failed("no room for the picture".into()))?;
	page.fill(tiny_skia::Color::WHITE);
	let scale = tiny_skia::Transform::from_scale(SCALE, SCALE);
	resvg::render(&tree, scale, &mut page.as_mut());
	page.encode_png().map_err(|e| failed(e.to_string()))
}
