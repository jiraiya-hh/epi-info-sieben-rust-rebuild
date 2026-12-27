//! What the plots of a model add to a scatter: R's red smooth line, the
//! limits of Cook's distance, and the numbers of the records that stand out.

use super::{colour, fmt_tick, Frame, Palette};
use std::fmt::Write;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ResidualMarks {
	/// The trend of the points, by increasing x.
	pub smooth: Vec<(f64, f64)>,
	/// Dashed lines, each drawn as far as it lies inside the plot.
	pub limits: Vec<Vec<(f64, f64)>>,
	/// (name, position) of the points to name.
	pub named: Vec<(String, (f64, f64))>,
	/// Draw each point on a stem from 0, as R's `type = "h"`.
	pub stems: bool,
}

impl ResidualMarks {
	/// Draw the marks; `at` turns a value into a place on the picture.
	pub(super) fn draw(
		&self,
		o: &mut String,
		p: &Palette,
		f: &Frame,
		points: &[(f64, f64)],
		at: impl Fn((f64, f64)) -> (f64, f64),
	) {
		writeln!(
			o,
			r#"<defs><clipPath id="residual-plot"><rect x="{}" y="{}" width="{}" height="{}"/></clipPath></defs>"#,
			f.left,
			f.top,
			f.w(),
			f.h()
		)
		.unwrap();
		let mut path = |points: &[(f64, f64)], style: &str| {
			let places: Vec<String> = points
				.iter()
				.map(|&q| at(q))
				.map(|(x, y)| format!("{x:.2},{y:.2}"))
				.collect();
			writeln!(
				o,
				r#"<polyline clip-path="url(#residual-plot)" points="{}" fill="none" {style}/>"#,
				places.join(" ")
			)
			.unwrap();
		};
		for limit in &self.limits {
			let style = format!(r#"stroke="{}" stroke-dasharray="6 4""#, p.ink2);
			path(limit, &style);
		}
		let red = format!(r#"stroke="{}" stroke-width="2""#, colour(p, 7));
		if !self.smooth.is_empty() {
			path(&self.smooth, &red);
		}
		if self.stems {
			for &(x, y) in points {
				let style =
					format!(r#"stroke="{}" stroke-width="1.5""#, colour(p, 0));
				path(&[(x, 0.0), (x, y)], &style);
			}
		}
		for (name, point) in &self.named {
			let (x, y) = at(*point);
			// near the right edge the name goes to the left of its point
			let (dx, anchor) =
				if x > f.right - 40.0 { (-8.0, "end") } else { (8.0, "start") };
			writeln!(
				o,
				r#"<text x="{:.2}" y="{:.2}" text-anchor="{anchor}" font-family="'Noto Sans', sans-serif" font-size="11" fill="{}">{name}<title>({}, {})</title></text>"#,
				x + dx,
				y - 4.0,
				p.ink2,
				fmt_tick(point.0),
				fmt_tick(point.1)
			)
			.unwrap();
		}
	}
}
