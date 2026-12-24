//! Drawings (SVG) as pictures: for files that cannot hold a drawing, and for
//! the map on the screen.

use eframe::egui;
use resvg::{tiny_skia, usvg};
use std::sync::OnceLock;

/// Labels are drawn with our own fonts, and with the computer's for scripts
/// those lack. Reading them takes a moment, so it is done once.
fn options() -> &'static usvg::Options<'static> {
	static OPTIONS: OnceLock<usvg::Options> = OnceLock::new();
	OPTIONS.get_or_init(|| {
		let mut options = usvg::Options::default();
		let fonts = options.fontdb_mut();
		fonts.load_system_fonts();
		for (_, bytes) in crate::fonts::NOTO {
			fonts.load_font_data(bytes.to_vec());
		}
		options
	})
}

fn draw(svg: &str, scale: f32) -> Result<tiny_skia::Pixmap, String> {
	let tree = usvg::Tree::from_str(svg, options()).map_err(|e| e.to_string())?;
	let size = tree.size();
	let (width, height) = (size.width() * scale, size.height() * scale);
	let mut page = tiny_skia::Pixmap::new(width.round() as u32, height.round() as u32)
		.ok_or("no room for the picture")?;
	page.fill(tiny_skia::Color::WHITE);
	resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut page.as_mut());
	Ok(page)
}

/// A PNG file on white paper, `scale` times the drawing's own size.
pub fn png(svg: &str, scale: f32) -> Result<Vec<u8>, String> {
	// the screen's off-white would show as a box on white paper
	let page = draw(&svg.replace("#fcfcfb", "#ffffff"), scale)?;
	page.encode_png().map_err(|e| e.to_string())
}

/// The drawing's pixels for the screen.
pub fn pixels(svg: &str, scale: f32) -> Result<egui::ColorImage, String> {
	let page = draw(svg, scale)?;
	let size = [page.width() as usize, page.height() as usize];
	Ok(egui::ColorImage::from_rgba_premultiplied(size, page.data()))
}
