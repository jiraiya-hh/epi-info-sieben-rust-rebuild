//! Charts for Epi Info's GRAPH command and survival output, drawn as SVG.
//!
//! A [`Chart`] describes what to draw; [`svg`] draws it in the light or dark
//! theme. The same description will later be painted by the egui window.
//!
//! Design (colour-blind-checked palette, thin marks, 2px surface gaps
//! between touching bars, 4px rounded bar ends, hairline grid, a legend for
//! two or more series, a hover tooltip on every mark):
//! * [`Kind::EpiCurve`] – contiguous intervals (days, hours, …), stacked by
//!   a second variable, as Epi Info's "Epi Curve".
//! * [`Kind::Columns`] – one column per category, side by side or stacked
//!   ("Column"/"Bar").
//! * [`Kind::Steps`] – step functions such as Kaplan–Meier curves, with
//!   censoring ticks.
//! * [`Kind::Bars`] (horizontal), [`Kind::Lines`] (line or stacked area),
//!   [`Kind::Pie`] (a ring with shares) and [`Kind::Scatter`].

use std::fmt::Write;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
	Light,
	Dark,
}

/// A named series of values, one per category or interval.
#[derive(Debug, Clone, PartialEq)]
pub struct Series {
	pub name: String,
	pub values: Vec<f64>,
}

/// A step curve: (x, y) where y holds from x to the next point; `marks` are
/// extra points drawn as small ticks (censored records).
#[derive(Debug, Clone, PartialEq)]
pub struct StepSeries {
	pub name: String,
	pub points: Vec<(f64, f64)>,
	pub marks: Vec<(f64, f64)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
	/// Contiguous intervals; series stack.
	EpiCurve {
		bins: Vec<String>,
		series: Vec<Series>,
	},
	/// Separate categories; series side by side or stacked.
	Columns {
		categories: Vec<String>,
		series: Vec<Series>,
		stacked: bool,
	},
	/// Step functions on a numeric x axis (y from 0).
	Steps {
		series: Vec<StepSeries>,
		y_max: Option<f64>,
	},
	/// Horizontal bars, one per category (series side by side).
	Bars {
		categories: Vec<String>,
		series: Vec<Series>,
	},
	/// Lines through the categories in order; `area` fills under them
	/// (stacked when there are several series).
	Lines {
		categories: Vec<String>,
		series: Vec<Series>,
		area: bool,
	},
	/// Parts of a whole, as a ring (donut) with each share labelled.
	Pie {
		slices: Vec<(String, f64)>,
	},
	BoxPlot {
		groups: Vec<BoxGroup>,
	},
	/// Points on two numeric axes.
	Scatter {
		line: Option<(f64, f64)>,
		points: Vec<(f64, f64)>,
	},
	Growth {
		points: Vec<(f64, f64)>,
		curves: Vec<[f64; 4]>,
	},
	/// A map: shaded areas and/or points, already projected (x east,
	/// y north; any units, drawn to fit with the same scale both ways).
	Map(MapPlot),
}

/// Tukey whiskers, hinges and median in ascending order.
#[derive(Debug, Clone, PartialEq)]
pub struct BoxGroup {
	pub name: String,
	pub five: [f64; 5],
	pub outliers: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct MapPlot {
	pub sites: Vec<MapPoint>,
	pub areas: Vec<MapArea>,
	/// Distance-zone outlines, in the same projected coordinates as the map.
	pub rings: Vec<Vec<(f64, f64)>>,
	pub points: Vec<MapPoint>,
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

fn base64(b: &[u8]) -> String {
	const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
	let mut o = String::with_capacity(b.len().div_ceil(3) * 4);
	for c in b.chunks(3) {
		let n = (c[0] as u32) << 16
			| (*c.get(1).unwrap_or(&0) as u32) << 8
			| *c.get(2).unwrap_or(&0) as u32;
		for k in 0..4 {
			if k <= c.len() {
				o.push(T[(n >> (18 - 6 * k) & 63) as usize] as char);
			} else {
				o.push('=');
			}
		}
	}
	o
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

/// Sequential blues for shaded maps, light to dark (5 steps; fewer
/// classes use the darker end).
const SEQ_LIGHT: [&str; 5] = ["#d6e6f9", "#9ec5f0", "#5f9fe3", "#2a78d6", "#17509a"];
const SEQ_DARK: [&str; 5] = ["#1d3654", "#24538a", "#2f6fbf", "#5b9be6", "#a9cdf5"];

fn seq(dark: bool, k: usize, n: usize) -> &'static str {
	let ramp = if dark { &SEQ_DARK } else { &SEQ_LIGHT };
	let start = 5usize.saturating_sub(n.max(1));
	ramp[(start + k).min(4)]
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

#[derive(Debug, Clone, PartialEq)]
pub struct Chart {
	pub title: String,
	pub x_title: String,
	pub y_title: String,
	pub kind: Kind,
}

/// Colours by role. The categorical order is fixed (never cycled): a series
/// keeps its slot whatever else is shown.
struct Palette {
	surface: &'static str,
	ink: &'static str,
	ink2: &'static str,
	muted: &'static str,
	grid: &'static str,
	axis: &'static str,
	series: [&'static str; 8],
}

const LIGHT: Palette = Palette {
	surface: "#fcfcfb",
	ink: "#0b0b0b",
	ink2: "#52514e",
	muted: "#66645e",
	grid: "#e1e0d9",
	axis: "#c3c2b7",
	series: [
		"#2a78d6", "#eb6834", "#1baf7a", "#eda100", "#e87ba4", "#008300", "#6250d6",
		"#e34948",
	],
};

const DARK: Palette = Palette {
	surface: "#1a1a19",
	ink: "#f0efec",
	ink2: "#c3c2b7",
	muted: "#898781",
	grid: "#2c2c2a",
	axis: "#383835",
	series: [
		"#3987e5", "#d95926", "#199e70", "#c98500", "#d55181", "#0ca30c", "#9085e9",
		"#e66767",
	],
};

/// Series beyond the palette are folded by the caller (into "Other"); here
/// a ninth series reuses the last slot rather than inventing a hue.
fn colour(p: &Palette, i: usize) -> &'static str {
	p.series[i.min(p.series.len() - 1)]
}

fn esc(s: &str) -> String {
	s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Rough text width in px for layout (no font metrics in SVG).
fn text_w(s: &str, size: f64) -> f64 {
	s.chars().count() as f64 * size * 0.56
}

/// A "nice" axis: (step, top) with top ≥ max, about `target` ticks.
pub fn nice_axis(max: f64, target: usize) -> (f64, f64) {
	if max <= 0.0 || !max.is_finite() {
		return (1.0, 1.0);
	}
	let raw = max / target as f64;
	let mag = 10f64.powf(raw.log10().floor());
	let step = [1.0, 2.0, 2.5, 5.0, 10.0]
		.iter()
		.map(|m| m * mag)
		.find(|s| *s >= raw)
		.unwrap_or(10.0 * mag);
	(step, (max / step).ceil() * step)
}

/// A "nice" range covering lo..hi: (start, step, end).
pub fn nice_range(lo: f64, hi: f64, target: usize) -> (f64, f64, f64) {
	if !(lo.is_finite() && hi.is_finite()) {
		return (0.0, 1.0, 1.0);
	}
	if hi - lo < 1e-12 {
		return nice_range(lo - 1.0, hi + 1.0, target);
	}
	let raw = (hi - lo) / target as f64;
	let mag = 10f64.powf(raw.log10().floor());
	let step = [1.0, 2.0, 2.5, 5.0, 10.0]
		.iter()
		.map(|m| m * mag)
		.find(|s| *s >= raw)
		.unwrap_or(10.0 * mag);
	((lo / step).floor() * step, step, (hi / step).ceil() * step)
}

fn fmt_tick(v: f64) -> String {
	if (v - v.round()).abs() < 1e-9 {
		format!("{}", v.round() as i64)
	} else {
		let s = format!("{v:.2}");
		s.trim_end_matches('0').trim_end_matches('.').to_string()
	}
}

/// Corner radius of a bar's data end.
const BAR_RADIUS: f64 = 4.0;

/// A rectangle with the top corners rounded (data end), square at the base.
fn top_rounded(o: &mut String, x: f64, y: f64, w: f64, h: f64, fill: &str, tip: &str) {
	let r = BAR_RADIUS.min(w / 2.0).min(h);
	if h <= 0.0 || w <= 0.0 {
		return;
	}
	writeln!(
		o,
		r#"<path d="M{x:.2},{b:.2}V{y1:.2}Q{x:.2},{y:.2} {x1:.2},{y:.2}H{x2:.2}Q{xr:.2},{y:.2} {xr:.2},{y1:.2}V{b:.2}Z" fill="{fill}"><title>{tip}</title></path>"#,
		b = y + h,
		y1 = y + r,
		x1 = x + r,
		x2 = x + w - r,
		xr = x + w,
		tip = esc(tip)
	)
	.unwrap();
}

/// A horizontal bar rounded at its right (data) end.
fn right_rounded(o: &mut String, x: f64, y: f64, w: f64, h: f64, fill: &str, tip: &str) {
	let r = BAR_RADIUS.min(h / 2.0).min(w);
	if h <= 0.0 || w <= 0.0 {
		return;
	}
	writeln!(
		o,
		r#"<path d="M{x:.2},{y:.2}H{x1:.2}Q{xr:.2},{y:.2} {xr:.2},{y1:.2}V{y2:.2}Q{xr:.2},{yb:.2} {x1:.2},{yb:.2}H{x:.2}Z" fill="{fill}"><title>{tip}</title></path>"#,
		x1 = x + w - r,
		xr = x + w,
		y1 = y + r,
		y2 = y + h - r,
		yb = y + h,
		tip = esc(tip)
	)
	.unwrap();
}

fn title_height(c: &Chart) -> f64 {
	if c.title.is_empty() {
		20.0
	} else {
		44.0
	}
}

fn has_series_legend(c: &Chart, names: &[String]) -> bool {
	names.len() >= 2 || (!names.is_empty() && matches!(c.kind, Kind::Map(_)))
}

/// Title and (for two or more series) legend; returns the y where the plot
/// may start.
fn header(o: &mut String, c: &Chart, p: &Palette, width: f64, names: &[String]) -> f64 {
	let font = r#"font-family="'Noto Sans', 'Noto Sans Myanmar', sans-serif""#;
	let mut top = title_height(c);
	if !c.title.is_empty() {
		writeln!(o, r#"<text x="16" y="30" font-family="'Noto Sans', sans-serif" font-weight="600" font-size="18" fill="{}">{}</text>"#, p.ink, esc(&c.title)).unwrap();
	}
	if has_series_legend(c, names) {
		let mut x = 16.0;
		let y = top + 6.0;
		for (i, n) in names.iter().enumerate() {
			let w = text_w(n, 12.0) + 30.0;
			if x + w > width - 16.0 {
				break;
			}
			writeln!(o, r#"<rect x="{x}" y="{}" width="12" height="12" rx="3" fill="{}"/><text x="{}" y="{}" {font} font-size="12" fill="{}">{}</text>"#, y - 10.0, colour(p, i), x + 18.0, y, p.ink2, esc(n)).unwrap();
			x += w;
		}
		top += 22.0;
	}
	top
}

fn plain_rect(o: &mut String, x: f64, y: f64, w: f64, h: f64, fill: &str, tip: &str) {
	if h <= 0.0 || w <= 0.0 {
		return;
	}
	writeln!(o, r#"<rect x="{x:.2}" y="{y:.2}" width="{w:.2}" height="{h:.2}" fill="{fill}"><title>{}</title></rect>"#, esc(tip)).unwrap();
}

struct Frame {
	left: f64,
	top: f64,
	right: f64,
	bottom: f64,
}

impl Frame {
	fn w(&self) -> f64 {
		self.right - self.left
	}
	fn h(&self) -> f64 {
		self.bottom - self.top
	}
}

/// The y axis: from `lo` to `top` in steps of `step`, ticks as % if `percent`.
struct YScale {
	lo: f64,
	top: f64,
	step: f64,
	percent: bool,
}

/// Title, legend, y grid with ticks, axis titles. Returns the plot frame.
fn chrome(
	o: &mut String,
	c: &Chart,
	p: &Palette,
	width: f64,
	height: f64,
	y: YScale,
	names: &[String],
) -> Frame {
	let YScale { lo: y_lo, top: y_top, step: y_step, percent } = y;
	let font = r#"font-family="'Noto Sans', 'Noto Sans Myanmar', sans-serif""#;
	let top = header(o, c, p, width, names);
	let ticks: Vec<f64> = (0..)
		.map(|k| y_lo + k as f64 * y_step)
		.take_while(|v| *v <= y_top + 1e-9)
		.collect();
	let tick_label =
		|v: f64| if percent { format!("{}%", fmt_tick(v * 100.0)) } else { fmt_tick(v) };
	let label_w = ticks.iter().map(|v| text_w(&tick_label(*v), 11.0)).fold(0.0, f64::max);
	let left = 16.0 + if c.y_title.is_empty() { 0.0 } else { 20.0 } + label_w + 8.0;
	let f = Frame {
		left,
		top: top + 10.0,
		right: width - 20.0,
		bottom: height - if c.x_title.is_empty() { 44.0 } else { 62.0 },
	};
	for v in &ticks {
		let y = f.bottom - (v - y_lo) / (y_top - y_lo) * f.h();
		let line = if v.abs() < 1e-12 || *v == y_lo { p.axis } else { p.grid };
		writeln!(
			o,
			r#"<line x1="{:.2}" x2="{:.2}" y1="{y:.2}" y2="{y:.2}" stroke="{line}" stroke-width="1"/>"#,
			f.left, f.right
		)
		.unwrap();
		writeln!(
			o,
			r#"<text x="{:.2}" y="{:.2}" text-anchor="end" {font} font-size="11" fill="{}">{}</text>"#,
			f.left - 6.0,
			y + 4.0,
			p.muted,
			tick_label(*v)
		)
		.unwrap();
	}
	if !c.y_title.is_empty() {
		let (x, y) = (24.0, f.top + f.h() / 2.0);
		writeln!(o, r#"<text x="{x}" y="{y:.2}" transform="rotate(-90 {x} {y:.2})" text-anchor="middle" {font} font-size="12" fill="{}">{}</text>"#, p.ink2, esc(&c.y_title)).unwrap();
	}
	if !c.x_title.is_empty() {
		writeln!(
			o,
			r#"<text x="{:.2}" y="{:.2}" text-anchor="middle" {font} font-size="12" fill="{}">{}</text>"#,
			f.left + f.w() / 2.0,
			height - 16.0,
			p.ink2,
			esc(&c.x_title)
		)
		.unwrap();
	}
	f
}

/// Every how many labels one fits.
fn label_step(labels: &[String], slot: f64) -> usize {
	let widest = labels.iter().map(|l| text_w(l, 13.0)).fold(0.0, f64::max) + 8.0;
	((widest / slot).ceil() as usize).max(1)
}

/// The (year, month) of each label, when all are months such as 2022-12.
fn year_months(labels: &[String]) -> Option<Vec<(i32, u32)>> {
	let read = |label: &String| {
		let (year, month) = label.split_once('-')?;
		let month =
			month.parse().ok().filter(|m| month.len() == 2 && (1..=12).contains(m))?;
		Some((year.parse().ok()?, month))
	};
	labels.iter().map(read).collect()
}

/// Many months: the month under its bar (Jan, or J where bars are thin) and
/// the year once below, so that each bar can be read without counting. Where
/// even a letter has no room, only January, April, July and October have one.
fn month_axis(o: &mut String, f: &Frame, p: &Palette, months: &[(i32, u32)], slot: f64) {
	let font = r#"font-family="'Noto Sans', 'Noto Sans Myanmar', sans-serif""#;
	let name = |month: u32| {
		let at = (month as usize - 1) * 3;
		let letters = if slot >= text_w("May", 11.0) + 4.0 { 3 } else { 1 };
		&"JanFebMarAprMayJunJulAugSepOctNovDec"[at..at + letters]
	};
	let room = 9.0;
	for (i, (_, month)) in months.iter().enumerate() {
		if slot < room && (slot * 3.0 < room || month % 3 != 1) {
			continue;
		}
		let (x, y) = (f.left + slot * (i as f64 + 0.5), f.bottom + 14.0);
		writeln!(
			o,
			r#"<text x="{x:.2}" y="{y:.2}" text-anchor="middle" {font} font-size="11" fill="{}">{}</text>"#,
			p.ink2,
			name(*month)
		)
		.unwrap();
	}
	let (mut start, mut free_from) = (0, 0.0);
	for year in months.chunk_by(|a, b| a.0 == b.0) {
		let end = start + year.len();
		if start > 0 {
			let x = f.left + slot * start as f64;
			writeln!(
				o,
				r#"<line x1="{x:.2}" x2="{x:.2}" y1="{:.2}" y2="{:.2}" stroke="{}" stroke-width="1"/>"#,
				f.bottom,
				f.bottom + 32.0,
				p.axis
			)
			.unwrap();
		}
		let label = year[0].0.to_string();
		let half = text_w(&label, 13.0) / 2.0;
		let x = f.left + slot * (start + end) as f64 / 2.0;
		// a year with only a month or two may have no room for its name
		if x - half >= free_from && 2.0 * half <= slot * year.len() as f64 {
			writeln!(o, r#"<text x="{x:.2}" y="{:.2}" text-anchor="middle" {font} font-size="13" fill="{}">{label}</text>"#, f.bottom + 30.0, p.ink2).unwrap();
			free_from = x + half + 4.0;
		}
		start = end;
	}
}

/// Category labels under the plot; thinned to every k-th so they never
/// overlap.
fn x_labels(o: &mut String, f: &Frame, p: &Palette, labels: &[String], slot: f64) {
	let font = r#"font-family="'Noto Sans', 'Noto Sans Myanmar', sans-serif""#;
	let every = label_step(labels, slot);
	for (i, l) in labels.iter().enumerate() {
		if i % every == 0 {
			let x = f.left + slot * (i as f64 + 0.5);
			writeln!(
				o,
				r#"<text x="{x:.2}" y="{:.2}" text-anchor="middle" {font} font-size="13" fill="{}">{}</text>"#,
				f.bottom + 17.0,
				p.ink2,
				esc(l)
			)
			.unwrap();
		}
	}
}

/// Draw the chart as a standalone SVG document.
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

	pub fn screen(&self, x: f64, y: f64) -> (f64, f64) {
		(self.origin.0 + x * self.scale, self.origin.1 - y * self.scale)
	}

	pub fn projected(&self, x: f64, y: f64) -> (f64, f64) {
		((x - self.origin.0) / self.scale, (self.origin.1 - y) / self.scale)
	}
}

/// Bounds of everything on the map, or None when nothing has coordinates.
fn map_bounds(m: &MapPlot) -> Option<[f64; 4]> {
	let (mut x0, mut y0, mut x1, mut y1) =
		(f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
	for (x, y) in
		m.areas.iter()
			.flat_map(|a| a.rings.iter().flatten().copied())
			.chain(m.rings.iter().flat_map(|r| r.iter().copied()))
			.chain(m.points.iter().chain(&m.sites).map(|q| (q.x, q.y)))
	{
		if x.is_finite() && y.is_finite() {
			(x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
		}
	}
	x0.is_finite().then_some([x0, y0, x1, y1])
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
		let tip = match &a.value {
			Some(v) => format!("{}: {v}", a.name),
			None if m.classes.is_empty() => a.name.clone(),
			None => format!("{}: no data", a.name),
		};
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

/// Facility under a point in the chart's SVG coordinates.
pub fn facility_at(c: &Chart, size: (f64, f64), point: (f64, f64)) -> Option<&str> {
	let Kind::Map(m) = &c.kind else { return None };
	if m.sites.is_empty() {
		return None;
	}
	let view = MapView::fit(map_bounds(m)?, map_frame(c, m, size.0, size.1), 1.0, (0.0, 0.0))?;
	m.sites.iter().rev().find_map(|site| {
		let (x, y) = view.screen(site.x, site.y);
		((x - point.0).abs() <= 5.0 && (y - point.1).abs() <= 5.0)
			.then_some(site.label.as_str())
	})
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
	let (r, op) = if m.points.len() > 500 { (2.5, 0.6) } else { (4.0, 0.9) };
	for q in &m.points {
		// a cluster: area grows with the count, the number inside
		let (rr, oo) = if q.count > 1 {
			((r + 3.0 * (q.count as f64).sqrt()).min(28.0), 0.8)
		} else {
			(r, op)
		};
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

fn draw_map(
	o: &mut String,
	c: &Chart,
	p: &Palette,
	m: &MapPlot,
	dark: bool,
	width: f64,
	height: f64,
) {
	let font = r#"font-family="'Noto Sans', 'Noto Sans Myanmar', sans-serif""#;
	header(o, c, p, width, &m.groups);
	let site_h = if m.sites.is_empty() { 0.0 } else { 18.0 };
	let note_h = if m.note.is_empty() { 0.0 } else { 18.0 };
	let [left, top, right, bottom] = map_frame(c, m, width, height);
	let Some(bounds) = map_bounds(m) else {
		writeln!(
			o,
			r#"<text x="{left}" y="{}" {font} font-size="13" fill="{}">Nothing to draw</text>"#,
			top + 20.0,
			p.muted
		)
		.unwrap();
		return;
	};
	let Some(view) = MapView::fit(bounds, [left, top, right, bottom], 1.0, (0.0, 0.0)) else {
		return;
	};
	let scale = view.scale;
	let px = |x| view.screen(x, 0.0).0;
	let py = |y| view.screen(0.0, y).1;
	let bg = !m.background.is_empty();
	// street tiles are light whatever the theme: shade as on light, so darker is always more
	let dark = dark && !bg;
	let no_data = if dark { "#2c2c2a" } else { "#ecebe6" };
	if bg {
		writeln!(o, r#"<clipPath id="mapclip"><rect x="{left}" y="{top:.1}" width="{:.1}" height="{:.1}"/></clipPath><g clip-path="url(#mapclip)">"#, right - left, bottom - top).unwrap();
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
		writeln!(o, "</g>").unwrap();
	}
	map_areas(o, p, m, &view, dark, bg);
	map_rings(o, p, m, &view);
	map_points(o, p, m, &view, font);
	let fill = if m.classes.is_empty() { p.ink } else { "#fff" };
	for site in &m.sites {
		let (x, y) = view.screen(site.x, site.y);
		writeln!(o, r##"<rect x="{:.1}" y="{:.1}" width="9" height="9" fill="{fill}" stroke="#20201f"><title>{}</title></rect>"##, x - 4.5, y - 4.5, esc(&site.label)).unwrap();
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
	if bg && !m.credit.is_empty() {
		let w = text_w(&m.credit, 10.0) + 10.0;
		writeln!(o, r##"<rect x="{:.1}" y="{:.1}" width="{w:.1}" height="15" fill="#ffffff" fill-opacity="0.8"/><text x="{:.1}" y="{:.1}" text-anchor="end" {font} font-size="10" fill="#333333">{}</text>"##, right - w, bottom - 15.0, right - 5.0, bottom - 4.0, esc(&m.credit)).unwrap();
	}
}

pub fn svg(c: &Chart, theme: Theme, width: f64, height: f64) -> String {
	let p = if theme == Theme::Dark { &DARK } else { &LIGHT };
	let mut o = String::new();
	writeln!(o, r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}" role="img" aria-label="{}">"#, esc(&c.title)).unwrap();
	writeln!(o, r#"<rect width="{width}" height="{height}" fill="{}"/>"#, p.surface).unwrap();
	match &c.kind {
		Kind::EpiCurve { bins, series } => {
			draw_epi_curve(&mut o, c, p, (width, height), bins, series)
		}
		Kind::Columns { categories, series, stacked } => {
			draw_columns(&mut o, c, p, (width, height), categories, series, *stacked)
		}
		Kind::Steps { series, y_max } => {
			draw_steps(&mut o, c, p, (width, height), series, *y_max)
		}
		Kind::Bars { categories, series } => {
			draw_bars(&mut o, c, p, (width, height), categories, series)
		}
		Kind::Lines { categories, series, area } => {
			draw_lines(&mut o, c, p, (width, height), categories, series, *area)
		}
		Kind::Pie { slices } => draw_pie(&mut o, c, p, (width, height), slices),
		Kind::BoxPlot { groups } => draw_box_plot(&mut o, c, p, (width, height), groups),
		Kind::Map(m) => draw_map(&mut o, c, p, m, theme == Theme::Dark, width, height),
		Kind::Scatter { points, .. } | Kind::Growth { points, .. } => {
			draw_scatter(&mut o, c, p, (width, height), points)
		}
	}
	o.push_str("</svg>\n");
	o
}

/// The frame of an epidemic curve and the top of its y axis.
fn curve_frame(
	o: &mut String,
	c: &Chart,
	p: &Palette,
	(width, height): (f64, f64),
	bins: &[String],
	series: &[Series],
) -> (Frame, f64) {
	let totals = (0..bins.len()).map(|i| series.iter().map(|s| s.values[i]).sum());
	let (step, top) = nice_axis(totals.fold(0.0, f64::max), 6);
	let names: Vec<String> = series.iter().map(|s| s.name.clone()).collect();
	let y = YScale { lo: 0.0, top, step, percent: false };
	(chrome(o, c, p, width, height, y, &names), top)
}

/// What the bar at a point of an epidemic curve stands for: "2022-12: 425".
/// Anywhere above or below the bar counts, so a short bar is easy to find.
pub fn bar_at(c: &Chart, size: (f64, f64), point: (f64, f64)) -> Option<String> {
	let Kind::EpiCurve { bins, series } = &c.kind else { return None };
	let (f, _) = curve_frame(&mut String::new(), c, &LIGHT, size, bins, series);
	if point.0 < f.left || point.1 < f.top || point.1 > f.bottom + 34.0 {
		return None;
	}
	let i = ((point.0 - f.left) / f.w() * bins.len() as f64) as usize;
	let bin = bins.get(i)?;
	let total: f64 = series.iter().map(|s| s.values[i]).sum();
	let mut text = format!("{bin}: {}", fmt_tick(total));
	for s in series.iter().filter(|s| series.len() > 1 && s.values[i] > 0.0) {
		write!(text, "\n{}: {}", s.name, fmt_tick(s.values[i])).unwrap();
	}
	Some(text)
}

fn draw_epi_curve(
	o: &mut String,
	c: &Chart,
	p: &Palette,
	size: (f64, f64),
	bins: &[String],
	series: &[Series],
) {
	let (f, top) = curve_frame(o, c, p, size, bins, series);
	let slot = f.w() / bins.len().max(1) as f64;
	let gap = if slot > 6.0 { 2.0 } else { 0.0 };
	for (i, bin) in bins.iter().enumerate() {
		let x = f.left + slot * i as f64 + gap / 2.0;
		let mut y = f.bottom;
		let last = series.iter().rposition(|s| s.values[i] > 0.0);
		for (k, s) in series.iter().enumerate() {
			let v = s.values[i];
			if v <= 0.0 {
				continue;
			}
			let h = v / top * f.h();
			let seg_gap = if Some(k) == last { 0.0 } else { gap }; // 2px surface gap between stacked parts
			let tip = if series.len() > 1 {
				format!("{bin} · {}: {}", s.name, fmt_tick(v))
			} else {
				format!("{bin}: {}", fmt_tick(v))
			};
			if Some(k) == last {
				top_rounded(o, x, y - h, slot - gap, h, colour(p, k), &tip);
			} else {
				plain_rect(
					o,
					x,
					y - h + seg_gap,
					slot - gap,
					h - seg_gap,
					colour(p, k),
					&tip,
				);
			}
			y -= h;
		}
	}
	match year_months(bins) {
		Some(months) if label_step(bins, slot) > 1 => month_axis(o, &f, p, &months, slot),
		_ => x_labels(o, &f, p, bins, slot),
	}
}

fn draw_columns(
	o: &mut String,
	c: &Chart,
	p: &Palette,
	size: (f64, f64),
	categories: &[String],
	series: &[Series],
	stacked: bool,
) {
	let (width, height) = size;
	let n = categories.len().max(1);
	let max = if stacked {
		(0..categories.len())
			.map(|i| series.iter().map(|s| s.values[i]).sum::<f64>())
			.fold(0.0, f64::max)
	} else {
		series.iter().flat_map(|s| s.values.iter().copied()).fold(0.0, f64::max)
	};
	let (step, top) = nice_axis(max, 6);
	let names: Vec<String> = series.iter().map(|s| s.name.clone()).collect();
	let f = chrome(
		o,
		c,
		p,
		width,
		height,
		YScale { lo: 0.0, top, step, percent: false },
		&names,
	);
	let slot = f.w() / n as f64;
	let bars = if stacked { 1 } else { series.len().max(1) };
	// ≤ 64px per bar; the rest of the slot is air
	let bw = ((slot * 0.7 - 2.0 * (bars as f64 - 1.0)) / bars as f64).clamp(1.0, 64.0);
	let group_w = bw * bars as f64 + 2.0 * (bars as f64 - 1.0);
	for (i, cat) in categories.iter().enumerate() {
		let x0 = f.left + slot * i as f64 + (slot - group_w) / 2.0;
		let mut y = f.bottom;
		let last = series.iter().rposition(|s| s.values[i] > 0.0);
		for (k, s) in series.iter().enumerate() {
			let v = s.values[i];
			let h = v / top * f.h();
			let tip = if series.len() > 1 {
				format!("{cat} · {}: {}", s.name, fmt_tick(v))
			} else {
				format!("{cat}: {}", fmt_tick(v))
			};
			if stacked {
				if v <= 0.0 {
					continue;
				}
				if Some(k) == last {
					top_rounded(o, x0, y - h, bw, h, colour(p, k), &tip);
				} else {
					plain_rect(
						o,
						x0,
						y - h + 2.0,
						bw,
						h - 2.0,
						colour(p, k),
						&tip,
					);
				}
				y -= h;
			} else {
				let x = x0 + k as f64 * (bw + 2.0);
				top_rounded(o, x, f.bottom - h, bw, h, colour(p, k), &tip);
				// the count over the bar, when there is room to read it
				let label = fmt_tick(v);
				if v > 0.0 && bw >= text_w(&label, 12.0) + 2.0 {
					writeln!(
						o,
						r#"<text x="{:.2}" y="{:.2}" text-anchor="middle" font-family="'Noto Sans', sans-serif" font-size="12" fill="{}">{}</text>"#,
						x + bw / 2.0,
						f.bottom - h - 4.0,
						p.ink2,
						esc(&label)
					)
					.unwrap();
				}
			}
		}
	}
	x_labels(o, &f, p, categories, slot);
}

fn draw_steps(
	o: &mut String,
	c: &Chart,
	p: &Palette,
	size: (f64, f64),
	series: &[StepSeries],
	y_max: Option<f64>,
) {
	let (width, height) = size;
	let ymax = y_max.unwrap_or_else(|| {
		series.iter().flat_map(|s| s.points.iter().map(|q| q.1)).fold(0.0, f64::max)
	});
	let (ystep, ytop) =
		if (ymax - 1.0).abs() < 1e-12 { (0.25, 1.0) } else { nice_axis(ymax, 5) };
	let names: Vec<String> = series.iter().map(|s| s.name.clone()).collect();
	let percent = (ytop - 1.0).abs() < 1e-12;
	let f = chrome(
		o,
		c,
		p,
		width,
		height,
		YScale { lo: 0.0, top: ytop, step: ystep, percent },
		&names,
	);
	let xmax = series
		.iter()
		.flat_map(|s| s.points.iter().chain(&s.marks).map(|q| q.0))
		.fold(0.0, f64::max);
	let (xstep, xtop) = nice_axis(xmax, 8);
	let sx = |x: f64| f.left + x / xtop * f.w();
	let sy = |y: f64| f.bottom - y / ytop * f.h();
	let font = r#"font-family="'Noto Sans', 'Noto Sans Myanmar', sans-serif""#;
	for k in (0..).map(|k| k as f64 * xstep).take_while(|v| *v <= xtop + 1e-9) {
		writeln!(
			o,
			r#"<text x="{:.2}" y="{:.2}" text-anchor="middle" {font} font-size="11" fill="{}">{}</text>"#,
			sx(k),
			f.bottom + 16.0,
			p.muted,
			fmt_tick(k)
		)
		.unwrap();
	}
	for (i, s) in series.iter().enumerate() {
		let Some(&(x0, y0)) = s.points.first() else { continue };
		let mut d = format!("M{:.2},{:.2}", sx(x0), sy(y0));
		for w in s.points.windows(2) {
			write!(d, "H{:.2}V{:.2}", sx(w[1].0), sy(w[1].1)).unwrap();
		}
		let end = s.points.iter().chain(&s.marks).map(|q| q.0).fold(x0, f64::max);
		write!(d, "H{:.2}", sx(end)).unwrap();
		writeln!(o, r#"<path d="{d}" fill="none" stroke="{}" stroke-width="2" stroke-linejoin="round" stroke-linecap="round"><title>{}</title></path>"#, colour(p, i), esc(&s.name)).unwrap();
		for &(x, y) in &s.marks {
			writeln!(o, r#"<line x1="{0:.2}" x2="{0:.2}" y1="{1:.2}" y2="{2:.2}" stroke="{3}" stroke-width="2" stroke-linecap="round"><title>{4}: censored at {5}</title></line>"#, sx(x), sy(y) - 5.0, sy(y) + 5.0, colour(p, i), esc(&s.name), fmt_tick(x)).unwrap();
		}
	}
}

fn draw_bars(
	o: &mut String,
	c: &Chart,
	p: &Palette,
	size: (f64, f64),
	categories: &[String],
	series: &[Series],
) {
	let (width, height) = size;
	let names: Vec<String> = series.iter().map(|s| s.name.clone()).collect();
	let font = r#"font-family="'Noto Sans', 'Noto Sans Myanmar', sans-serif""#;
	let max = series.iter().flat_map(|s| s.values.iter().copied()).fold(0.0, f64::max);
	let (step, top) = nice_axis(max, 6);
	// title and legend; then category labels on the left, values along the bottom
	let head = header(o, c, p, width, &names);
	let label_w =
		categories.iter().map(|l| text_w(l, 12.0)).fold(0.0, f64::max).min(width * 0.35);
	let f = Frame {
		left: 16.0 + label_w + 10.0,
		top: head + 6.0,
		right: width - 24.0,
		bottom: height - if c.x_title.is_empty() { 34.0 } else { 52.0 },
	};
	for k in (0..).map(|k| k as f64 * step).take_while(|v| *v <= top + 1e-9) {
		let x = f.left + k / top * f.w();
		let line = if k == 0.0 { p.axis } else { p.grid };
		writeln!(
			o,
			r#"<line x1="{x:.2}" x2="{x:.2}" y1="{:.2}" y2="{:.2}" stroke="{line}" stroke-width="1"/>"#,
			f.top, f.bottom
		)
		.unwrap();
		writeln!(
			o,
			r#"<text x="{x:.2}" y="{:.2}" text-anchor="middle" {font} font-size="11" fill="{}">{}</text>"#,
			f.bottom + 16.0,
			p.muted,
			fmt_tick(k)
		)
		.unwrap();
	}
	if !c.x_title.is_empty() {
		writeln!(
			o,
			r#"<text x="{:.2}" y="{:.2}" text-anchor="middle" {font} font-size="12" fill="{}">{}</text>"#,
			f.left + f.w() / 2.0,
			height - 14.0,
			p.ink2,
			esc(&c.x_title)
		)
		.unwrap();
	}
	let slot = f.h() / categories.len().max(1) as f64;
	let bars = series.len().max(1) as f64;
	let bh = ((slot * 0.7 - 2.0 * (bars - 1.0)) / bars).clamp(1.0, 40.0);
	let group = bh * bars + 2.0 * (bars - 1.0);
	for (i, cat) in categories.iter().enumerate() {
		let y0 = f.top + slot * i as f64 + (slot - group) / 2.0;
		writeln!(
			o,
			r#"<text x="{:.2}" y="{:.2}" text-anchor="end" {font} font-size="12" fill="{}">{}</text>"#,
			f.left - 8.0,
			y0 + group / 2.0 + 4.0,
			p.ink2,
			esc(cat)
		)
		.unwrap();
		for (k, s) in series.iter().enumerate() {
			let w = s.values[i] / top * f.w();
			let tip = if series.len() > 1 {
				format!("{cat} · {}: {}", s.name, fmt_tick(s.values[i]))
			} else {
				format!("{cat}: {}", fmt_tick(s.values[i]))
			};
			right_rounded(
				o,
				f.left,
				y0 + k as f64 * (bh + 2.0),
				w,
				bh,
				colour(p, k),
				&tip,
			);
		}
	}
}

fn draw_lines(
	o: &mut String,
	c: &Chart,
	p: &Palette,
	size: (f64, f64),
	categories: &[String],
	series: &[Series],
	area: bool,
) {
	let (width, height) = size;
	let n = categories.len();
	let stacked = area && series.len() > 1;
	let max = if stacked {
		(0..n).map(|i| series.iter().map(|s| s.values[i]).sum::<f64>()).fold(0.0, f64::max)
	} else {
		series.iter().flat_map(|s| s.values.iter().copied()).fold(0.0, f64::max)
	};
	let (step, top) = nice_axis(max, 6);
	let names: Vec<String> = series.iter().map(|s| s.name.clone()).collect();
	let f = chrome(
		o,
		c,
		p,
		width,
		height,
		YScale { lo: 0.0, top, step, percent: false },
		&names,
	);
	let slot = f.w() / n.max(1) as f64;
	let sx = |i: usize| f.left + slot * (i as f64 + 0.5);
	let sy = |v: f64| f.bottom - v / top * f.h();
	let mut below = vec![0.0; n];
	for (k, s) in series.iter().enumerate() {
		let tops: Vec<f64> = (0..n)
			.map(|i| if stacked { below[i] + s.values[i] } else { s.values[i] })
			.collect();
		if area {
			let mut d = format!("M{:.2},{:.2}", sx(0), sy(tops[0]));
			for i in 1..n {
				write!(d, "L{:.2},{:.2}", sx(i), sy(tops[i])).unwrap();
			}
			for i in (0..n).rev() {
				write!(
					d,
					"L{:.2},{:.2}",
					sx(i),
					sy(if stacked { below[i] } else { 0.0 })
				)
				.unwrap();
			}
			let opacity = if stacked { 0.85 } else { 0.25 };
			writeln!(
				o,
				r#"<path d="{d}Z" fill="{}" fill-opacity="{opacity}"/>"#,
				colour(p, k)
			)
			.unwrap();
		}
		let mut d = String::new();
		for i in 0..n {
			write!(
				d,
				"{}{:.2},{:.2}",
				if i == 0 { "M" } else { "L" },
				sx(i),
				sy(tops[i])
			)
			.unwrap();
		}
		writeln!(o, r#"<path d="{d}" fill="none" stroke="{}" stroke-width="2" stroke-linejoin="round" stroke-linecap="round"/>"#, colour(p, k)).unwrap();
		// points with a surface ring; the tooltip carries the value
		if n <= 60 {
			for i in 0..n {
				let tip = if series.len() > 1 {
					format!(
						"{} · {}: {}",
						categories[i],
						s.name,
						fmt_tick(s.values[i])
					)
				} else {
					format!("{}: {}", categories[i], fmt_tick(s.values[i]))
				};
				writeln!(o, r#"<circle cx="{:.2}" cy="{:.2}" r="4" fill="{}" stroke="{}" stroke-width="2"><title>{}</title></circle>"#, sx(i), sy(tops[i]), colour(p, k), p.surface, esc(&tip)).unwrap();
			}
		}
		if stacked {
			below = tops;
		}
	}
	x_labels(o, &f, p, categories, slot);
}

fn draw_pie(o: &mut String, c: &Chart, p: &Palette, size: (f64, f64), slices: &[(String, f64)]) {
	let (width, height) = size;
	let font = r#"font-family="'Noto Sans', 'Noto Sans Myanmar', sans-serif""#;
	let names: Vec<String> = Vec::new(); // the list beside the ring is the legend
	let head = header(o, c, p, width, &names);
	let total: f64 = slices.iter().map(|s| s.1).sum();
	let r = ((height - head - 30.0) / 2.0).min(width * 0.25).max(20.0);
	let (cx, cy) = (24.0 + r, head + 10.0 + r);
	let inner = r * 0.58;
	let mut a0 = -std::f64::consts::FRAC_PI_2;
	for (k, (name, v)) in slices.iter().enumerate() {
		if *v <= 0.0 || total <= 0.0 {
			continue;
		}
		let sweep = v / total * std::f64::consts::TAU;
		let a1 = a0 + sweep;
		let tip = format!("{name}: {} ({:.1}%)", fmt_tick(*v), v / total * 100.0);
		if sweep >= std::f64::consts::TAU - 1e-9 {
			writeln!(o, r#"<circle cx="{cx:.2}" cy="{cy:.2}" r="{:.2}" fill="none" stroke="{}" stroke-width="{:.2}"><title>{}</title></circle>"#, (r + inner) / 2.0, colour(p, k), r - inner, esc(&tip)).unwrap();
		} else {
			let pt = |rad: f64, a: f64| (cx + rad * a.cos(), cy + rad * a.sin());
			let large = if sweep > std::f64::consts::PI { 1 } else { 0 };
			let (x0, y0) = pt(r, a0);
			let (x1, y1) = pt(r, a1);
			let (x2, y2) = pt(inner, a1);
			let (x3, y3) = pt(inner, a0);
			// a 2px surface-coloured edge separates neighbouring slices
			writeln!(o, r#"<path d="M{x0:.2},{y0:.2}A{r:.2},{r:.2} 0 {large} 1 {x1:.2},{y1:.2}L{x2:.2},{y2:.2}A{inner:.2},{inner:.2} 0 {large} 0 {x3:.2},{y3:.2}Z" fill="{}" stroke="{}" stroke-width="2" stroke-linejoin="round"><title>{}</title></path>"#, colour(p, k), p.surface, esc(&tip)).unwrap();
		}
		a0 = a1;
	}
	writeln!(o, r#"<text x="{cx:.2}" y="{:.2}" text-anchor="middle" font-family="'Noto Sans', sans-serif" font-weight="600" font-size="20" fill="{}">{}</text>"#, cy + 2.0, p.ink, fmt_tick(total)).unwrap();
	writeln!(o, r#"<text x="{cx:.2}" y="{:.2}" text-anchor="middle" {font} font-size="11" fill="{}">total</text>"#, cy + 18.0, p.muted).unwrap();
	// legend with counts and shares, so identity is never colour alone
	let lx = cx + r + 36.0;
	for (k, (name, v)) in slices.iter().enumerate() {
		let y = head + 22.0 + k as f64 * 24.0;
		let share = if total > 0.0 { v / total * 100.0 } else { 0.0 };
		writeln!(o, r#"<rect x="{lx:.2}" y="{:.2}" width="12" height="12" rx="3" fill="{}"/><text x="{:.2}" y="{y:.2}" {font} font-size="13" fill="{}">{}</text><text x="{:.2}" y="{y:.2}" {font} font-size="13" fill="{}">{} ({share:.1}%)</text>"#, y - 10.0, colour(p, k), lx + 20.0, p.ink, esc(name), lx + 20.0 + text_w(name, 13.0) + 12.0, p.ink2, fmt_tick(*v)).unwrap();
	}
}

fn draw_box_plot(o: &mut String, c: &Chart, p: &Palette, size: (f64, f64), groups: &[BoxGroup]) {
	let (width, height) = size;
	let values = groups.iter().flat_map(|g| g.five.iter().chain(&g.outliers)).copied();
	let (lo, step, hi) = nice_range(
		values.clone().fold(f64::INFINITY, f64::min),
		values.fold(f64::NEG_INFINITY, f64::max),
		6,
	);
	let f = chrome(o, c, p, width, height, YScale { lo, top: hi, step, percent: false }, &[]);
	let y = |v: f64| f.bottom - (v - lo) / (hi - lo) * f.h();
	let slot = f.w() / groups.len().max(1) as f64;
	let half_width = (slot * 0.3).min(40.0);
	for (i, group) in groups.iter().enumerate() {
		let x = f.left + slot * (i as f64 + 0.5);
		let (left, right) = (x - half_width, x + half_width);
		let [low, q1, median, q3, high] = group.five.map(y);
		writeln!(
			o,
			r#"<g stroke="{}"><title>{}: {}</title>"#,
			p.ink,
			esc(&group.name),
			group.five.map(fmt_tick).join(", ")
		)
		.unwrap();
		writeln!(
			o,
			r#"<path d="M{x} {low} V{high} M{left} {low} H{right} M{left} {high} H{right}" fill="none"/>"#
		)
		.unwrap();
		writeln!(o, r#"<rect x="{left}" y="{q3}" width="{}" height="{}" fill="{}"/><path d="M{left} {median} H{right}" stroke-width="2"/>"#, 2.0 * half_width, q1-q3, colour(p, 0)).unwrap();
		for value in &group.outliers {
			writeln!(
				o,
				r#"<circle cx="{x}" cy="{}" r="3" fill="{}"><title>{}</title></circle>"#,
				y(*value),
				p.surface,
				fmt_tick(*value)
			)
			.unwrap();
		}
		o.push_str("</g>");
	}
	x_labels(o, &f, p, &groups.iter().map(|g| g.name.clone()).collect::<Vec<_>>(), slot);
}

fn draw_scatter(o: &mut String, c: &Chart, p: &Palette, size: (f64, f64), points: &[(f64, f64)]) {
	let (width, height) = size;
	let curves = match &c.kind {
		Kind::Growth { curves, .. } => curves.as_slice(),
		_ => &[],
	};
	let xs = points.iter().map(|q| q.0).chain(curves.iter().map(|r| r[0]));
	let ys = points.iter().map(|q| q.1).chain(curves.iter().flat_map(|r| [r[1], r[3]]));
	let (xlo, xhi) =
		(xs.clone().fold(f64::INFINITY, f64::min), xs.fold(f64::NEG_INFINITY, f64::max));
	let (ylo, yhi) =
		(ys.clone().fold(f64::INFINITY, f64::min), ys.fold(f64::NEG_INFINITY, f64::max));
	let (x0, xstep, x1) = nice_range(xlo, xhi, 8);
	let line = match c.kind {
		Kind::Scatter { line, .. } => line,
		_ => None,
	};
	let (ylo, yhi) = match line {
		Some((b, 0.0)) => (ylo.min(b), yhi.max(b)),
		_ => (ylo, yhi),
	};
	let (y0, ystep, y1) = nice_range(ylo, yhi, 6);
	let names = if curves.is_empty() {
		Vec::new()
	} else {
		["Visits", "5th percentile", "Median", "95th percentile"].map(String::from).to_vec()
	};
	let f = chrome(
		o,
		c,
		p,
		width,
		height,
		YScale { lo: y0, top: y1, step: ystep, percent: false },
		&names,
	);
	let font = r#"font-family="'Noto Sans', 'Noto Sans Myanmar', sans-serif""#;
	let sx = |x: f64| f.left + (x - x0) / (x1 - x0) * f.w();
	let sy = |y: f64| f.bottom - (y - y0) / (y1 - y0) * f.h();
	for k in (0..).map(|k| x0 + k as f64 * xstep).take_while(|v| *v <= x1 + 1e-9) {
		writeln!(
			o,
			r#"<text x="{:.2}" y="{:.2}" text-anchor="middle" {font} font-size="11" fill="{}">{}</text>"#,
			sx(k),
			f.bottom + 16.0,
			p.muted,
			fmt_tick(k)
		)
		.unwrap();
	}
	if let Some((b, m)) = line {
		writeln!(o, r##"<defs><clipPath id="scatter-plot"><rect x="{}" y="{}" width="{}" height="{}"/></clipPath></defs><line clip-path="url(#scatter-plot)" x1="{}" y1="{}" x2="{}" y2="{}" stroke="{}"/>"##,
			f.left, f.top, f.w(), f.h(), f.left, sy(b + m*x0), f.right, sy(b + m*x1), p.muted).unwrap();
	}
	if !curves.is_empty() {
		let mut line = |points: Vec<String>, index| {
			writeln!(
				o,
				r#"<polyline points="{}" fill="none" stroke="{}" stroke-width="2"/>"#,
				points.join(" "),
				colour(p, index)
			)
			.unwrap();
		};
		for index in 1..=3 {
			line(
				curves.iter()
					.map(|r| format!("{:.2},{:.2}", sx(r[0]), sy(r[index])))
					.collect(),
				index,
			);
		}
		line(
			points.iter().map(|&(x, y)| format!("{:.2},{:.2}", sx(x), sy(y))).collect(),
			0,
		);
	}
	// many points: smaller and translucent so overlaps show
	let (r, op) = if points.len() > 500 { (3.0, 0.5) } else { (4.0, 0.85) };
	for &(x, y) in points {
		writeln!(o, r#"<circle cx="{:.2}" cy="{:.2}" r="{r}" fill="{}" fill-opacity="{op}" stroke="{}" stroke-width="1.5"><title>({}, {})</title></circle>"#, sx(x), sy(y), colour(p, 0), p.surface, fmt_tick(x), fmt_tick(y)).unwrap();
	}
}

#[cfg(test)]
mod b64 {
	#[test]
	fn base64_matches_rfc4648() {
		assert_eq!(super::base64(b""), "");
		assert_eq!(super::base64(b"f"), "Zg==");
		assert_eq!(super::base64(b"fo"), "Zm8=");
		assert_eq!(super::base64(b"foobar"), "Zm9vYmFy");
	}
}
