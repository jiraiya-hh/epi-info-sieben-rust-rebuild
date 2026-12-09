//! Kaplan–Meier survival and tests comparing groups (Analysis KMSURVIVAL).
//!
//! Replaces `StatisticsRepository/EIKaplanMeierSurvival.vb` and `logrank2`
//! in `EICoxGraph.vb`: the product-limit survival table for each group, and
//! the log-rank and Wilcoxon (Gehan–Breslow, weights = number at risk) tests.
//!
//! Additions to Epi Info: Greenwood standard errors with limits on the log
//! scale (R's `survfit` default) and the median survival time.

use crate::dist::{chi2_sf, normal_quantile};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KmRow {
    pub time: f64,
    pub at_risk: f64,
    pub failures: f64,
    pub censored: f64,
    pub survival: f64,
    /// Greenwood standard error of the survival probability.
    pub se: f64,
    pub lower: f64,
    pub upper: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct KmCurve {
    /// One row per distinct time (failures or censorings).
    pub rows: Vec<KmRow>,
    pub n: f64,
    pub failures: f64,
    /// The first time survival falls to 0.5 or below (midway to the next
    /// failure time when it equals 0.5 exactly, as R does); `None` if it never does.
    pub median: Option<f64>,
}

/// Product-limit estimate for one group. `event[i]` is true for a failure,
/// false for a censored record.
pub fn kaplan_meier(time: &[f64], event: &[bool], confidence: f64) -> KmCurve {
    let mut idx: Vec<usize> = (0..time.len()).collect();
    idx.sort_by(|&a, &b| time[a].total_cmp(&time[b]));
    let z = normal_quantile(0.5 + confidence / 2.0);
    let (mut s, mut green) = (1.0_f64, 0.0_f64);
    let mut at_risk = time.len() as f64;
    let mut rows = Vec::new();
    let mut i = 0;
    while i < idx.len() {
        let t = time[idx[i]];
        let (mut d, mut c) = (0.0, 0.0);
        while i < idx.len() && time[idx[i]] == t {
            if event[idx[i]] {
                d += 1.0
            } else {
                c += 1.0
            }
            i += 1;
        }
        if d > 0.0 {
            s *= (at_risk - d) / at_risk;
            green += if at_risk > d { d / (at_risk * (at_risk - d)) } else { f64::INFINITY };
        }
        let (se, lower, upper) = if s > 0.0 && green.is_finite() {
            let h = green.sqrt();
            (s * h, s * (-z * h).exp(), (s * (z * h).exp()).min(1.0))
        } else {
            (f64::NAN, f64::NAN, f64::NAN) // survival 0: Greenwood is infinite
        };
        rows.push(KmRow {
            time: t,
            at_risk,
            failures: d,
            censored: c,
            survival: s,
            se,
            lower,
            upper,
        });
        at_risk -= d + c;
    }
    let failures = rows.iter().map(|r| r.failures).sum();
    let events: Vec<&KmRow> = rows.iter().filter(|r| r.failures > 0.0).collect();
    let median = events.iter().position(|r| r.survival <= 0.5 + 1e-12).map(|k| {
        if (events[k].survival - 0.5).abs() < 1e-12 {
            // flat at exactly 0.5: midway to the next failure time
            events.get(k + 1).map_or(events[k].time, |nx| (events[k].time + nx.time) / 2.0)
        } else {
            events[k].time
        }
    });
    KmCurve { rows, n: time.len() as f64, failures, median }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroupTest {
    pub statistic: f64,
    pub df: f64,
    pub p: f64,
}

/// Log-rank and Wilcoxon (Gehan–Breslow) tests of equal survival across
/// groups `group[i]` in `0..groups`; `None` with fewer than two groups.
pub fn compare(
    time: &[f64],
    event: &[bool],
    group: &[usize],
    groups: usize,
) -> Option<(GroupTest, GroupTest)> {
    // groups with no records take no part (as in R's survdiff)
    let mut present: Vec<usize> = group.to_vec();
    present.sort_unstable();
    present.dedup();
    if present.len() < groups {
        let remap: Vec<usize> =
            group.iter().map(|k| present.binary_search(k).expect("present")).collect();
        return compare(time, event, &remap, present.len());
    }
    if groups < 2 {
        return None;
    }
    let g = groups - 1; // the last group is dropped (its O − E is implied)
    let mut idx: Vec<usize> = (0..time.len()).collect();
    idx.sort_by(|&a, &b| time[a].total_cmp(&time[b]));
    let mut risk = vec![0.0; groups];
    for &k in group {
        risk[k] += 1.0;
    }
    let mut u = [vec![0.0; g], vec![0.0; g]]; // O − E: log-rank, Wilcoxon
    let mut v = [vec![vec![0.0; g]; g], vec![vec![0.0; g]; g]];
    let mut i = 0;
    while i < idx.len() {
        let t = time[idx[i]];
        let mut d = vec![0.0; groups];
        let mut left = vec![0.0; groups];
        while i < idx.len() && time[idx[i]] == t {
            let k = group[idx[i]];
            if event[idx[i]] {
                d[k] += 1.0;
            }
            left[k] += 1.0;
            i += 1;
        }
        let n: f64 = risk.iter().sum();
        let dt: f64 = d.iter().sum();
        if dt > 0.0 {
            let var_f = if n > 1.0 { dt * (n - dt) / (n * n * (n - 1.0)) } else { 0.0 };
            for (w, weight) in [(0, 1.0), (1, n)] {
                for a in 0..g {
                    u[w][a] += weight * (d[a] - risk[a] * dt / n);
                    for b in 0..g {
                        let delta = if a == b { n } else { 0.0 };
                        v[w][a][b] += weight * weight * risk[a] * (delta - risk[b]) * var_f;
                    }
                }
            }
        }
        for k in 0..groups {
            risk[k] -= left[k];
        }
    }
    let stat = |w: usize| {
        let x = crate::logistic::solve(&v[w], &u[w])
            .map_or(f64::NAN, |s| s.iter().zip(&u[w]).map(|(a, b)| a * b).sum());
        GroupTest { statistic: x, df: g as f64, p: chi2_sf(x, g as f64) }
    };
    Some((stat(0), stat(1)))
}

/// A Cox model's results. Same layout as logistic regression: for each
/// term, `odds_ratio`/`lower`/`upper` hold the **hazard ratio** and its
/// Wald limits; there is no constant.
pub type CoxFit = crate::logistic::LogisticFit;

/// Cox proportional-hazards regression (Analysis COXPH), Breslow's method
/// for tied times as in Epi Info's `BreslowLikelihood`
/// (`EICoxLikelihood.vb`), equal to R `coxph(ties = "breslow")`.
/// `strata[i]`, if given, fits a stratified model (separate baseline hazard
/// per stratum). `n` counts records; the score and likelihood-ratio tests
/// compare with all coefficients 0.
pub fn cox(
    time: &[f64],
    event: &[bool],
    x: &[Vec<f64>],
    names: &[String],
    strata: Option<&[usize]>,
    confidence: f64,
) -> Result<CoxFit, crate::logistic::FitError> {
    cox_weighted(time, event, x, None, names, strata, confidence)
}

/// As [`cox`], with frequency (case) weights, as R's `coxph(weights = )`.
pub fn cox_weighted(
    time: &[f64],
    event: &[bool],
    x: &[Vec<f64>],
    weights: Option<&[f64]>,
    names: &[String],
    strata: Option<&[usize]>,
    confidence: f64,
) -> Result<CoxFit, crate::logistic::FitError> {
    cox_extended(time, event, x, weights, names, strata, confidence, None)
}

/// The extended Cox model (time-dependent covariates, as Analysis COXPH's
/// `term :time function:`). `g(t)` gives one multiplier per column of `x`
/// at event time `t`: column `a` enters the risk set at `t` as
/// `x[i][a] * g(t)[a]` (1 for ordinary columns). Same as R
/// `coxph(..., tt = function(x, t, ...) x * g(t), ties = "breslow")`.
#[allow(clippy::too_many_arguments)]
pub fn cox_extended(
    time: &[f64],
    event: &[bool],
    x: &[Vec<f64>],
    weights: Option<&[f64]>,
    names: &[String],
    strata: Option<&[usize]>,
    confidence: f64,
    g: Option<&dyn Fn(f64) -> Vec<f64>>,
) -> Result<CoxFit, crate::logistic::FitError> {
    let wt = |i: usize| weights.map_or(1.0, |w| w[i]);
    use crate::logistic::{invert, newton, solve, FitError, LogisticFit, Term};
    let n = time.len();
    let k = names.len();
    if n == 0 || k == 0 {
        return Err(FitError::NoData);
    }
    if !event.iter().any(|&e| e) {
        return Err(FitError::OutcomeConstant);
    }
    let st = |i: usize| strata.map_or(0, |s| s[i]);
    // by stratum, then time descending: risk sets accumulate as we go
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| st(a).cmp(&st(b)).then(time[b].total_cmp(&time[a])));

    // time-dependent: g at each distinct event time, computed once
    let gtab: Option<Vec<(f64, Vec<f64>)>> = g.map(|g| {
        let mut ts: Vec<f64> = (0..n).filter(|&i| event[i]).map(|i| time[i]).collect();
        ts.sort_by(f64::total_cmp);
        ts.dedup();
        ts.into_iter().map(|t| (t, g(t))).collect()
    });
    let eval_tv =
        |b: &[f64], derivs: bool, gt: &[(f64, Vec<f64>)]| -> (f64, Vec<f64>, Vec<Vec<f64>>) {
            let (mut ll, mut g, mut h) = (0.0, vec![0.0; k], vec![vec![0.0; k]; k]);
            for (t, gm) in gt {
                let mut ss: Vec<usize> =
                    (0..n).filter(|&i| event[i] && time[i] == *t).map(st).collect();
                ss.sort_unstable();
                ss.dedup();
                for s in ss {
                    let risk: Vec<usize> =
                        (0..n).filter(|&i| st(i) == s && time[i] >= *t).collect();
                    let z: Vec<Vec<f64>> = risk
                        .iter()
                        .map(|&i| x[i].iter().zip(gm).map(|(a, c)| a * c).collect())
                        .collect();
                    let eta: Vec<f64> =
                        z.iter().map(|zi| zi.iter().zip(b).map(|(a, c)| a * c).sum()).collect();
                    let m = eta.iter().copied().fold(f64::MIN, f64::max);
                    let (mut s0, mut s1, mut s2) = (0.0, vec![0.0; k], vec![vec![0.0; k]; k]);
                    let mut d = 0.0;
                    for (r_i, &i) in risk.iter().enumerate() {
                        let r = wt(i) * (eta[r_i] - m).exp();
                        s0 += r;
                        if derivs {
                            for a in 0..k {
                                s1[a] += r * z[r_i][a];
                                for c in 0..=a {
                                    s2[a][c] += r * z[r_i][a] * z[r_i][c];
                                }
                            }
                        }
                        if event[i] && time[i] == *t {
                            d += wt(i);
                            ll += wt(i) * (eta[r_i] - m);
                            if derivs {
                                for a in 0..k {
                                    g[a] += wt(i) * z[r_i][a];
                                }
                            }
                        }
                    }
                    ll -= d * s0.ln();
                    if derivs {
                        for a in 0..k {
                            g[a] -= d * s1[a] / s0;
                            for c in 0..=a {
                                h[a][c] += d * (s2[a][c] / s0 - s1[a] * s1[c] / (s0 * s0));
                            }
                        }
                    }
                }
            }
            for a in 0..k {
                for c in a + 1..k {
                    h[a][c] = h[c][a];
                }
            }
            (ll, g, h)
        };
    let eval_ph = |b: &[f64], derivs: bool| -> (f64, Vec<f64>, Vec<Vec<f64>>) {
        let eta: Vec<f64> = (0..n).map(|i| x[i].iter().zip(b).map(|(a, c)| a * c).sum()).collect();
        let m = eta.iter().copied().fold(f64::MIN, f64::max);
        let (mut ll, mut g, mut h) = (0.0, vec![0.0; k], vec![vec![0.0; k]; k]);
        let mut j = 0;
        while j < n {
            // one stratum
            let s = st(order[j]);
            let (mut s0, mut s1, mut s2) = (0.0, vec![0.0; k], vec![vec![0.0; k]; k]);
            while j < n && st(order[j]) == s {
                let t = time[order[j]];
                // everyone tied at t joins the risk set first
                let start = j;
                while j < n && st(order[j]) == s && time[order[j]] == t {
                    let i = order[j];
                    let r = wt(i) * (eta[i] - m).exp();
                    s0 += r;
                    if derivs {
                        for a in 0..k {
                            s1[a] += r * x[i][a];
                            for c in 0..=a {
                                s2[a][c] += r * x[i][a] * x[i][c];
                            }
                        }
                    }
                    j += 1;
                }
                let deaths: Vec<usize> =
                    order[start..j].iter().copied().filter(|&i| event[i]).collect();
                if deaths.is_empty() {
                    continue;
                }
                let d: f64 = deaths.iter().map(|&i| wt(i)).sum();
                ll += deaths.iter().map(|&i| wt(i) * (eta[i] - m)).sum::<f64>() - d * s0.ln();
                if derivs {
                    for a in 0..k {
                        g[a] +=
                            deaths.iter().map(|&i| wt(i) * x[i][a]).sum::<f64>() - d * s1[a] / s0;
                        for c in 0..=a {
                            h[a][c] += d * (s2[a][c] / s0 - s1[a] * s1[c] / (s0 * s0));
                        }
                    }
                }
            }
        }
        for a in 0..k {
            for c in a + 1..k {
                h[a][c] = h[c][a];
            }
        }
        (ll, g, h)
    };
    let eval = |b: &[f64], derivs: bool| match &gtab {
        Some(gt) => eval_tv(b, derivs, gt),
        None => eval_ph(b, derivs),
    };
    let loglik = |b: &[f64]| eval(b, false).0;
    let grad_info = |b: &[f64]| {
        let (_, g, h) = eval(b, true);
        (g, h)
    };
    let b0 = vec![0.0; k];
    let (ll0, g0, h0) = eval(&b0, true);
    if invert(&h0).is_none() {
        return Err(FitError::Singular);
    }
    let (b, ll, mut converged, iterations) = newton(b0, ll0, &loglik, &grad_info);
    let (_, h) = grad_info(&b);
    let cov = invert(&h).unwrap_or_else(|| {
        converged = false;
        vec![vec![f64::NAN; k]; k]
    });
    let z_crit = normal_quantile(0.5 + confidence / 2.0);
    let terms = (0..k)
        .map(|j| {
            let se = cov[j][j].abs().sqrt();
            let z = b[j] / se;
            Term {
                name: names[j].clone(),
                coef: b[j],
                se,
                z,
                p: 2.0 * crate::dist::normal_sf(z.abs()),
                odds_ratio: b[j].exp(),
                lower: (b[j] - z_crit * se).exp(),
                upper: (b[j] + z_crit * se).exp(),
            }
        })
        .collect();
    let df = k as f64;
    let lr = -2.0 * (ll0 - ll);
    let score = solve(&h0, &g0).map_or(f64::NAN, |s| s.iter().zip(&g0).map(|(a, c)| a * c).sum());
    Ok(LogisticFit {
        terms,
        converged,
        iterations,
        log_likelihood: ll,
        log_likelihood_null: ll0,
        likelihood_ratio: (lr, df, chi2_sf(lr, df)),
        score: (score, df, chi2_sf(score, df)),
        n,
    })
}
