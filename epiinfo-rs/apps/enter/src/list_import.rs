//! Preview and append choices in the field draft. The normal Save field action writes them.
use crate::design::{parse_code_table, Draft};
use eframe::egui;
use epi_data::project::{comment_code, FieldType};
use std::collections::HashSet;
use std::path::Path;

pub struct Import {
    headers: Vec<String>,
    rows: Vec<Vec<String>>,
    targets: Vec<String>,
    columns: Vec<usize>,
}

impl Import {
    pub fn open(path: &Path, draft: &Draft) -> Result<Self, String> {
        let (headers, rows) = epi_data::excel::list_rows(path).map_err(|e| e.to_string())?;
        if headers.is_empty() || rows.is_empty() {
            return Err("The file needs a heading row and at least one entry".into());
        }
        let targets = match draft.kind {
            FieldType::Codes => {
                parse_code_table(&draft.choices).into_iter().next().unwrap_or_else(|| {
                    let mut names = headers.clone();
                    names[0] = draft.name.clone();
                    names
                })
            }
            FieldType::CommentLegal => vec!["Code".into(), "Meaning".into()],
            _ => vec!["Choice".into()],
        };
        let columns = targets
            .iter()
            .enumerate()
            .map(|(i, t)| {
                headers
                    .iter()
                    .position(|h| h.eq_ignore_ascii_case(t))
                    .unwrap_or(i.min(headers.len() - 1))
            })
            .collect();
        Ok(Self { headers, rows, targets, columns })
    }

    fn selected(&self, row: &[String]) -> Vec<String> {
        self.columns.iter().map(|&i| row.get(i).cloned().unwrap_or_default()).collect()
    }

    fn merge(
        &self,
        draft: &Draft,
        form: Option<&epi_data::project::Form>,
    ) -> Result<String, String> {
        let codes = draft.kind == FieldType::Codes;
        let mut lines: Vec<String> = if codes {
            parse_code_table(&draft.choices).iter().map(|r| r.join("\t")).collect()
        } else {
            draft.choices.lines().map(str::to_string).collect()
        };
        if codes && lines.is_empty() {
            lines.push(self.targets.join("\t"));
        }
        let key = |s: &str| {
            if draft.kind == FieldType::CommentLegal {
                comment_code(s).trim().to_lowercase()
            } else {
                s.trim().to_lowercase()
            }
        };
        // The same parent code can gain another child in a cascading list.
        // For a plain lookup, keep the first mapping for each existing code.
        let list_columns: Vec<_> = self
            .targets
            .iter()
            .enumerate()
            .skip(1)
            .filter(|(_, target)| {
                form.and_then(|f| f.field(target)).is_some_and(|f| {
                    matches!(
                        f.def.kind,
                        FieldType::Codes | FieldType::LegalValues | FieldType::CommentLegal
                    )
                })
            })
            .map(|(i, _)| i)
            .collect();
        let row_key = |line: &str| -> Vec<String> {
            if !codes {
                return vec![key(line)];
            }
            let cells: Vec<_> = line.split('\t').collect();
            std::iter::once(0)
                .chain(list_columns.iter().copied())
                .map(|i| cells.get(i).unwrap_or(&"").trim().to_lowercase())
                .collect()
        };
        let mut seen: HashSet<Vec<String>> =
            lines.iter().skip(usize::from(codes)).map(|s| row_key(s)).collect();
        for (i, row) in self.rows.iter().enumerate() {
            let cells = self.selected(row);
            if cells.iter().all(String::is_empty) {
                continue;
            }
            if cells[0].is_empty() || cells.iter().any(|c| c.contains(['\n', '\r', '\t'])) {
                return Err(format!("Check row {} for an empty choice or a line break", i + 2));
            }
            let value = match draft.kind {
                FieldType::Codes => cells.join("\t"),
                FieldType::CommentLegal if self.columns[0] != self.columns[1] => {
                    format!("{}- {}", cells[0], cells[1])
                }
                _ => cells[0].clone(),
            };
            if draft.kind == FieldType::CommentLegal && !value.contains('-') {
                return Err(format!("Choose a meaning column for code {}", cells[0]));
            }
            if seen.insert(row_key(&value)) {
                lines.push(value);
            }
        }
        Ok(lines.join("\n"))
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        draft: &mut Draft,
        form: &epi_data::project::Form,
        message: &mut String,
    ) -> bool {
        ui.heading("Load choices");
        for (i, (name, col)) in self.targets.iter().zip(&mut self.columns).enumerate() {
            ui.horizontal(|ui| {
                ui.label(name);
                egui::ComboBox::from_id_salt(("list-column", i))
                    .selected_text(&self.headers[*col])
                    .show_ui(ui, |ui| {
                        for (j, h) in self.headers.iter().enumerate() {
                            ui.selectable_value(col, j, h);
                        }
                    });
            });
        }
        ui.label("Preview");
        egui::Grid::new("choices-preview").striped(true).show(ui, |ui| {
            for row in self.rows.iter().take(5) {
                for s in self.selected(row) {
                    ui.label(s);
                }
                ui.end_row();
            }
        });
        if ui.button("Add to choices").clicked() {
            match self.merge(draft, Some(form)) {
                Ok(text) => {
                    draft.choices = text;
                    *message = "Choices added. Save the field to keep them.".into();
                    return true;
                }
                Err(e) => *message = e,
            }
        }
        ui.label(message.as_str());
        ui.button("Cancel").clicked()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reload_keeps_old_rows_and_literal_codes() {
        let path =
            std::env::temp_dir().join(format!("choices-{}.csv", epi_data::project::new_guid()));
        std::fs::write(&path, "Name,ID\nChanged,001\nNew,NA\nNew,NA\n").unwrap();
        let mut draft = Draft::new_field();
        draft.kind = FieldType::Codes;
        draft.choices = "ID\tName\n002\tEarlier\n001\tOld".into();
        let import = Import::open(&path, &draft).unwrap();
        draft.choices = import.merge(&draft, None).unwrap();
        assert_eq!(draft.choices, "ID\tName\n002\tEarlier\n001\tOld\nNA\tNew");
        assert_eq!(import.merge(&draft, None).unwrap(), draft.choices);
        std::fs::remove_file(path).unwrap();
    }
}
