//! Maps: what one holds, how it is placed on the page, and its drawing.

use super::*;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct MapPlot {
	pub sites: Vec<MapPoint>,
	pub areas: Vec<MapArea>,
	/// Distance-zone outlines, in the same projected coordinates as the map.
	pub rings: Vec<Vec<(f64, f64)>>,
	pub points: Vec<MapPoint>,
	/// The records one by one, when `points` are grouped into circles: a map
	/// that can be zoomed groups them again for what is in view.
	pub singles: Vec<MapPoint>,
	/// Coordinates are Web Mercator metres, so distances and streets can be shown.
	pub geo: bool,
	/// Shading classes, light to dark ("0.0 – 5.2"); empty: areas unshaded.
	pub classes: Vec<String>,
	pub diverging: bool,
	/// Point groups (one colour each); fewer than 2: one colour, no legend.
	pub groups: Vec<String>,
	/// A line under the map ("8 counties without data").
	pub note: String,
	/// Street-map tiles under everything (same coordinates as the map).
	pub background: Vec<MapTile>,
	/// The background's credit, shown in the corner.
	pub credit: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MapTile {
	pub x0: f64,
	pub y0: f64,
	pub x1: f64,
	pub y1: f64,
	pub png: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MapArea {
	pub name: String,
	/// Outer rings and holes (drawn even-odd).
	pub rings: Vec<Vec<(f64, f64)>>,
	/// Shading class (index into `classes`); None: no data.
	pub class: Option<usize>,
	/// The value, for the tooltip.
	pub value: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MapPoint {
	pub x: f64,
	pub y: f64,
	pub group: usize,
	pub label: String,
	/// Records it stands for: 1, or more for a case cluster (drawn bigger,
	/// with the number).
	pub count: usize,
}

fn area_color(m: &MapPlot, dark: bool, k: usize) -> &'static str {
	const LIGHT: [&str; 7] =
		["#17509a", "#3d79b8", "#8ab9e3", "#c9c9c9", "#ec9c91", "#ce5147", "#9c211c"];
	const DARK: [&str; 7] =
		["#4794db", "#3778b2", "#2c597e", "#a9a9a9", "#8d4b45", "#bf6154", "#ef8171"];
	if m.diverging {
		(if dark { DARK } else { LIGHT })[k]
	} else {
		seq(dark, k, m.classes.len())
	}
}

/// What part of a map is shown: the place in the middle, and how many map
/// units one pixel covers. `None` in its place shows the whole map.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
	pub centre: (f64, f64),
	pub per_pixel: f64,
}

/// Uniform map scale and translation in screen pixels. Y increases downward.
pub struct MapView {
	scale: f64,
	origin: (f64, f64),
}

impl MapView {
	pub fn fit(bounds: [f64; 4], frame: [f64; 4], zoom: f64, pan: (f64, f64)) -> Option<Self> {
		let [x0, y0, x1, y1] = bounds;
		let [left, top, right, bottom] = frame;
		let (w, h) = (x1 - x0, y1 - y0);
		if w < 0.0 || h < 0.0 || right <= left || bottom <= top {
			return None;
		}
		let pad = (w.max(h) * 0.05).max(1e-6);
		let scale = zoom
			* ((right - left) / (w + 2.0 * pad)).min((bottom - top) / (h + 2.0 * pad));
		let origin = (
			(left + right - (x0 + x1) * scale) / 2.0 + pan.0,
			(top + bottom + (y0 + y1) * scale) / 2.0 + pan.1,
		);
		(scale.is_finite() && scale > 0.0 && origin.0.is_finite() && origin.1.is_finite())
			.then_some(Self { scale, origin })
	}

	/// The view of `look`, with its centre in the middle of the frame.
	pub fn of(look: Look, frame: [f64; 4]) -> Self {
		let [left, top, right, bottom] = frame;
		let scale = 1.0 / look.per_pixel;
		let origin = (
			(left + right) / 2.0 - look.centre.0 * scale,
			(top + bottom) / 2.0 + look.centre.1 * scale,
		);
		Self { scale, origin }
	}

	pub fn screen(&self, x: f64, y: f64) -> (f64, f64) {
		(self.origin.0 + x * self.scale, self.origin.1 - y * self.scale)
	}

	pub fn projected(&self, x: f64, y: f64) -> (f64, f64) {
		((x - self.origin.0) / self.scale, (self.origin.1 - y) / self.scale)
	}
}

type Bounds = [f64; 4];

/// The box round these places, or None when there are none.
fn bounds_of(places: impl Iterator<Item = (f64, f64)>) -> Option<Bounds> {
	let (mut x0, mut y0, mut x1, mut y1) =
		(f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
	for (x, y) in places {
		if x.is_finite() && y.is_finite() {
			(x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
		}
	}
	x0.is_finite().then_some([x0, y0, x1, y1])
}

fn span(b: Bounds) -> f64 {
	(b[2] - b[0]).max(b[3] - b[1])
}

/// Where most cases are: the closest half of them, and what lies near it. A
/// few wrong coordinates, such as 0 and 0, do not draw the map to the sea.
fn crowd(cases: &[MapPoint]) -> Option<Bounds> {
	/// So many cases are measured, and so many tried as the middle.
	const MEASURED: usize = 4000;
	const TRIED: usize = 200;
	let every = |n: usize, most: usize| n.div_ceil(most).max(1);
	let places: Vec<(f64, f64)> = cases
		.iter()
		.flat_map(|q| std::iter::repeat_n((q.x, q.y), q.count.clamp(1, 1000)))
		.filter(|(x, y)| x.is_finite() && y.is_finite())
		.collect();
	let some: Vec<_> = places.iter().step_by(every(places.len(), MEASURED)).collect();
	let half = some.len().checked_sub(1)? / 2;
	let far = |a: &(f64, f64), b: &(f64, f64)| (a.0 - b.0).hypot(a.1 - b.1);
	let (reach, middle) = some
		.iter()
		.step_by(every(some.len(), TRIED))
		.map(|middle| {
			let mut all: Vec<f64> = some.iter().map(|q| far(q, middle)).collect();
			(*all.select_nth_unstable_by(half, f64::total_cmp).1, **middle)
		})
		.min_by(|a, b| a.0.total_cmp(&b.0))?;
	let reach = (reach * 3.0).max(LEAST / 2.0);
	bounds_of(places.into_iter().filter(|q| far(q, &middle) <= reach)).map(widened)
}

/// Cases all at one place still show about this much round them (metres).
const LEAST: f64 = 300.0;

fn widened([x0, y0, x1, y1]: Bounds) -> Bounds {
	let more = ((LEAST - span([x0, y0, x1, y1])) / 2.0).max(0.0);
	[x0 - more, y0 - more, x1 + more, y1 + more]
}

/// The part of the map to show, or None when nothing has coordinates: all of
/// it, or only the cases when the areas under them are far larger (a world
/// map under one district's cases). True: the areas run over the edge.
fn map_bounds(m: &MapPlot) -> Option<(Bounds, bool)> {
	/// With this many times the cases' width, the areas are only background.
	const FAR_LARGER: f64 = 8.0;
	let areas = m.areas.iter().flat_map(|a| a.rings.iter().flatten().copied());
	let cases = || {
		let rings = m.rings.iter().flat_map(|r| r.iter().copied());
		// every case: the circles drawn may be only those now in view
		let all = if m.singles.is_empty() { &m.points } else { &m.singles };
		rings.chain(all.iter().chain(&m.sites).map(|q| (q.x, q.y)))
	};
	let all = bounds_of(areas.chain(cases()))?;
	let near = bounds_of(cases()).filter(|_| m.geo && m.classes.is_empty());
	let Some(near) = near.filter(|b| span(*b) * FAR_LARGER < span(all)) else {
		return Some((all, false));
	};
	Some((widened(near), true))
}

/// One ring as SVG path data, skipping points closer than half a pixel.
fn ring_path(d: &mut String, ring: &[(f64, f64)], view: &MapView) {
	let px = |x| view.screen(x, 0.0).0;
	let py = |y| view.screen(0.0, y).1;
	let mut last: Option<(f64, f64)> = None;
	let mut n = 0;
	for &(x, y) in ring {
		let q = (px(x), py(y));
		// skip points closer than half a pixel to the last
		if let Some(l) = last {
			if (q.0 - l.0).abs() < 0.5 && (q.1 - l.1).abs() < 0.5 {
				continue;
			}
		}
		write!(d, "{}{:.1},{:.1}", if n == 0 { "M" } else { "L" }, q.0, q.1).unwrap();
		last = Some(q);
		n += 1;
	}
	if n > 0 {
		d.push('Z');
	}
}

/// The shaded areas, with their outlines and hover text.
fn map_areas(o: &mut String, p: &Palette, m: &MapPlot, view: &MapView, dark: bool, bg: bool) {
	let no_data = if dark { "#2c2c2a" } else { "#ecebe6" };
	for a in &m.areas {
		let mut d = String::new();
		for ring in &a.rings {
			ring_path(&mut d, ring, view);
		}
		let fill = match a.class {
			Some(k) => area_color(m, dark, k),
			None if m.classes.is_empty() => {
				if dark {
					"#262625"
				} else {
					"#f2f1ec"
				}
			}
			None => no_data,
		};
		let tip = area_text(m, a);
		// over a street map: see-through shading, empty areas outlined only
		let (fill, op) = match (bg, a.class) {
			(true, Some(_)) => (fill, 0.7),
			(true, None) => ("none", 1.0),
			_ => (fill, 1.0),
		};
		let stroke = if bg {
			"#52514e"
		} else if m.classes.is_empty() {
			p.axis
		} else {
			p.surface
		};
		writeln!(o, r#"<path d="{d}" fill="{fill}" fill-opacity="{op}" fill-rule="evenodd" stroke="{stroke}" stroke-width="{}" stroke-linejoin="round"><title>{}</title></path>"#, if bg { 1.2 } else { 0.8 }, esc(&tip)).unwrap();
	}
}

fn map_frame(c: &Chart, m: &MapPlot, width: f64, height: f64) -> [f64; 4] {
	let class_h = if m.classes.is_empty() { 0.0 } else { 26.0 };
	let site_h = if m.sites.is_empty() { 0.0 } else { 18.0 };
	let note_h = if m.note.is_empty() { 0.0 } else { 18.0 };
	let legend_h = if has_series_legend(c, &m.groups) { 22.0 } else { 0.0 };
	[
		16.0,
		title_height(c) + legend_h + 8.0,
		width - 16.0,
		height - 12.0 - class_h - site_h - note_h,
	]
}

/// The whole map in its frame, as a look that can then be moved and zoomed.
/// `None` when the chart is no map or has nothing to show.
pub fn whole(c: &Chart, size: (f64, f64)) -> Option<Look> {
	let Kind::Map(m) = &c.kind else { return None };
	fitted(c, m, size, map_bounds(m)?.0)
}

/// Where most cases are, in the map's frame. `None` when there are no cases.
pub fn most_cases(c: &Chart, size: (f64, f64)) -> Option<Look> {
	let Kind::Map(m) = &c.kind else { return None };
	let all = if m.singles.is_empty() { &m.points } else { &m.singles };
	fitted(c, m, size, crowd(all).filter(|_| m.geo)?)
}

fn fitted(c: &Chart, m: &MapPlot, size: (f64, f64), bounds: Bounds) -> Option<Look> {
	let frame = map_frame(c, m, size.0, size.1);
	let view = MapView::fit(bounds, frame, 1.0, (0.0, 0.0))?;
	let middle = ((frame[0] + frame[2]) / 2.0, (frame[1] + frame[3]) / 2.0);
	Some(Look { centre: view.projected(middle.0, middle.1), per_pixel: 1.0 / view.scale })
}

/// Where the map itself lies in the drawing: left, top, right, bottom. The
/// title is above it, the legend and notes below.
pub fn frame(c: &Chart, size: (f64, f64)) -> Option<[f64; 4]> {
	let Kind::Map(m) = &c.kind else { return None };
	Some(map_frame(c, m, size.0, size.1))
}

/// What is at a point of a map's drawing, in words: a facility, a case, or an
/// area with its value.
pub fn at_point(
	c: &Chart,
	size: (f64, f64),
	point: (f64, f64),
	look: Option<Look>,
) -> Option<String> {
	let Kind::Map(m) = &c.kind else { return None };
	let frame = map_frame(c, m, size.0, size.1);
	let inside = (frame[0]..=frame[2]).contains(&point.0)
		&& (frame[1]..=frame[3]).contains(&point.1);
	if !inside {
		return None;
	}
	let (bounds, background_only) = map_bounds(m)?;
	let view = match look {
		Some(look) => MapView::of(look, frame),
		None => MapView::fit(bounds, frame, 1.0, (0.0, 0.0))?,
	};
	let near = |q: &&MapPoint, reach: f64| {
		let (x, y) = view.screen(q.x, q.y);
		(x - point.0).hypot(y - point.1) <= reach
	};
	let site = m.sites.iter().rev().find(|q| near(q, 7.0));
	let case = || {
		let small = dot(m).0;
		m.points.iter().rev().find(|q| near(q, point_radius(q, small) + 2.0))
	};
	if let Some(q) = site.or_else(case) {
		return Some(q.label.clone());
	}
	if background_only {
		return None; // the country's name everywhere tells nothing
	}
	let place = view.projected(point.0, point.1);
	m.areas.iter()
		.rev()
		.find(|a| inside_rings(&a.rings, place))
		.map(|a| area_text(m, a))
		.filter(|text| !text.is_empty())
}

/// Is the point inside, counting holes as outside (even-odd)?
fn inside_rings(rings: &[Vec<(f64, f64)>], (px, py): (f64, f64)) -> bool {
	let mut inside = false;
	for ring in rings {
		let before = ring.iter().cycle().skip(ring.len().saturating_sub(1));
		for (&(x1, y1), &(x0, y0)) in ring.iter().zip(before) {
			if (y1 > py) != (y0 > py) && px < (x0 - x1) * (py - y1) / (y0 - y1) + x1 {
				inside = !inside;
			}
		}
	}
	inside
}

/// An area's name with its value, or "no data" on a shaded map.
fn area_text(m: &MapPlot, a: &MapArea) -> String {
	match &a.value {
		Some(v) => format!("{}: {v}", a.name),
		None if m.classes.is_empty() => a.name.clone(),
		None => format!("{}: no data", a.name),
	}
}

/// Radius and opacity of one record's dot: small and light when there are many.
fn dot(m: &MapPlot) -> (f64, f64) {
	if m.points.len() > 500 {
		(2.5, 0.6)
	} else {
		(4.0, 0.9)
	}
}

/// A circle's radius: its area grows with the records it stands for.
fn point_radius(q: &MapPoint, dot: f64) -> f64 {
	if q.count > 1 {
		(dot + 3.0 * (q.count as f64).sqrt()).min(28.0)
	} else {
		dot
	}
}

/// A line with its length on the ground, a round number of metres or
/// kilometres. Mercator stretches away from the equator, so the length is
/// that of the middle of the map. A `credit` so wide that it would meet the
/// line in the corner lifts it.
fn scale_bar(
	o: &mut String,
	p: &Palette,
	view: &MapView,
	frame: [f64; 4],
	font: &str,
	credit: f64,
) {
	const EARTH: f64 = 6_378_137.0;
	let [left, top, right, bottom] = frame;
	let (_, y) = view.projected(left, (top + bottom) / 2.0);
	let metres = 1.0 / view.scale / (y / EARTH).cosh();
	let power = 10f64.powf((110.0 * metres).log10().floor());
	let Some(length) =
		[5.0, 2.0, 1.0].map(|k| k * power).into_iter().find(|l| *l <= 110.0 * metres)
	else {
		return;
	};
	let text = if length >= 1000.0 {
		format!("{} km", length / 1000.0)
	} else {
		format!("{length} m")
	};
	let (x, w) = (left + 8.0, length / metres);
	let lift = if x + w + 8.0 > right - credit { 16.0 } else { 0.0 };
	let y = bottom - 10.0 - lift;
	let ink = p.ink;
	writeln!(o, r#"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="24" fill="{}" fill-opacity="0.8"/><path d="M{x:.1},{:.1}V{y:.1}H{:.1}V{:.1}" fill="none" stroke="{ink}" stroke-width="1.5"/><text x="{:.1}" y="{:.1}" {font} font-size="11" text-anchor="middle" fill="{ink}">{text}</text>"#, x - 4.0, y - 19.0, w + 8.0, p.surface, y - 5.0, x + w, y - 5.0, x + w / 2.0, y - 7.0).unwrap();
}

/// Distance-zone outlines, under the points.
fn map_rings(o: &mut String, p: &Palette, m: &MapPlot, view: &MapView) {
	for ring in &m.rings {
		let mut d = String::new();
		ring_path(&mut d, ring, view);
		writeln!(
			o,
			r#"<path d="{d}" fill="none" stroke="{}" stroke-width="1" stroke-opacity="0.8"/>"#,
			p.axis
		)
		.unwrap();
	}
}

/// The points: single cases, or clusters with their count inside.
fn map_points(o: &mut String, p: &Palette, m: &MapPlot, view: &MapView, font: &str) {
	let groups = &m.groups;
	let px = |x| view.screen(x, 0.0).0;
	let py = |y| view.screen(0.0, y).1;
	let (r, op) = dot(m);
	for q in &m.points {
		// a cluster: area grows with the count, the number inside
		let (rr, oo) = (point_radius(q, r), if q.count > 1 { 0.8 } else { op });
		// over shaded areas: a light halo and a dark edge, so a point shows
		// on any shade; with no groups, dark points
		let over = !m.classes.is_empty();
		if over {
			writeln!(
				o,
				r#"<circle cx="{:.1}" cy="{:.1}" r="{:.1}" fill="{}" pointer-events="none"/>"#,
				px(q.x),
				py(q.y),
				rr + 2.0,
				p.surface
			)
			.unwrap();
		}
		let fill = if over && groups.is_empty() {
			p.ink
		} else {
			colour(p, if groups.is_empty() { 0 } else { q.group })
		};
		let (edge, oo) = if over { (p.ink, 1.0) } else { (p.surface, oo) };
		writeln!(o, r#"<circle cx="{:.1}" cy="{:.1}" r="{rr:.1}" fill="{fill}" fill-opacity="{oo}" stroke="{edge}" stroke-width="1"><title>{}</title></circle>"#, px(q.x), py(q.y), esc(&q.label)).unwrap();
		if q.count > 1 {
			writeln!(o, r#"<text x="{:.1}" y="{:.1}" {font} font-size="11" font-weight="600" text-anchor="middle" fill="{}" pointer-events="none">{}</text>"#, px(q.x), py(q.y) + 4.0, p.surface, q.count).unwrap();
		}
	}
}

/// A map: the street background, areas shaded by class, rings, points and
/// facilities, then the legend and notes. With a look it is cut at the frame
/// and has a scale bar.
pub(super) fn draw_map(
	o: &mut String,
	c: &Chart,
	p: &Palette,
	m: &MapPlot,
	dark: bool,
	(width, height): (f64, f64),
	look: Option<Look>,
) {
	let font = r#"font-family="'Noto Sans', 'Noto Sans Myanmar', sans-serif""#;
	header(o, c, p, width, &m.groups);
	let site_h = if m.sites.is_empty() { 0.0 } else { 18.0 };
	let note_h = if m.note.is_empty() { 0.0 } else { 18.0 };
	let [left, top, right, bottom] = map_frame(c, m, width, height);
	let Some((bounds, cut)) = map_bounds(m) else {
		writeln!(
			o,
			r#"<text x="{left}" y="{}" {font} font-size="13" fill="{}">Nothing to draw</text>"#,
			top + 20.0,
			p.muted
		)
		.unwrap();
		return;
	};
	let frame = [left, top, right, bottom];
	let whole = || MapView::fit(bounds, frame, 1.0, (0.0, 0.0));
	let Some(view) = look.map(|look| MapView::of(look, frame)).or_else(whole) else {
		return;
	};
	let scale = view.scale;
	let px = |x| view.screen(x, 0.0).0;
	let py = |y| view.screen(0.0, y).1;
	let bg = !m.background.is_empty();
	// street tiles are light whatever the theme: shade as on light, so darker is always more
	let dark = dark && !bg;
	let no_data = if dark { "#2c2c2a" } else { "#ecebe6" };
	let cut = cut || look.is_some();
	if bg || cut {
		writeln!(o, r#"<clipPath id="mapclip"><rect x="{left}" y="{top:.1}" width="{:.1}" height="{:.1}"/></clipPath><g clip-path="url(#mapclip)">"#, right - left, bottom - top).unwrap();
	}
	if bg {
		for t in &m.background {
			// a hair of overlap hides seams between tiles
			let (x, y, w, h) = (
				px(t.x0),
				py(t.y1),
				(t.x1 - t.x0) * scale + 0.5,
				(t.y1 - t.y0) * scale + 0.5,
			);
			writeln!(o, r#"<image x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{h:.1}" preserveAspectRatio="none" href="data:image/png;base64,{}"/>"#, base64(&t.png)).unwrap();
		}
	}
	if bg && !cut {
		writeln!(o, "</g>").unwrap();
	}
	map_areas(o, p, m, &view, dark, bg);
	map_rings(o, p, m, &view);
	map_points(o, p, m, &view, font);
	let credit = if bg && !m.credit.is_empty() { text_w(&m.credit, 10.0) + 10.0 } else { 0.0 };
	let fill = if m.classes.is_empty() { p.ink } else { "#fff" };
	for site in &m.sites {
		let (x, y) = view.screen(site.x, site.y);
		writeln!(o, r##"<rect x="{:.1}" y="{:.1}" width="9" height="9" fill="{fill}" stroke="#20201f"><title>{}</title></rect>"##, x - 4.5, y - 4.5, esc(&site.label)).unwrap();
	}
	if look.is_some() && m.geo {
		scale_bar(o, if bg { &LIGHT } else { p }, &view, frame, font, credit);
	}
	if cut {
		writeln!(o, "</g>").unwrap();
	}
	// legend: the classes, then "No data" if any area has none
	let mut x = left;
	let ly = height - 12.0 - note_h - 6.0 - site_h;
	if !m.sites.is_empty() {
		writeln!(
			o,
			r#"<text x="{left}" y="{:.1}" {font} font-size="12" fill="{}">■ Facilities ({})</text>"#,
			ly + site_h,
			p.ink2,
			m.sites.len()
		)
		.unwrap();
	}
	for (k, label) in m.classes.iter().enumerate() {
		writeln!(o, r#"<rect x="{x:.1}" y="{:.1}" width="14" height="12" rx="2" fill="{}"/><text x="{:.1}" y="{ly:.1}" {font} font-size="12" fill="{}">{}</text>"#, ly - 10.0, area_color(m, dark, k), x + 19.0, p.ink2, esc(label)).unwrap();
		x += text_w(label, 12.0) + 34.0;
	}
	if !m.classes.is_empty() && m.areas.iter().any(|a| a.class.is_none()) {
		writeln!(o, r#"<rect x="{x:.1}" y="{:.1}" width="14" height="12" rx="2" fill="{}" stroke="{}" stroke-width="0.8"/><text x="{:.1}" y="{ly:.1}" {font} font-size="12" fill="{}">No data</text>"#, ly - 10.0, if bg { "none" } else { no_data }, if bg { p.ink2 } else { p.axis }, x + 19.0, p.ink2).unwrap();
	}
	if !m.note.is_empty() {
		writeln!(
			o,
			r#"<text x="{left}" y="{:.1}" {font} font-size="11" fill="{}">{}</text>"#,
			height - 10.0,
			p.muted,
			esc(&m.note)
		)
		.unwrap();
	}
	if credit > 0.0 {
		let w = credit;
		writeln!(o, r##"<rect x="{:.1}" y="{:.1}" width="{w:.1}" height="15" fill="#ffffff" fill-opacity="0.8"/><text x="{:.1}" y="{:.1}" text-anchor="end" {font} font-size="10" fill="#333333">{}</text>"##, right - w, bottom - 15.0, right - 5.0, bottom - 4.0, esc(&m.credit)).unwrap();
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn point(x: f64, y: f64) -> MapPoint {
		MapPoint { x, y, group: 0, label: format!("{x} {y}"), count: 1 }
	}

	fn chart(plot: MapPlot) -> Chart {
		Chart {
			title: "Cases".into(),
			x_title: String::new(),
			y_title: String::new(),
			kind: Kind::Map(plot),
		}
	}

	fn square(name: &str, side: f64) -> MapArea {
		let ring = vec![(0.0, 0.0), (side, 0.0), (side, side), (0.0, side)];
		MapArea { name: name.into(), rings: vec![ring], class: None, value: None }
	}

	const SIZE: (f64, f64) = (900.0, 480.0);

	#[test]
	fn a_look_at_the_whole_map_draws_things_in_the_same_place() {
		let c = chart(MapPlot {
			geo: true,
			points: vec![point(0.0, 0.0), point(5000.0, 3000.0)],
			..Default::default()
		});
		let look = whole(&c, SIZE).unwrap();
		let circles = |svg: String| {
			svg.lines()
				.filter(|l| l.starts_with("<circle"))
				.map(str::to_owned)
				.collect::<Vec<_>>()
		};
		let plain = circles(svg(&c, Theme::Light, SIZE.0, SIZE.1));
		assert_eq!(plain.len(), 2);
		let looked = svg_look(&c, Theme::Light, SIZE.0, SIZE.1, Some(look));
		assert_eq!(circles(looked), plain);
	}

	#[test]
	fn a_world_map_under_one_town_shows_the_town() {
		let world = square("World", 40_000_000.0);
		let town = vec![point(9_000_000.0, 9_000_000.0), point(9_002_000.0, 9_001_000.0)];
		let mut plot = MapPlot {
			geo: true,
			areas: vec![world],
			points: town,
			..Default::default()
		};
		let (bounds, cut) = map_bounds(&plot).unwrap();
		assert!(cut && span(bounds) == 2000.0);
		// cases at one house still show their surroundings
		plot.points.truncate(1);
		assert_eq!(span(map_bounds(&plot).unwrap().0), 300.0);
		// a map shaded by country stays whole
		plot.classes = vec!["1".into()];
		assert!(!map_bounds(&plot).unwrap().1);
	}

	#[test]
	fn the_map_goes_to_where_most_cases_are() {
		let mut cases: Vec<MapPoint> = (0..60)
			.map(|n| {
				point(
					9e6 + f64::from(n % 8) * 400.0,
					2e6 + f64::from(n / 8) * 400.0,
				)
			})
			.collect();
		// wrong coordinates, and a town far away
		cases.extend([point(0.0, 0.0), point(0.0, 0.0), point(2e6, 9e6)]);
		cases.extend((0..20).map(|n| point(9.5e6 + f64::from(n), 2.4e6)));
		let [x0, y0, x1, y1] = crowd(&cases).unwrap();
		assert_eq!((x0, y0, x1, y1), (9e6, 2e6, 9_002_800.0, 2_002_800.0));
		assert_eq!(span(crowd(&cases[..1]).unwrap()), 300.0);
		assert!(crowd(&[]).is_none());

		// the whole map has them all, whatever part is in view now
		let all = bounds_of(cases.iter().map(|q| (q.x, q.y))).unwrap();
		let plot = MapPlot { geo: true, singles: cases, ..Default::default() };
		assert_eq!(map_bounds(&plot).unwrap().0, all);
	}

	#[test]
	fn pointing_reads_cases_before_areas_and_skips_holes() {
		let mut area = square("North", 1000.0);
		area.value = Some("12".into());
		area.rings.push(vec![
			(400.0, 400.0),
			(600.0, 400.0),
			(600.0, 600.0),
			(400.0, 600.0),
		]);
		let c = chart(MapPlot {
			areas: vec![area],
			classes: vec!["12".into()],
			points: vec![point(200.0, 200.0)],
			..Default::default()
		});
		let look = Look { centre: (500.0, 500.0), per_pixel: 4.0 };
		let [left, top, right, bottom] = frame(&c, SIZE).unwrap();
		let at = |x: f64, y: f64| {
			let p = (
				(left + right) / 2.0 + (x - 500.0) / 4.0,
				(top + bottom) / 2.0 - (y - 500.0) / 4.0,
			);
			at_point(&c, SIZE, p, Some(look))
		};
		assert_eq!(at(200.0, 200.0).as_deref(), Some("200 200"));
		assert_eq!(at(900.0, 100.0).as_deref(), Some("North: 12"));
		assert_eq!(at(500.0, 500.0), None);
		assert_eq!(at(1200.0, 500.0), None);
	}

	#[test]
	fn a_wide_credit_lifts_the_scale_bar() {
		let frame = [0.0, 0.0, 300.0, 200.0];
		let view = MapView::of(Look { centre: (0.0, 0.0), per_pixel: 100.0 }, frame);
		let top = |credit: f64| {
			let mut o = String::new();
			scale_bar(&mut o, &LIGHT, &view, frame, "", credit);
			let y = o.split("y=\"").nth(1).unwrap().split('"').next().unwrap();
			y.parse::<f64>().unwrap()
		};
		assert_eq!(top(0.0), top(150.0));
		// the credit is 15 high, the bar's own box 24
		assert!(top(250.0) + 24.0 <= 185.0, "{}", top(250.0));
	}

	/// At 60 degrees Mercator is stretched twice: 100 map metres are 50 real ones.
	#[test]
	fn the_scale_bar_gives_the_length_on_the_ground() {
		let y = 6_378_137.0 * (60f64.to_radians().tan() + 2.0).ln();
		let bar = |per_pixel: f64, y: f64| {
			let view = MapView::of(
				Look { centre: (0.0, y), per_pixel },
				[0.0, 0.0, 900.0, 480.0],
			);
			let mut o = String::new();
			scale_bar(&mut o, &LIGHT, &view, [0.0, 0.0, 900.0, 480.0], "", 0.0);
			let width: f64 = o
				.split("width=\"")
				.nth(1)
				.unwrap()
				.split('"')
				.next()
				.unwrap()
				.parse()
				.unwrap();
			(
				width - 8.0,
				o.split("fill=\"")
					.last()
					.unwrap()
					.split('>')
					.nth(1)
					.unwrap()
					.to_string(),
			)
		};
		let (width, text) = bar(100.0, 0.0);
		assert_eq!((width, text.as_str()), (100.0, "10 km</text"));
		let (width, text) = bar(100.0, y);
		assert_eq!((width, text.as_str()), (100.0, "5 km</text"));
	}
}
