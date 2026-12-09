//! Age in months or measured size in centimetres and the 5th, 50th and 95th percentiles in measurement units.
use super::{cdc, enter, who2006_tables, who2007_tables, Missing, Sex};

pub const REFERENCES: [&str; 4] = ["WHO 2006", "WHO 2007", "CDC 2000", "NCHS 1977/78"];

pub fn indicators(reference: &str) -> &'static [&'static str] {
    match reference {
        "WHO 2006" => &[
            "Weight (kg)",
            "Length/height (cm)",
            "BMI (kg/m²)",
            "Head circumference (cm)",
            "Arm circumference (cm)",
            "Triceps skinfold (mm)",
            "Subscapular skinfold (mm)",
            "Weight for length (kg)",
            "Weight for height (kg)",
        ],
        "WHO 2007" => &["Weight (kg)", "Height (cm)", "BMI (kg/m²)"],
        "CDC 2000" => &[
            "Infant weight (kg)",
            "Child weight (kg)",
            "Length (cm)",
            "Height (cm)",
            "Head circumference (cm)",
            "BMI (kg/m²)",
            "Weight for length (kg)",
            "Weight for height (kg)",
        ],
        "NCHS 1977/78" => &[
            "Weight (kg)",
            "Length (cm)",
            "Height (cm)",
            "Weight for length (kg)",
            "Weight for height (kg)",
        ],
        _ => &[],
    }
}

pub fn size_axis(indicator: &str) -> Option<&'static str> {
    match indicator {
        "Weight for length (kg)" => Some("Recumbent length (cm)"),
        "Weight for height (kg)" => Some("Standing height (cm)"),
        _ => None,
    }
}

pub fn percentiles(reference: &str, indicator: &str, sex: Sex) -> Result<Vec<[f64; 4]>, Missing> {
    use cdc::CdcSeries::*;
    if !indicators(reference).contains(&indicator) {
        return Err(Missing::OutsideReference);
    }
    let rows = match reference {
        "NCHS 1977/78" => {
            let metric = match indicator {
                "Weight (kg)" => "WtAge",
                "Length (cm)" => "LgthAge",
                "Weight for height (kg)" => "WtHt",
                "Weight for length (kg)" => "WtLgth",
                _ => "HtAge",
            };
            let mut rows = enter::nchs_percentiles(metric, sex).ok_or(Missing::Table)?;
            rows.retain(|r| match metric {
                "WtHt" => (65.0..=137.).contains(&r[0]),
                "WtLgth" => (49.0..=100.).contains(&r[0]),
                "LgthAge" => (0.0..=23.).contains(&r[0]),
                "HtAge" => (24.0..=119.).contains(&r[0]),
                _ => (0.0..=119.).contains(&r[0]),
            });
            return Ok(rows);
        }
        "CDC 2000" => cdc::rows(
            match indicator {
                "Weight for length (kg)" => WeightForLength,
                "Weight for height (kg)" => WeightForStature,
                "Infant weight (kg)" => InfantWeight,
                "Child weight (kg)" => ChildWeight,
                "Length (cm)" => Length,
                "Height (cm)" => Stature,
                "Head circumference (cm)" => Head,
                _ => Bmi,
            },
            sex,
        )?,
        _ => {
            let series = match indicator {
                "Weight for length (kg)" => "wfl",
                "Weight for height (kg)" => "wfh",
                "Weight (kg)" => "wfa",
                "Length/height (cm)" => "lhfa",
                "Height (cm)" => "hfa",
                "BMI (kg/m²)" if reference == "WHO 2007" => "bmi",
                "BMI (kg/m²)" => "bfa",
                "Head circumference (cm)" => "hcfa",
                "Arm circumference (cm)" => "acfa",
                "Triceps skinfold (mm)" => "tsfa",
                _ => "ssfa",
            };
            let sex = match sex {
                Sex::Boy => "boys",
                Sex::Girl => "girls",
            };
            let tables =
                if reference == "WHO 2006" { who2006_tables()? } else { who2007_tables()? };
            tables.get(format!("{series}-{sex}").as_str()).ok_or(Missing::Table)?
        }
    };
    Ok(rows
        .iter()
        .map(|&[age, l, m, s]| {
            let value = |z: f64| {
                if l == 0. {
                    m * (s * z).exp()
                } else {
                    m * (1. + l * s * z).powf(1. / l)
                }
            };
            let months = if reference == "WHO 2006" && size_axis(indicator).is_none() {
                age / 30.4375
            } else {
                age
            };
            [months, value(-1.6448536269514722), m, value(1.6448536269514722)]
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_curves_have_ordered_coordinates_and_percentiles() {
        for reference in REFERENCES {
            for &indicator in indicators(reference) {
                for sex in [Sex::Girl, Sex::Boy] {
                    let rows = percentiles(reference, indicator, sex).unwrap();
                    assert!(rows.len() > 1);
                    assert!(rows.windows(2).all(|r| r[0][0] < r[1][0]), "{reference} {indicator}");
                    assert!(
                        rows.iter().all(|r| r[1] > 0. && r[1] < r[2] && r[2] < r[3]),
                        "{reference} {indicator}"
                    );
                }
            }
        }
        for (reference, indicator, sex, age, median) in [
            ("WHO 2006", "Weight (kg)", Sex::Girl, 0., 3.2322),
            ("WHO 2007", "Height (cm)", Sex::Boy, 61., 110.2647),
            ("NCHS 1977/78", "Weight for height (kg)", Sex::Boy, 65., 7.5),
        ] {
            let first = percentiles(reference, indicator, sex).unwrap()[0];
            assert_eq!((first[0], first[2]), (age, median));
        }
        // First male row of CDC's wtageinf.csv, P5, P50 and P95 in kg.
        let first = percentiles("CDC 2000", "Infant weight (kg)", Sex::Boy).unwrap()[0];
        for (v, want) in first.into_iter().zip([0., 2.52690402, 3.530203168, 4.34029274]) {
            assert!((v - want).abs() < 1e-7);
        }
    }
}
