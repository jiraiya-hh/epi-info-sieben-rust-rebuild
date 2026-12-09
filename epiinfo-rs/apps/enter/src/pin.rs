//! Offline coordinate preview. The record changes only when Accept is pressed.
use eframe::egui;
use std::path::Path;

pub struct Picker {
    pub pair: (usize, usize),
    rings: Vec<Vec<(f64, f64)>>,
    bounds: [f64; 4],
    pub location: Option<(f64, f64)>,
    zoom: f64,
    pan: (f64, f64),
    pub label: String,
}

/// Geographic WGS84 in degrees, as written by ESRI and GDAL (WKT1).
fn wgs84(prj: &str) -> bool {
    let mut wkt = prj.to_ascii_uppercase().replace(char::is_whitespace, "");
    for (from, to) in [
        ("GCS_WGS_1984", "WGS84"),
        ("D_WGS_1984", "WGS84"),
        ("WGS_1984", "WGS84"),
        ("WGS_84", "WGS84"),
        ("6378137.0,", "6378137,"),
        ("0.0]", "0]"),
        ("0.0174532925199433", "0.017453292519943295"),
    ] {
        wkt = wkt.replace(from, to);
    }
    for code in ["7030", "6326", "8901", "9122", "9108", "4326"] {
        wkt = wkt.replace(&format!(",AUTHORITY[\"EPSG\",\"{code}\"]"), "");
    }
    wkt == r#"GEOGCS["WGS84",DATUM["WGS84",SPHEROID["WGS84",6378137,298.257223563]],PRIMEM["GREENWICH",0],UNIT["DEGREE",0.017453292519943295]]"#
}

impl Picker {
    pub fn open(
        path: &Path,
        pair: (usize, usize),
        location: Option<(f64, f64)>,
    ) -> Result<Self, String> {
        if path != Path::new(epi_map::COUNTRIES) {
            let ext = path.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
            let known = match ext.as_str() {
                "kml" => true,
                "geojson" | "json" => {
                    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
                    let doc: serde_json::Value =
                        serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
                    doc.get("crs").is_none_or(|v| v.is_null())
                }
                "shp" => {
                    let prj =
                        std::fs::read_to_string(path.with_extension("prj")).unwrap_or_default();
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
        let mut bounds = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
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
            label: if path == Path::new(epi_map::COUNTRIES) {
                "Built-in countries".into()
            } else {
                path.display().to_string()
            },
        })
    }

    pub fn map(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(&self.label);
            for (label, factor) in [("−", 0.5), ("+", 2.0)] {
                if ui.button(label).clicked() {
                    let next = (self.zoom * factor).clamp(1., 1024.);
                    self.pan = (self.pan.0 * next / self.zoom, self.pan.1 * next / self.zoom);
                    self.zoom = next;
                }
            }
        });
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(480., 280.), egui::Sense::click_and_drag());
        if response.dragged() {
            let d = response.drag_delta();
            self.pan.0 += f64::from(d.x);
            self.pan.1 += f64::from(d.y);
        }
        let frame = [rect.left(), rect.top(), rect.right(), rect.bottom()].map(f64::from);
        let Some(view) = epi_graph::MapView::fit(self.bounds, frame, self.zoom, self.pan) else {
            return;
        };
        let screen = |x, y| {
            let (u, v) = view.screen(x, y);
            egui::pos2(u as f32, v as f32)
        };
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0., ui.visuals().extreme_bg_color);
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
            painter.circle_filled(screen(x, y), 4., ui.visuals().selection.stroke.color);
            ui.label(format!("Latitude {lat:.6}   Longitude {lon:.6}"));
        } else {
            ui.label("Click a location. Drag to move the map.");
        }
    }
}
