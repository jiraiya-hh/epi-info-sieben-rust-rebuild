//! Editable starting forms for a clinic.
use epi_data::project::{FieldDef, FieldType::*, Project, RuleKind::*};
use epi_data::DataError;

fn codes(field: &mut FieldDef, rows: &[&str]) {
    field.code_table = rows.iter().map(|row| row.split('|').map(str::to_owned).collect()).collect();
}

pub fn install(project: &mut Project) -> Result<(), DataError> {
    let patients = project.add_form("Patients")?;
    let visits = project.add_form("Visits")?;
    let other = "Other / new village";
    for (form, fields) in [
        (
            &patients,
            vec![
                ("PatientID", "Patient ID", Uppercase),
                ("PatientName", "Patient name", Text),
                ("Sex", "Sex", CommentLegal),
                ("RegistrationDate", "Registration date", Date),
                ("DateOfBirth", "Date of birth, if known", Date),
                ("AgeValue", "Reported age", Number),
                ("AgeUnit", "Age in", LegalValues),
                ("AgeYears", "Age at registration (years)", Number),
                ("AgeMonths", "Age at registration (months)", Number),
                ("HeadVillage", "Head village", Codes),
                ("SubVillage", "Sub-village", Codes),
                ("Village", "Village", Codes),
                ("VillageID", "Village ID", Text),
                ("NewVillage", "New village name", Text),
                ("Visits", "Visits", Related),
            ],
        ),
        (
            &visits,
            vec![
                ("VisitDate", "Visit date", Date),
                ("ChiefComplaint", "Chief complaint", Multiline),
                ("ClinicalDiagnosis", "Clinical diagnosis", Multiline),
                ("DiagnosisCode", "Diagnosis code", Codes),
                ("DiagnosisName", "Diagnosis name", Text),
                ("FollowUpDate", "Follow-up date", Date),
                ("Notes", "Notes", Multiline),
            ],
        ),
    ] {
        // Create targets before connecting the Codes tables, keeping the entry order.
        let mut linked = Vec::new();
        for (name, prompt, kind) in fields {
            let mut field = FieldDef::new(name, prompt, kind);
            field.required = matches!(name, "PatientID" | "VisitDate" | "RegistrationDate");
            field.read_only = matches!(name, "VillageID" | "DiagnosisName");
            match name {
                "PatientID" => field.unique = true,
                "AgeValue" => field.lower = Some("0".into()),
                "Sex" => field.choices = vec!["M- Male".into(), "F- Female".into()],
                "AgeUnit" => field.choices = vec!["Years".into(), "Months".into(), "Days".into()],
                "Visits" => field.related = Some("Visits".into()),
                "HeadVillage" => codes(
                    &mut field,
                    &[
                        "HeadVillage|SubVillage",
                        "North|Hill",
                        "South|Valley",
                        "North|Other / new village",
                        "South|Other / new village",
                        "Other / new village|Other / new village",
                    ],
                ),
                "SubVillage" => codes(
                    &mut field,
                    &[
                        "SubVillage|Village",
                        "Hill|Pine",
                        "Valley|River",
                        "Hill|Other / new village",
                        "Valley|Other / new village",
                        "Other / new village|Other / new village",
                    ],
                ),
                "Village" => codes(
                    &mut field,
                    &["Village|VillageID", "Pine|V001", "River|V002", "Other / new village|Other"],
                ),
                "DiagnosisCode" => codes(
                    &mut field,
                    &["DiagnosisCode|DiagnosisName", "A09|Gastroenteritis", "J00|Common cold"],
                ),
                _ => {}
            }
            if kind == Codes {
                let mut placeholder = field.clone();
                placeholder.code_table =
                    vec![vec![name.into()], vec![field.code_table[1][0].clone()]];
                let saved = project.add_field(&form.name, form.pages[0].page_id, &placeholder)?;
                linked.push((saved.field_id, field));
            } else {
                project.add_field(&form.name, form.pages[0].page_id, &field)?;
            }
        }
        for (id, field) in linked {
            let current = project.form(&form.name)?;
            let mut field = field;
            field.top = current.field(&field.name).unwrap().def.top;
            project.update_field(&current, id, &field)?;
        }
    }
    let patients = project.form("Patients")?;
    let visits = project.form("Visits")?;
    let unknown =
        format!("HeadVillage = \"{other}\" OR SubVillage = \"{other}\" OR Village = \"{other}\"");
    project.set_rule(&patients, "NewVillage", ShowIf, Some((&unknown, "")))?;
    project.set_rule(&patients, "RegistrationDate", Default, Some(("SYSTEMDATE", "")))?;
    let area = format!("IIF({unknown}, \"Other\", IIF(Village = (.), (.), VillageID))");
    project.set_rule(&patients, "VillageID", Calculate, Some((&area, "")))?;
    for (name, unit, reported) in [
        ("AgeYears", "YEARS", "IIF(AgeUnit = \"Years\", TRUNC(AgeValue), IIF(AgeUnit = \"Months\", TRUNC(AgeValue / 12), TRUNC(AgeValue / 365.25)))"),
        ("AgeMonths", "MONTHS", "IIF(AgeUnit = \"Years\", TRUNC(AgeValue * 12), IIF(AgeUnit = \"Months\", TRUNC(AgeValue), TRUNC(AgeValue / 30.4375)))"),
    ] {
        let expr = format!("IIF(DateOfBirth = (.), IIF(AgeUnit = (.), (.), {reported}), {unit}(DateOfBirth, RegistrationDate))");
        project.set_rule(&patients, name, Calculate, Some((&expr, "")))?;
    }
    project.set_rule(&visits, "VisitDate", Default, Some(("SYSTEMDATE", "")))?;
    project.set_rule(
        &visits,
        "FollowUpDate",
        Check,
        Some(("FollowUpDate >= VisitDate", "Follow-up must be on or after the visit date.")),
    )?;
    Ok(())
}
