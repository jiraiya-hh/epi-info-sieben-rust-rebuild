//! Normal Q–Q points/lines and Shapiro–Wilk W/p against R's
//! `qqnorm`, `qqline` type-7 quartiles and `shapiro.test`.

use epi_stats::normality::{normal_qq, shapiro};

fn numbers(s: &str) -> Vec<f64> {
	s.split_whitespace().map(|v| v.parse().unwrap()).collect()
}

fn close(got: f64, want: f64) -> bool {
	(got - want).abs() <= 5e-12 * want.abs().max(1e-12)
}

#[test]
fn matches_r() {
	let mut rows = 0;
	for line in include_str!("fixtures/normality_r.csv").lines().skip(1) {
		let f: Vec<&str> = line.split('|').collect();
		let x = if f[0] == "n5000" {
			(1..=5000).map(|i| (i as f64).sin() + i as f64 / 5000.0).collect()
		} else {
			numbers(f[1])
		};
		let got = shapiro(&x).unwrap();
		assert!(close(got.w, f[2].parse().unwrap()), "{} W: {:?}", f[0], got);
		assert!(close(got.p, f[3].parse().unwrap()), "{} p: {:?}", f[0], got);
		if !f[4].is_empty() {
			let qq = normal_qq(&x).unwrap();
			let want_x = numbers(f[4]);
			let want_y = numbers(f[5]);
			for (i, (&(x, y), (&wx, &wy))) in
				qq.points.iter().zip(want_x.iter().zip(&want_y)).enumerate()
			{
				assert!(
					close(x, wx) && close(y, wy),
					"{} point {i}: {:?}",
					f[0],
					(x, y)
				);
			}
			let want = (f[6].parse().unwrap(), f[7].parse().unwrap());
			assert!(
				close(qq.line.0, want.0) && close(qq.line.1, want.1),
				"{} line",
				f[0]
			);
		}
		rows += 1;
	}
	assert_eq!(rows, 7);
}

#[test]
fn unsupported_or_constant_samples_have_no_test() {
	assert!(shapiro(&[1.0, 2.0]).is_none());
	assert!(shapiro(&[2.0, 2.0, 2.0]).is_none());
	assert!(shapiro(&[1.0, f64::INFINITY, 2.0]).is_none());
	assert!(shapiro(&vec![1.0; 5001]).is_none());
}
