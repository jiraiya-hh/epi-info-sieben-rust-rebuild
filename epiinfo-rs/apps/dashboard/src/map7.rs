//! Read an Epi Info 7 map (.map7) as a Sieben dashboard.

use crate::cvs7::{self, child, source, text};
use crate::model::{Card, Dashboard, Kind};
use roxmltree::Node;
use std::path::Path;

/// Read `xml` (the text of `file`); companion files are looked for beside it.
pub fn read(xml: &str, file: &Path) -> Result<cvs7::Read, String> {
	let xml = xml.trim_start_matches('\u{feff}');
	let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
	let root = doc.root_element();
	if root.tag_name().name() != "Layers" {
		return Err("this is not an Epi Info 7 map (.map7)".into());
	}
	let mut dash = Dashboard::default();
	let mut left_out = Vec::new();
	let mut helper_read = false;
	for layer in root.children().filter(|n| n.tag_name().name() == "dataLayer") {
		if !helper_read {
			if let Some(h) = child(layer, "dashboardHelper") {
				dash = cvs7::helper(h, file, &mut left_out);
				helper_read = true;
			}
		}
		colours(layer, &mut left_out);
		let kind =
			layer.attribute("layerType").unwrap_or("").rsplit('.').next().unwrap_or("");
		match kind {
			"ClusterLayerProperties" | "PointLayerProperties" => {
				dash.cards.push(points(layer));
			}
			"ChoroplethLayerProperties" => dash.cards.push(areas(layer, file)),
			_ if kind.starts_with("DotDensity") => {
				left_out.push("The dot-density layer was not brought over.".into());
			}
			_ => left_out.push(format!("The {kind} data layer was not brought over.")),
		}
	}
	references(root, &mut left_out);
	Ok(cvs7::Read { dash, left_out })
}

/// A coordinate layer as clustered points.
fn points(layer: Node) -> Card {
	Card {
		chart: "Points".into(),
		a: text(layer, "latitude"),
		b: text(layer, "longitude"),
		cluster: true,
		..Card::new(Kind::Map)
	}
}

/// A choropleth as areas shaded by a record count or a field's sum.
fn areas(layer: Node, file: &Path) -> Card {
	let value = text(layer, "value");
	let counted = value.is_empty() || value.eq_ignore_ascii_case("{Record Count}");
	Card {
		chart: "Shaded areas".into(),
		file: source(&text(layer, "shapeFile"), file),
		a: if counted { text(layer, "dataKey") } else { value },
		b: text(layer, "dataKey"),
		c: text(layer, "shapeKey"),
		agg: if counted { "COUNT".into() } else { "SUM".into() },
		..Card::new(Kind::Map)
	}
}

/// Colour and class settings have no equivalent on a Sieben map card.
fn colours(layer: Node, left_out: &mut Vec<String>) {
	let saved: Vec<String> = [
		("point", "color"),
		("dot", "dotColor"),
		("high", "highColor"),
		("low", "lowColor"),
		("missing", "missingColor"),
	]
	.into_iter()
	.map(|(label, tag)| (label, text(layer, tag)))
	.filter(|(_, value)| !value.is_empty())
	.map(|(label, value)| format!("{label} {value}"))
	.collect();
	if !saved.is_empty() {
		left_out.push(format!(
			"The saved colours ({}) were not brought over.",
			saved.join(", ")
		));
	}
	let classes = text(layer, "classes");
	if !classes.is_empty() {
		left_out.push(format!("The saved class setting ({classes}) was not brought over."));
	}
}

/// Note online backgrounds without fetching them.
fn references(root: Node, left_out: &mut Vec<String>) {
	let base = root.attribute("baseMapType").unwrap_or("");
	if !base.is_empty() && !base.eq_ignore_ascii_case("blank") {
		left_out.push(format!(
			"The {base} map background was not brought over; no online tiles were fetched."
		));
	}
	for layer in root.children().filter(|n| n.tag_name().name() == "referenceLayer") {
		let server = child(layer, "referenceLayer")
			.map(|n| text(n, "serverName"))
			.unwrap_or_default();
		if server.is_empty() {
			left_out.push("The online reference map was not brought over; no online tiles were fetched.".into());
		} else {
			left_out.push(format!(
				"The online reference map at {server} was not brought over; no online tiles were fetched."
			));
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn sample(path: &str, companions: &[&str]) -> (tempfile::TempDir, cvs7::Read) {
		let dir = tempfile::tempdir().unwrap();
		let source = Path::new(env!("CARGO_MANIFEST_DIR"))
			.join("../../../cdc-epi-info-7")
			.join(path);
		let file = dir.path().join("sample.map7");
		std::fs::copy(source, &file).unwrap();
		for name in companions {
			std::fs::write(dir.path().join(name), "").unwrap();
		}
		let xml = std::fs::read_to_string(&file).unwrap();
		let parsed = read(&xml, &file).unwrap();
		(dir, parsed)
	}

	#[test]
	fn ecoli_becomes_a_clustered_point_map() {
		let (dir, r) = sample("Epi.Core/Projects/EColi/EColi.map7", &["EColi.prj"]);
		assert_eq!(r.dash.source, dir.path().join("EColi.prj").display().to_string());
		assert_eq!(r.dash.form, "FoodHistory");
		assert_eq!(r.dash.cards.len(), 1);
		let c = &r.dash.cards[0];
		assert_eq!((c.kind, c.chart.as_str()), (Kind::Map, "Points"));
		assert_eq!((c.a.as_str(), c.b.as_str()), ("Latitude", "Longitude"));
		assert!(c.cluster);
		assert!(!c.background);
		assert_eq!(r.left_out.len(), 2, "{:?}", r.left_out);
		assert!(r.left_out.iter().any(|s| s.contains("#99FF1100")));
		assert!(r.left_out.iter().any(|s| s.contains("online reference map")));
	}

	#[test]
	fn mexico_becomes_a_summed_shaded_map() {
		let (dir, r) = sample(
			"Epi.Core/Projects/Sample/birthsMexico.map7",
			&["Sample.prj", "MXState.shp"],
		);
		assert_eq!(r.dash.source, dir.path().join("Sample.prj").display().to_string());
		assert_eq!(r.dash.cards.len(), 1);
		let c = &r.dash.cards[0];
		assert_eq!((c.chart.as_str(), c.agg.as_str()), ("Shaded areas", "SUM"));
		assert_eq!(
			(c.a.as_str(), c.b.as_str(), c.c.as_str()),
			("PerTeenBirths95", "STATE", "name")
		);
		assert_eq!(c.file, dir.path().join("MXState.shp").display().to_string());
		assert!(!c.background);
		assert_eq!(r.left_out.len(), 3, "{:?}", r.left_out);
		assert!(r.left_out.iter().any(|s| s.contains("class setting (2)")));
	}

	#[test]
	fn community_map_brings_over_both_layers() {
		let (dir, r) = sample(
			"Epi.Core/Resources/Training Projects/CommunityHealthAssessment/CommunityHealthAssessment.map7",
			&["CommunityHealthAssessment.prj", "ALBZCTA_region.shp"],
		);
		assert_eq!(
			r.dash.source,
			dir.path().join("CommunityHealthAssessment.prj").display().to_string()
		);
		assert_eq!(r.dash.cards.len(), 2);
		let points = &r.dash.cards[0];
		assert_eq!(
			(points.chart.as_str(), points.a.as_str(), points.b.as_str()),
			("Points", "Latitude", "Longitude")
		);
		assert!(points.cluster);
		let areas = &r.dash.cards[1];
		assert_eq!((areas.chart.as_str(), areas.agg.as_str()), ("Shaded areas", "SUM"));
		assert_eq!(
			(areas.a.as_str(), areas.b.as_str(), areas.c.as_str()),
			("MissDays", "ChildZip", "zip")
		);
		assert_eq!(areas.file, dir.path().join("ALBZCTA_region.shp").display().to_string());
		assert!(r.dash.cards.iter().all(|c| !c.background));
		assert_eq!(r.left_out.len(), 3, "{:?}", r.left_out);
		assert!(r.left_out.iter().any(|s| s.contains("no online tiles were fetched")));
	}
}
