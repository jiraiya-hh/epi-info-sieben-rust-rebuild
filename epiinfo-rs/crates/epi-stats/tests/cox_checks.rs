//! Compare every diagnostic and both plot coordinates with oracle/cox_checks.R.
use epi_stats::survival::{cox, cox_checks::Model};

fn example(id: &str) {
	let fixture = include_str!("fixtures/cox_checks.txt");
	let rows = fixture.split_once(&format!("{id}\n")).unwrap().1;
	let read = |key: &str| -> Vec<f64> {
		let line = rows.lines().find(|s| s.starts_with(&format!("{key}|"))).unwrap();
		line.split('|').skip(1).map(|s| s.parse().unwrap()).collect()
	};
	let check = |key: &str, got: &[f64]| {
		let want = read(key);
		assert_eq!(got.len(), want.len(), "{id} {key}");
		for (i, (&a, b)) in got.iter().zip(want).enumerate() {
			assert!(
				(a - b).abs() < 1e-8 * b.abs().max(1.),
				"{id} {key}[{i}]: {a} vs {b}"
			);
		}
	};
	let time = read("time");
	let event: Vec<_> = read("event").iter().map(|&e| e == 1.).collect();
	let site: Vec<_> = read("site").iter().map(|&s| s as usize).collect();
	let strata = (id == "strata").then_some(site.as_slice());
	let term_of = if id == "factor" { vec![0, 1, 1] } else { vec![0, 1] };
	let x: Vec<_> = read("x")
		.into_iter()
		.zip(read("other"))
		.map(|(x, z)| {
			if id == "factor" {
				vec![x, (z == 2.).into(), (z == 3.).into()]
			} else {
				vec![x, z]
			}
		})
		.collect();
	let names = vec![String::new(); term_of.len()];
	let fit = cox(&time, &event, &x, &names, strata, 0.95).unwrap();
	let model =
		Model { time: &time, event: &event, x: &x, strata, term_of: &term_of, fit: &fit };
	let c = model.checks(&[0]).unwrap();
	check("counts", &[c.events as f64, fit.terms.len() as f64, c.per_coefficient]);
	let ph: Vec<_> =
		c.proportional.iter().flatten().flat_map(|t| [t.chi2, t.df, t.p]).collect();
	check("ph", &ph);
	let square = c.curvature[0].1.unwrap();
	check("square", &[square.chi2, square.p]);
	let vif: Vec<_> =
		c.vif.unwrap()
			.into_iter()
			.flat_map(|g| [g.gvif, g.df as f64, g.gvif.powf(0.5 / g.df as f64)])
			.collect();
	check("vif", &vif);
	let pull: Vec<_> = c
		.influence
		.iter()
		.flat_map(|&(i, j, v)| [(i + 1) as f64, (j + 1) as f64, v])
		.collect();
	check("pull", &pull);
	assert_eq!(c.plots.len(), 2);
	for (j, plot) in c.plots {
		check("km", &plot.points.iter().map(|p| p.0).collect::<Vec<_>>());
		let y: Vec<_> = plot.points.iter().map(|p| p.1).collect();
		check(&format!("y{}", j + 1), &y);
		let curve: Vec<_> = plot.smooth.iter().flat_map(|&(x, y)| [x, y]).collect();
		check(&format!("smooth{}", j + 1), &curve);
	}
}

#[test]
fn proportional() {
	example("proportional");
}

#[test]
fn crossing() {
	example("crossing");
}

#[test]
fn ties() {
	example("ties");
}

#[test]
fn strata() {
	example("strata");
}

#[test]
fn factor() {
	example("factor");
}
