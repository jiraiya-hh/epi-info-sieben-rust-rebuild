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
use std::collections::HashMap;

/// Pearson chi-square for an M x N table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PearsonResult {
    pub chi_square: f64,
    pub df: f64,
    pub p: f64,
    /// Smallest expected count (Epi Info warns below 5, and below 1).
    pub min_expected: f64,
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
    PearsonResult { chi_square: chi, df, p: chi2_sf(chi, df), min_expected: min_e }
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
/// Memory is capped separately by `MAX_STORED`.
pub fn fisher_exact_limited(table: &[Vec<u64>], max_work: usize) -> Option<f64> {
    // Enumerate over the shorter dimension within each column.
    let t: Vec<Vec<u64>> =
        if table.len() > table[0].len() { transpose(table) } else { table.to_vec() };
    let r = t.len();
    let c = t[0].len();
    let rows: Vec<u64> = t.iter().map(|row| row.iter().sum()).collect();
    let mut cols: Vec<u64> = (0..c).map(|j| t.iter().map(|row| row[j]).sum()).collect();
    let n: u64 = rows.iter().sum();
    let lf = LnFact::new(n as usize);

    // ln P(table) = K − Σ ln x_ij!, with K = Σ ln r_i! + Σ ln c_j! − ln n!.
    let k = rows.iter().map(|&x| lf.get(x)).sum::<f64>()
        + cols.iter().map(|&x| lf.get(x)).sum::<f64>()
        - lf.get(n);
    let obs = k - t.iter().flatten().map(|&x| lf.get(x)).sum::<f64>();
    let cut = obs + (1.0 + 1e-7f64).ln();

    // Largest columns first keeps the network small.
    cols.sort_unstable_by(|a, b| b.cmp(a));

    let mut start = rows.clone();
    start.sort_unstable();
    // stage: remaining row totals → list of (past ln weight, ln total mass of paths)
    let mut stage: HashMap<Vec<u64>, Vec<(f64, f64)>> = HashMap::new();
    stage.insert(start, vec![(0.0, 0.0)]);
    let mut p_total = f64::NEG_INFINITY;
    let mut work = 0usize;
    let mut bounds = Bounds::default();

    for j in 0..c {
        let rest_cols = &cols[j..];
        // Paths into each next node, merged on arrival: equal past weights
        // (to 1e-9) share one bucket, so memory grows with distinct weights,
        // not with the number of partial tables.
        let mut next: HashMap<Vec<u64>, HashMap<i64, (f64, f64)>> = HashMap::new();
        let mut stored = 0usize;
        for (remaining, paths) in stage {
            // Exact most / least probable ways to finish from this node.
            let (hi, lo) = bounds.get(j, &remaining, &cols, &lf, &mut work);
            if work > max_work || bounds.0.len() > MAX_STORED {
                return None;
            }
            // Σ over all completions of Π 1/x! = m! / (Π R_i! Π C_j!).
            let m: u64 = remaining.iter().sum();
            let mass = lf.get(m)
                - remaining.iter().map(|&x| lf.get(x)).sum::<f64>()
                - rest_cols.iter().map(|&x| lf.get(x)).sum::<f64>();
            let mut expand = Vec::new();
            for (past, w) in paths {
                if k + past + hi <= cut {
                    p_total = log_add(p_total, w + k + mass);
                } else if k + past + lo > cut {
                    // no completion is as extreme as the observed table
                } else {
                    expand.push((past, w));
                }
            }
            if expand.is_empty() {
                continue;
            }
            // Expand one column: every way to split cols[j] across the rows.
            let mut x = vec![0u64; r];
            split(&remaining, cols[j], 0, &mut x, &mut |alloc: &[u64]| {
                work += expand.len();
                let step: f64 = -alloc.iter().map(|&v| lf.get(v)).sum::<f64>();
                let mut key: Vec<u64> = remaining.iter().zip(alloc).map(|(a, b)| a - b).collect();
                key.sort_unstable();
                let bucket = next.entry(key).or_default();
                for &(past, w) in &expand {
                    let p = past + step;
                    let q = (p * 1e9).round() as i64;
                    match bucket.get_mut(&q) {
                        Some(e) => e.1 = log_add(e.1, w + step),
                        None => {
                            bucket.insert(q, (p, w + step));
                            stored += 1;
                        }
                    }
                }
            });
            if work > max_work || stored > MAX_STORED {
                return None;
            }
        }
        stage = next.into_iter().map(|(key, b)| (key, b.into_values().collect())).collect();
    }
    // After the last column every surviving path is one complete table.
    for (_, paths) in stage {
        for (past, w) in paths {
            if k + past <= cut {
                p_total = log_add(p_total, w + k);
            }
        }
    }
    Some(p_total.exp().min(1.0))
}

/// Exact longest / shortest remaining path through the network, cached per
/// node (column index, sorted remaining row totals): the largest and smallest
/// Σ −ln x! over every way to fill the remaining columns.
#[derive(Default)]
struct Bounds(HashMap<(usize, Vec<u64>), (f64, f64)>);

impl Bounds {
    fn get(
        &mut self,
        j: usize,
        rows: &[u64],
        cols: &[u64],
        lf: &LnFact,
        work: &mut usize,
    ) -> (f64, f64) {
        if j == cols.len() {
            return (0.0, 0.0);
        }
        if let Some(&b) = self.0.get(&(j, rows.to_vec())) {
            return b;
        }
        // The last column is forced: it takes whatever is left in each row.
        if j == cols.len() - 1 {
            let v = -rows.iter().map(|&x| lf.get(x)).sum::<f64>();
            self.0.insert((j, rows.to_vec()), (v, v));
            return (v, v);
        }
        let (mut hi, mut lo) = (f64::NEG_INFINITY, f64::INFINITY);
        let mut children = Vec::new();
        let mut x = vec![0u64; rows.len()];
        split(rows, cols[j], 0, &mut x, &mut |alloc: &[u64]| {
            let step: f64 = -alloc.iter().map(|&v| lf.get(v)).sum::<f64>();
            let mut key: Vec<u64> = rows.iter().zip(alloc).map(|(a, b)| a - b).collect();
            key.sort_unstable();
            children.push((step, key));
        });
        *work += children.len();
        for (step, key) in children {
            let (h, l) = self.get(j + 1, &key, cols, lf, work);
            hi = hi.max(step + h);
            lo = lo.min(step + l);
        }
        self.0.insert((j, rows.to_vec()), (hi, lo));
        (hi, lo)
    }
}

/// Call `f` with every split of `total` into `caps.len()` parts, part i ≤ caps[i].
fn split(caps: &[u64], total: u64, i: usize, x: &mut Vec<u64>, f: &mut impl FnMut(&[u64])) {
    if i == caps.len() - 1 {
        if total <= caps[i] {
            x[i] = total;
            f(x);
        }
        return;
    }
    let room: u64 = caps[i + 1..].iter().sum();
    let lo = total.saturating_sub(room);
    let hi = caps[i].min(total);
    for v in lo..=hi {
        x[i] = v;
        split(caps, total - v, i + 1, x, f);
    }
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
    let r = table.len();
    let c = table[0].len();
    let rows: Vec<u64> = table.iter().map(|row| row.iter().sum()).collect();
    let n: u64 = rows.iter().sum();
    let lf = LnFact::new(n as usize);
    // Only Σ −ln x! varies between tables with the same margins.
    let stat = |t: &[u64]| -t.iter().map(|&x| lf.get(x)).sum::<f64>();
    let obs = stat(&table.iter().flatten().copied().collect::<Vec<_>>());
    let cut = obs + (1.0 + 1e-7f64).ln();

    // Column label of each person, shuffled; the first rows[0] go to row 0, etc.
    let mut people: Vec<usize> = (0..c)
        .flat_map(|j| {
            std::iter::repeat(j).take(table.iter().map(|row| row[j]).sum::<u64>() as usize)
        })
        .collect();
    let mut rng = SplitMix64(seed);
    let mut cells = vec![0u64; r * c];
    let mut hits = 0u32;
    for _ in 0..b {
        // Fisher–Yates shuffle
        for i in (1..people.len()).rev() {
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
    fn new(n: usize) -> Self {
        let mut v = Vec::with_capacity(n + 1);
        v.push(0.0);
        for k in 1..=n {
            v.push(v[k - 1] + (k as f64).ln());
        }
        Self(v)
    }
    fn get(&self, k: u64) -> f64 {
        self.0[k as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Brute force over all tables with the given margins (small tables only).
    fn brute(table: &[Vec<u64>]) -> f64 {
        let r = table.len();
        let c = table[0].len();
        let rows: Vec<u64> = table.iter().map(|x| x.iter().sum()).collect();
        let cols: Vec<u64> = (0..c).map(|j| table.iter().map(|x| x[j]).sum()).collect();
        let n: u64 = rows.iter().sum();
        let lf = LnFact::new(n as usize);
        let k = rows.iter().map(|&x| lf.get(x)).sum::<f64>()
            + cols.iter().map(|&x| lf.get(x)).sum::<f64>()
            - lf.get(n);
        let lp = |t: &Vec<Vec<u64>>| k - t.iter().flatten().map(|&x| lf.get(x)).sum::<f64>();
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
                for v in 0..=row_left.min(col_left) {
                    t[i][j] = v;
                    if i == r - 1 && v != col_left {
                        continue;
                    }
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
