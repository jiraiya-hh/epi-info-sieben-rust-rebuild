//! Coordinate preview, offline by default. The record changes only when
//! Accept is pressed. A street map underneath is the user's choice: it
//! downloads OpenStreetMap tiles (cached for 30 days, then works offline).
use eframe::egui;
use epi_map::tiles::Tile;
use std::path::Path;
use std::sync::mpsc;

type TileResult = Result<Vec<Tile>, String>;

pub struct Picker {
	pub pair: (usize, usize),
	rings: Vec<Vec<(f64, f64)>>,
	bounds: [f64; 4],
	pub location: Option<(f64, f64)>,
	zoom: f64,
	pan: (f64, f64),
	pub label: String,
	street: Street,
}

/// The optional street map: its tiles and the area they were asked for.
#[derive(Default)]
struct Street {
	on: bool,
	tiles: Vec<([f64; 4], egui::TextureHandle)>,
	asked: Option<[f64; 4]>,
	loading: Option<mpsc::Receiver<TileResult>>,
	note: String,
}

/// A `.prj` for geographic WGS84 in degrees, however it is spelled: ESRI
/// or GDAL WKT1 (GEOGCS), WKT2 (GEOGCRS), a proj string, or EPSG 4326.
/// Projected systems (PROJCS) and other datums are refused.
fn wgs84(prj: &str) -> bool {
	let w = prj.to_ascii_uppercase().replace(|c: char| c.is_whitespace() || c == '_', "");
	if w.contains("PROJCS") || w.contains("PROJCRS") {
		return false;
	}
	if w.contains("+PROJ=") {
		let geographic = w.contains("+PROJ=LONGLAT") || w.contains("+PROJ=LATLONG");
		return geographic && (w.contains("+DATUM=WGS84") || w.contains("+ELLPS=WGS84"));
	}
	let geographic = ["GEOGCS[", "GEOGCRS[", "GEODCRS["].iter().any(|k| w.starts_with(k));
	let datum = ["WGS1984", "WGS84"].iter().any(|k| w.contains(k));
	(geographic && datum && w.contains("DEGREE")) || w.trim_end_matches(';') == "EPSG:4326"
}

impl Picker {
	/// Read the boundaries to place a pin on. Only a file known to be in WGS84
	/// longitude and latitude is taken: any other would put the pin in the wrong
	/// place.
	pub fn open(
		path: &Path,
		pair: (usize, usize),
		location: Option<(f64, f64)>,
	) -> Result<Self, String> {
		if path != Path::new(epi_map::COUNTRIES) {
			let ext = path
				.extension()
				.and_then(|x| x.to_str())
				.unwrap_or("")
				.to_ascii_lowercase();
			let known = match ext.as_str() {
				"kml" => true,
				"geojson" | "json" => {
					let bytes =
						std::fs::read(path).map_err(|e| e.to_string())?;
					let doc: serde_json::Value = serde_json::from_slice(&bytes)
						.map_err(|e| e.to_string())?;
					doc.get("crs").is_none_or(|v| v.is_null())
				}
				"shp" => {
					let prj =
						std::fs::read_to_string(path.with_extension("prj"))
							.unwrap_or_default();
					wgs84(&prj)
				}
				_ => false,
			};
			if !known {
				return Err("Choose boundaries with known WGS84 longitude and latitude.".into());
			}
		}
		let features = epi_map::read(path)?;
		if !epi_map::geographic(&features) {
			return Err("Boundary coordinates are outside longitude/latitude.".into());
		}
		let mut bounds =
			[f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
		let rings: Vec<_> = features
			.into_iter()
			.flat_map(|f| f.rings)
			.map(|ring| {
				ring.into_iter()
					.map(|(x, y)| {
						let (x, y) = epi_map::mercator(x, y);
						bounds = [
							bounds[0].min(x),
							bounds[1].min(y),
							bounds[2].max(x),
							bounds[3].max(y),
						];
						(x, y)
					})
					.collect()
			})
			.collect();
		if !bounds[0].is_finite() {
			return Err("The map contains no boundaries.".into());
		}
		Ok(Self {
			pair,
			rings,
			bounds,
			location,
			zoom: 1.0,
			pan: (0.0, 0.0),
			street: Street::default(),
			label: if path == Path::new(epi_map::COUNTRIES) {
				"Built-in countries".into()
			} else {
				path.display().to_string()
			},
		})
	}

	/// Street tiles are still being fetched.
	pub fn loading(&self) -> bool {
		self.street.on && (self.street.loading.is_some() || self.street.asked.is_none())
	}

	/// The same picker with the street map already on.
	pub fn with_street(mut self) -> Self {
		self.street.on = true;
		self
	}

	/// The map: click to place the pin, drag to move the map, − and + to zoom. The
	/// street map under it is optional, as it needs the internet.
	pub fn map(&mut self, ui: &mut egui::Ui) {
		ui.horizontal(|ui| {
			ui.label(&self.label);
			for (label, factor) in [("−", 0.5), ("+", 2.0)] {
				if ui.button(label).clicked() {
					let next = (self.zoom * factor).clamp(1., 1024.);
					self.pan = (
						self.pan.0 * next / self.zoom,
						self.pan.1 * next / self.zoom,
					);
					self.zoom = next;
				}
			}
			let street = ui.checkbox(&mut self.street.on, "Street map").on_hover_text(
				"Shows OpenStreetMap under the boundaries. Needs the internet \
				 the first time; tiles are kept for 30 days.",
			);
			if street.changed() && !self.street.on {
				self.street = Street::default();
			}
		});
		let (rect, response) = ui
			.allocate_exact_size(egui::vec2(480., 280.), egui::Sense::click_and_drag());
		if response.dragged() {
			let d = response.drag_delta();
			self.pan.0 += f64::from(d.x);
			self.pan.1 += f64::from(d.y);
		}
		let frame = [rect.left(), rect.top(), rect.right(), rect.bottom()].map(f64::from);
		let Some(view) = epi_graph::MapView::fit(self.bounds, frame, self.zoom, self.pan)
		else {
			return;
		};
		let screen = |x, y| {
			let (u, v) = view.screen(x, y);
			egui::pos2(u as f32, v as f32)
		};
		let painter = ui.painter_at(rect);
		painter.rect_filled(rect, 0., ui.visuals().extreme_bg_color);
		if self.street.on {
			let (x0, y0) = view.projected(frame[0], frame[3]);
			let (x1, y1) = view.projected(frame[2], frame[1]);
			if !response.dragged() {
				self.street.ask([x0, y0, x1, y1], frame[2] - frame[0]);
			}
			self.street.receive(ui.ctx());
			let uv = egui::Rect::from_min_max(egui::pos2(0., 0.), egui::pos2(1., 1.));
			for ([x0, y0, x1, y1], tex) in &self.street.tiles {
				let r = egui::Rect::from_two_pos(
					screen(*x0, *y1),
					screen(*x1, *y0),
				);
				painter.image(tex.id(), r, uv, egui::Color32::WHITE);
			}
		}
		for ring in &self.rings {
			painter.add(egui::Shape::line(
				ring.iter().map(|&(x, y)| screen(x, y)).collect(),
				egui::Stroke::new(1., ui.visuals().text_color()),
			));
		}
		if let Some(p) = response.interact_pointer_pos().filter(|_| response.clicked()) {
			let (x, y) = view.projected(p.x.into(), p.y.into());
			self.location = epi_map::lon_lat(x, y, true).map(|(lon, lat)| (lat, lon));
		}
		if let Some((lat, lon)) = self.location {
			let (x, y) = epi_map::mercator(lon, lat);
			painter.circle_filled(
				screen(x, y),
				4.,
				ui.visuals().selection.stroke.color,
			);
			ui.label(format!("Latitude {lat:.6}   Longitude {lon:.6}"));
		} else {
			ui.label("Click a location. Drag to move the map.");
		}
		if self.street.on {
			let credit = if self.street.note.is_empty() {
				epi_map::tiles::ATTRIBUTION
			} else {
				&self.street.note
			};
			ui.label(egui::RichText::new(credit).small().weak());
		}
	}
}

impl Street {
	/// Fetch tiles for the area shown, once per area, off the UI thread.
	fn ask(&mut self, area: [f64; 4], width_px: f64) {
		if self.loading.is_some() || self.asked == Some(area) {
			return;
		}
		self.asked = Some(area);
		let (tx, rx) = mpsc::channel();
		std::thread::spawn(move || {
			let [x0, y0, x1, y1] = area;
			let tiles = epi_map::tiles::background((x0, y0, x1, y1), width_px);
			// fails only when the map was closed meanwhile: nobody is waiting
			tx.send(tiles).ok();
		});
		self.loading = Some(rx);
	}

	/// Take finished tiles, if any, as textures.
	fn receive(&mut self, ctx: &egui::Context) {
		let Some(rx) = &self.loading else { return };
		let result = match rx.try_recv() {
			Ok(r) => r,
			Err(mpsc::TryRecvError::Empty) => {
				ctx.request_repaint_after(std::time::Duration::from_millis(100));
				return;
			}
			Err(mpsc::TryRecvError::Disconnected) => Err("the download stopped".into()),
		};
		self.loading = None;
		match result {
			Ok(tiles) => {
				self.note.clear();
				self.tiles = tiles
					.iter()
					.enumerate()
					.filter_map(|(i, t)| texture(ctx, i, t))
					.collect();
			}
			Err(e) => self.note = format!("No street map: {e}"),
		}
	}
}

/// One tile as a texture with its place (Web Mercator x0, y0, x1, y1).
fn texture(ctx: &egui::Context, i: usize, t: &Tile) -> Option<([f64; 4], egui::TextureHandle)> {
	let img = image::load_from_memory(&t.png).ok()?.to_rgba8();
	let size = [img.width() as usize, img.height() as usize];
	let tex = ctx.load_texture(
		format!("street-tile-{i}"),
		egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()),
		Default::default(),
	);
	Some(([t.x0, t.y0, t.x1, t.y1], tex))
}

#[cfg(test)]
mod tests {
	use super::wgs84;

	#[test]
	fn wgs84_in_its_usual_spellings() {
		let esri = r#"GEOGCS["GCS_WGS_1984",DATUM["D_WGS_1984",SPHEROID["WGS_1984",6378137.0,298.257223563]],PRIMEM["Greenwich",0.0],UNIT["Degree",0.0174532925199433]]"#;
		let gdal = r#"GEOGCS["WGS 84",DATUM["WGS_1984",SPHEROID["WGS 84",6378137,298.257223563,AUTHORITY["EPSG","7030"]],TOWGS84[0,0,0,0,0,0,0],AUTHORITY["EPSG","6326"]],PRIMEM["Greenwich",0],UNIT["degree",0.0174532925199433],AUTHORITY["EPSG","4326"]]"#;
		let wkt2 = r#"GEOGCRS["WGS 84",DATUM["World Geodetic System 1984",ELLIPSOID["WGS 84",6378137,298.257223563]],CS[ellipsoidal,2],AXIS["latitude",north],AXIS["longitude",east],ANGLEUNIT["degree",0.0174532925199433],ID["EPSG",4326]]"#;
		for ok in [esri, gdal, wkt2, "+proj=longlat +datum=WGS84 +no_defs", "EPSG:4326"] {
			assert!(wgs84(ok), "{ok}");
		}
		let utm = r#"PROJCS["WGS_1984_UTM_Zone_47N",GEOGCS["GCS_WGS_1984",DATUM["D_WGS_1984",SPHEROID["WGS_1984",6378137.0,298.257223563]],PRIMEM["Greenwich",0.0],UNIT["Degree",0.0174532925199433]],PROJECTION["Transverse_Mercator"],UNIT["Meter",1.0]]"#;
		let indian = r#"GEOGCS["GCS_Indian_1975",DATUM["D_Indian_1975",SPHEROID["Everest_Adjustment_1937",6377276.345,300.8017]],PRIMEM["Greenwich",0.0],UNIT["Degree",0.0174532925199433]]"#;
		for bad in [utm, indian, "", "+proj=utm +zone=47 +datum=WGS84"] {
			assert!(!wgs84(bad), "{bad}");
		}
	}
}
