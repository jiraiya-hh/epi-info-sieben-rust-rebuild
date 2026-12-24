//! Queen contiguity and Getis-Ord Gi* for area maps.

use std::collections::{HashMap, HashSet};

/// Indices of other areas sharing a vertex, in input order.
pub fn queen_neighbours(areas: &[Vec<Vec<(f64, f64)>>]) -> Vec<Vec<usize>> {
	let mut bounds = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
	for &(x, y) in areas.iter().flatten().flatten() {
		bounds = [bounds[0].min(x), bounds[1].min(y), bounds[2].max(x), bounds[3].max(y)];
	}
	let step =
		((bounds[2] - bounds[0]).max(bounds[3] - bounds[1]) * 1e-9).max(f64::MIN_POSITIVE);
	let mut vertices: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
	let mut neighbours = vec![HashSet::new(); areas.len()];
	for (i, area) in areas.iter().enumerate() {
		let keys: HashSet<_> = area
			.iter()
			.flatten()
			.map(|&(x, y)| {
				(
					((x - bounds[0]) / step).round() as i64,
					((y - bounds[1]) / step).round() as i64,
				)
			})
			.collect();
		for key in keys {
			let owners = vertices.entry(key).or_default();
			for &other in owners.iter() {
				neighbours[i].insert(other);
				neighbours[other].insert(i);
			}
			owners.push(i);
		}
	}
	neighbours
		.into_iter()
		.map(|set| {
			let mut list: Vec<_> = set.into_iter().collect();
			list.sort_unstable();
			list
		})
		.collect()
}

/// Binary-weight Gi* with self included. Missing areas and islands have no score.
pub fn local_g_star(values: &[Option<f64>], neighbours: &[Vec<usize>]) -> Vec<Option<f64>> {
	let n = values.iter().flatten().count() as f64;
	let mean = values.iter().flatten().sum::<f64>() / n;
	let variance = values.iter().flatten().map(|x| (x - mean).powi(2)).sum::<f64>() / n;
	values.iter()
		.zip(neighbours)
		.map(|(&value, adjacent)| {
			let mut sum = value? - mean;
			let mut weight = 1.0;
			for x in adjacent.iter().filter_map(|&j| values[j]) {
				sum += x - mean;
				weight += 1.0;
			}
			if weight == 1.0 || weight == n || variance <= 0.0 {
				return None;
			}
			let z = sum / (variance * weight * (n - weight) / (n - 1.0)).sqrt();
			z.is_finite().then_some(z)
		})
		.collect()
}

const CLASSES: [&str; 7] =
	["Cold 99%", "Cold 95%", "Cold 90%", "Not significant", "Hot 90%", "Hot 95%", "Hot 99%"];

fn class(z: f64) -> usize {
	if z <= -2.58 {
		0
	} else if z <= -1.96 {
		1
	} else if z <= -1.65 {
		2
	} else if z < 1.65 {
		3
	} else if z < 1.96 {
		4
	} else if z < 2.58 {
		5
	} else {
		6
	}
}

pub(crate) fn shade(plot: &mut epi_graph::MapPlot, values: &[(usize, f64)]) -> String {
	use std::fmt::Write as _;

	let rings: Vec<_> = plot.areas.iter().map(|area| area.rings.clone()).collect();
	let neighbours = queen_neighbours(&rings);
	let mut x = vec![None; rings.len()];
	for &(i, value) in values {
		x[i] = Some(value);
	}
	let scores = local_g_star(&x, &neighbours);
	plot.diverging = true;
	plot.classes = CLASSES.map(str::to_owned).to_vec();
	let mut order: Vec<_> = (0..x.len()).collect();
	order.sort_by(|&i, &j| {
		let key = |k: usize| scores[k].unwrap_or(f64::NEG_INFINITY);
		key(j).total_cmp(&key(i))
	});
	let width = plot.areas.iter().map(|a| a.name.chars().count()).max().unwrap_or(0).max(4);
	let mut text = format!("  {:<width$} | Value | Gi* z | Class\n", "Area");
	for i in order {
		let area = &mut plot.areas[i];
		area.class = x[i].map(|_| scores[i].map_or(3, class));
		let value = area.value.as_deref().unwrap_or("—");
		let z = scores[i].map_or_else(|| "—".into(), |z| format!("{z:.2}"));
		let label = match scores[i].map(class) {
			Some(k) => CLASSES[k],
			None if x[i].is_none() => "No data",
			None if neighbours[i].iter().all(|&j| x[j].is_none()) => "No neighbours",
			None => "Undefined",
		};
		writeln!(text, "  {:<width$} | {value} | {z} | {label}", area.name).unwrap();
	}
	text.push_str("  Gi* compares each area and its neighbours with the whole map. With many areas some will look significant by chance.\n");
	text
}

#[cfg(test)]
pub(crate) mod tests {
	use super::*;

	pub(crate) fn grid() -> Vec<Vec<Vec<(f64, f64)>>> {
		(0..16).map(|i| {
			let (x, y) = (f64::from(i % 4), f64::from(i / 4));
			vec![vec![(x, y), (x + 1., y), (x + 1., y + 1.), (x, y + 1.), (x, y)]]
		})
		.collect()
	}

	pub(crate) const VALUES: [f64; 16] =
		[40., 35., 3., 1., 38., 32., 4., 2., 6., 5., 2., 1., 1., 2., 1., 0.];

	#[test]
	fn queen_and_gi_star_match_r() {
		let expected_neighbours = [
			"2,5,6",
			"1,3,5,6,7",
			"2,4,6,7,8",
			"3,7,8",
			"1,2,6,9,10",
			"1,2,3,5,7,9,10,11",
			"2,3,4,6,8,10,11,12",
			"3,4,7,11,12",
			"5,6,10,13,14",
			"5,6,7,9,11,13,14,15",
			"6,7,8,10,12,14,15,16",
			"7,8,11,15,16",
			"9,10,14",
			"9,10,11,13,15",
			"10,11,12,14,16",
			"11,12,15",
		];
		let neighbours = queen_neighbours(&grid());
		for (actual, expected) in neighbours.iter().zip(expected_neighbours) {
			let ids: Vec<_> = actual.iter().map(|i| (i + 1).to_string()).collect();
			assert_eq!(ids.join(","), expected);
		}
		let expected = [
			3.83243249,
			2.93513364,
			0.4084762742,
			-1.252367374,
			3.0698887,
			2.22535301,
			-0.4047964386,
			-1.747604678,
			0.6442976284,
			-0.2075352299,
			-1.58836369,
			-1.848670973,
			-1.101706637,
			-1.612849619,
			-1.814982208,
			-1.478358479,
		];
		let scores = local_g_star(&VALUES.map(Some), &neighbours);
		let error = scores
			.into_iter()
			.zip(expected)
			.map(|(score, reference)| ((score.unwrap() - reference) / reference).abs())
			.fold(0.0, f64::max);
		eprintln!("Maximum relative difference from R: {error:.3e}");
		assert!(error < 1e-9);
	}

	#[test]
	fn class_breaks_and_grid() {
		assert_eq!(
			[-2.58, -1.96, -1.65, 0., 1.65, 1.96, 2.58].map(class),
			[0, 1, 2, 3, 4, 5, 6]
		);
		let z = local_g_star(&VALUES.map(Some), &queen_neighbours(&grid()));
		let classes: Vec<_> = z.into_iter().flatten().map(class).collect();
		assert_eq!(classes, [6, 6, 3, 3, 6, 5, 3, 2, 3, 3, 3, 2, 3, 3, 2, 3]);
	}

	#[test]
	fn undefined_scores() {
		let neighbours = [vec![1], vec![0], vec![]];
		assert_eq!(local_g_star(&[Some(7.); 3], &neighbours), vec![None; 3]);
		assert_eq!(local_g_star(&[Some(1.), Some(2.), None], &neighbours), vec![None; 3]);
		assert_eq!(local_g_star(&[Some(1.), None, Some(3.)], &neighbours), vec![None; 3]);
	}
}
