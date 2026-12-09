//! Complex sample (survey) estimates: Analysis CSFREQ, CSTABLES, CSMEANS.
//!
//! Replaces `StatisticsRepository/EICSTables.vb` and `EICSMeans.vb` (Epi
//! Info's CSAMPLE): weighted proportions, means and 2 x 2 measures with
//! Taylor-series (linearization) standard errors for a stratified cluster
//! sample, primary sampling units (PSUs) drawn with replacement. Limits use
//! Student's t with df = number of PSUs − number of strata (1.96 with one
//! PSU), as Epi Info. The same design in R:
//! `svydesign(ids = ~psu, strata = ~stratum, weights = ~w)`.
//!
//! A stratum with a single PSU adds nothing to the variance (Epi Info; R's
//! `survey.lonely.psu = "certainty"`).

use crate::dist::t_quantile_upper;

/// The sample design, one entry per record: weight, stratum and PSU (any
/// numbering; PSUs are taken within their stratum).
#[derive(Debug, Clone, Copy)]
pub struct Design<'a> {
    pub weight: &'a [f64],
    pub stratum: &'a [usize],
    pub psu: &'a [usize],
}

/// An estimate with its linearized standard error and limits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Estimate {
    pub value: f64,
    pub se: f64,
    pub lower: f64,
    pub upper: f64,
}

impl<'a> Design<'a> {
    pub fn n(&self) -> usize {
        self.weight.len()
    }

    /// (PSUs, strata) counted over the whole sample.
    pub fn sizes(&self) -> (usize, usize) {
        let mut pairs: Vec<(usize, usize)> =
            self.stratum.iter().copied().zip(self.psu.iter().copied()).collect();
        pairs.sort_unstable();
        pairs.dedup();
        let mut strata: Vec<usize> = self.stratum.to_vec();
        strata.sort_unstable();
        strata.dedup();
        (pairs.len(), strata.len())
    }

    /// Degrees of freedom for the limits: PSUs − strata.
    pub fn df(&self) -> usize {
        let (p, s) = self.sizes();
        p.saturating_sub(s)
    }

    /// The limits' multiplier: t(df) for the confidence level, or 1.96 when
    /// there is only one PSU (as Epi Info).
    pub fn multiplier(&self, confidence: f64) -> f64 {
        let (p, _) = self.sizes();
        if p <= 1 || self.df() == 0 {
            1.96
        } else {
            t_quantile_upper((1.0 - confidence) / 2.0, self.df() as f64)
        }
    }

    /// Variance of a total Σ zᵢ: Σ_h n_h/(n_h − 1) Σ_a (z_ha − z̄_h)², with
    /// z_ha the PSU sums in stratum h.
    pub fn variance_of_total(&self, z: &[f64]) -> f64 {
        let mut idx: Vec<usize> = (0..z.len()).collect();
        idx.sort_by_key(|&i| (self.stratum[i], self.psu[i]));
        let mut var = 0.0;
        let mut i = 0;
        while i < idx.len() {
            let h = self.stratum[idx[i]];
            let mut sums: Vec<f64> = Vec::new();
            while i < idx.len() && self.stratum[idx[i]] == h {
                let a = self.psu[idx[i]];
                let mut s = 0.0;
                while i < idx.len() && self.stratum[idx[i]] == h && self.psu[idx[i]] == a {
                    s += z[idx[i]];
                    i += 1;
                }
                sums.push(s);
            }
            let nh = sums.len() as f64;
            if nh > 1.0 {
                let mean = sums.iter().sum::<f64>() / nh;
                var += nh / (nh - 1.0) * sums.iter().map(|s| (s - mean).powi(2)).sum::<f64>();
            }
        }
        var
    }

    fn estimate(&self, value: f64, z: &[f64], confidence: f64) -> Estimate {
        let se = self.variance_of_total(z).sqrt();
        let m = self.multiplier(confidence);
        Estimate { value, se, lower: value - m * se, upper: value + m * se }
    }
}

/// Weighted mean of `y` over the records in `domain` (a ratio estimator:
/// a proportion when y is 0/1), with its linearized SE.
pub fn mean(y: &[f64], domain: &[bool], d: &Design, confidence: f64) -> Option<Estimate> {
    let (t, ty) = (0..d.n())
        .filter(|&i| domain[i])
        .fold((0.0, 0.0), |(t, ty), i| (t + d.weight[i], ty + d.weight[i] * y[i]));
    if t <= 0.0 {
        return None;
    }
    let m = ty / t;
    let z: Vec<f64> =
        (0..d.n()).map(|i| if domain[i] { d.weight[i] * (y[i] - m) / t } else { 0.0 }).collect();
    Some(d.estimate(m, &z, confidence))
}

/// Weighted mean of `y` in `a` minus that in `b` (CSMEANS "Difference").
pub fn mean_difference(
    y: &[f64],
    a: &[bool],
    b: &[bool],
    d: &Design,
    confidence: f64,
) -> Option<Estimate> {
    let tot = |dom: &[bool]| {
        (0..d.n())
            .filter(|&i| dom[i])
            .fold((0.0, 0.0), |(t, ty), i| (t + d.weight[i], ty + d.weight[i] * y[i]))
    };
    let ((ta, tya), (tb, tyb)) = (tot(a), tot(b));
    if ta <= 0.0 || tb <= 0.0 {
        return None;
    }
    let (ma, mb) = (tya / ta, tyb / tb);
    let z: Vec<f64> = (0..d.n())
        .map(|i| {
            let mut v = 0.0;
            if a[i] {
                v += d.weight[i] * (y[i] - ma) / ta;
            }
            if b[i] {
                v -= d.weight[i] * (y[i] - mb) / tb;
            }
            v
        })
        .collect();
    Some(d.estimate(ma - mb, &z, confidence))
}

/// One row of a complex-sample frequency table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FreqRow {
    /// Records (unweighted).
    pub count: usize,
    /// Sum of weights.
    pub weighted: f64,
    /// Percent with SE and limits, in percent.
    pub percent: Estimate,
    /// Epi Info's design effect: variance ÷ [p(1 − p)/(n − 1)]; NaN when
    /// it cannot be formed.
    pub deff: f64,
}

/// Percent of the domain's weight in each category `cat[i]` (0..ncat);
/// records with `cat[i] = None` (missing) are left out.
pub fn freq(
    cat: &[Option<usize>],
    ncat: usize,
    domain: &[bool],
    d: &Design,
    confidence: f64,
) -> Vec<FreqRow> {
    let used: Vec<bool> = (0..d.n()).map(|i| domain[i] && cat[i].is_some()).collect();
    let n_dom = used.iter().filter(|&&u| u).count();
    (0..ncat)
        .map(|k| {
            let y: Vec<f64> = cat.iter().map(|c| if *c == Some(k) { 1.0 } else { 0.0 }).collect();
            let count = (0..d.n()).filter(|&i| used[i] && cat[i] == Some(k)).count();
            let weighted: f64 =
                (0..d.n()).filter(|&i| used[i] && cat[i] == Some(k)).map(|i| d.weight[i]).sum();
            let e = mean(&y, &used, d, confidence).unwrap_or(Estimate {
                value: f64::NAN,
                se: f64::NAN,
                lower: f64::NAN,
                upper: f64::NAN,
            });
            let p = e.value;
            let srs = p * (1.0 - p) / (n_dom as f64 - 1.0);
            let deff = if srs > 0.0 && srs.is_finite() { e.se * e.se / srs } else { f64::NAN };
            FreqRow {
                count,
                weighted,
                percent: Estimate {
                    value: 100.0 * e.value,
                    se: 100.0 * e.se,
                    lower: 100.0 * e.lower,
                    upper: 100.0 * e.upper,
                },
                deff,
            }
        })
        .collect()
}

/// Measures of a weighted 2 x 2 table: exposure `exposed[i]` (Some(true)
/// = exposed), outcome `ill[i]` (Some(true) = ill); records missing either
/// are left out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TwoByTwoSurvey {
    /// Weighted cells a (exposed ill), b (exposed well), c, d.
    pub cells: [f64; 4],
    /// Odds ratio with SE (of the OR) and limits from log OR.
    pub odds_ratio: Option<Estimate>,
    /// Risk ratio with SE (of the RR) and limits from log RR.
    pub risk_ratio: Option<Estimate>,
    /// Risk difference in percent.
    pub risk_difference: Option<Estimate>,
}

pub fn two_by_two(
    exposed: &[Option<bool>],
    ill: &[Option<bool>],
    d: &Design,
    confidence: f64,
) -> TwoByTwoSurvey {
    let n = d.n();
    let e1: Vec<bool> = (0..n).map(|i| exposed[i] == Some(true) && ill[i].is_some()).collect();
    let e0: Vec<bool> = (0..n).map(|i| exposed[i] == Some(false) && ill[i].is_some()).collect();
    let y: Vec<f64> = ill.iter().map(|v| if *v == Some(true) { 1.0 } else { 0.0 }).collect();
    let sum =
        |f: &dyn Fn(usize) -> bool| (0..n).filter(|&i| f(i)).map(|i| d.weight[i]).sum::<f64>();
    let a = sum(&|i| e1[i] && y[i] == 1.0);
    let b = sum(&|i| e1[i] && y[i] == 0.0);
    let c = sum(&|i| e0[i] && y[i] == 1.0);
    let dd = sum(&|i| e0[i] && y[i] == 0.0);
    let (t1, t0) = (a + b, c + dd);
    let m = d.multiplier(confidence);
    let mut out = TwoByTwoSurvey {
        cells: [a, b, c, dd],
        odds_ratio: None,
        risk_ratio: None,
        risk_difference: None,
    };
    if t1 <= 0.0 || t0 <= 0.0 {
        return out;
    }
    let (p1, p0) = (a / t1, c / t0);
    // influence of each record on p1 and p0
    let u1: Vec<f64> =
        (0..n).map(|i| if e1[i] { d.weight[i] * (y[i] - p1) / t1 } else { 0.0 }).collect();
    let u0: Vec<f64> =
        (0..n).map(|i| if e0[i] { d.weight[i] * (y[i] - p0) / t0 } else { 0.0 }).collect();
    let se_of = |z: Vec<f64>| d.variance_of_total(&z).sqrt();
    if a > 0.0 && c > 0.0 {
        let rr = p1 / p0;
        let se_log = se_of((0..n).map(|i| u1[i] / p1 - u0[i] / p0).collect());
        out.risk_ratio = Some(Estimate {
            value: rr,
            se: rr * se_log,
            lower: (rr.ln() - m * se_log).exp(),
            upper: (rr.ln() + m * se_log).exp(),
        });
        let rd = p1 - p0;
        let se = se_of((0..n).map(|i| u1[i] - u0[i]).collect());
        out.risk_difference = Some(Estimate {
            value: 100.0 * rd,
            se: 100.0 * se,
            lower: 100.0 * (rd - m * se),
            upper: 100.0 * (rd + m * se),
        });
    }
    if a > 0.0 && b > 0.0 && c > 0.0 && dd > 0.0 {
        let or = (a * dd) / (b * c);
        let se_log =
            se_of((0..n).map(|i| u1[i] / (p1 * (1.0 - p1)) - u0[i] / (p0 * (1.0 - p0))).collect());
        out.odds_ratio = Some(Estimate {
            value: or,
            se: or * se_log,
            lower: (or.ln() - m * se_log).exp(),
            upper: (or.ln() + m * se_log).exp(),
        });
    }
    out
}
