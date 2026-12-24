//! Tables with more than two rows or columns (M x N).
//!
//! Replaces `Epi.Statistics/SingleMxN.cs`: `CalcChiSq` (Pearson chi-square
//! with an expected-count warning) and `CalcFisher` / `FEXACT` (Fisher's exact
//! test, a C# translation of Mehta & Patel's Fortran network algorithm).
//!
//! Fisher's exact test here is a compact network algorithm. The table is built
//! one column at a time; partial tables that leave the same remaining row
//! totals are merged (rows are interchangeable, so the totals are kept
//! sorted). For each such node the most and least probable ways to finish the
//! table are computed exactly once and cached (the longest and shortest paths
//! of the network). If even the most probable finish is no more likely than
//! the observed table, the whole group counts, and its total probability is
//! known in closed form; if even the least probable finish is more likely,
//! none of it counts. Only the groups in between are expanded further.

use crate::dist::chi2_sf;
use std::collections::{BTreeMap, HashMap};

/// Pearson chi-square for an M x N table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PearsonResult {
	pub chi_square: f64,
	pub df: f64,
	pub p: f64,
	/// Smallest expected count (Epi Info warns below 5, and below 1).
	pub min_expected: f64,
	/// sqrt(chi_square / (n * min(rows - 1, columns - 1))).
	pub cramers_v: f64,
}

/// `table[i][j]`: row i, column j. Rows and columns must all have totals > 0.
pub fn pearson(table: &[Vec<f64>]) -> PearsonResult {
	let r = table.len();
	let c = table[0].len();
	let rows: Vec<f64> = table.iter().map(|row| row.iter().sum()).collect();
	let cols: Vec<f64> = (0..c).map(|j| table.iter().map(|row| row[j]).sum()).collect();
	let n: f64 = rows.iter().sum();
	let (mut chi, mut min_e) = (0.0, f64::INFINITY);
	for i in 0..r {
		for j in 0..c {
			let e = rows[i] * cols[j] / n;
			chi += (table[i][j] - e).powi(2) / e;
			min_e = min_e.min(e);
		}
	}
	let df = ((r - 1) * (c - 1)) as f64;
	let cramers_v = (chi / (n * ((r - 1).min(c - 1)) as f64)).sqrt();
	PearsonResult { chi_square: chi, df, p: chi2_sf(chi, df), min_expected: min_e, cramers_v }
}

/// Fisher's exact test p-value (two-sided: the total probability of all
/// tables with the same margins that are no more probable than the observed
/// one, with R's relative tolerance of 1e-7). `None` if the work limit is
/// reached (a few seconds; large 4x4 and 5x5 tables), as Epi Info's
/// "Could not compute Fisher's Exact. Possibly too many iterations".
pub fn fisher_exact(table: &[Vec<u64>]) -> Option<f64> {
	fisher_exact_limited(table, 5_000_000)
}

/// Most partial tables (or cached nodes) kept at once: about 200 MB. Beyond
/// this the test gives up rather than exhaust memory.
const MAX_STORED: usize = 3_000_000;

/// As [`fisher_exact`], with an explicit cap on the number of expansions.
/// Memory is capped separately by `MAX_STORED`. The shorter side of the table
/// is split within each column, largest column first: that keeps the network
/// small.
pub fn fisher_exact_limited(table: &[Vec<u64>], max_work: usize) -> Option<f64> {
	let t: Vec<Vec<u64>> =
		if table.len() > table[0].len() { transpose(table) } else { table.to_vec() };
	let c = t[0].len();
	let mut rows: Vec<u64> = t.iter().map(|row| row.iter().sum()).collect();
	let mut cols: Vec<u64> = (0..c).map(|j| t.iter().map(|row| row[j]).sum()).collect();
	let n: u64 = rows.iter().sum();
	let lf = LnFact::build(n as usize)?;
	let k = rows.iter().map(|&x| lf.get(x)).sum::<f64>()
		+ cols.iter().map(|&x| lf.get(x)).sum::<f64>()
		- lf.get(n);
	let obs = k - t.iter().flatten().map(|&x| lf.get(x)).sum::<f64>();
	cols.sort_unstable_by(|a, b| b.cmp(a));
	rows.sort_unstable();

	let mut net = Network {
		lf,
		cols,
		k,
		cut: obs + (1.0 + 1e-7f64).ln(),
		p_total: f64::NEG_INFINITY,
		max_work,
		work: 0,
		bounds: Bounds { limit: max_work, ..Bounds::default() },
	};
	let mut stage = Stage::from([(rows, vec![(0.0, 0.0)])]);
	for j in 0..c {
		stage = net.add_column(j, stage)?;
	}
	net.count_complete(stage)?;
	Some(net.p_total.exp().min(1.0))
}

/// Partial tables with one probability so far: its ln weight (Σ −ln x! of the
/// cells filled in), and the ln of their total mass.
type Path = (f64, f64);

/// The partial tables after some columns, by the row totals still to fill.
/// Ordered maps: the sums run in the same order every time, so the p-value is
/// the same to the last bit on every run.
type Stage = BTreeMap<Vec<u64>, Vec<Path>>;

/// A stage being filled. Equal past weights (to 1e-9) share one bucket, so
/// memory grows with distinct weights, not with the number of partial tables.
type NextStage = BTreeMap<Vec<u64>, BTreeMap<i64, Path>>;

/// Fisher's exact test under way. Its steps return `None` when the work or
/// memory limit is reached, or the person pressed Stop.
struct Network {
	lf: LnFact,
	/// Column totals, largest first.
	cols: Vec<u64>,
	/// ln P(table) = k − Σ ln x_ij!, with k = Σ ln r_i! + Σ ln c_j! − ln n!.
	k: f64,
	/// ln P of the observed table, with R's tolerance: a table no more
	/// probable than this counts.
	cut: f64,
	/// ln of the probability counted so far.
	p_total: f64,
	max_work: usize,
	work: usize,
	bounds: Bounds,
}

impl Network {
	/// Fill column `j` in every partial table that is still undecided.
	fn add_column(&mut self, j: usize, stage: Stage) -> Option<Stage> {
		let mut next = NextStage::new();
		let mut stored = 0;
		for (remaining, paths) in stage {
			let undecided = self.decide(j, &remaining, paths)?;
			if !undecided.is_empty() {
				self.split_column(
					j,
					&remaining,
					&undecided,
					&mut next,
					&mut stored,
				)?;
			}
		}
		Some(next.into_iter().map(|(key, b)| (key, b.into_values().collect())).collect())
	}

	/// Settle the paths whose finishes all count (added to the total) or
	/// none of which count (dropped), and return the others. Over all
	/// finishes, Σ Π 1/x! = m! / (Π R_i! Π C_j!), so those that all count
	/// need no listing.
	fn decide(&mut self, j: usize, remaining: &[u64], paths: Vec<Path>) -> Option<Vec<Path>> {
		let (hi, lo) = self.bounds.get(j, remaining, &self.cols, &self.lf, &mut self.work);
		if self.work > self.max_work
			|| self.bounds.map.len() > MAX_STORED
			|| crate::cancel::requested()
		{
			return None;
		}
		let m: u64 = remaining.iter().sum();
		let mass = self.lf.get(m)
			- remaining.iter().map(|&x| self.lf.get(x)).sum::<f64>()
			- self.cols[j..].iter().map(|&x| self.lf.get(x)).sum::<f64>();
		let mut undecided = Vec::new();
		for (i, (past, w)) in paths.into_iter().enumerate() {
			if crate::cancel::checkpoint(i) {
				return None;
			}
			let all_count = self.k + past + hi <= self.cut;
			let none_count = self.k + past + lo > self.cut;
			if all_count {
				self.p_total = log_add(self.p_total, w + self.k + mass);
			} else if !none_count {
				undecided.push((past, w));
			}
		}
		Some(undecided)
	}

	/// Every way to split column `j` across the rows, for each undecided
	/// path. The listing itself stops once over the limit, not after it.
	fn split_column(
		&mut self,
		j: usize,
		remaining: &[u64],
		undecided: &[Path],
		next: &mut NextStage,
		stored: &mut usize,
	) -> Option<()> {
		let mut x = vec![0u64; remaining.len()];
		split(remaining, self.cols[j], 0, &mut x, &mut |alloc: &[u64]| {
			self.work += undecided.len();
			let (step, key) = self.lf.after(remaining, alloc);
			let bucket = next.entry(key).or_default();
			for (_, &(past, w)) in undecided
				.iter()
				.enumerate()
				.take_while(|(i, _)| !crate::cancel::checkpoint(*i))
			{
				*stored +=
					usize::from(add_to_bucket(bucket, past + step, w + step));
			}
			self.work <= self.max_work && *stored <= MAX_STORED
		});
		let over = self.work > self.max_work || *stored > MAX_STORED;
		(!over && !crate::cancel::requested()).then_some(())
	}

	/// After the last column every path left is one complete table: count
	/// those no more probable than the observed one.
	fn count_complete(&mut self, stage: Stage) -> Option<()> {
		for (_, paths) in stage {
			for (i, (past, w)) in paths.into_iter().enumerate() {
				if crate::cancel::checkpoint(i) {
					return None;
				}
				if self.k + past <= self.cut {
					self.p_total = log_add(self.p_total, w + self.k);
				}
			}
		}
		Some(())
	}
}

/// Cached most / least probable finishes per node, and the work budget:
/// once spent, `get` stops early and the caller gives up (simulated p).
#[derive(Default)]
struct Bounds {
	map: HashMap<(usize, Vec<u64>), (f64, f64)>,
	limit: usize,
}

impl Bounds {
	/// Exact longest / shortest remaining path through the network, cached
	/// per node (column index, sorted remaining row totals): the largest and
	/// smallest Σ −ln x! over every way to fill the remaining columns. The
	/// last column is forced: it takes whatever is left in each row.
	fn get(
		&mut self,
		j: usize,
		rows: &[u64],
		cols: &[u64],
		lf: &LnFact,
		work: &mut usize,
	) -> (f64, f64) {
		if j == cols.len() || *work > self.limit {
			return (0.0, 0.0);
		}
		if let Some(&b) = self.map.get(&(j, rows.to_vec())) {
			return b;
		}
		if j == cols.len() - 1 {
			let v = -rows.iter().map(|&x| lf.get(x)).sum::<f64>();
			self.map.insert((j, rows.to_vec()), (v, v));
			return (v, v);
		}
		let (mut hi, mut lo) = (f64::NEG_INFINITY, f64::INFINITY);
		let mut children = Vec::new();
		let mut x = vec![0u64; rows.len()];
		// a column with many ways to split (big totals, many rows) would
		// fill memory before the budget check: count while listing
		let room = self.limit.saturating_sub(*work);
		let listed = split(rows, cols[j], 0, &mut x, &mut |alloc: &[u64]| {
			children.push(lf.after(rows, alloc));
			children.len() <= room
		});
		*work += children.len();
		if !listed {
			*work = self.limit + 1;
			return (0.0, 0.0);
		}
		for (i, (step, key)) in children.into_iter().enumerate() {
			if crate::cancel::checkpoint(i) {
				break;
			}
			let (h, l) = self.get(j + 1, &key, cols, lf, work);
			hi = hi.max(step + h);
			lo = lo.min(step + l);
		}
		self.map.insert((j, rows.to_vec()), (hi, lo));
		(hi, lo)
	}
}

/// Call `f` with every split of `total` into `caps.len()` parts, part i ≤ caps[i],
/// until `f` returns false; false if it was stopped.
fn split(
	caps: &[u64],
	total: u64,
	i: usize,
	x: &mut Vec<u64>,
	f: &mut impl FnMut(&[u64]) -> bool,
) -> bool {
	if i == caps.len() - 1 {
		if total <= caps[i] {
			x[i] = total;
			return f(x);
		}
		return true;
	}
	let room: u64 = caps[i + 1..].iter().sum();
	let lo = total.saturating_sub(room);
	let hi = caps[i].min(total);
	for v in lo..=hi {
		if crate::cancel::checkpoint((v - lo) as usize) {
			break;
		}
		x[i] = v;
		if !split(caps, total - v, i + 1, x, f) {
			return false;
		}
	}
	true
}

/// How a Fisher p-value was obtained.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FisherMethod {
	Exact,
	/// Monte Carlo estimate from this many random tables.
	Simulated {
		tables: u32,
	},
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FisherResult {
	pub p: f64,
	pub method: FisherMethod,
}

/// Fisher's exact test, falling back to a simulated p-value (as R's
/// `simulate.p.value = TRUE`, 10,000 tables, fixed seed) when the exact
/// computation would exceed its work limit.
pub fn fisher(table: &[Vec<u64>]) -> FisherResult {
	match fisher_exact(table) {
		Some(p) => FisherResult { p, method: FisherMethod::Exact },
		None => {
			let tables = 10_000;
			FisherResult {
				p: fisher_simulated(table, tables, 20261129),
				method: FisherMethod::Simulated { tables },
			}
		}
	}
}

/// Monte Carlo Fisher p-value: `b` random tables with the observed margins
/// (people shuffled between columns within fixed row totals), p = (1 + number
/// at most as probable as the observed table) / (b + 1), as R. Time is
/// proportional to b × n; memory is one table.
pub fn fisher_simulated(table: &[Vec<u64>], b: u32, seed: u64) -> f64 {
	if crate::cancel::requested() {
		return f64::NAN;
	}
	let r = table.len();
	let c = table[0].len();
	let rows: Vec<u64> = table.iter().map(|row| row.iter().sum()).collect();
	let n: u64 = rows.iter().sum();
	let Some(lf) = LnFact::build(n as usize) else { return f64::NAN };
	// Only Σ −ln x! varies between tables with the same margins.
	let stat = |t: &[u64]| -t.iter().map(|&x| lf.get(x)).sum::<f64>();
	let obs = stat(&table.iter().flatten().copied().collect::<Vec<_>>());
	let cut = obs + (1.0 + 1e-7f64).ln();

	// Column label of each person, shuffled; the first rows[0] go to row 0, etc.
	let mut people: Vec<usize> = (0..c)
		.flat_map(|j| {
			std::iter::repeat_n(j, table.iter().map(|row| row[j]).sum::<u64>() as usize)
		})
		.collect();
	let mut rng = SplitMix64(seed);
	let mut cells = vec![0u64; r * c];
	let mut hits = 0u32;
	for _ in 0..b {
		// Fisher–Yates shuffle
		for i in (1..people.len()).rev() {
			if crate::cancel::checkpoint(people.len() - 1 - i) {
				return f64::NAN;
			}
			let k = (rng.next() % (i as u64 + 1)) as usize;
			people.swap(i, k);
		}
		cells.iter_mut().for_each(|x| *x = 0);
		let mut at = 0usize;
		for (i, &ri) in rows.iter().enumerate() {
			for &j in &people[at..at + ri as usize] {
				cells[i * c + j] += 1;
			}
			at += ri as usize;
		}
		if stat(&cells) <= cut {
			hits += 1;
		}
	}
	(1.0 + hits as f64) / (b as f64 + 1.0)
}

/// Small, fast, reproducible random numbers (SplitMix64).
struct SplitMix64(u64);

impl SplitMix64 {
	fn next(&mut self) -> u64 {
		self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
		let mut z = self.0;
		z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
		z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
		z ^ (z >> 31)
	}
}

fn transpose(t: &[Vec<u64>]) -> Vec<Vec<u64>> {
	(0..t[0].len()).map(|j| t.iter().map(|row| row[j]).collect()).collect()
}

/// Add weight `w` (log) to the bucket entry of probability `p` (log),
/// keyed by `p` rounded to 1e-9; true when the entry is new.
fn add_to_bucket(bucket: &mut BTreeMap<i64, (f64, f64)>, p: f64, w: f64) -> bool {
	let q = (p * 1e9).round() as i64;
	match bucket.get_mut(&q) {
		Some(e) => {
			e.1 = log_add(e.1, w);
			false
		}
		None => {
			bucket.insert(q, (p, w));
			true
		}
	}
}

fn log_add(x: f64, y: f64) -> f64 {
	if x == f64::NEG_INFINITY {
		return y;
	}
	if y == f64::NEG_INFINITY {
		return x;
	}
	let m = x.max(y);
	m + ((x - m).exp() + (y - m).exp()).ln()
}

/// Table of ln k!.
struct LnFact(Vec<f64>);

impl LnFact {
	/// `None` when the person pressed Stop.
	fn build(n: usize) -> Option<Self> {
		let mut v = Vec::with_capacity(n + 1);
		v.push(0.0);
		for k in 1..=n {
			if crate::cancel::checkpoint(k - 1) {
				return None;
			}
			v.push(v[k - 1] + (k as f64).ln());
		}
		Some(Self(v))
	}
	fn get(&self, k: u64) -> f64 {
		self.0[k as usize]
	}

	/// Split one column as `alloc` over rows with these totals left: the ln
	/// weight it adds (−Σ ln x!), and the totals then left, sorted.
	fn after(&self, remaining: &[u64], alloc: &[u64]) -> (f64, Vec<u64>) {
		let step = -alloc.iter().map(|&v| self.get(v)).sum::<f64>();
		let mut key: Vec<u64> = remaining.iter().zip(alloc).map(|(a, b)| a - b).collect();
		key.sort_unstable();
		(step, key)
	}
}

#[cfg(test)]
mod tests {
	/// Many rows and columns with big totals: the exact test must give up
	/// early (simulated p) instead of listing billions of splits.
	#[test]
	fn wide_table_with_big_totals_falls_back_without_filling_memory() {
		let weeks = [
			10u64, 160, 143, 148, 141, 97, 53, 77, 48, 32, 32, 45, 435, 269, 270, 386,
			198, 191, 261, 271, 205, 155, 190, 141, 83, 24,
		];
		let table: Vec<Vec<u64>> = weeks
			.iter()
			.map(|&w| (0..7).map(|k| (w * (k + 2) / 35).max(1)).collect())
			.collect();
		assert_eq!(fisher(&table).method, FisherMethod::Simulated { tables: 10_000 });
	}

	use super::*;

	/// Brute force over all tables with the given margins (small tables only).
	fn brute(table: &[Vec<u64>]) -> f64 {
		let r = table.len();
		let c = table[0].len();
		let rows: Vec<u64> = table.iter().map(|x| x.iter().sum()).collect();
		let cols: Vec<u64> = (0..c).map(|j| table.iter().map(|x| x[j]).sum()).collect();
		let n: u64 = rows.iter().sum();
		let lf = LnFact::build(n as usize).unwrap();
		let k = rows.iter().map(|&x| lf.get(x)).sum::<f64>()
			+ cols.iter().map(|&x| lf.get(x)).sum::<f64>()
			- lf.get(n);
		let lp =
			|t: &Vec<Vec<u64>>| k - t.iter().flatten().map(|&x| lf.get(x)).sum::<f64>();
		let obs = lp(&table.to_vec());
		let mut total = 0.0;
		// fill row by row, cell by cell
		fn rec(
			i: usize,
			j: usize,
			t: &mut Vec<Vec<u64>>,
			rows: &[u64],
			cols: &[u64],
			out: &mut dyn FnMut(&Vec<Vec<u64>>),
		) {
			let (r, c) = (rows.len(), cols.len());
			if i == r {
				out(t);
				return;
			}
			let row_used: u64 = t[i][..j].iter().sum();
			let col_used: u64 = (0..i).map(|k| t[k][j]).sum();
			let row_left = rows[i] - row_used;
			let col_left = cols[j] - col_used;
			if j == c - 1 {
				if row_left > col_left {
					return;
				}
				t[i][j] = row_left;
				if i == r - 1 && row_left != col_left {
					return;
				}
				rec(i + 1, 0, t, rows, cols, out);
			} else {
				// in the last row a cell must take the rest of its column
				let last_row = i == r - 1;
				for v in (0..=row_left.min(col_left))
					.filter(|&v| !last_row || v == col_left)
				{
					t[i][j] = v;
					rec(i, j + 1, t, rows, cols, out);
				}
			}
		}
		let mut t = vec![vec![0; c]; r];
		rec(0, 0, &mut t, &rows, &cols, &mut |t| {
			let p = lp(t);
			if p <= obs + (1.0 + 1e-7f64).ln() {
				total += p.exp();
			}
		});
		total
	}

	#[test]
	fn matches_brute_force() {
		let cases: Vec<Vec<Vec<u64>>> = vec![
			vec![vec![5, 2, 1], vec![1, 4, 6], vec![2, 2, 3]],
			vec![vec![3, 1, 0, 2], vec![0, 2, 4, 1]],
			vec![vec![1, 0, 2], vec![0, 3, 1], vec![2, 1, 0]],
			vec![vec![4, 4], vec![2, 6], vec![5, 1], vec![0, 3]],
			vec![vec![6, 1, 2], vec![2, 5, 1]],
		];
		for t in cases {
			let got = fisher_exact(&t).unwrap();
			let want = brute(&t);
			assert!((got - want).abs() < 1e-12, "{t:?}: {got} vs {want}");
		}
	}
}
