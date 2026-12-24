//! Street-map background: OpenStreetMap's standard tiles under a map.
//!
//! Following the tile usage policy (operations.osmfoundation.org/policies/
//! tiles): a User-Agent naming this application, at most 2 downloads at a
//! time, tiles kept in a cache on disk (re-fetched after 30 days), only
//! the few tiles one map needs, and the credit "© OpenStreetMap
//! contributors" shown on the map. Without a connection the map is drawn
//! without its background.

use crate::mercator;
use std::path::PathBuf;

pub const ATTRIBUTION: &str = "© OpenStreetMap contributors";
const URL: &str = "https://tile.openstreetmap.org";
const USER_AGENT: &str = concat!(
	"EpiInfoSieben/",
	env!("CARGO_PKG_VERSION"),
	" (independent rebuild of Epi Info 7; desktop maps)"
);
const EARTH: f64 = 6_378_137.0 * std::f64::consts::PI; // half the Web Mercator width
const MAX_TILES: usize = 30;

/// One tile placed in Web Mercator metres, with its PNG.
#[derive(Debug, Clone, PartialEq)]
pub struct Tile {
	pub x0: f64,
	pub y0: f64,
	pub x1: f64,
	pub y1: f64,
	pub png: Vec<u8>,
}

/// The tiles (zoom, x, y) covering `bounds` (Web Mercator: x0, y0, x1, y1)
/// at a zoom where the map's `width_px` shows about one tile pixel per
/// screen pixel, and at most 30 tiles.
pub fn cover(bounds: (f64, f64, f64, f64), width_px: f64) -> Vec<(u32, u32, u32)> {
	let (x0, y0, x1, y1) = bounds;
	let span = (x1 - x0).max((y1 - y0) * 1.6).max(1.0);
	let mut z =
		((width_px * 2.0 * EARTH) / (256.0 * span)).log2().floor().clamp(1.0, 18.0) as u32;
	loop {
		let n = 1u32 << z;
		let size = 2.0 * EARTH / n as f64;
		let tx = |x: f64| (((x + EARTH) / size).floor().max(0.0) as u32).min(n - 1);
		let ty = |y: f64| (((EARTH - y) / size).floor().max(0.0) as u32).min(n - 1);
		let (a, b, c, d) = (tx(x0), tx(x1), ty(y1), ty(y0));
		let count = ((b - a + 1) * (d - c + 1)) as usize;
		if count <= MAX_TILES || z == 1 {
			return (a..=b).flat_map(|x| (c..=d).map(move |y| (z, x, y))).collect();
		}
		z -= 1;
	}
}

/// Where tiles are kept: EPIINFO_CACHE if set (the portable build sets it
/// beside the app), else the user's cache folder.
pub fn cache_dir() -> PathBuf {
	if let Some(d) = std::env::var_os("EPIINFO_CACHE") {
		return PathBuf::from(d).join("tiles");
	}
	let base = std::env::var_os("LOCALAPPDATA")
		.map(PathBuf::from)
		.or_else(|| std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from))
		.or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
		.unwrap_or_else(std::env::temp_dir);
	base.join("epiinfo").join("tiles")
}

fn fetch_one(z: u32, x: u32, y: u32) -> Result<Vec<u8>, String> {
	let path = cache_dir().join(format!("{z}/{x}/{y}.png"));
	let fresh = std::fs::metadata(&path)
		.and_then(|m| m.modified())
		.ok()
		.and_then(|t| t.elapsed().ok())
		.is_some_and(|age| age.as_secs() < 30 * 24 * 3600);
	if fresh {
		if let Ok(b) = std::fs::read(&path) {
			return Ok(b);
		}
	}
	let got = ureq::get(&format!("{URL}/{z}/{x}/{y}.png"))
		.set("User-Agent", USER_AGENT)
		.timeout(std::time::Duration::from_secs(10))
		.call()
		.map_err(|e| e.to_string())
		.and_then(|r| {
			let mut b = Vec::new();
			std::io::Read::read_to_end(&mut r.into_reader().take(2_000_000), &mut b)
				.map_err(|e| e.to_string())?;
			Ok(b)
		});
	match got {
		Ok(b) => {
			let kept = path
				.parent()
				.map_or(Ok(()), std::fs::create_dir_all)
				.and_then(|()| std::fs::write(&path, &b));
			if let Err(e) = kept {
				eprintln!("Could not keep a map tile for offline use: {e}");
			}
			Ok(b)
		}
		// offline: an old cached tile is better than none
		Err(e) => std::fs::read(&path).map_err(|_| e),
	}
}

use std::io::Read as _;

/// The background for a map with these bounds (Web Mercator). Err when
/// no tile could be had (offline and nothing cached).
pub fn background(bounds: (f64, f64, f64, f64), width_px: f64) -> Result<Vec<Tile>, String> {
	let want = cover(bounds, width_px);
	let results = std::sync::Mutex::new(Vec::new());
	let next = std::sync::atomic::AtomicUsize::new(0);
	// two downloads at a time, as the tile policy asks
	std::thread::scope(|s| {
		for _ in 0..2 {
			s.spawn(|| loop {
				let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
				let Some(&(z, x, y)) = want.get(i) else { break };
				let r = fetch_one(z, x, y);
				results.lock().unwrap().push(((z, x, y), r));
			});
		}
	});
	let mut tiles = Vec::new();
	let mut last_err = None;
	for ((z, x, y), r) in results.into_inner().unwrap() {
		match r {
			Ok(png) => {
				let size = 2.0 * EARTH / (1u64 << z) as f64;
				let x0 = -EARTH + x as f64 * size;
				let y1 = EARTH - y as f64 * size;
				tiles.push(Tile { x0, y0: y1 - size, x1: x0 + size, y1, png });
			}
			Err(e) => last_err = Some(e),
		}
	}
	if tiles.is_empty() {
		return Err(format!(
			"the street map could not be loaded ({})",
			last_err.unwrap_or_else(|| "no tiles".into())
		));
	}
	Ok(tiles)
}

/// Fetches the tiles for the area shown without holding up the window.
#[derive(Default)]
pub struct Loader {
	asked: Option<[f64; 4]>,
	loading: Option<std::sync::mpsc::Receiver<Result<Vec<Tile>, String>>>,
}

impl Loader {
	/// Fetch the tiles for `area` (x0, y0, x1, y1), once per area and one
	/// area at a time.
	pub fn ask(&mut self, area: [f64; 4], width_px: f64) {
		if self.loading.is_some() || self.asked == Some(area) {
			return;
		}
		self.asked = Some(area);
		let (tx, rx) = std::sync::mpsc::channel();
		std::thread::spawn(move || {
			let [x0, y0, x1, y1] = area;
			let tiles = background((x0, y0, x1, y1), width_px);
			// fails only when the map was closed meanwhile: nobody is waiting
			tx.send(tiles).ok();
		});
		self.loading = Some(rx);
	}

	/// The tiles, once they have come.
	pub fn receive(&mut self) -> Option<Result<Vec<Tile>, String>> {
		use std::sync::mpsc::TryRecvError;
		let result = match self.loading.as_ref()?.try_recv() {
			Ok(r) => r,
			Err(TryRecvError::Empty) => return None,
			Err(TryRecvError::Disconnected) => Err("the download stopped".into()),
		};
		self.loading = None;
		Some(result)
	}

	/// Tiles are on their way.
	pub fn waiting(&self) -> bool {
		self.loading.is_some()
	}

	/// Nothing was asked for yet.
	pub fn unused(&self) -> bool {
		self.asked.is_none()
	}
}

/// Bounds (Web Mercator) of longitude/latitude points.
pub fn bounds_of(lonlat: impl Iterator<Item = (f64, f64)>) -> Option<(f64, f64, f64, f64)> {
	let mut b: Option<(f64, f64, f64, f64)> = None;
	for (lon, lat) in lonlat {
		let (x, y) = mercator(lon, lat);
		b = Some(match b {
			None => (x, y, x, y),
			Some((a, c, d, e)) => (a.min(x), c.min(y), d.max(x), e.max(y)),
		});
	}
	b
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn tiles_cover_soho_at_street_zoom() {
		// John Snow's Soho: about 600 m across
		let b = bounds_of([(-0.1400, 51.5115), (-0.1330, 51.5150)].into_iter()).unwrap();
		let t = cover(b, 900.0);
		let z = t[0].0;
		assert!((16..=18).contains(&z), "zoom {z}");
		assert!(t.len() <= MAX_TILES && !t.is_empty());
		// the centre's tile by OSM's own formula (wiki: Slippy map tilenames)
		let (lon, lat) = (-0.1365f64, 51.5132f64);
		let n = (1u32 << z) as f64;
		let x = ((lon + 180.0) / 360.0 * n).floor() as u32;
		let y = ((1.0
			- (lat.to_radians().tan() + 1.0 / lat.to_radians().cos()).ln()
				/ std::f64::consts::PI)
			/ 2.0 * n)
			.floor() as u32;
		assert!(t.contains(&(z, x, y)), "{t:?} lacks {x},{y}");
		// a whole state: low zoom, few tiles
		let md = bounds_of([(-79.5, 37.9), (-75.0, 39.7)].into_iter()).unwrap();
		let t = cover(md, 900.0);
		assert!((6..=9).contains(&t[0].0) && t.len() <= MAX_TILES, "{t:?}");
	}
}
