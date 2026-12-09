//! Boundaries for maps: read the areas (and points) of a KML, GeoJSON or
//! shapefile with their attributes, and project longitude/latitude to a
//! flat map (Web Mercator, as web maps use).
//!
//! Replaces what Epi Info 7's Maps took from ESRI's client: only reading
//! and drawing boundaries, which is what MAP and the Dashboard need.

pub mod tiles;

/// Reserved layer name in saved MAP commands.
pub const COUNTRIES: &str = "builtin:countries";

use std::path::Path;

/// One feature: its attributes, its rings (outer boundaries and holes,
/// from all its polygons) and, for a point feature, the point.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Feature {
    pub props: Vec<(String, String)>,
    pub rings: Vec<Vec<(f64, f64)>>,
    pub points: Vec<(f64, f64)>,
}

impl Feature {
    /// An attribute's value (name matched ignoring case).
    pub fn prop(&self, name: &str) -> Option<&str> {
        self.props.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

/// Read a boundary file: .kml, .geojson / .json, or .shp (with its .dbf).
pub fn read(path: &Path) -> Result<Vec<Feature>, String> {
    if path == Path::new(COUNTRIES) {
        return countries();
    }
    if !path.exists() {
        return Err(format!("there is no map file at \"{}\"", path.display()));
    }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let f = match ext.as_str() {
        "kml" => kml(&std::fs::read_to_string(path).map_err(|e| e.to_string())?)?,
        "geojson" | "json" => geojson(&std::fs::read_to_string(path).map_err(|e| e.to_string())?)?,
        "shp" => shp(path)?,
        _ => {
            return Err(format!(
                "maps read .kml, .geojson or .shp files, not \"{}\"",
                path.display()
            ))
        }
    };
    if f.is_empty() {
        return Err(format!("{} has no features", path.display()));
    }
    Ok(f)
}

/// The attribute names of the features (for messages and pickers).
pub fn attribute_names(features: &[Feature]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for f in features {
        for (k, _) in &f.props {
            if !names.iter().any(|n| n.eq_ignore_ascii_case(k)) {
                names.push(k.clone());
            }
        }
    }
    names
}

/// True when every coordinate could be longitude/latitude in degrees.
pub fn geographic(features: &[Feature]) -> bool {
    features
        .iter()
        .flat_map(|f| f.rings.iter().flatten().chain(f.points.iter()))
        .all(|&(x, y)| (-180.0..=180.0).contains(&x) && (-90.0..=90.0).contains(&y))
}

/// Longitude/latitude (degrees) to Web Mercator (metres).
pub fn mercator(lon: f64, lat: f64) -> (f64, f64) {
    let r = 6_378_137.0;
    let lat = lat.clamp(-85.05, 85.05).to_radians();
    (r * lon.to_radians(), r * (std::f64::consts::FRAC_PI_4 + lat / 2.0).tan().ln())
}

/// Invert only known Web Mercator coordinates inside the displayed world.
pub fn lon_lat(x: f64, y: f64, web_mercator: bool) -> Option<(f64, f64)> {
    let lon = (x / 6_378_137.0).to_degrees();
    let lat = (y / 6_378_137.0).sinh().atan().to_degrees();
    (web_mercator && lon.abs() <= 180.0 && lat.abs() <= 85.05).then_some((lon, lat))
}

fn coords(text: &str) -> Vec<(f64, f64)> {
    text.split_whitespace()
        .filter_map(|t| {
            let mut it = t.split(',');
            let x = it.next()?.trim().parse().ok()?;
            let y = it.next()?.trim().parse().ok()?;
            Some((x, y))
        })
        .collect()
}

/// KML placemarks: name, ExtendedData (Data/value and SchemaData/SimpleData),
/// polygons (outer and inner boundaries, also inside MultiGeometry), points.
fn kml(text: &str) -> Result<Vec<Feature>, String> {
    let doc =
        roxmltree::Document::parse(text).map_err(|e| format!("the KML could not be read: {e}"))?;
    let mut out = Vec::new();
    for pm in doc.descendants().filter(|n| n.tag_name().name() == "Placemark") {
        let mut f = Feature::default();
        for n in pm.descendants() {
            match n.tag_name().name() {
                "name" if n.parent() == Some(pm) => {
                    f.props.push(("name".into(), n.text().unwrap_or("").trim().to_string()))
                }
                "Data" => {
                    let v = n
                        .children()
                        .find(|c| c.tag_name().name() == "value")
                        .and_then(|c| c.text())
                        .unwrap_or("");
                    f.props.push((
                        n.attribute("name").unwrap_or("").to_string(),
                        v.trim().to_string(),
                    ));
                }
                "SimpleData" => f.props.push((
                    n.attribute("name").unwrap_or("").to_string(),
                    n.text().unwrap_or("").trim().to_string(),
                )),
                "LinearRing" => {
                    if let Some(c) = n.children().find(|c| c.tag_name().name() == "coordinates") {
                        f.rings.push(coords(c.text().unwrap_or("")));
                    }
                }
                "Point" => {
                    if let Some(c) = n.children().find(|c| c.tag_name().name() == "coordinates") {
                        f.points.extend(coords(c.text().unwrap_or("")));
                    }
                }
                _ => {}
            }
        }
        out.push(f);
    }
    Ok(out)
}

fn geojson(text: &str) -> Result<Vec<Feature>, String> {
    use serde_json::Value;
    let v: Value =
        serde_json::from_str(text).map_err(|e| format!("the GeoJSON could not be read: {e}"))?;
    let feats: Vec<&Value> = match v.get("type").and_then(Value::as_str) {
        Some("FeatureCollection") => v
            .get("features")
            .and_then(Value::as_array)
            .map(|a| a.iter().collect())
            .unwrap_or_default(),
        Some("Feature") => vec![&v],
        _ => return Err("the GeoJSON is not a Feature or FeatureCollection".into()),
    };
    let pt = |c: &Value| -> Option<(f64, f64)> {
        let a = c.as_array()?;
        Some((a.first()?.as_f64()?, a.get(1)?.as_f64()?))
    };
    let ring = |r: &Value| -> Vec<(f64, f64)> {
        r.as_array().map(|a| a.iter().filter_map(pt).collect()).unwrap_or_default()
    };
    fn geometry(
        g: &Value,
        f: &mut Feature,
        pt: &dyn Fn(&Value) -> Option<(f64, f64)>,
        ring: &dyn Fn(&Value) -> Vec<(f64, f64)>,
    ) {
        let c = g.get("coordinates");
        match g.get("type").and_then(Value::as_str) {
            Some("Polygon") => {
                f.rings.extend(c.and_then(Value::as_array).into_iter().flatten().map(ring))
            }
            Some("MultiPolygon") => f.rings.extend(
                c.and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_array)
                    .flatten()
                    .map(ring),
            ),
            Some("Point") => f.points.extend(c.and_then(pt)),
            Some("MultiPoint") => {
                f.points.extend(c.and_then(Value::as_array).into_iter().flatten().filter_map(pt))
            }
            Some("GeometryCollection") => {
                for g in g.get("geometries").and_then(Value::as_array).into_iter().flatten() {
                    geometry(g, f, pt, ring);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for x in feats {
        let mut f = Feature::default();
        if let Some(p) = x.get("properties").and_then(Value::as_object) {
            for (k, v) in p {
                let s = match v {
                    Value::String(s) => s.clone(),
                    Value::Null => String::new(),
                    other => other.to_string(),
                };
                f.props.push((k.clone(), s));
            }
        }
        if let Some(g) = x.get("geometry") {
            geometry(g, &mut f, &pt, &ring);
        }
        out.push(f);
    }
    Ok(out)
}

fn shp(path: &Path) -> Result<Vec<Feature>, String> {
    let reader = shapefile::Reader::from_path(path).map_err(|e| {
        format!("the shapefile could not be read (it needs its .dbf beside it): {e}")
    })?;
    read_shapes(reader)
}

/// Decode the embedded Natural Earth shapefile without temporary files.
pub fn countries() -> Result<Vec<Feature>, String> {
    use std::io::{Cursor, Read};
    let bytes = include_bytes!("../assets/ne_110m_admin_0_countries.zip");
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let mut member = |extension: &str| -> Result<_, String> {
        let mut data = Vec::new();
        archive
            .by_name(&format!("ne_110m_admin_0_countries.{extension}"))
            .map_err(|e| e.to_string())?
            .read_to_end(&mut data)
            .map_err(|e| e.to_string())?;
        Ok(Cursor::new(data))
    };
    let shapes = shapefile::ShapeReader::new(member("shp")?).map_err(|e| e.to_string())?;
    let attributes = shapefile::dbase::Reader::new(member("dbf")?).map_err(|e| e.to_string())?;
    let mut features = read_shapes(shapefile::Reader::new(shapes, attributes))?;
    // The archive's eastern antimeridian extends a few ULPs past 180.
    for (x, _) in features.iter_mut().flat_map(|f| f.rings.iter_mut().flatten()) {
        *x = x.clamp(-180.0, 180.0);
    }
    Ok(features)
}

fn read_shapes<T: std::io::Read + std::io::Seek, D: std::io::Read + std::io::Seek>(
    mut reader: shapefile::Reader<T, D>,
) -> Result<Vec<Feature>, String> {
    use shapefile::dbase::FieldValue as F;
    use shapefile::Shape;
    let mut out = Vec::new();
    for r in reader.iter_shapes_and_records() {
        let (shape, rec) = r.map_err(|e| e.to_string())?;
        let mut f = Feature::default();
        for (k, v) in rec.into_iter() {
            let s = match v {
                F::Character(s) => s.unwrap_or_default(),
                F::Numeric(n) => n
                    .map(|x| {
                        if x.fract() == 0.0 && x.abs() < 1e15 {
                            format!("{}", x as i64)
                        } else {
                            x.to_string()
                        }
                    })
                    .unwrap_or_default(),
                F::Float(n) => n.map(|x| x.to_string()).unwrap_or_default(),
                F::Integer(i) => i.to_string(),
                F::Double(x) => x.to_string(),
                F::Logical(b) => {
                    b.map(|b| if b { "Yes" } else { "No" }.to_string()).unwrap_or_default()
                }
                other => format!("{other:?}"),
            };
            f.props.push((k, s.trim().to_string()));
        }
        match shape {
            Shape::Polygon(p) => f
                .rings
                .extend(p.rings().iter().map(|r| r.points().iter().map(|q| (q.x, q.y)).collect())),
            Shape::PolygonZ(p) => f
                .rings
                .extend(p.rings().iter().map(|r| r.points().iter().map(|q| (q.x, q.y)).collect())),
            Shape::PolygonM(p) => f
                .rings
                .extend(p.rings().iter().map(|r| r.points().iter().map(|q| (q.x, q.y)).collect())),
            Shape::Point(q) => f.points.push((q.x, q.y)),
            Shape::PointZ(q) => f.points.push((q.x, q.y)),
            Shape::Multipoint(m) => f.points.extend(m.points().iter().map(|q| (q.x, q.y))),
            _ => {}
        }
        out.push(f);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_countries() {
        let features = countries().unwrap();
        assert_eq!(features.len(), 177);
        assert!(features.iter().all(|f| !f.rings.is_empty()));
        assert!(features.iter().any(|f| f.prop("ISO_A3") == Some("MMR")));
    }

    #[test]
    fn kml_placemarks() {
        let k = r#"<?xml version="1.0"?><kml xmlns="http://www.opengis.net/kml/2.2"><Document>
          <Placemark><name>A</name><ExtendedData><Data name="Code"><value>01</value></Data></ExtendedData>
            <MultiGeometry><Polygon><outerBoundaryIs><LinearRing><coordinates>0,0,0 1,0,0 1,1,0 0,0,0</coordinates></LinearRing></outerBoundaryIs>
              <innerBoundaryIs><LinearRing><coordinates>0.2,0.1 0.5,0.1 0.5,0.3 0.2,0.1</coordinates></LinearRing></innerBoundaryIs></Polygon>
            <Polygon><outerBoundaryIs><LinearRing><coordinates>5,5 6,5 6,6 5,5</coordinates></LinearRing></outerBoundaryIs></Polygon></MultiGeometry></Placemark>
          <Placemark><name>P</name><ExtendedData><SchemaData><SimpleData name="kind">well</SimpleData></SchemaData></ExtendedData><Point><coordinates>2.5,3.5</coordinates></Point></Placemark>
        </Document></kml>"#;
        let f = kml(k).unwrap();
        assert_eq!(f.len(), 2);
        assert_eq!((f[0].prop("NAME"), f[0].prop("code")), (Some("A"), Some("01")));
        assert_eq!(f[0].rings.len(), 3);
        assert_eq!(f[0].rings[0], vec![(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 0.0)]);
        assert_eq!((f[1].prop("kind"), f[1].points.clone()), (Some("well"), vec![(2.5, 3.5)]));
        assert!(geographic(&f));
    }

    #[test]
    fn geojson_features() {
        let g = r#"{"type":"FeatureCollection","features":[
          {"type":"Feature","properties":{"name":"Loikaw","code":12,"x":null},"geometry":{"type":"MultiPolygon","coordinates":[[[[97,19],[97.5,19],[97.5,19.5],[97,19]]],[[[98,20],[98.2,20],[98.2,20.2],[98,20]]]]}},
          {"type":"Feature","properties":{"name":"well"},"geometry":{"type":"Point","coordinates":[97.2,19.67]}}]}"#;
        let f = geojson(g).unwrap();
        assert_eq!(f[0].prop("code"), Some("12"));
        assert_eq!(f[0].prop("x"), Some(""));
        assert_eq!(f[0].rings.len(), 2);
        assert_eq!(f[1].points, vec![(97.2, 19.67)]);
        assert_eq!(attribute_names(&f), ["code", "name", "x"]);
    }

    #[test]
    fn mercator_matches_known_points() {
        let (x, y) = mercator(0.0, 0.0);
        assert!(x.abs() < 1e-9 && y.abs() < 1e-9);
        // London, as web maps place it
        let (x, y) = mercator(-0.1276, 51.5072);
        assert!((x - -14_204.0).abs() < 5.0 && (y - 6_711_542.0).abs() < 50.0, "{x} {y}");
    }

    #[test]
    fn shapefile_round_trip() {
        use shapefile::dbase::{FieldName, TableWriterBuilder};
        let dir = std::env::temp_dir().join("epi-map-test");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.shp");
        let table =
            TableWriterBuilder::new().add_character_field(FieldName::try_from("NAME").unwrap(), 20);
        let mut w = shapefile::Writer::from_path(&p, table).unwrap();
        let poly = shapefile::Polygon::new(shapefile::PolygonRing::Outer(vec![
            shapefile::Point::new(0.0, 0.0),
            shapefile::Point::new(0.0, 1.0),
            shapefile::Point::new(1.0, 1.0),
            shapefile::Point::new(0.0, 0.0),
        ]));
        let mut rec = shapefile::dbase::Record::default();
        rec.insert("NAME".into(), shapefile::dbase::FieldValue::Character(Some("Demoso".into())));
        w.write_shape_and_record(&poly, &rec).unwrap();
        drop(w);
        let f = read(&p).unwrap();
        assert_eq!(f[0].prop("NAME"), Some("Demoso"));
        assert_eq!(f[0].rings[0].len(), 4);
    }
}
