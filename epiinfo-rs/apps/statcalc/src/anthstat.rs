//! One visit, assessed offline with the selected publisher's reference.
use eframe::egui;
use epi_data::Date;
use epi_stats::anthstat::{
    cdc::{self, CdcSeries},
    who2006_published, who2007, Indicator, Missing, Position, Score, Sex, Visit,
};

#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum Reference {
    #[default]
    Who2006,
    Who2007,
    Cdc2000,
    Nchs1977,
}
impl Reference {
    fn name(self) -> &'static str {
        match self {
            Self::Who2006 => "WHO 2006",
            Self::Who2007 => "WHO 2007",
            Self::Nchs1977 => "NCHS 1977/78 (historical)",
            Self::Cdc2000 => "CDC 2000",
        }
    }
}
#[derive(Default, PartialEq, Eq)]
enum AgeUnit {
    #[default]
    Months,
    Days,
    Dates,
}

#[derive(Default)]
pub struct Panel {
    reference: Reference,
    female: Option<bool>,
    unit: AgeUnit,
    age: String,
    birth: String,
    date: String,
    imperial: bool,
    position: Option<bool>,
    oedema: bool,
    weight: String,
    height: String,
    head: String,
    arm: String,
    triceps: String,
    subscapular: String,
}
fn number(text: &str, factor: f64) -> Option<f64> {
    text.trim().parse::<f64>().ok().filter(|n| n.is_finite() && *n > 0.).map(|n| n * factor)
}
type Row = (&'static str, Result<Score, Missing>);

impl Panel {
    pub fn example() -> Self {
        Self {
            female: Some(false),
            age: "9".into(),
            weight: "9.7".into(),
            reference: Reference::Cdc2000,
            position: Some(false),
            height: "72".into(),
            ..Default::default()
        }
    }

    fn visit(&self) -> Visit {
        let days = match self.unit {
            AgeUnit::Dates => Date::parse(&self.date)
                .zip(Date::parse(&self.birth))
                .map(|(v, b)| f64::from(v.days) - f64::from(b.days)),
            AgeUnit::Days => self.age.trim().parse().ok(),
            AgeUnit::Months => self.age.trim().parse::<f64>().ok().map(|n| n * 30.4375),
        };
        let length = if self.imperial { 2.54 } else { 1. };
        Visit {
            sex: self.female.map(|f| if f { Sex::Girl } else { Sex::Boy }),
            age_days: days,
            kg: number(&self.weight, if self.imperial { 0.45359237 } else { 1. }),
            cm: number(&self.height, length),
            position: self.position.map(|standing| {
                if standing {
                    Position::Standing
                } else {
                    Position::Recumbent
                }
            }),
            oedema: self.oedema,
            head_cm: number(&self.head, length),
            arm_cm: number(&self.arm, length),
            triceps_mm: number(&self.triceps, 1.),
            subscapular_mm: number(&self.subscapular, 1.),
        }
    }

    fn results(&self) -> Vec<Row> {
        use Indicator::*;
        let v = self.visit();
        if self.reference == Reference::Who2006 {
            return [
                ("Weight for age", WeightForAge),
                ("Length/height for age", HeightForAge),
                ("Weight for length/height", WeightForSize),
                ("BMI for age", BmiForAge),
                ("Head circumference", HeadForAge),
                ("Arm circumference", ArmForAge),
                ("Triceps skinfold", TricepsForAge),
                ("Subscapular skinfold", SubscapularForAge),
            ]
            .into_iter()
            .map(|(name, i)| (name, who2006_published(v, i)))
            .collect();
        }
        let Some(sex) = v.sex else {
            return vec![("Visit", Err(Missing::Sex))];
        };
        if self.reference == Reference::Nchs1977 {
            let age = v.age_days.map(|d| d / 30.4375);
            let mut rows = Vec::new();
            let mut add = |name,
                           metric,
                           measurement: Option<f64>,
                           key: Option<f64>,
                           missing_key,
                           weight_based| {
                use epi_stats::anthstat::enter;
                let result = (|| {
                    if weight_based && v.oedema {
                        return Err(Missing::Oedema);
                    }
                    let x = measurement.ok_or(Missing::Measurement)?;
                    let key = key.ok_or(missing_key)?;
                    let z = enter::score("NCHS 1977", metric, x, key, sex)
                        .map_err(|_| Missing::Table)?
                        .ok_or(Missing::OutsideReference)?;
                    Ok(Score {
                        z,
                        percentile: enter::percentile(z).ok_or(Missing::OutsideReference)?,
                        flagged: false,
                        adjusted_cm: None,
                    })
                })();
                rows.push((name, result));
            };
            add("Weight for age", "WtAge", v.kg, age, Missing::Age, true);
            if let Some(standing) = self.position {
                let (age_name, age_metric, size_name, size_metric) = if standing {
                    ("Height for age", "HtAge", "Weight for height", "WtHt")
                } else {
                    ("Length for age", "LgthAge", "Weight for length", "WtLgth")
                };
                add(age_name, age_metric, v.cm, age, Missing::Age, false);
                add(size_name, size_metric, v.kg, v.cm, Missing::Measurement, true);
            }
            return rows;
        }
        let Some(age) = v.age_days.map(|d| d / 30.4375) else {
            return vec![("Visit", Err(Missing::Age))];
        };
        let bmi = v.kg.zip(v.cm).map(|(kg, cm)| kg / (cm / 100.).powi(2));
        if self.reference == Reference::Who2007 {
            return [
                ("Weight for age", WeightForAge, v.kg),
                ("Height for age", HeightForAge, v.cm),
                ("BMI for age", BmiForAge, bmi),
            ]
            .into_iter()
            .map(|(name, i, x)| (name, who2007(sex, age, i, x.unwrap_or(f64::NAN), v.oedema)))
            .collect();
        }
        if !(0.0..=240.).contains(&age) {
            return vec![("Visit", Err(Missing::OutsideReference))];
        }
        let mut rows = vec![];
        let mut add = |name, series, x: Option<f64>, weight_based| {
            let result = if weight_based && v.oedema {
                Err(Missing::Oedema)
            } else {
                x.ok_or(Missing::Measurement)
                    .and_then(|x| cdc::completed_month(series, sex, age, x))
            };
            rows.push((name, result));
        };
        if age < 36. {
            add("Infant weight for age", CdcSeries::InfantWeight, v.kg, true);
            add("Head circumference", CdcSeries::Head, v.head_cm, false);
            if self.position == Some(false) {
                add("Length for age", CdcSeries::Length, v.cm, false);
            }
        }
        if age >= 24. {
            add("Child weight for age", CdcSeries::ChildWeight, v.kg, true);
            if self.position == Some(true) {
                add("Stature for age", CdcSeries::Stature, v.cm, false);
                add("BMI for age", CdcSeries::Bmi, bmi, true);
            }
        }
        if let Some(standing) = self.position {
            let series =
                if standing { CdcSeries::WeightForStature } else { CdcSeries::WeightForLength };
            let result = if v.oedema {
                Err(Missing::Oedema)
            } else {
                v.cm.zip(v.kg)
                    .ok_or(Missing::Measurement)
                    .and_then(|(cm, kg)| cdc::at(series, sex, cm, kg))
            };
            rows.push((if standing { "Weight for stature" } else { "Weight for length" }, result));
        }
        rows
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.heading("Nutritional anthropometry");
        ui.horizontal_wrapped(|ui| {
            ui.label("Reference");
            for r in
                [Reference::Who2006, Reference::Who2007, Reference::Cdc2000, Reference::Nchs1977]
            {
                ui.selectable_value(&mut self.reference, r, r.name());
            }
        });
        ui.horizontal(|ui| {
            ui.label("Sex");
            ui.selectable_value(&mut self.female, Some(false), "Male");
            ui.selectable_value(&mut self.female, Some(true), "Female");
        });
        ui.horizontal(|ui| {
            ui.label("Age");
            ui.selectable_value(&mut self.unit, AgeUnit::Months, "Months");
            ui.selectable_value(&mut self.unit, AgeUnit::Days, "Days");
            ui.selectable_value(&mut self.unit, AgeUnit::Dates, "Dates");
        });
        let input = |ui: &mut egui::Ui, label: &str, v: &mut String| {
            ui.horizontal(|ui| {
                ui.label(label);
                ui.add(egui::TextEdit::singleline(v).desired_width(115.));
            });
        };
        match self.unit {
            AgeUnit::Dates => {
                input(ui, "Date of birth (YYYY-MM-DD)", &mut self.birth);
                input(ui, "Visit date (YYYY-MM-DD)", &mut self.date);
            }
            AgeUnit::Days => input(ui, "Age in days", &mut self.age),
            AgeUnit::Months => input(ui, "Age in months", &mut self.age),
        }
        ui.horizontal(|ui| {
            ui.label("Measurements");
            ui.selectable_value(&mut self.imperial, false, "kg / cm");
            ui.selectable_value(&mut self.imperial, true, "lb / in");
        });
        input(ui, if self.imperial { "Weight (lb)" } else { "Weight (kg)" }, &mut self.weight);
        let length = if self.imperial { "in" } else { "cm" };
        input(ui, &format!("Length/height ({length})"), &mut self.height);
        ui.horizontal(|ui| {
            ui.label("Measured");
            ui.selectable_value(&mut self.position, None, "Unknown");
            ui.selectable_value(&mut self.position, Some(false), "Recumbent");
            ui.selectable_value(&mut self.position, Some(true), "Standing");
        });
        ui.checkbox(&mut self.oedema, "Oedema present");
        if matches!(self.reference, Reference::Who2006 | Reference::Cdc2000) {
            input(ui, &format!("Head circumference ({length})"), &mut self.head);
            if self.reference == Reference::Who2006 {
                input(ui, &format!("Arm circumference ({length})"), &mut self.arm);
                input(ui, "Triceps skinfold (mm)", &mut self.triceps);
                input(ui, "Subscapular skinfold (mm)", &mut self.subscapular);
            }
        }
        ui.separator();
        ui.heading(self.reference.name());
        let rows = self.results();
        if let Some(cm) = rows.iter().find_map(|(_, r)| r.as_ref().ok()?.adjusted_cm) {
            if self.visit().cm != Some(cm) {
                ui.label(format!("Adjusted length/height: {cm:.2} cm"));
            }
        }
        egui::Grid::new("anthstat_results").striped(true).show(ui, |ui| {
            for heading in ["Indicator", "z-score", "Percentile", "Plausibility"] {
                ui.strong(heading);
            }
            ui.end_row();
            for (name, result) in rows {
                ui.label(name);
                match result {
                    Ok(score) => {
                        let (z, p, status) = display(&score);
                        ui.label(z);
                        ui.label(p);
                        ui.label(if self.reference == Reference::Nchs1977 {
                            "Not assessed"
                        } else {
                            status
                        });
                    }
                    Err(reason) => {
                        ui.label(reason.message());
                    }
                }
                ui.end_row();
            }
        });
    }
}
fn display(s: &Score) -> (String, String, &'static str) {
    (
        format!("{:.2}", s.z),
        format!("{:.2}", s.percentile),
        if s.flagged { "Flagged" } else { "Within limits" },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn historical_weight_for_height_needs_no_age() {
        let mut p = Panel {
            reference: Reference::Nchs1977,
            female: Some(false),
            position: Some(true),
            height: "65".into(),
            weight: "7.5".into(),
            ..Default::default()
        };
        assert!(matches!(p.results()[0].1, Err(Missing::Age)));
        assert_eq!(p.results()[2].1.as_ref().unwrap().percentile, 50.);
        p.oedema = true;
        assert!(matches!(p.results()[2].1, Err(Missing::Oedema)));
        p.oedema = false;
        p.height = "64.9".into();
        assert!(matches!(p.results()[2].1, Err(Missing::OutsideReference)));
    }

    #[test]
    fn display_matches_cdc_example_in_pounds() {
        let mut panel = Panel::example();
        panel.imperial = true;
        panel.weight = (9.7 / 0.45359237f64).to_string();
        let rows = panel.results();
        let score = rows[0].1.as_ref().unwrap();
        assert_eq!(display(score).0, "0.21");
        assert_eq!(score.percentile.round(), 58.);
    }

    #[test]
    fn school_age_display_matches_oracle_and_directs_younger_visits_to_who2006() {
        let fixture = include_str!("../../../crates/epi-stats/tests/anthstat/who2007.tsv");
        let c: Vec<_> = fixture
            .lines()
            .skip(1)
            .map(|r| r.split('\t').collect::<Vec<_>>())
            .find(|r| r[0] == "1" && r[1] == "61.25" && r[4] == "n")
            .unwrap();
        let mut panel = Panel {
            reference: Reference::Who2007,
            female: Some(false),
            age: c[1].into(),
            height: c[2].into(),
            weight: c[3].into(),
            ..Default::default()
        };
        let rows = panel.results();
        assert_eq!(
            display(rows[0].1.as_ref().unwrap()).0,
            format!("{:.2}", c[7].parse::<f64>().unwrap())
        );
        panel.age = "60".into();
        assert!(panel.results()[0].1.as_ref().unwrap_err().message().contains("WHO 2006"));
    }

    #[test]
    fn display_uses_original_visit_units_and_who_fixture() {
        let p = Panel {
            reference: Reference::Who2006,
            female: Some(false),
            unit: AgeUnit::Dates,
            birth: "2020-01-01".into(),
            date: "2020-06-29".into(),
            height: "65".into(),
            weight: "7".into(),
            position: Some(true),
            ..Default::default()
        };
        let fixture = include_str!("../../../crates/epi-stats/tests/anthstat/young-standing.tsv")
            .lines()
            .nth(1)
            .unwrap();
        let expected: Vec<_> = fixture.split('\t').collect();
        let rows = p.results();
        for (index, col) in [(1, 7), (2, 8), (3, 9)] {
            assert_eq!(display(rows[index].1.as_ref().unwrap()).0, expected[col]);
        }
        assert_eq!(p.height, "65");
    }
}
