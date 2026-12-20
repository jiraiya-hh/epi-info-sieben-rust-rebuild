//! Dot-density maps and distance rings for MAP commands.

use crate::map::{area_map, clusters, point_map, Agg, AreaJoin, MapLook, MapSummary};
use epi_data::Dataset;
use epi_graph::{Chart, Kind, MapPoint};
use std::path::Path;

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

#[derive(Debug, Clone, Copy)]
pub struct RadiusOptions<'a> {
	pub km: f64,
	pub group: Option<&'a str>,
	pub cluster: bool,
}

/// Rings around all points, or only the selected value of the colour-by field.
pub fn radius_map(
	data: &Dataset,
	lat: &str,
	lon: &str,
	group: Option<&str>,
	shapes: Option<&Path>,
	look: MapLook,
	options: RadiusOptions,
) -> Result<(Chart, MapSummary), String> {
	let (mut chart, summary) = point_map(data, lat, lon, group, shapes, look, false)?;
	let Kind::Map(plot) = &mut chart.kind else { return Ok((chart, summary)) };
	let locations: Vec<(f64, f64, usize)> = plot
		.points
		.iter()
		.filter_map(|p| {
			epi_map::lon_lat(p.x, p.y, true)
				.map(|(longitude, latitude)| (latitude, longitude, p.group))
		})
		.collect();
	if !plot.note.is_empty() {
		plot.note.push_str("; ");
	}
	// rings around every record say nothing: they need a group at the centres
	let Some(name) = options.group else {
		plot.note.push_str(&format!(
			"to draw {} km rings, choose the group at their centres (e.g. Facility)",
			options.km
		));
		if options.cluster {
			plot.points = clusters(std::mem::take(&mut plot.points));
		}
		return Ok((chart, summary));
	};
	let is_centre = |g: usize| plot.groups.get(g).is_some_and(|x| x == name);
	let centres: Vec<(f64, f64)> =
		locations.iter().filter(|l| is_centre(l.2)).map(|&(la, lo, _)| (la, lo)).collect();
	// the other records, and how many are near a centre
	let others: Vec<(f64, f64)> =
		locations.iter().filter(|l| !is_centre(l.2)).map(|&(la, lo, _)| (la, lo)).collect();
	let within = others
		.iter()
		.filter(|&&p| centres.iter().any(|&c| haversine(p, c) <= options.km))
		.count();
	plot.rings = centres.iter().map(|&centre| radius_ring(centre, options.km)).collect();
	if options.cluster {
		plot.points = clusters(std::mem::take(&mut plot.points));
	}
	plot.note.push_str(&format!(
		"{within} of {} records within {} km of a {name} point",
		others.len(),
		options.km
	));
	Ok((chart, summary))
}

/// Facility rings and counts from the original coordinates, even when points cluster.
pub(crate) fn facility_buffers(
	chart: &mut Chart,
	data: &Dataset,
	lat: &str,
	lon: &str,
	sites: &[crate::facilities::Site],
	km: f64,
	summary: &mut MapSummary,
) {
	let Kind::Map(plot) = &mut chart.kind else { return };
	let lat = &data.column(lat).expect("checked by point_map").data;
	let lon = &data.column(lon).expect("checked by point_map").data;
	let locations: Vec<_> = (0..data.rows())
		.filter_map(|i| {
			let y = crate::map::num_at(lat, i)?;
			let x = crate::map::num_at(lon, i)?;
			crate::facilities::valid_location(y, x).then_some((y, x))
		})
		.collect();
	let mut covered = vec![false; locations.len()];
	for site in sites {
		let centre = (site.lat, site.lon);
		plot.rings.push(radius_ring(centre, km));
		let mut count = 0_usize;
		for (p, hit) in locations.iter().zip(&mut covered) {
			if haversine(*p, centre) <= km {
				*hit = true;
				count += 1;
			}
		}
		summary.values.push((site.name.clone(), count as f64));
	}
	summary.values.sort_by(|a, b| b.1.total_cmp(&a.1));
	let within = covered.iter().filter(|&&hit| hit).count();
	if !plot.note.is_empty() {
		plot.note.push_str("; ");
	}
	plot.note.push_str(&format!(
		"{within} of {} records within {km} km of a facility",
		locations.len()
	));
}

/// Great-circle distance in kilometres; arguments are (latitude, longitude).
pub fn haversine(a: (f64, f64), b: (f64, f64)) -> f64 {
	const EARTH_KM: f64 = 6371.0088;
	let (lat1, lon1) = (a.0.to_radians(), a.1.to_radians());
	let (lat2, lon2) = (b.0.to_radians(), b.1.to_radians());
	let h = ((lat2 - lat1) / 2.0).sin().powi(2)
		+ lat1.cos() * lat2.cos() * ((lon2 - lon1) / 2.0).sin().powi(2);
	2.0 * EARTH_KM * h.sqrt().min(1.0).asin()
}

/// Ring every nonmissing group using the point map’s coordinates.
pub(crate) fn group_rings(
	chart: &mut Chart,
	data: &Dataset,
	lat: &str,
	lon: &str,
	group: &str,
) -> usize {
	use crate::facilities::valid_location;
	use crate::map::num_at;

	let Kind::Map(plot) = &mut chart.kind else { return 0 };
	let lat = &data.column(lat).expect("checked by point map").data;
	let lon = &data.column(lon).expect("checked by point map").data;
	let group = data.column(group).expect("checked by point map");
	let mut members = std::collections::BTreeMap::<_, Vec<_>>::new();
	for i in 0..data.rows() {
		let Some(point) = num_at(lat, i).zip(num_at(lon, i)) else { continue };
		if let Some(key) =
			group.data.display(i).filter(|_| valid_location(point.0, point.1))
		{
			members.entry(key).or_default().push(point);
		}
	}
	for points in members.values() {
		let centre = centre(points.iter().copied(), points.len());
		let radius = points.iter().map(|&p| haversine(p, centre)).fold(0.0, f64::max);
		plot.rings.push(radius_ring(centre, (radius + 0.1).max(0.2)));
	}
	if !plot.note.is_empty() {
		plot.note.push_str("; ");
	}
	plot.note.push_str(&format!("{} groups ringed", members.len()));
	members.len()
}

/// Arithmetic mean of latitude and longitude for a nonempty group.
pub(crate) fn centre(points: impl Iterator<Item = (f64, f64)>, count: usize) -> (f64, f64) {
	let (lat, lon) = points.fold((0.0, 0.0), |(y, x), (lat, lon)| (y + lat, x + lon));
	(lat / count as f64, lon / count as f64)
}

/// A 64-vertex ring at a true distance from (latitude, longitude).
fn radius_ring(centre: (f64, f64), km: f64) -> Vec<(f64, f64)> {
	const EARTH_KM: f64 = 6371.0088;
	let (lat1, lon1) = (centre.0.to_radians(), centre.1.to_radians());
	let distance = km / EARTH_KM;
	(0..64).map(|i| {
		let bearing = i as f64 * std::f64::consts::TAU / 64.0;
		let lat2 = (lat1.sin() * distance.cos()
			+ lat1.cos() * distance.sin() * bearing.cos())
		.asin();
		let lon2 = lon1
			+ (bearing.sin() * distance.sin() * lat1.cos())
				.atan2(distance.cos() - lat1.sin() * lat2.sin());
		epi_map::mercator(lon2.to_degrees(), lat2.to_degrees())
	})
	.collect()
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

	#[test]
	fn distances_and_ring_vertices_are_geodesic() {
		let degree = haversine((0.0, 0.0), (1.0, 0.0));
		assert!((degree - 111.195).abs() < 0.01, "{degree}");
		let ring = radius_ring((10.0, 20.0), 60.0);
		assert_eq!(ring.len(), 64);
		for &(x, y) in &ring {
			let (lon, lat) = epi_map::lon_lat(x, y, true).unwrap();
			assert!((haversine((10.0, 20.0), (lat, lon)) - 60.0).abs() < 1e-9);
		}
	}
}
