//! Graphs as PNG pictures, for files that cannot hold a drawing.

use epi_graph::{Chart, Theme};

/// A graph's size in the report, before `SCALE`.
pub(super) const SIZE: (f64, f64) = (900.0, 480.0);
/// Twice the size, so print is sharp.
const SCALE: f32 = 2.0;

/// The charts as pictures on white.
pub(super) fn png(charts: &[&Chart]) -> Result<Vec<Vec<u8>>, String> {
	charts.iter()
		.map(|chart| {
			let svg = epi_graph::svg(chart, Theme::Light, SIZE.0, SIZE.1);
			epi_ui::picture::png(&svg, SCALE)
				.map_err(|e| format!("the graph \"{}\": {e}", chart.title))
		})
		.collect()
}
