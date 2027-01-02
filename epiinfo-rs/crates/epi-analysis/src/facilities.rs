//! Read geographic points for facility maps and distance calculations.

use epi_data::{csv_reader::read_csv_path, ColumnData};
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct Site {
	pub lat: f64,
	pub lon: f64,
	pub name: String,
}

pub fn read_sites(path: &Path, name_field: Option<&str>) -> Result<Vec<Site>, String> {
	read_sites_with_skipped(path, name_field).map(|(sites, _)| sites)
}

/// The facilities in a CSV file (by its latitude and longitude columns) or in a
/// map file of points, and how many were left out for an impossible place.
pub fn read_sites_with_skipped(
	path: &Path,
	name_field: Option<&str>,
) -> Result<(Vec<Site>, usize), String> {
	let mut sites = Vec::new();
	let mut skipped = 0;
	let mut add = |lat, lon, name: Option<String>| {
		if valid_location(lat, lon) {
			let name = name
				.filter(|name| !name.trim().is_empty())
				.unwrap_or_else(|| format!("Facility {}", sites.len() + 1));
			sites.push(Site { lat, lon, name });
		} else {
			skipped += 1;
		}
	};
	if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("csv")) {
		let data = read_csv_path(path).map_err(|e| e.to_string())?;
		// the names go on a map, where nothing could say that they were guessed
		if data.letter_note().is_some() {
			return Err(epi_data::letters::SAVE_AGAIN.into());
		}
		let coord = |names: &[&str], label| {
			names.iter()
				.find_map(|name| data.column(name))
				.ok_or_else(|| format!("{} has no {label} column", path.display()))
		};
		let lat = coord(&["lat", "latitude", "y"], "latitude")?;
		let lon = coord(&["lon", "long", "lng", "longitude", "x"], "longitude")?;
		let name = name_field
			.or_else(|| default_name(data.columns.iter().map(|c| c.name.as_str())));
		let name = name.and_then(|name| data.column(name));
		for row in 0..data.rows() {
			add(
				coordinate(&lat.data, row).unwrap_or(f64::NAN),
				coordinate(&lon.data, row).unwrap_or(f64::NAN),
				name.and_then(|col| col.label(row)),
			);
		}
	} else {
		let features = match epi_map::read(path) {
			Err(e) if e == format!("{} has no features", path.display()) => Vec::new(),
			result => result?,
		};
		for feature in features {
			let name = name_field.or_else(|| {
				default_name(feature.props.iter().map(|(k, _)| k.as_str()))
			});
			let name = name.and_then(|name| feature.prop(name));
			for &(lon, lat) in &feature.points {
				add(lat, lon, name.map(str::to_owned));
			}
		}
	}
	if sites.is_empty() && skipped == 0 {
		return Err(format!(
			"{} has no points (facilities must be points)",
			path.display()
		));
	}
	Ok((sites, skipped))
}

fn default_name<'a>(fields: impl Iterator<Item = &'a str> + Clone) -> Option<&'a str> {
	["name", "facility", "site"]
		.iter()
		.find_map(|n| fields.clone().find(|field| field.eq_ignore_ascii_case(n)))
		.or_else(|| {
			fields.filter(|field| field.len() >= 4).find(|field| {
				field.get(..4)
					.is_some_and(|prefix| prefix.eq_ignore_ascii_case("name"))
			})
		})
}

pub(crate) fn coordinate(data: &ColumnData, row: usize) -> Option<f64> {
	match data {
		ColumnData::Number(_) | ColumnData::Text(_) => crate::map::num_at(data, row),
		_ => None,
	}
}

/// The nearest facility and its distance in kilometres from (latitude, longitude).
pub fn nearest_site(point: (f64, f64), sites: &[Site]) -> Option<(f64, &Site)> {
	sites.iter()
		.map(|site| (crate::map_extras::haversine(point, (site.lat, site.lon)), site))
		.min_by(|a, b| a.0.total_cmp(&b.0))
}

pub(crate) fn valid_location(lat: f64, lon: f64) -> bool {
	(-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::map_extras::haversine;

	#[test]
	fn reads_csv_and_geojson() {
		let dir = std::env::temp_dir()
			.join("epi-gis-tests")
			.join(format!("sites-{}", std::process::id()));
		std::fs::create_dir_all(&dir).unwrap();
		let csv = dir.join("facilities.csv");
		std::fs::write(&csv, "LAT,Lng,Name\n1,2,Clinic\nbad,3,Skip\n4,5,\n").unwrap();
		let (sites, skipped) = read_sites_with_skipped(&csv, None).unwrap();
		assert_eq!(skipped, 1);
		assert_eq!(
			sites,
			[
				Site { lat: 1.0, lon: 2.0, name: "Clinic".into() },
				Site { lat: 4.0, lon: 5.0, name: "Facility 2".into() },
			]
		);
		let json = dir.join("facilities.geojson");
		std::fs::write(&json, r#"{"type":"FeatureCollection","features":[
			{"type":"Feature","properties":{"label":"West"},"geometry":{"type":"Point","coordinates":[2,1]}},
			{"type":"Feature","properties":{"label":"East"},"geometry":{"type":"Point","coordinates":[5,4]}}]}"#).unwrap();
		let sites = read_sites(&json, Some("LABEL")).unwrap();
		assert_eq!(
			sites,
			[
				Site { lat: 1.0, lon: 2.0, name: "West".into() },
				Site { lat: 4.0, lon: 5.0, name: "East".into() },
			]
		);
	}

	#[test]
	fn great_circle_distances() {
		assert!((haversine((0.0, 0.0), (0.0, 1.0)) - 111.195).abs() < 0.01);
		assert!((haversine((16.8409, 96.1735), (21.9588, 96.0891)) - 569.0).abs() < 2.0);
	}
}
