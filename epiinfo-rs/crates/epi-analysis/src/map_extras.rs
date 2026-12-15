//! Dot-density maps and distance rings for MAP commands.

use crate::map::{area_map, Agg, AreaJoin, MapLook, MapSummary};
use epi_data::Dataset;
use epi_graph::{Chart, Kind, MapPoint};

/// One seeded dot per `dot_value` records, placed inside its area.
pub fn dot_map(
	data: &Dataset,
	var: &str,
	dot_value: usize,
	join: AreaJoin,
	look: MapLook,
) -> Result<(Chart, MapSummary), String> {
	let (mut chart, summary) = area_map(data, Agg::Count, var, None, join, look)?;
	let Kind::Map(plot) = &mut chart.kind else { return Ok((chart, summary)) };
	let mut points = Vec::new();
	for (i, area) in plot.areas.iter().enumerate() {
		let value =
			area.value.as_deref().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
		let count = (value / dot_value as f64).round() as usize;
		points.extend(density_points(&area.rings, count, i as u64).into_iter().map(
			|(x, y)| MapPoint { x, y, group: 0, label: area.name.clone(), count: 1 },
		));
	}
	for area in &mut plot.areas {
		area.class = None;
	}
	plot.classes.clear();
	plot.points = points;
	if !plot.note.is_empty() {
		plot.note.push_str("; ");
	}
	plot.note.push_str(&format!("One dot = {dot_value} records"));
	Ok((chart, summary))
}

fn random_unit(seed: &mut u64) -> f64 {
	*seed = seed.wrapping_add(0x9e3779b97f4a7c15);
	let mut z = *seed;
	z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
	z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
	((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
}

/// Even-odd containment: points in holes are outside the area.
fn inside_rings(rings: &[Vec<(f64, f64)>], point: (f64, f64)) -> bool {
	let (x, y) = point;
	let mut inside = false;
	for ring in rings {
		for edge in ring.windows(2) {
			let ((ax, ay), (bx, by)) = (edge[0], edge[1]);
			if (ay > y) != (by > y) && x < (bx - ax) * (y - ay) / (by - ay) + ax {
				inside = !inside;
			}
		}
	}
	inside
}

fn density_points(rings: &[Vec<(f64, f64)>], count: usize, area: u64) -> Vec<(f64, f64)> {
	let Some(outer) = rings.first().filter(|r| r.len() >= 4) else { return Vec::new() };
	let (mut x0, mut y0, mut x1, mut y1) =
		(f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
	for &(x, y) in outer {
		(x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
	}
	if !x0.is_finite() || !y0.is_finite() || x1 <= x0 || y1 <= y0 {
		return Vec::new();
	}
	let mut seed = area ^ 0xd1b54a32d192ed03;
	let mut points = Vec::with_capacity(count);
	for _ in 0..count {
		for _ in 0..4096 {
			let point = (
				x0 + random_unit(&mut seed) * (x1 - x0),
				y0 + random_unit(&mut seed) * (y1 - y0),
			);
			if inside_rings(rings, point) {
				points.push(point);
				break;
			}
		}
	}
	points
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn seeded_dots_stay_inside_polygons_and_outside_holes() {
		let square =
			|x0, y0, x1, y1| vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)];
		let rings = vec![square(0.0, 0.0, 10.0, 10.0), square(4.0, 4.0, 6.0, 6.0)];
		let first = density_points(&rings, 100, 7);
		assert_eq!(first.len(), 100);
		assert!(first.iter().all(|&p| inside_rings(&rings, p)));
		assert_eq!(first, density_points(&rings, 100, 7));
		assert_ne!(first, density_points(&rings, 100, 8));
	}
}
