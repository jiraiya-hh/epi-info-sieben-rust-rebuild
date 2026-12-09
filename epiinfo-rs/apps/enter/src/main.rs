// a window program on Windows: no console window beside it
#![cfg_attr(windows, windows_subsystem = "windows")]
//! Epi Info Enter, rebuilt in Rust with egui: simple, fast data entry.
//!
//! Open a project (.db), pick a form, type. One clean column per page;
//! Tab moves between fields; moving to another record saves this one.
//! Keys: Ctrl+S save, Ctrl+N new record, Page Up / Page Down previous /
//! next record. Errors show in red under their field and stop the save.
//! What is entered reads straight into Analysis (READ {file.db}:Form).
//!
//!   epi-enter [project.db] [--form NAME] [--page N] [--design] [--theme light|dark] [--screenshot out.png]

use eframe::egui;
use epi_data::project::{comment_code, FieldType, Project};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

mod checkcode;
mod clinic;
mod design;
mod dictionary;
mod find;
mod list_import;
mod model;
mod pin;
mod printform;
mod recovery;
mod templates;
use design::{Action, Ask, Designer};
use model::{Entry, Position};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Enter,
    Design,
}

struct App {
    path: String,
    open_path: String,
    forms: Vec<String>,
    entry: Option<Entry>,
    status: String,
    mode: Mode,
    designer: Designer,
    /// Find records, open in place of the form page.
    find: Option<find::FindView>,
    /// A record left unsaved last time, offered back.
    offer: Option<recovery::Pending>,
    /// Keep a recovery copy of unsaved typing (off for screenshots/tests).
    recover_on: bool,
    pin: Option<pin::Picker>,
    /// What the recovery copy last held.
    kept: Option<Vec<String>>,
    /// Check code: the form, record and page last seen; the field with the
    /// cursor; the values last seen; messages waiting to be shown.
    cc_key: Option<(u64, usize)>,
    cc_focus: Option<usize>,
    /// The form whose Form Before last ran.
    cc_form_seen: Option<u64>,
    cc_choice: Option<usize>,
    running: Option<std::process::Child>,
    duplicates: Vec<find::Hit>,
    cc_dialogs: Vec<(String, String)>,
    /// The answer being typed for a check-code DIALOG question.
    cc_answer: String,
    /// A GOTO waiting until the message before it is acknowledged.
    cc_goto: Option<String>,
    /// The field a GOTO sent the cursor to, until the cursor is in it (only
    /// then can it be "left" again and run its After).
    cc_wait: Option<usize>,
    /// The frame a message appeared in (its key press must not close it).
    cc_dialog_frame: u64,
    /// A permanent removal waiting for Yes.
    confirm: Option<Confirm>,
    /// For a project with no forms: the new form's name.
    first_form: String,
    /// A shared project on a PostgreSQL server: the connect form.
    server: Server,
    /// The password for the server project open now (kept only in memory,
    /// never shown or saved).
    secret: Option<String>,
    /// A project open without forms (offered "New form").
    pending: Option<Project>,
    /// Import: the old project (.mdb) and its problem, if any.
    import_from: String,
    import_error: Option<String>,
    shot: Option<Screenshot>,
    /// The system's Open / Save window.
    files: epi_ui::files::FileWindow,
    /// Related forms opened from parent records, outermost first: where to
    /// come back to (form, its parent filter, record, button text).
    trail: Vec<Back>,
}

/// Where a shared project lives.
#[derive(Default)]
struct Server {
    host: String,
    port: String,
    database: String,
    user: String,
    password: String,
    error: Option<String>,
}

impl Server {
    /// The address without the password (shown, kept in the path box).
    fn url(&self) -> String {
        let host = self.host.trim();
        let port = self.port.trim();
        let user = self.user.trim();
        let at = if user.is_empty() { String::new() } else { format!("{user}@") };
        let hp = match (host.is_empty(), port.is_empty()) {
            (true, _) => String::new(),
            (false, true) => host.to_string(),
            (false, false) => format!("{host}:{port}"),
        };
        format!("postgresql://{at}{hp}/{}", self.database.trim())
    }
}

/// An address without its password (to show).
fn redact(url: &str) -> String {
    let Some(i) = url.find("://") else { return url.to_string() };
    let (scheme, rest) = url.split_at(i + 3);
    let end = rest.find('/').unwrap_or(rest.len());
    let (auth, path) = rest.split_at(end);
    match auth.split_once('@') {
        Some((user, host)) => {
            format!("{scheme}{}@{host}{path}", user.split(':').next().unwrap_or(user))
        }
        None => url.to_string(),
    }
}

/// An address with the password put in (percent-encoded).
fn with_password(url: &str, password: &str) -> String {
    let Some(i) = url.find("://") else { return url.to_string() };
    let (scheme, rest) = url.split_at(i + 3);
    let end = rest.find('/').unwrap_or(rest.len());
    let (auth, path) = rest.split_at(end);
    let enc: String = password
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    match auth.split_once('@') {
        Some((user, host)) => {
            format!("{scheme}{}:{enc}@{host}{path}", user.split(':').next().unwrap_or(user))
        }
        None => {
            let user =
                std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_default();
            format!("{scheme}{user}:{enc}@{auth}{path}")
        }
    }
}

struct Back {
    form: String,
    parent: Option<String>,
    record: String,
    title: String,
}

/// What a confirmation removes, for good.
#[derive(Debug, Clone, PartialEq)]
enum Confirm {
    Record,
    AllDeleted(usize),
    FieldData(i64, String, usize),
    Form(String),
    /// Closing with a field edit that cannot be saved yet (why).
    Unsaved(String),
}

impl Confirm {
    fn text(&self) -> String {
        match self {
            Confirm::Record => "Remove this record from the file for good? It cannot be restored.".into(),
            Confirm::AllDeleted(n) => format!("Remove the {n} record(s) marked deleted from the file for good? They cannot be restored."),
            Confirm::FieldData(_, name, n) => format!("Remove the field {name} and what was entered in it in {n} record(s)? This cannot be undone."),
            Confirm::Form(f) => format!("Remove the form {f} ({form}'s pages, fields and all its records)? This cannot be undone.", form = f),
            Confirm::Unsaved(why) => format!("The field you are editing is not saved: {why}. Close and lose this change?"),
        }
    }
}

struct Screenshot {
    path: PathBuf,
    frames: u32,
    requested: bool,
    done: Arc<AtomicBool>,
}

const DEMO: &str = "~/Documents/EpiInfo/demo.db";

/// A relative page offset from GOTO (`GOTO +1` / `GOTO -1`): the signed
/// number is added to the current 0-based page. Out of range stays put,
/// as CDC's next/previous page does at the first/last page.
fn goto_relative_page(pages: usize, current: usize, t: &str) -> Option<usize> {
    let n = match t.parse::<isize>() {
        Ok(n) if t.starts_with('+') || t.starts_with('-') => n,
        _ => return None,
    };
    let target = current as isize + n;
    (0..pages as isize).contains(&target).then_some(target as usize)
}

impl App {
    fn new(file: Option<String>, form: Option<String>, shot: Option<PathBuf>) -> App {
        let mut app = App {
            open_path: String::new(),
            path: file.clone().unwrap_or_default(),
            forms: Vec::new(),
            entry: None,
            status: "Open a project (.db), make a new one, or try the demo project.".into(),
            mode: Mode::Enter,
            designer: Designer::default(),
            find: None,
            offer: None,
            recover_on: false,
            pin: None,
            kept: None,
            cc_key: None,
            cc_focus: None,
            cc_form_seen: None,
            cc_choice: None,
            running: None,
            duplicates: Vec::new(),
            cc_dialogs: Vec::new(),
            cc_answer: String::new(),
            cc_goto: None,
            cc_wait: None,
            cc_dialog_frame: 0,
            confirm: None,
            first_form: "Cases".into(),
            server: Server { host: "localhost".into(), port: "5432".into(), ..Default::default() },
            secret: None,
            pending: None,
            import_from: String::new(),
            import_error: None,
            shot: shot.map(|path| Screenshot {
                path,
                frames: 0,
                requested: false,
                done: Arc::new(AtomicBool::new(false)),
            }),
            trail: Vec::new(),
            files: Default::default(),
        };
        if file.is_some() {
            app.open_project(form.as_deref());
        }
        app
    }

    fn resolved(&self) -> PathBuf {
        let p = epi_data::resolve(&std::env::current_dir().unwrap_or_default(), &self.path);
        match &self.secret {
            Some(pw) if epi_data::db::is_url(&self.path) && !pw.is_empty() => {
                PathBuf::from(with_password(&self.path, pw))
            }
            _ => p,
        }
    }

    fn open_project(&mut self, form: Option<&str>) {
        if !self.leave_design() {
            self.status = "Finish or discard the field being edited first.".into();
            return;
        }
        if !self.save_current() {
            self.path.clone_from(&self.open_path);
            return;
        }
        self.find = None;
        // an Epi Info 7 Access project (or its .prj) is brought in once, by Import
        let lower = self.path.trim().to_ascii_lowercase();
        if !epi_data::db::is_url(&self.path)
            && (lower.ends_with(".mdb") || lower.ends_with(".accdb") || lower.ends_with(".prj"))
        {
            self.import_from = self.path.clone();
            self.entry = None;
            self.status = "This is an Epi Info 7 project (.mdb, .accdb, .prj). Press Import to bring its forms and records in, once; then open the copy.".into();
            return;
        }
        self.trail.clear();
        self.pending = None;
        if !epi_data::db::is_url(&self.path) {
            self.secret = None;
        }
        match Project::open(&self.resolved()) {
            Ok(p) => {
                // tests leave the real recent list alone
                if !epi_data::db::is_url(&self.path) && !cfg!(test) {
                    epi_ui::recent::add(&self.resolved());
                }
                self.forms = p.form_names().unwrap_or_default();
                let pick = form.map(str::to_string).or_else(|| self.forms.first().cloned());
                match pick {
                    Some(f) => self.open_form_in(p, &f),
                    None => {
                        self.entry = None;
                        self.pending = Some(p);
                        self.status = "This project has no forms yet: make one below.".into();
                    }
                }
            }
            Err(e) => {
                self.entry = None;
                self.status = e.to_string();
            }
        }
    }

    fn open_form_in(&mut self, p: Project, form: &str) {
        match Entry::open(p, form) {
            Ok(e) => {
                self.open_path.clone_from(&self.path);
                self.status = format!("{}: {} records", e.form.name, e.records.len());
                self.entry = Some(e);
            }
            Err(e) => self.status = e.to_string(),
        }
    }

    /// A related-form button: save this record, open the linked records.
    fn open_related(&mut self, field: usize) {
        if !self.cc_flush() {
            return;
        }
        let Some(e) = &mut self.entry else { return };
        let Some(f) = e.form.fields.get(field) else { return };
        let (target, title) = (
            f.def.related.clone().unwrap_or_default(),
            if f.def.prompt.is_empty() { f.def.name.clone() } else { f.def.prompt.clone() },
        );
        let gid = match e.save_for_link() {
            Ok(Some(g)) => g,
            Ok(None) => {
                self.status = "Not saved: fix the fields marked in red first.".into();
                return;
            }
            Err(err) => {
                self.status = format!("Could not save: {err}");
                return;
            }
        };
        let back = Back {
            form: e.form.name.clone(),
            parent: e.parent.clone(),
            record: gid.clone(),
            title: format!("{} {}", e.form.name, e.position_text().to_lowercase()),
        };
        let e = self.entry.take().unwrap();
        let globals = e.globals();
        let parent_values = e.parent_values();
        let project = e.project;
        match Entry::open_with(project, &target, Some(gid)) {
            Ok(mut child) => {
                child.inherit_parent(parent_values);
                child.adopt_globals(&globals);
                self.status =
                    format!("{title}: {} record(s) for this {}", child.records.len(), back.form);
                self.trail.push(back);
                self.entry = Some(child);
            }
            Err(err) => {
                self.status = format!("Could not open {target}: {err}");
                self.trail.clear();
                // reopen the parent so nothing is lost
                if let Ok(p) = Project::open(&self.resolved()) {
                    self.open_form_in(p, &back.form);
                    if let Some(pe) = &mut self.entry {
                        pe.adopt_globals(&globals);
                    }
                }
            }
        }
    }

    /// Back from a related form to the record that opened it.
    fn go_back(&mut self) {
        if !self.save_current() {
            return;
        }
        let (Some(b), Some(e)) = (self.trail.pop(), self.entry.take()) else { return };
        let globals = e.globals();
        match Entry::open_with(e.project, &b.form, b.parent) {
            Ok(mut p) => {
                let _ = p.go_to_id(&b.record);
                p.adopt_globals(&globals);
                self.status = format!("Back to {}. {}", p.form.name, p.position_text());
                self.entry = Some(p);
            }
            Err(err) => self.status = format!("Could not go back: {err}"),
        }
    }

    /// Leave the Form Designer's current field: save it if it changed.
    /// false: it cannot be saved yet (the designer says why); stay.
    fn leave_design(&mut self) -> bool {
        match &mut self.entry {
            Some(e) if self.mode == Mode::Design => design::leave(e, &mut self.designer),
            _ => true,
        }
    }

    fn save_current(&mut self) -> bool {
        if !self.cc_flush() {
            return false;
        }
        if let Some(e) = &mut self.entry {
            match e.save() {
                Ok(true) => return true,
                Ok(false) => self.status = "Not saved: fix the fields marked in red.".into(),
                Err(err) => self.status = format!("Could not save: {err}"),
            }
            return false;
        }
        true
    }

    /// Run a move/save and report.
    fn act(&mut self, what: &str, f: impl FnOnce(&mut Entry) -> Result<bool, epi_data::DataError>) {
        // the field being typed in is finished first (its After block), as
        // Epi Info leaves the field before it saves or moves
        if !self.cc_flush() {
            return;
        }
        let Some(e) = &mut self.entry else { return };
        self.status = match f(e) {
            Ok(true) => format!("{what}. {}", e.position_text()),
            Ok(false) => "Not saved: fix the fields marked in red.".into(),
            Err(err) => format!("Problem: {err}"),
        };
    }

    /// The confirmation box for a permanent removal.
    fn confirm_window(&mut self, ctx: &egui::Context) {
        let Some(c) = self.confirm.clone() else { return };
        let (mut yes, mut no) = (false, false);
        let unsaved = matches!(c, Confirm::Unsaved(_));
        egui::Window::new(if unsaved { "Not saved" } else { "Delete for good?" })
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, -40.0])
            .show(ctx, |ui| {
                ui.set_max_width(420.0);
                ui.label(c.text());
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .button(
                            egui::RichText::new(if unsaved {
                                "Close without saving"
                            } else {
                                "Delete for good"
                            })
                            .color(ui.visuals().error_fg_color),
                        )
                        .clicked()
                    {
                        yes = true;
                    }
                    if ui.button(if unsaved { "Keep editing" } else { "Cancel" }).clicked()
                        || ui.input(|i| i.key_pressed(egui::Key::Escape))
                    {
                        no = true;
                    }
                });
            });
        if no {
            self.confirm = None;
        }
        if !yes {
            return;
        }
        self.confirm = None;
        if unsaved {
            // the person chose to lose the edit: forget it and close
            self.designer.original = None;
            self.designer.open(design::Draft::new_field());
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        let Some(e) = &mut self.entry else { return };
        let form_def = e.form.clone();
        let result = match &c {
            Confirm::Record => match e.at {
                Position::Record(i) => {
                    let g = e.records[i].global_id.clone();
                    e.project
                        .purge_record(&form_def, &g)
                        .map(|_| "Record removed for good".to_string())
                }
                Position::New => Ok(String::new()),
            },
            Confirm::AllDeleted(_) => e
                .project
                .purge_deleted(&form_def)
                .map(|n| format!("{n} deleted record(s) removed for good")),
            Confirm::FieldData(id, name, _) => {
                e.project.delete_field_and_data(&form_def, *id).map(|_| {
                    self.designer.open(design::Draft::new_field());
                    format!("Field {name} and its data removed")
                })
            }
            Confirm::Form(_) => {
                e.project.delete_form(&form_def).map(|_| format!("Form {} removed", form_def.name))
            }
            Confirm::Unsaved(_) => Ok(String::new()),
        };
        match result {
            Ok(m) => {
                self.status = m.clone();
                self.designer.message = m;
                if matches!(c, Confirm::Form(_)) {
                    // open another form of the project, if any
                    self.open_project(None);
                } else if let Some(e) = &mut self.entry {
                    let _ = e.reload();
                }
            }
            Err(err) => self.status = format!("Problem: {err}"),
        }
    }

    fn screenshot_step(&mut self, ctx: &egui::Context) {
        let Some(shot) = &mut self.shot else { return };
        if shot.done.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        shot.frames += 1;
        if shot.frames >= 8 && !shot.requested {
            shot.requested = true;
            let (path, done, ctx2) = (shot.path.clone(), shot.done.clone(), ctx.clone());
            ctx.request_screenshot(move |img| {
                let [w, h] = img.size;
                let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                match image::save_buffer(&path, &bytes, w as u32, h as u32, image::ColorType::Rgba8)
                {
                    Ok(()) => eprintln!("saved {}", path.display()),
                    Err(e) => eprintln!("could not save {}: {e}", path.display()),
                }
                done.store(true, Ordering::SeqCst);
                ctx2.request_repaint();
            });
        }
        ctx.request_repaint();
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.heading("Enter");
            ui.add_space(12.0);
            if ui.button("Open…").on_hover_text("Open a project (.db)").clicked() {
                self.files.show(
                    ui.ctx(),
                    "open",
                    "Open a project",
                    epi_ui::files::start_dir(&self.path),
                    epi_ui::files::PROJECT,
                    None,
                );
            }
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.path)
                    .hint_text("or type a path and press Enter")
                    .desired_width(260.0),
            );
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.open_project(None);
            }
            if ui
                .button("Demo project")
                .on_hover_text(format!("Make (or open) {DEMO}: a small outbreak form to try"))
                .clicked()
            {
                self.path = DEMO.into();
                let p = self.resolved();
                if !p.exists() {
                    if let Err(e) = model::create_demo(&p) {
                        self.status = format!("Could not make the demo: {e}");
                        return;
                    }
                }
                self.open_project(None);
            }
            if self.forms.len() > 1 {
                let current = self.entry.as_ref().map(|e| e.form.name.clone()).unwrap_or_default();
                let mut pick = current.clone();
                egui::ComboBox::from_id_salt("form").selected_text(&pick).show_ui(ui, |ui| {
                    for f in &self.forms {
                        ui.selectable_value(&mut pick, f.clone(), f);
                    }
                });
                if pick != current {
                    self.open_project(Some(&pick)); // also leaves any related-form trail
                }
            }
            if self.entry.is_some() {
                ui.separator();
                let before = self.mode;
                let mut to = self.mode;
                ui.selectable_value(&mut to, Mode::Enter, "Enter data");
                ui.selectable_value(&mut to, Mode::Design, "Design form");
                // design → entry: the field being edited is saved first
                if to != before && self.leave_design() && self.save_current() {
                    self.mode = to;
                }
                if self.mode != before {
                    // entering → design: keep what was typed; design → entry: pick up changes
                    if let Some(e) = &mut self.entry {
                        let _ = e.reload();
                    }
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                epi_ui::fonts::display_menu(ui);
            });
        });
    }

    fn record_bar(&mut self, ui: &mut egui::Ui) {
        let Some(e) = &self.entry else { return };
        let (pos, deleted, changed, n, name) = (
            e.position_text(),
            e.current_deleted(),
            e.changed(),
            e.records.len(),
            e.form.name.clone(),
        );
        if let Some(b) = self.trail.last() {
            let mut back = false;
            ui.horizontal(|ui| {
                back = ui
                    .button(format!("◀ Back to {}", b.form))
                    .on_hover_text("Save and return to the record that opened this form")
                    .clicked();
                ui.label(egui::RichText::new(format!("{name} of {}", b.title)).weak());
            });
            if back {
                self.go_back();
                return;
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new(&name).strong());
            ui.separator();
            if ui.button("⏮").on_hover_text("First record").clicked() && n > 0 {
                self.act("First record", |e| e.go(Position::Record(0)));
            }
            if ui.button("◀").on_hover_text("Previous record (Page Up)").clicked() {
                self.act("Previous record", Entry::previous);
            }
            ui.label(&pos);
            if ui.button("▶").on_hover_text("Next record (Page Down)").clicked() {
                self.act("Next record", Entry::next);
            }
            if ui.button("⏭").on_hover_text("Last record").clicked() && n > 0 {
                self.act("Last record", |e| e.go(Position::Record(e.records.len() - 1)));
            }
            ui.separator();
            if ui
                .selectable_label(self.find.is_some(), "Find…")
                .on_hover_text("Find records (Ctrl+F)")
                .clicked()
            {
                self.toggle_find();
            }
            // as Epi Info 7's Enter toolbar: this form in the other tools
            ui.menu_button("More", |ui| {
                let local = !epi_data::db::is_url(&self.path);
                let why = if local {
                    ""
                } else {
                    " (for a project file; on a server, open it from the Dashboard)"
                };
                if ui
                    .add_enabled(local, egui::Button::new("Dashboard"))
                    .on_hover_text(format!("Open this form in the Dashboard{why}"))
                    .clicked()
                {
                    self.open_in("Dashboard", &[]);
                }
                if ui
                    .add_enabled(local, egui::Button::new("Map"))
                    .on_hover_text(format!("Map this form's records{why}"))
                    .clicked()
                {
                    self.open_in("Map", &["--map"]);
                }
                if ui
                    .add_enabled(local, egui::Button::new("Line list"))
                    .on_hover_text(format!("All records in a table, in the Dashboard{why}"))
                    .clicked()
                {
                    self.open_in("Line list", &["--list"]);
                }
                ui.menu_button("Print", |ui| {
                    if ui.button("This record").clicked() {
                        self.print(false);
                        ui.close();
                    }
                    if ui.button("All records").clicked() {
                        self.print(true);
                        ui.close();
                    }
                });
            });
            if ui.button("New").on_hover_text("New record (Ctrl+N)").clicked() {
                self.act("New record", |e| e.go(Position::New));
            }
            if ui
                .add_enabled(changed, egui::Button::new("Save"))
                .on_hover_text("Save (Ctrl+S); moving to another record saves too")
                .clicked()
            {
                self.act("Saved", Entry::save);
            }
            let in_record = matches!(self.entry.as_ref().map(|e| e.at), Some(Position::Record(_)));
            let del_label = if deleted { "Restore" } else { "Delete" };
            if ui
                .add_enabled(in_record, egui::Button::new(del_label))
                .on_hover_text("Deleted records stay in the file and can be restored")
                .clicked()
            {
                self.act(if deleted { "Restored" } else { "Marked deleted" }, |e| {
                    e.toggle_deleted().map(|_| true)
                });
            }
            if deleted
                && ui
                    .button(
                        egui::RichText::new("Delete for good…").color(ui.visuals().error_fg_color),
                    )
                    .clicked()
            {
                self.confirm = Some(Confirm::Record);
            }
            let marked =
                self.entry.as_ref().map_or(0, |e| e.records.iter().filter(|r| r.deleted).count());
            if marked > 0 && ui.small_button(format!("Remove all deleted ({marked})…")).clicked()
            {
                self.confirm = Some(Confirm::AllDeleted(marked));
            }
            if changed {
                ui.label(
                    egui::RichText::new("● not saved").small().color(ui.visuals().warn_fg_color),
                );
            }
            if !changed && in_record {
                ui.label("Saved");
            }
            if deleted {
                ui.label(
                    egui::RichText::new("DELETED").strong().color(ui.visuals().error_fg_color),
                );
            }
        });
    }

    /// Open this form in the Dashboard (with `extra`: --map, --list).
    /// The record being typed is saved first, so it shows there too.
    fn open_in(&mut self, what: &str, extra: &[&str]) {
        if !self.save_current() {
            return;
        }
        let Some(e) = &self.entry else { return };
        let mut args: Vec<String> = extra.iter().map(|a| a.to_string()).collect();
        args.extend(["--form".to_string(), e.form.name.clone()]);
        if extra.contains(&"--map") {
            if let Some(&(la, lo)) = model::gps_pairs(&e.form).first() {
                args.extend([
                    "--points".to_string(),
                    format!("{},{}", e.form.fields[la].def.name, e.form.fields[lo].def.name),
                ]);
            }
        }
        args.push(self.resolved().display().to_string());
        self.status = match epi_ui::launch::launch("epi-dashboard", "Epi Info Dashboard", &args) {
            Ok(()) => format!(
                "Opening {} in the {}…",
                e.form.name,
                if what == "Dashboard" {
                    "Dashboard".to_string()
                } else {
                    format!("Dashboard ({})", what.to_lowercase())
                }
            ),
            Err(err) => err,
        };
    }

    /// Keep (or drop) the recovery copy of what is being typed. Called at
    /// the end of each frame, so it holds this frame's keystrokes.
    fn track_recovery(&mut self) {
        // while last time's record is being offered, leave its copy alone
        if !self.recover_on || self.offer.is_some() {
            return;
        }
        let typing = self.entry.as_ref().filter(|e| self.mode == Mode::Enter && e.changed());
        match typing {
            Some(e) => {
                if self.kept.as_ref() != Some(&e.buf) {
                    recovery::keep(&recovery::Pending {
                        project: self.open_path.clone(),
                        form: e.form.name.clone(),
                        record: match e.at {
                            Position::Record(i) => e.records.get(i).map(|r| r.global_id.clone()),
                            Position::New => None,
                        },
                        values: e
                            .form
                            .fields
                            .iter()
                            .zip(&e.buf)
                            .map(|(f, v)| (f.def.name.clone(), v.clone()))
                            .collect(),
                    });
                    self.kept = Some(e.buf.clone());
                }
            }
            None => {
                if self.kept.take().is_some() {
                    recovery::clear();
                }
            }
        }
    }

    /// Put last time's unsaved record back on the screen, not saved yet.
    fn restore(&mut self) {
        if !self.leave_design() || !self.save_current() {
            return;
        }
        let Some(p) = self.offer.take() else { return };
        self.mode = Mode::Enter;
        self.path = p.project.clone();
        self.open_project(Some(&p.form));
        let Some(e) = &mut self.entry else {
            self.status = format!("Could not open {} to restore the record. It is kept; try again after opening the project.", p.project);
            self.offer = Some(p);
            return;
        };
        if !e.form.name.eq_ignore_ascii_case(&p.form) {
            self.status = format!(
                "The form {} is not in this project any more; the record could not be restored.",
                p.form
            );
            recovery::clear();
            return;
        }
        // the record itself; if it was removed meanwhile, as a new one
        let there =
            p.record.as_ref().and_then(|g| e.records.iter().position(|r| &r.global_id == g));
        let note = match (there, &p.record) {
            (Some(i), _) => e.go(Position::Record(i)).map(|_| ""),
            (None, Some(_)) => {
                e.go(Position::New).map(|_| " (its record was removed, so it is a new record now)")
            }
            (None, None) => e.go(Position::New).map(|_| ""),
        };
        match note {
            Ok(note) => {
                for (name, v) in &p.values {
                    if let Some(i) = e.form.fields.iter().position(|f| &f.def.name == name) {
                        e.buf[i] = v.clone();
                    }
                }
                self.kept = None;
                self.status =
                    format!("Restored what you were typing{note}. Check it, then press Save.");
            }
            Err(err) => self.status = format!("Could not restore: {err}"),
        }
    }

    /// The offer, above everything else until answered.
    fn offer_bar(&mut self, ui: &mut egui::Ui) {
        let Some(p) = &self.offer else { return };
        let file = std::path::Path::new(&p.project)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| p.project.clone());
        let what = if p.record.is_some() { "changes to a record" } else { "a new record" };
        let (mut restore, mut discard) = (false, false);
        egui::Frame::group(ui.style()).fill(ui.visuals().faint_bg_color).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "Enter closed before {what} in {} ({file}) was saved.",
                        p.form
                    ))
                    .strong(),
                );
                restore = ui.button("Restore it").clicked();
                discard = ui.button("Discard").clicked();
            });
        });
        if restore {
            self.restore();
        } else if discard {
            self.offer = None;
            recovery::clear();
            self.status = "Discarded the unsaved record from last time.".into();
        }
    }

    /// Epi Info's check code: run the blocks for what happened since the
    /// last frame (a form, record or page opened; the cursor left a field;
    /// a box or list was chosen), then do what they asked.
    fn cc_events(&mut self, ctx: &egui::Context) {
        use checkcode::{Scope, When};
        // Find, a confirmation or the designer only cover the record for a
        // while: coming back is not a new record, so nothing re-runs
        let entering = self.mode == Mode::Enter
            && self.find.is_none()
            && self.confirm.is_none()
            && self.duplicates.is_empty();
        let Some(e) = self.entry.as_mut().filter(|e| entering && !e.cc.blocks.is_empty()) else {
            self.cc_focus = None;
            return;
        };
        // a message is open: it is modal, nothing else runs until OK
        if !self.cc_dialogs.is_empty() {
            return;
        }
        // after OK: the GOTO that came with the message
        if let Some(t) = self.cc_goto.take() {
            e.cc_out.goto = Some(t);
        }
        let page_name =
            |e: &Entry, k: usize| e.form.pages.get(k).map(|p| p.name.clone()).unwrap_or_default();
        let prev = self.cc_key;
        // a form opened since: its Form Before runs (each Entry starts with
        // a fresh number, so any change of form or project shows here)
        let opened = self.cc_form_seen != Some(e.opened);
        let form_changed = opened;
        let record_changed = prev.is_none_or(|k| k.0 != e.shown);
        let n = e.form.fields.len();
        let fid = |i: usize| egui::Id::unique(("field", "fields", i));
        let focused = ctx.memory(|m| m.focused());
        let now = focused.and_then(|f| (0..n).find(|&i| fid(i) == f));
        if record_changed {
            self.cc_focus = None;
            self.cc_wait = None;
            e.cc_reset();
            if form_changed {
                e.cc_run(&Scope::Form, When::Before);
                let skipped = e.cc.skipped();
                if !skipped.is_empty() {
                    self.status = format!(
                        "This form's check code runs here, except: {}.",
                        skipped.join(", ")
                    );
                }
            }
            let fresh = e.at == Position::New && !e.changed();
            e.cc_run(&Scope::Record, When::Before);
            e.cc_run(&Scope::Page(page_name(e, e.page)), When::Before);
            if fresh {
                // starting values, as defaults: not typing
                e.saved = e.buf.clone();
            }
        } else {
            if let Some(k) = prev.map(|k| k.1).filter(|&k| k != e.page) {
                e.cc_run(&Scope::Page(page_name(e, k)), When::After);
                e.cc_run(&Scope::Page(page_name(e, e.page)), When::Before);
            }
            // the cursor left a field
            if let Some(a) = self.cc_focus.filter(|&a| Some(a) != now && a < n) {
                e.cc_run(&Scope::Field(e.form.fields[a].def.name.clone()), When::After);
            }
            // a box, option or list chosen
            if let Some(i) = self.cc_choice.take().filter(|&i| i < n) {
                let field = Scope::Field(e.form.fields[i].def.name.clone());
                e.cc_run(&field, When::Click);
                e.cc_run(&field, When::After);
            }
            if let Some(b) = now.filter(|&b| Some(b) != self.cc_focus) {
                e.cc_run(&Scope::Field(e.form.fields[b].def.name.clone()), When::Before);
            }
        }
        // after a GOTO, the field counts only once the cursor is really in it
        match self.cc_wait {
            Some(w) if now == Some(w) => {
                self.cc_wait = None;
                self.cc_focus = now;
            }
            Some(_) => self.cc_focus = None,
            None => self.cc_focus = now,
        }
        // Remember the event before pausing for a match or external program.
        self.cc_key = Some((e.shown, e.page));
        self.cc_form_seen = Some(e.opened);
        // what the blocks asked for
        if !e.cc_out.launches.is_empty() {
            self.cc_focus = None;
            return;
        }
        let mut out = std::mem::take(&mut e.cc_out);
        // a DIALOG question stays with the record until it is answered
        e.cc_out.pending = out.pending.take();
        if std::mem::take(&mut out.quit) {
            // QUIT closes the form as the window's close does: saved first
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if std::mem::take(&mut out.beep) {
            if let Err(err) = epi_analysis::desktop::beep() {
                out.notes.push(format!("BEEP: {err}"));
            }
        }
        if let Some(args) = out.auto_search.take() {
            match find::duplicates(e, &args) {
                Ok(hits) if !hits.is_empty() => {
                    self.duplicates = hits;
                    e.cc_out = out;
                    self.cc_focus = None;
                    return;
                }
                Err(err) => out.problems.push(err),
                _ => {}
            }
        }
        if !out.dialogs.is_empty() {
            self.cc_dialog_frame = ctx.cumulative_frame_nr();
            // the field was left; its After has run. Where to go next waits
            // for OK, so acknowledging does not leave the field again
            self.cc_focus = None;
            ctx.memory_mut(|m| m.stop_text_input());
        }
        self.cc_dialogs.extend(out.dialogs);
        let goto = if self.cc_dialogs.is_empty() {
            out.goto
        } else {
            self.cc_goto = out.goto.or(self.cc_goto.take());
            None
        };
        if let Some(p) = out.problems.first().or(out.notes.first()) {
            self.status = format!("Check code: {p}");
        }
        if let Some(t) = goto {
            let field = e.form.fields.iter().position(|f| f.def.name.eq_ignore_ascii_case(&t));
            let target_page = match field {
                Some(i) => e.form.pages.iter().position(|p| p.page_id == e.form.fields[i].page_id),
                None => e
                    .form
                    .pages
                    .iter()
                    .position(|p| p.name.eq_ignore_ascii_case(&t))
                    .or_else(|| goto_relative_page(e.form.pages.len(), e.page, &t))
                    .or_else(|| {
                        // a signed offset that lands outside the form stays put
                        if t.starts_with('+') || t.starts_with('-') {
                            return None;
                        }
                        t.parse::<usize>()
                            .ok()
                            .and_then(|k| k.checked_sub(1))
                            .filter(|&k| k < e.form.pages.len())
                    }),
            };
            // another page: leave this one and enter that one, as moving does
            if let Some(pg) = target_page.filter(|&pg| pg != e.page) {
                e.cc_run(&Scope::Page(page_name(e, e.page)), When::After);
                e.page = pg;
                e.cc_run(&Scope::Page(page_name(e, pg)), When::Before);
                if !e.cc_out.dialogs.is_empty() {
                    self.cc_dialog_frame = ctx.cumulative_frame_nr();
                }
                self.cc_dialogs.append(&mut e.cc_out.dialogs);
                ctx.request_repaint();
            }
            if let Some(i) = field {
                ctx.memory_mut(|m| m.request_focus(fid(i)));
                self.cc_focus = None;
                self.cc_wait = Some(i);
            }
        }
        self.cc_choice = None;
        self.cc_key = Some((e.shown, e.page));
        if !self.cc_dialogs.is_empty() {
            e.cc_out.new_record |= out.new_record;
            e.cc_out.save_record |= out.save_record;
            if out.goto_form.is_some() {
                e.cc_out.goto_form = out.goto_form;
            }
            return;
        }
        if out.save_record {
            self.act("Saved", Entry::save);
        }
        if out.new_record {
            self.act("New record", |e| e.go(Position::New));
        }
        if let Some(f) = out.goto_form {
            if self.forms.iter().any(|x| x.eq_ignore_ascii_case(&f)) {
                self.open_project(Some(&f));
            } else {
                self.status = format!("Check code: no form called {f} in this project");
            }
        }
    }

    /// Run the After block of the field with the cursor, now (before a
    /// save or a move). false: the block asked to stay (a message or a
    /// GOTO), so the save or move waits.
    fn cc_flush(&mut self) -> bool {
        if !self.duplicates.is_empty() || !self.cc_dialogs.is_empty() || self.cc_goto.is_some() {
            return false;
        }
        if self.entry.as_ref().is_some_and(|e| {
            !e.cc_out.dialogs.is_empty()
                || e.cc_out.goto.is_some()
                || !e.cc_out.launches.is_empty()
                || e.cc_out.auto_search.is_some()
        }) {
            return false;
        }
        let Some(a) = self.cc_focus.take() else { return true };
        let Some(e) = self.entry.as_mut().filter(|e| {
            self.mode == Mode::Enter && !e.cc.blocks.is_empty() && a < e.form.fields.len()
        }) else {
            return true;
        };
        e.cc_run(
            &checkcode::Scope::Field(e.form.fields[a].def.name.clone()),
            checkcode::When::After,
        );
        if let Some(args) = e.cc_out.auto_search.take() {
            match find::duplicates(e, &args) {
                Ok(hits) => self.duplicates = hits,
                Err(err) => e.cc_out.problems.push(err),
            }
        }
        let stay = !self.duplicates.is_empty()
            || !e.cc_out.dialogs.is_empty()
            || e.cc_out.goto.is_some()
            || !e.cc_out.launches.is_empty();
        if stay {
            // shown and acted on by the next frame's events
            self.status = "Check the message, then try again.".into();
        }
        !stay
    }

    /// A check-code DIALOG question (after any messages): the answer goes in
    /// its field or variable and the rest of the block runs.
    fn cc_ask_window(&mut self, ctx: &egui::Context) {
        if !self.cc_dialogs.is_empty() {
            return;
        }
        let Some(ask) =
            self.entry.as_ref().and_then(|e| e.cc_out.pending.as_ref()).map(|p| p.ask.clone())
        else {
            return;
        };
        use checkcode::AskKind;
        let mut done: Option<Option<String>> = None;
        let mut problem = String::new();
        // a typed answer: Enter pressed in the box, and the answer if valid
        let (mut typed, mut answer): (Option<bool>, Option<String>) = (None, None);
        egui::Modal::new(egui::Id::unique("check-code-question")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.heading(if ask.title.is_empty() { "Question" } else { &ask.title });
            ui.label(&ask.prompt);
            ui.add_space(8.0);
            match &ask.kind {
                AskKind::YesNo => {
                    ui.horizontal(|ui| {
                        if ui.button("Yes").clicked() {
                            done = Some(Some("Yes".into()));
                        }
                        if ui.button("No").clicked() {
                            done = Some(Some("No".into()));
                        }
                    });
                }
                AskKind::Choice(items) => {
                    for c in items {
                        if ui.button(c).clicked() {
                            done = Some(Some(c.clone()));
                        }
                    }
                }
                kind => {
                    let r = ui.text_edit_singleline(&mut self.cc_answer);
                    r.request_focus();
                    typed = Some(r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                    let text = self.cc_answer.trim().to_string();
                    let valid = match kind {
                        AskKind::Number => text.is_empty() || text.parse::<f64>().is_ok(),
                        AskKind::Date => {
                            text.is_empty() || epi_data::DateTime::parse(&text).is_some()
                        }
                        _ => true,
                    };
                    if !valid {
                        problem = if matches!(kind, AskKind::Number) {
                            "Type a number.".into()
                        } else {
                            "Type a date, e.g. 2024-03-01.".into()
                        };
                    }
                    answer = valid.then_some(text);
                }
            }
            if !problem.is_empty() {
                ui.colored_label(ui.visuals().error_fg_color, &problem);
            }
            ui.add_space(4.0);
            // OK and Cancel side by side, OK first
            ui.horizontal(|ui| {
                if let Some(enter) = typed {
                    let ok = ui.button("OK").clicked() || enter;
                    if ok {
                        if let Some(t) = answer.take() {
                            done = Some(Some(t));
                        }
                    }
                }
                if ui.button("Cancel").clicked() {
                    done = Some(None);
                }
            });
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                done = Some(None);
            }
        });
        if let Some(answer) = done {
            self.cc_answer.clear();
            if let Some(e) = &mut self.entry {
                e.cc_answer(answer);
            }
            ctx.request_repaint();
        }
    }

    /// Check code's DIALOG messages, one at a time.
    fn cc_dialog_window(&mut self, ctx: &egui::Context) {
        let Some((title, text)) = self.cc_dialogs.first().cloned() else { return };
        let mut ok = false;
        egui::Modal::new(egui::Id::unique("check-code-dialog")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.heading(if title.is_empty() { "Message" } else { &title });
            ui.label(text);
            ui.add_space(8.0);
            // the key that brought the message up does not close it
            let fresh = ctx.cumulative_frame_nr() <= self.cc_dialog_frame;
            ok = ui.button("OK").clicked()
                || (!fresh
                    && ui.input(|i| {
                        i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Escape)
                    }));
        });
        if ok {
            self.cc_dialogs.remove(0);
            self.cc_dialog_frame = ctx.cumulative_frame_nr();
            ctx.request_repaint();
        }
    }

    /// The form with this record (or every record) as a page to print, as
    /// Epi Info's Print. The record being typed is saved first.
    fn print(&mut self, all: bool) {
        if !self.save_current() {
            return;
        }
        let Some(e) = &self.entry else { return };
        let rules = e.project.rules(&e.form).unwrap_or_default();
        let project = std::path::Path::new(&self.path)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "project".into());
        let mut recs: Vec<(String, Vec<String>)> = Vec::new();
        if all {
            for (k, r) in e.records.iter().enumerate().filter(|(_, r)| !r.deleted) {
                if let Ok(v) = model::load(&e.project, &e.form, &r.global_id) {
                    recs.push((format!("Record {}", k + 1), v));
                }
            }
        } else {
            recs.push((e.position_text(), e.buf.clone()));
        }
        if recs.is_empty() {
            self.status = "No records to print.".into();
            return;
        }
        let which = if all {
            "all".to_string()
        } else {
            e.current_id().map(|g| g.chars().take(8).collect()).unwrap_or_else(|| "new".into())
        };
        let out = epi_data::resolve(
            &std::env::current_dir().unwrap_or_default(),
            &format!("~/Documents/EpiInfo/{}-{}-{which}.html", project, e.form.name),
        );
        if let Some(dir) = out.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        self.status =
            match std::fs::write(&out, printform::html_records(&project, &e.form, &rules, &recs)) {
                Ok(()) => format!(
                    "{} (print it from the browser)",
                    epi_ui::files::open_with_desktop(&out)
                ),
                Err(err) => format!("Could not save the page to print: {err}"),
            };
    }

    /// Open or close Find. Opening saves the record being typed first.
    fn toggle_find(&mut self) {
        if self.find.take().is_none() && self.entry.is_some() && self.save_current() {
            self.find = Some(find::FindView { focus: true, ..Default::default() });
        }
    }

    fn find_page(&mut self, ui: &mut egui::Ui) {
        let (Some(e), Some(f)) = (&self.entry, &mut self.find) else { return };
        match find::ui(ui, e, f) {
            find::Action::None => {}
            find::Action::Close => self.find = None,
            find::Action::Open(gid) => {
                self.find = None;
                self.act("Found", |e| e.go_to_id(&gid));
            }
        }
    }

    fn form_page(&mut self, ui: &mut egui::Ui) {
        let Some(e) = &mut self.entry else {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new("No form open.").heading());
                ui.label("Type a project file above and press Open, or press Demo project.");
            });
            return;
        };
        // pages as tabs
        if e.form.pages.len() > 1 {
            let mut page = e.page;
            ui.horizontal(|ui| {
                for (i, p) in e.form.pages.iter().enumerate() {
                    ui.selectable_value(&mut page, i, &p.name);
                }
            });
            if page != e.page && self.cc_flush() {
                self.entry.as_mut().unwrap().page = page;
            }
            ui.separator();
        }
        let e = self.entry.as_mut().expect("form is open");
        let page_id = e.form.pages.get(e.page).map(|p| p.page_id);
        for pair @ (lat, lon) in model::gps_pairs(&e.form) {
            if Some(e.form.fields[lat].page_id) != page_id || !e.can_place_pin(pair) {
                continue;
            }
            if ui
                .button(format!(
                    "Place pin for {} / {}",
                    e.form.fields[lat].def.name, e.form.fields[lon].def.name
                ))
                .clicked()
            {
                let current = e.buf[lat].parse().ok().zip(e.buf[lon].parse().ok());
                match pin::Picker::open(std::path::Path::new(epi_map::COUNTRIES), pair, current) {
                    Ok(picker) => self.pin = Some(picker),
                    Err(error) => self.status = error,
                }
            }
        }
        let clicked = egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.set_max_width(760.0);
            e.split_locations();
            e.calculate();
            let shown = e.visible();
            let calc = calculated(&e.form, &e.rules);
            fields_grid(
                ui,
                "fields",
                &e.form,
                page_id,
                &mut e.buf,
                &e.errors,
                &shown,
                &calc,
                &Extra {
                    counts: &e.child_counts,
                    photos: Some(&e.photos),
                    disabled: &e.cc_disabled,
                    high: &e.cc_high,
                },
            )
        });
        if let Some(i) = clicked.inner {
            if e.form.fields[i].def.kind == FieldType::Related {
                self.open_related(i);
            } else {
                self.cc_choice = Some(i);
            }
        }
    }

    /// Nothing open: open, demo, or start a new project.
    fn welcome(&mut self, ui: &mut egui::Ui) {
        ui.add_space(30.0);
        ui.label(egui::RichText::new("No form open").heading());
        // an open project without forms: make one here
        if self.forms.is_empty() && self.pending.is_some() {
            if let Some(mut pr) = self.pending.take() {
                {
                    ui.label(format!("{} has no forms. Make one:", self.path.trim()));
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.first_form).desired_width(160.0),
                        );
                        if ui.button("New form").clicked() {
                            match pr.add_form(self.first_form.trim()) {
                                Ok(f) => {
                                    let name = f.name.clone();
                                    self.open_project(Some(&name));
                                    self.mode = Mode::Design;
                                }
                                Err(e) => self.status = e.to_string(),
                            }
                        }
                    });
                    ui.add_space(16.0);
                }
                if self.pending.is_none() && self.entry.is_none() && self.forms.is_empty() {
                    self.pending = Some(pr);
                }
            }
        }
        ui.label("Press Open… at the top to choose a project, press Demo project to try one, or start a new project:");
        ui.add_space(12.0);
        ui.add_space(18.0);
        ui.label(egui::RichText::new("Import an Epi Info project").strong());
        ui.label(egui::RichText::new("an Epi Info 7 Access project (.mdb, .accdb, .prj): its forms, fields and records, ready to enter into").small().weak());
        ui.horizontal(|ui| {
            if ui
                .button("Choose and import…")
                .on_hover_text(
                    "Pick the .mdb, .accdb or .prj; a copy is made in ~/Documents/EpiInfo",
                )
                .clicked()
            {
                self.files.show(
                    ui.ctx(),
                    "import",
                    "Import an Epi Info 7 project",
                    epi_ui::files::start_dir(&self.import_from),
                    epi_ui::files::MDB,
                    None,
                );
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.import_from)
                    .hint_text("or type ~/Documents/old/Sample.mdb")
                    .desired_width(260.0),
            );
            if ui.button("Import").clicked() {
                self.import_project();
            }
        });
        if let Some(e) = &self.import_error {
            ui.label(egui::RichText::new(e).color(ui.visuals().error_fg_color));
        }
        ui.add_space(18.0);
        match design::new_project_panel(ui, &mut self.designer) {
            Action::NewProject(path, form) => self.create_project(&path, &form),
            Action::Open(path) => {
                self.path = path;
                self.open_project(None);
            }
            Action::ChooseNew => {
                let name = epi_ui::files::file_name(&self.designer.new_project, "survey.db");
                self.files.show(
                    ui.ctx(),
                    "new",
                    "New project",
                    epi_ui::files::start_dir(&self.designer.new_project),
                    epi_ui::files::PROJECT,
                    Some(&name),
                );
            }
            Action::None => {}
        }
        ui.add_space(18.0);
        self.server_panel(ui);
    }

    /// A shared project on a PostgreSQL server: several people enter into
    /// it at once, each on their own computer.
    fn server_panel(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("Shared project on a server (PostgreSQL)").strong());
        ui.label(egui::RichText::new("for several people entering at once; the database is made by whoever runs the server").small().weak());
        let sv = &mut self.server;
        egui::Grid::new("server").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            ui.label("Server");
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut sv.host)
                        .hint_text("localhost or 10.0.0.5")
                        .desired_width(200.0),
                );
                ui.label("port");
                ui.add(egui::TextEdit::singleline(&mut sv.port).desired_width(60.0));
            });
            ui.end_row();
            ui.label("Database");
            ui.add(
                egui::TextEdit::singleline(&mut sv.database)
                    .hint_text("e.g. survey")
                    .desired_width(200.0),
            );
            ui.end_row();
            ui.label("User");
            ui.add(
                egui::TextEdit::singleline(&mut sv.user)
                    .hint_text("your server user name")
                    .desired_width(200.0),
            );
            ui.end_row();
            ui.label("Password");
            ui.add(
                egui::TextEdit::singleline(&mut sv.password)
                    .password(true)
                    .hint_text("if the server asks for one")
                    .desired_width(200.0),
            );
            ui.end_row();
        });
        let ready = !self.server.database.trim().is_empty();
        let (mut open, mut make) = (false, false);
        ui.horizontal(|ui| {
            open = ui.add_enabled(ready, egui::Button::new("Open project")).clicked();
            make = ui
                .add_enabled(ready, egui::Button::new("Make a new project there"))
                .on_hover_text(format!("first form: {}", self.first_form))
                .clicked();
        });
        if let Some(e) = &self.server.error {
            ui.label(egui::RichText::new(e).color(ui.visuals().error_fg_color));
        }
        if open || make {
            self.path = self.server.url();
            self.secret = (!self.server.password.is_empty()).then(|| self.server.password.clone());
            self.server.error = None;
            if make {
                let form = self.first_form.clone();
                let full = self.resolved().display().to_string();
                self.create_project(&full, &form);
                if let Some(e) = self.designer.create_error.take() {
                    self.server.error = Some(e);
                }
            } else {
                self.open_project(None);
                if self.entry.is_none() && self.pending.is_none() {
                    self.server.error = Some(self.status.clone());
                }
            }
        }
    }

    /// Import the .mdb/.accdb/.prj named in the box into ~/Documents/EpiInfo/<name>.db
    /// (a free name) and open it.
    fn import_project(&mut self) {
        self.import_error = None;
        let here = std::env::current_dir().unwrap_or_default();
        let from = epi_data::resolve(&here, &self.import_from);
        let stem = from
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "imported".into());
        let dest = (1..1000)
            .map(|n| {
                if n == 1 {
                    format!("~/Documents/EpiInfo/{stem}.db")
                } else {
                    format!("~/Documents/EpiInfo/{stem}{n}.db")
                }
            })
            .map(|p| epi_data::resolve(&here, &p))
            .find(|p| !p.exists())
            .unwrap_or_else(|| epi_data::resolve(&here, "~/Documents/EpiInfo/imported.db"));
        match Project::import_mdb(&from, &dest) {
            Ok(_) => {
                self.path = dest.display().to_string();
                self.open_project(None);
                self.status = format!("Imported {} into {}", from.display(), dest.display());
            }
            Err(e) => self.import_error = Some(format!("Could not import: {e}")),
        }
    }

    fn create_project(&mut self, path: &str, form: &str) {
        let url = epi_data::db::is_url(path);
        let mut p = epi_data::resolve(&std::env::current_dir().unwrap_or_default(), path);
        if p.extension().is_none() && !url {
            p.set_extension("db");
        }
        // what is shown: never the password
        let shown = if url { redact(path) } else { p.display().to_string() };
        let form = if self.designer.clinic { "Patients" } else { form.trim() };
        self.designer.create_error = None;
        self.designer.existing = None;
        // check everything first, so a failed Create leaves no half-made file
        if let Err(e) = epi_data::project::check_name(form) {
            self.designer.create_error = Some(format!("Form name: {e}"));
            return;
        }
        if !url && p.exists() {
            self.designer.create_error = Some(format!("{} already exists.", p.display()));
            self.designer.existing = Some(p.display().to_string());
            return;
        }
        let name = if url {
            path.rsplit('/')
                .next()
                .and_then(|d| d.split('?').next())
                .filter(|d| !d.is_empty())
                .unwrap_or("Project")
                .to_string()
        } else {
            p.file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "Project".into())
        };
        let made = Project::create_with(&p, &name, |pr| {
            if self.designer.clinic {
                clinic::install(pr)?;
            } else {
                pr.add_form(form)?;
            }
            Ok(())
        });
        match made {
            Ok(_) => {
                self.path = if url { shown.clone() } else { p.display().to_string() };
                self.open_project(Some(form));
                self.mode = Mode::Design;
                self.designer = Designer {
                    message: format!("Project made: {shown}. Add fields to {form}.",),
                    ..Designer::default()
                };
            }
            Err(e) => {
                self.designer.create_error = Some(format!("Could not make the project: {e}"));
            }
        }
    }

    fn design_view(&mut self, ui: &mut egui::Ui) {
        if let Some(w) = self.designer.want_file.take() {
            let ctx = ui.ctx().clone();
            match w {
                "choices" => self.files.show(
                    &ctx,
                    "choices",
                    "Load choices from a file",
                    epi_ui::files::start_dir(""),
                    ("Choice lists", &["csv", "xlsx", "ods"]),
                    None,
                ),
                "template" => self.files.show(
                    &ctx,
                    "template",
                    "Add a template",
                    templates::folder(),
                    ("Epi Info template (.json)", &["json"]),
                    None,
                ),
                _ => self.files.show(
                    &ctx,
                    "sheet",
                    "Make a form from a spreadsheet",
                    epi_ui::files::start_dir(""),
                    ("Spreadsheet (Excel, CSV)", &["xlsx", "xls", "xlsm", "ods", "csv"]),
                    None,
                ),
            }
        }
        if let Some(name) = self.designer.switch_to.take() {
            self.open_project(Some(&name));
            self.mode = Mode::Design;
            self.designer.page = 0;
        }
        let Some(e) = &mut self.entry else { return };
        let d = &mut self.designer;
        // keep the form list current (new forms appear at once)
        if let Ok(f) = e.project.form_names() {
            self.forms = f;
        }
        egui::Panel::left("design-outline").resizable(true).default_size(250.0).show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| design::outline(ui, e, d));
        });
        if d.preview.len() != e.form.fields.len() {
            d.preview = vec![String::new(); e.form.fields.len()];
        }
        let preview = |ui: &mut egui::Ui, e: &mut Entry, d: &mut Designer| {
            // the editor may have just added or removed a field
            if d.preview.len() != e.form.fields.len() {
                d.preview = vec![String::new(); e.form.fields.len()];
            }
            let page_id = e.form.pages.get(d.page).map(|p| p.page_id);
            ui.label(egui::RichText::new("Preview").strong());
            ui.label(
                egui::RichText::new("as it looks in Enter; typing here saves nothing")
                    .small()
                    .weak(),
            );
            ui.separator();
            let shown = model::shown_for(&e.form, &e.rules, &d.preview);
            let calc = calculated(&e.form, &e.rules);
            fields_grid(
                ui,
                "preview",
                &e.form,
                page_id,
                &mut d.preview,
                &[],
                &shown,
                &calc,
                &Extra::default(),
            );
        };
        // preview beside the editor when there is room, else below it
        if ui.available_width() >= 1000.0 {
            egui::Panel::right("design-preview").resizable(true).default_size(380.0).show(
                ui,
                |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("preview-scroll")
                        .show(ui, |ui| preview(ui, e, d));
                },
            );
            egui::CentralPanel::default().show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("editor-scroll")
                    .show(ui, |ui| design::editor(ui, e, d));
            });
        } else {
            egui::CentralPanel::default().show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt("editor-scroll").show(ui, |ui| {
                    design::editor(ui, e, d);
                    ui.add_space(16.0);
                    ui.separator();
                    preview(ui, e, d);
                });
            });
        }
    }
}

/// Which fields are worked out by a rule (not typed).
fn calculated(
    form: &epi_data::project::Form,
    rules: &[(usize, epi_data::project::RuleKind, epi_analysis::program::Expr, String)],
) -> Vec<bool> {
    let mut c = vec![false; form.fields.len()];
    for (i, k, _, _) in rules {
        if *k == epi_data::project::RuleKind::Calculate {
            c[*i] = true;
        }
    }
    // filled by a Codes field: not typed either
    for (j, by) in model::filled_by(form).into_iter().enumerate() {
        if by.is_some() {
            c[j] = true;
        }
    }
    c
}

/// The fields of one page as Enter shows them: prompt, input, error.
/// Fields hidden by a rule are left out; calculated ones cannot be typed in.
#[allow(clippy::too_many_arguments)]
fn fields_grid(
    ui: &mut egui::Ui,
    id: &str,
    form: &epi_data::project::Form,
    page_id: Option<i64>,
    buf: &mut [String],
    errors: &[(usize, String)],
    shown: &[bool],
    calc: &[bool],
    extra: &Extra,
) -> Option<usize> {
    let mut clicked = None;
    let gps = model::gps_pairs(form);
    let blocks = model::page_blocks(form, page_id, |i| shown.get(i).copied().unwrap_or(true));
    for (k, (g, rows)) in blocks.iter().enumerate() {
        let grid = |ui: &mut egui::Ui, buf: &mut [String], clicked: &mut Option<usize>| {
            let cols = rows.iter().map(Vec::len).max().unwrap_or(1) * 2;
            egui::Grid::new((id, k))
                .num_columns(cols)
                .spacing([16.0, 8.0])
                .min_col_width(if cols > 2 { 110.0 } else { 150.0 })
                .show(ui, |ui| {
                    for row in rows {
                        for &i in row {
                            if cell(ui, id, form, i, buf, errors, calc, extra, &gps, row.len() > 1)
                            {
                                *clicked = Some(i);
                            }
                        }
                        ui.end_row();
                    }
                });
        };
        match g {
            Some(g) => {
                ui.add_space(4.0);
                egui::Frame::group(ui.style()).corner_radius(6.0).inner_margin(8.0).show(
                    ui,
                    |ui| {
                        let t = &form.fields[*g].def;
                        ui.label(
                            egui::RichText::new(if t.prompt.is_empty() {
                                &t.name
                            } else {
                                &t.prompt
                            })
                            .strong(),
                        );
                        ui.add_space(4.0);
                        grid(ui, buf, &mut clicked);
                    },
                );
                ui.add_space(4.0);
            }
            None => grid(ui, buf, &mut clicked),
        }
    }
    clicked
}

/// One field in the grid: its prompt and its input (two cells). True if
/// a related-form button or a choice was pressed.
#[allow(clippy::too_many_arguments)]
fn cell(
    ui: &mut egui::Ui,
    id: &str,
    form: &epi_data::project::Form,
    i: usize,
    buf: &mut [String],
    errors: &[(usize, String)],
    calc: &[bool],
    extra: &Extra,
    gps: &[(usize, usize)],
    narrow: bool,
) -> bool {
    let d = &form.fields[i].def;
    if d.kind == FieldType::Label {
        ui.label(egui::RichText::new(&d.prompt).heading());
        ui.label("");
        return false;
    }
    if d.kind == FieldType::Mirror {
        // another field's answer, shown again (not typed, not stored)
        ui.label(if d.prompt.is_empty() { d.name.clone() } else { d.prompt.clone() });
        let src = d
            .mirror_of
            .as_deref()
            .and_then(|n| form.fields.iter().position(|f| f.def.name.eq_ignore_ascii_case(n)));
        let v = src.and_then(|k| buf.get(k)).cloned().unwrap_or_default();
        ui.label(egui::RichText::new(if v.is_empty() { "—".into() } else { v }).strong());
        return false;
    }
    if d.kind == FieldType::Related {
        let title = if d.prompt.is_empty() { d.name.clone() } else { d.prompt.clone() };
        ui.label("");
        let n = extra.counts.get(i).copied().unwrap_or(0);
        let target = d.related.clone().unwrap_or_default();
        return ui
            .button(egui::RichText::new(format!("{title} ({n}) →")).strong())
            .on_hover_text(format!("Open the {target} records of this record (saves it first)"))
            .clicked();
    }
    let prompt = if d.prompt.is_empty() { d.name.clone() } else { d.prompt.clone() };
    let prompt = if d.required { format!("{prompt} *") } else { prompt };
    let font = epi_ui::fonts::entry_font(ui, &prompt);
    let text_p = if extra.high.get(i).copied().unwrap_or(false) {
        egui::RichText::new(prompt).strong().background_color(ui.visuals().selection.bg_fill)
    } else {
        egui::RichText::new(prompt)
    };
    ui.label(text_p.family(font.family)).on_hover_text(format!("{} ({})", d.name, d.kind.label()));
    let off = extra.disabled.get(i).copied().unwrap_or(false);
    let error = errors.iter().find(|(k, _)| *k == i).map(|(_, m)| m.clone());
    // a longitude: its latitude, for the map link
    let lat_text = gps.iter().find(|(_, l)| *l == i).and_then(|(la, _)| buf.get(*la).cloned());
    // a field added this very frame has no value slot yet: it shows next frame
    // a list narrowed by another field's choice (a state's counties)
    let only = if d.kind == FieldType::Codes { model::narrowed(form, buf, i) } else { None };
    let Some(text) = buf.get_mut(i) else {
        ui.label("");
        return false;
    };
    let is_calc = calc.get(i).copied().unwrap_or(false);
    let mut choice = false;
    ui.vertical(|ui| {
        if d.kind == FieldType::Image {
            ui.add_enabled_ui(!d.read_only && !off, |ui| {
                photo_widget(ui, (id, i), text, extra.photos.and_then(|p| p.get(&i)))
            });
        } else {
            choice = ui
                .add_enabled_ui(!d.read_only && !is_calc && !off, |ui| {
                    field_widget(ui, (id, i), d, text, narrow, only.as_deref())
                })
                .inner;
        }
        if is_calc {
            let by = model::filled_by(form)[i];
            let note = match by {
                Some(k) => format!(
                    "from {}",
                    if form.fields[k].def.prompt.is_empty() {
                        &form.fields[k].def.name
                    } else {
                        &form.fields[k].def.prompt
                    }
                ),
                None => "calculated".into(),
            };
            ui.label(egui::RichText::new(note).small().weak());
        }
        if gps.iter().any(|(lat, _)| *lat == i) && text.trim().is_empty() {
            ui.label(
                egui::RichText::new(
                    "or paste a whole location (16.6741, 97.2096 or a map link) to fill both",
                )
                .small()
                .weak(),
            );
        }
        if let Some(lat) = &lat_text {
            let (a, b) = (lat.trim().parse::<f64>(), text.trim().parse::<f64>());
            if let (Ok(a), Ok(b)) = (a, b) {
                if (-90.0..=90.0).contains(&a) && (-180.0..=180.0).contains(&b) {
                    ui.hyperlink_to(
                        egui::RichText::new("Show on map").small(),
                        format!("https://www.openstreetmap.org/?mlat={a}&mlon={b}#map=16/{a}/{b}"),
                    );
                }
            }
        }
        if let Some(m) = error {
            ui.label(egui::RichText::new(m).small().color(ui.visuals().error_fg_color));
        }
    });
    choice
}

/// The input for one field; edits `text` (see model::Buffer).
fn field_widget(
    ui: &mut egui::Ui,
    key: (&str, usize),
    d: &epi_data::project::FieldDef,
    text: &mut String,
    narrow: bool,
    only: Option<&[String]>,
) -> bool {
    let mut choice = false;
    let id = egui::Id::unique(("field", key.0, key.1));
    let i = key;
    // side by side: inputs take less room
    let w = |x: f32| if narrow { x * 0.6 } else { x };
    match d.kind {
        FieldType::Text | FieldType::Uppercase | FieldType::Number => {
            let w = w(if d.kind == FieldType::Number { 140.0 } else { 360.0 });
            let hint = match (d.kind, &d.lower, &d.upper) {
                (FieldType::Number, Some(l), Some(u)) => format!("{l} – {u}"),
                _ => String::new(),
            };
            let font = epi_ui::fonts::entry_font(ui, text);
            ui.add(
                egui::TextEdit::singleline(text).font(font).id(id).desired_width(w).hint_text(hint),
            );
            if d.kind == FieldType::Uppercase && text.chars().any(|c| c.is_lowercase()) {
                *text = text.to_uppercase();
            }
        }
        FieldType::Multiline => {
            let font = epi_ui::fonts::entry_font(ui, text);
            ui.add(
                egui::TextEdit::multiline(text)
                    .font(font)
                    .id(id)
                    .desired_width(w(360.0))
                    .desired_rows(3),
            );
        }
        FieldType::Date | FieldType::DateTime => {
            ui.horizontal(|ui| {
                let hint =
                    if d.kind == FieldType::Date { "YYYY-MM-DD" } else { "YYYY-MM-DD HH:MM" };
                ui.add(
                    egui::TextEdit::singleline(text).id(id).desired_width(160.0).hint_text(hint),
                );
                if ui.small_button("Today").clicked() {
                    let now = epi_data::DateTime::local_now();
                    *text = if d.kind == FieldType::Date {
                        now.date().to_string()
                    } else {
                        now.to_string()
                    };
                }
            });
        }
        FieldType::YesNo => {
            ui.horizontal(|ui| {
                for v in ["Yes", "No"] {
                    if ui.selectable_label(text == v, v).clicked() {
                        choice = true;
                        *text = if text == v { String::new() } else { v.into() };
                    }
                }
            });
        }
        FieldType::Checkbox => {
            let mut on = text == "Yes";
            if ui.checkbox(&mut on, "").changed() {
                choice = true;
                *text = if on { "Yes".into() } else { "No".into() };
            }
        }
        FieldType::Option => {
            ui.horizontal_wrapped(|ui| {
                for (k, c) in d.choices.iter().enumerate() {
                    let ks = k.to_string();
                    if ui.radio(*text == ks, c).clicked() {
                        choice = true;
                        *text = ks;
                    }
                }
                if !text.is_empty() && ui.small_button("clear").clicked() {
                    choice = true;
                    text.clear();
                }
            });
        }
        FieldType::LegalValues | FieldType::CommentLegal => {
            let shown = if text.is_empty() { "choose…".to_string() } else { text.clone() };
            egui::ComboBox::from_id_salt(("combo", i.0, i.1))
                .width(240.0)
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    choice |= ui.selectable_value(text, String::new(), "(blank)").clicked();
                    for c in &d.choices {
                        choice |= ui
                            .selectable_value(text, c.clone(), c)
                            .on_hover_text(if d.kind == FieldType::CommentLegal {
                                format!("stored as {}", comment_code(c))
                            } else {
                                String::new()
                            })
                            .clicked();
                    }
                });
        }
        FieldType::Time => {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(text).id(id).desired_width(90.0).hint_text("HH:MM"),
                );
                if ui.small_button("Now").clicked() {
                    let secs = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |x| x.as_secs() as i64);
                    let t = epi_data::DateTime { seconds: secs }.to_string();
                    *text = t
                        .split(' ')
                        .nth(1)
                        .map(|x| x.chars().take(5).collect())
                        .unwrap_or_default();
                }
            });
        }
        FieldType::Phone => {
            ui.add(
                egui::TextEdit::singleline(text)
                    .id(id)
                    .desired_width(200.0)
                    .hint_text("e.g. +95 9 123 456 789"),
            );
        }
        FieldType::AutoId => {
            ui.label(
                egui::RichText::new(if text.is_empty() {
                    "made when the record starts"
                } else {
                    text.as_str()
                })
                .monospace()
                .weak(),
            );
        }
        FieldType::Codes => {
            let shown = if text.is_empty() { "choose…".to_string() } else { text.clone() };
            egui::ComboBox::from_id_salt(("codes", i.0, i.1))
                .width(w(240.0))
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    choice |= ui.selectable_value(text, String::new(), "(blank)").clicked();
                    let head = d.code_table.first().cloned().unwrap_or_default();
                    // each choice once (a state has a row per county), and only
                    // those allowed by the field that narrows it
                    let mut seen = std::collections::HashSet::new();
                    for row in d.code_table.iter().skip(1) {
                        let v = row.first().cloned().unwrap_or_default();
                        if v.trim().is_empty()
                            || !seen.insert(v.clone())
                            || only.is_some_and(|o| !o.contains(&v))
                        {
                            continue;
                        }
                        // what else this choice fills, as a hint
                        let fills: Vec<String> = head
                            .iter()
                            .zip(row)
                            .skip(1)
                            .map(|(h, c)| format!("{h}: {c}"))
                            .collect();
                        choice |= ui
                            .selectable_value(text, v.clone(), &v)
                            .on_hover_text(fills.join(", "))
                            .clicked();
                    }
                });
        }
        FieldType::Grid => grid_widget(ui, i, d, text),
        FieldType::Label
        | FieldType::Related
        | FieldType::Image
        | FieldType::Group
        | FieldType::Mirror => {}
    }
    choice
}

/// A Grid field: a small table — a row per item, + Row, ✕ to remove.
fn grid_widget(
    ui: &mut egui::Ui,
    key: (&str, usize),
    d: &epi_data::project::FieldDef,
    text: &mut String,
) {
    let n = d.grid.len();
    let mut rows = model::grid_rows(text, n);
    let mut changed = false;
    let mut remove = None;
    egui::Frame::group(ui.style()).inner_margin(6.0).show(ui, |ui| {
        // wide tables scroll sideways rather than squeeze their cells
        egui::ScrollArea::horizontal().id_salt(("grid-scroll", key.0, key.1)).show(ui, |ui| {
            egui::Grid::new(("grid", key.0, key.1))
                .num_columns(n + 1)
                .spacing([8.0, 4.0])
                .striped(true)
                .show(ui, |ui| {
                    for c in &d.grid {
                        ui.label(egui::RichText::new(&c.text).small().strong());
                    }
                    ui.label("");
                    ui.end_row();
                    for (r, row) in rows.iter_mut().enumerate() {
                        for (c, cell) in d.grid.iter().zip(row.iter_mut()) {
                            let before = cell.clone();
                            match c.kind {
                                FieldType::YesNo => {
                                    ui.horizontal(|ui| {
                                        for v in ["Yes", "No"] {
                                            if ui.selectable_label(cell.as_str() == v, v).clicked()
                                            {
                                                *cell = if cell.as_str() == v {
                                                    String::new()
                                                } else {
                                                    v.into()
                                                };
                                            }
                                        }
                                    });
                                }
                                FieldType::LegalValues if !c.choices.is_empty() => {
                                    egui::ComboBox::from_id_salt((
                                        "gridc", key.0, key.1, r, &c.name,
                                    ))
                                    .width(120.0)
                                    .selected_text(if cell.is_empty() {
                                        "…".to_string()
                                    } else {
                                        cell.clone()
                                    })
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(cell, String::new(), "(blank)");
                                        for ch in &c.choices {
                                            ui.selectable_value(cell, ch.clone(), ch);
                                        }
                                    });
                                }
                                k => {
                                    let (w, hint) = match k {
                                        FieldType::Number => (70.0, ""),
                                        FieldType::Date => (100.0, "YYYY-MM-DD"),
                                        _ => (140.0, ""),
                                    };
                                    ui.add_sized(
                                        [w, 20.0],
                                        egui::TextEdit::singleline(cell).hint_text(hint),
                                    );
                                }
                            }
                            changed |= *cell != before;
                        }
                        if ui.small_button("✕").on_hover_text("Remove this row").clicked() {
                            remove = Some(r);
                        }
                        ui.end_row();
                    }
                });
        });
        if ui.small_button("+ Row").clicked() {
            rows.push(vec![String::new(); n]);
            changed = true;
        }
    });
    if let Some(r) = remove {
        rows.remove(r);
        changed = true;
    }
    if changed {
        *text = model::grid_text(&rows);
    }
}

/// What the field grid shows beyond the typed values.
#[derive(Default)]
struct Extra<'a> {
    /// Related-form buttons: linked record counts, per field.
    counts: &'a [usize],
    /// Pictures stored in the record, per field.
    photos: Option<&'a std::collections::HashMap<usize, Vec<u8>>>,
    /// Check code's DISABLE and HIGHLIGHT, per field (may be empty).
    disabled: &'a [bool],
    high: &'a [bool],
}

/// An image field: the picture, a box for a file path (or drop a picture
/// on the window), Remove.
fn photo_widget(
    ui: &mut egui::Ui,
    key: (&str, usize),
    text: &mut String,
    stored: Option<&Vec<u8>>,
) {
    let t = text.trim().to_string();
    let is_stored = t.starts_with(model::STORED);
    let pic: Option<Result<egui::TextureHandle, String>> = if is_stored {
        stored.map(|b| thumbnail(ui.ctx(), b))
    } else if !t.is_empty() {
        Some(model::read_picture(&t).and_then(|b| thumbnail(ui.ctx(), &b)))
    } else {
        None
    };
    match &pic {
        Some(Ok(tex)) => {
            ui.add(egui::Image::new(tex).max_size(egui::vec2(240.0, 180.0)).corner_radius(4.0));
        }
        Some(Err(m)) if !is_stored => {
            ui.label(egui::RichText::new(m).small().color(ui.visuals().warn_fg_color));
        }
        _ => {}
    }
    ui.horizontal(|ui| {
        if is_stored {
            ui.label(egui::RichText::new(&t).small().weak());
        } else {
            ui.add(
                egui::TextEdit::singleline(text)
                    .id(egui::Id::unique(("photo", key.0, key.1)))
                    .desired_width(300.0)
                    .hint_text("picture file, or drop one on the window"),
            );
        }
        if !text.is_empty() && ui.small_button("Remove").clicked() {
            text.clear();
        }
    });
}

/// A picture made small for the form, kept between frames.
fn thumbnail(ctx: &egui::Context, bytes: &[u8]) -> Result<egui::TextureHandle, String> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.len().hash(&mut h);
    bytes[..bytes.len().min(65536)].hash(&mut h);
    bytes[bytes.len().saturating_sub(65536)..].hash(&mut h);
    let id = egui::Id::unique(("thumb", h.finish()));
    if let Some(r) = ctx.data(|d| d.get_temp::<Result<egui::TextureHandle, String>>(id)) {
        return r;
    }
    let r = image::load_from_memory(bytes)
        .map_err(|_| "this picture could not be read".to_string())
        .map(|img| {
            let small = img.thumbnail(480, 480).to_rgba8();
            let size = [small.width() as usize, small.height() as usize];
            ctx.load_texture(
                format!("thumb{}", h.finish()),
                egui::ColorImage::from_rgba_unmultiplied(size, small.as_raw()),
                Default::default(),
            )
        });
    ctx.data_mut(|d| d.insert_temp(id, r.clone()));
    r
}

impl eframe::App for App {
    fn persist_egui_memory(&self) -> bool {
        self.shot.is_none()
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.files.set_parent(frame);
        let ctx = ui.ctx().clone();
        // closing: save the field being designed, as moving on does; if it
        // cannot be saved, ask before losing it
        if ctx.input(|i| i.viewport().close_requested()) || !self.cc_dialogs.is_empty() {
            self.pin = None;
        }
        if let Some(picker) = &mut self.pin {
            if let Some((tag, path)) = self.files.take() {
                if tag == "pin" {
                    match pin::Picker::open(&path, picker.pair, picker.location) {
                        Ok(next) => *picker = next,
                        Err(err) => self.status = err,
                    }
                }
            }
            let mut close = false;
            egui::CentralPanel::default().show(ui, |ui| {
                ui.heading("Place a pin");
                if ui.button("Choose boundary file…").clicked() {
                    self.files.show(
                        &ctx,
                        "pin",
                        "Choose boundaries",
                        epi_ui::files::start_dir(&self.path),
                        epi_ui::files::MAPS,
                        None,
                    );
                }
                picker.map(ui);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(picker.location.is_some(), egui::Button::new("Accept"))
                        .clicked()
                    {
                        if let (Some(entry), Some(location)) = (&mut self.entry, picker.location) {
                            entry.place_pin(picker.pair, location);
                        }
                        close = true;
                    }
                    close |= ui.button("Cancel").clicked();
                });
                ui.label(&self.status);
            });
            if close {
                self.pin = None;
            }
            self.track_recovery();
            return;
        }
        if let Some(child) = &mut self.running {
            match child.try_wait() {
                Ok(Some(status)) => {
                    self.status = format!("Program exited with {status}");
                    self.running = None;
                }
                Err(err) => {
                    self.status = err.to_string();
                    self.running = None;
                }
                Ok(None) => {
                    egui::CentralPanel::default().show(ui, |ui| {
                        ui.label("Waiting for the external program to close.");
                    });
                    ctx.request_repaint_after(std::time::Duration::from_millis(250));
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    self.track_recovery();
                    return;
                }
            }
        }
        if let Some(launch) = self.entry.as_ref().and_then(|e| e.cc_out.launches.first()).cloned() {
            let mut run = false;
            let mut skip = false;
            egui::CentralPanel::default().show(ui, |ui| {
                ui.heading("Run external program?");
                ui.label(launch.description());
                skip =
                    ui.button("Skip").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
                run = ui.button("Run").clicked();
            });
            if run {
                let path = self.resolved();
                let base =
                    path.parent().filter(|p| p.is_dir()).unwrap_or(std::path::Path::new("."));
                match launch.spawn(base) {
                    Ok(child) if launch.wait => self.running = Some(child),
                    Ok(mut child) => {
                        std::thread::spawn(move || {
                            let _ = child.wait();
                        });
                    }
                    Err(err) => self.status = format!("EXECUTE: {err}"),
                }
            }
            if run || skip {
                self.entry.as_mut().unwrap().cc_out.launches.remove(0);
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.track_recovery();
            return;
        }
        if !self.duplicates.is_empty() {
            if ctx.input(|i| i.viewport().close_requested()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
            let mut selected = None;
            let mut close = false;
            egui::CentralPanel::default().show(ui, |ui| {
                ui.heading("Possible duplicate");
                close = ui.button("Keep entering this record").clicked()
                    || ui.input(|i| i.key_pressed(egui::Key::Escape));
                ui.label("Opening a match discards unsaved changes to this record.");
                egui::ScrollArea::both().show(ui, |ui| {
                    for hit in &self.duplicates {
                        ui.horizontal(|ui| {
                            if ui.button(format!("Open record {}", hit.number)).clicked() {
                                selected = Some(hit.number - 1);
                            }
                            for cell in &hit.cells {
                                ui.label(cell);
                            }
                        });
                    }
                });
            });
            if let (Some(i), Some(e)) = (selected, self.entry.as_mut()) {
                match e.show_record(Position::Record(i)) {
                    Ok(_) => {
                        e.cc_out = Default::default();
                        close = true;
                    }
                    Err(err) => self.status = err.to_string(),
                }
            }
            if close {
                self.duplicates.clear();
            }
            self.track_recovery();
            return;
        }
        let message_open = !self.cc_dialogs.is_empty();
        if message_open {
            ui.disable();
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.confirm.is_some() || !self.save_current() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            } else if !self.leave_design() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                let why = self
                    .designer
                    .message
                    .trim_start_matches("Not saved yet: ")
                    .split(". Finish it")
                    .next()
                    .unwrap_or_default()
                    .to_string();
                self.confirm = Some(Confirm::Unsaved(why));
            }
        }
        self.screenshot_step(&ctx);
        if let Some((tag, p)) = self.files.take() {
            let path = p.display().to_string();
            match tag.as_str() {
                "open" => {
                    self.path = path;
                    self.open_project(None);
                }
                "import" => {
                    self.import_from = path;
                    self.import_project();
                }
                "new" => {
                    self.designer.new_project = path;
                    self.designer.existing = None;
                    self.designer.create_error = None;
                }
                "template" => {
                    if let Some(e) = &mut self.entry {
                        let page_id = e.form.pages.get(self.designer.page).map(|p| p.page_id);
                        self.designer.message = match (
                            std::fs::read_to_string(&p)
                                .map_err(|x| x.to_string())
                                .and_then(|t| templates::Template::from_json(&t)),
                            page_id,
                        ) {
                            (Ok(t), Some(pg)) => {
                                let form = e.form.name.clone();
                                design::add_template(e, &form, pg, &t)
                            }
                            (Err(err), _) => err,
                            (_, None) => "Add a page first".into(),
                        };
                    }
                }
                "choices" => {
                    if self.designer.import_draft.take().as_ref() == Some(&self.designer.draft) {
                        match list_import::Import::open(&p, &self.designer.draft) {
                            Ok(import) => self.designer.list_import = Some(import),
                            Err(err) => self.designer.message = err,
                        }
                    } else {
                        self.designer.message = "The field changed. Choose the file again.".into();
                    }
                }
                "sheet" => {
                    let name = p
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| "Form".into());
                    let taken = self.forms.clone();
                    let form_name = design::name_from_question(&name, &taken);
                    self.designer.message =
                        match epi_data::open(&p, None).map_err(|x| x.to_string()).and_then(|data| {
                            templates::from_sheet(&data, &form_name)
                                .map(|(t, design)| (t, design, data))
                        }) {
                            Ok((template, design, data)) => {
                                self.designer.sheet = Some(design::SheetPlan {
                                    file: p.clone(),
                                    form_name,
                                    template,
                                    design,
                                    data,
                                    bring_rows: true,
                                });
                                "Check the new form below, then press Make the form".into()
                            }
                            Err(err) => format!("Could not read {}: {err}", p.display()),
                        };
                }
                _ => {}
            }
        }
        // keys
        let (save, new, next, prev, find) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::S),
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::N),
                i.consume_key(egui::Modifiers::NONE, egui::Key::PageDown),
                i.consume_key(egui::Modifiers::NONE, egui::Key::PageUp),
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::F),
            )
        });
        if !message_open && find && self.mode == Mode::Enter {
            self.toggle_find();
        }
        if !message_open && save {
            self.act("Saved", Entry::save);
        }
        if !message_open && new {
            self.act("New record", |e| e.go(Position::New));
        }
        if !message_open && next {
            self.act("Next record", Entry::next);
        }
        if !message_open && prev {
            self.act("Previous record", Entry::previous);
        }
        // a picture dropped on the window goes into this page's image field
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| !p.as_os_str().is_empty())
                .collect()
        });
        if let (false, Some(path), Mode::Enter, Some(e)) =
            (message_open, dropped.first(), self.mode, &mut self.entry)
        {
            let page_id = e.form.pages.get(e.page).map(|p| p.page_id);
            let shown = e.shown();
            let slots: Vec<usize> = (0..e.form.fields.len())
                .filter(|&i| {
                    e.form.fields[i].def.kind == FieldType::Image
                        && Some(e.form.fields[i].page_id) == page_id
                        && shown.get(i).copied().unwrap_or(true)
                        && !e.form.fields[i].def.read_only
                })
                .collect();
            match slots.iter().find(|&&i| e.buf[i].is_empty()).or(slots.first()) {
                Some(&i) => {
                    e.buf[i] = path.display().to_string();
                    self.status = format!(
                        "Picture put in {} (saved with the record)",
                        e.form.fields[i].def.name
                    );
                }
                None => self.status = "This page has no photo field to put the picture in.".into(),
            }
        }

        egui::Panel::top("top").show(ui, |ui| {
            ui.add_space(6.0);
            self.top_bar(ui);
            ui.add_space(4.0);
            if self.mode == Mode::Enter {
                self.record_bar(ui);
                ui.add_space(4.0);
            }
            if self.offer.is_some() {
                self.offer_bar(ui);
                ui.add_space(4.0);
            }
        });
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.label(egui::RichText::new(&self.status).weak());
        });
        if let Some(a) = self.designer.ask.take() {
            self.confirm = Some(match a {
                Ask::DeleteFieldData(id, name, n) => Confirm::FieldData(id, name, n),
                Ask::DeleteForm(f) => Confirm::Form(f),
            });
        }
        self.confirm_window(&ctx);
        egui::CentralPanel::default().show(ui, |ui| {
            if self.entry.is_none() {
                self.welcome(ui);
            } else if self.mode == Mode::Design {
                self.design_view(ui);
            } else if self.find.is_some() {
                self.find_page(ui);
            } else {
                self.form_page(ui);
            }
        });
        self.cc_events(&ctx);
        self.cc_dialog_window(&ctx);
        self.cc_ask_window(&ctx);
        self.track_recovery();
    }

    /// Save the record being edited when the window closes.
    fn on_exit(&mut self) {
        self.save_current();
        // saved: no copy needed; not saved (errors marked): keep it to offer
        self.track_recovery();
    }
}

fn main() -> eframe::Result {
    // portable (portable.txt beside the program): everything in Data/
    let portable = epi_ui::portable::setup();
    // a stop on a bug is written to logs/enter.log in the settings folder
    epi_ui::crash::install("enter");
    let mut args = std::env::args().skip(1);
    let (mut file, mut form, mut shot, mut theme, mut design, mut page) =
        (None, None, None, None, false, 1usize);
    let mut find_q: Option<String> = None;
    let mut import: Option<String> = None;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--form" => form = args.next(),
            "--design" => design = true,
            // --find NAME=VALUE: open Find with this search (for screenshots)
            "--find" => find_q = args.next(),
            // --import old.mdb: bring an Epi Info 7 project in, as Import does
            "--import" => import = args.next(),
            "--page" => page = args.next().and_then(|p| p.parse().ok()).unwrap_or(1),
            "--screenshot" => shot = args.next().map(PathBuf::from),
            "--theme" => {
                theme = match args.next().as_deref() {
                    Some("light") => Some(egui::ThemePreference::Light),
                    Some("dark") => Some(egui::ThemePreference::Dark),
                    _ => None,
                }
            }
            f => file = Some(f.to_string()),
        }
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Enter — Epi Info Sieben")
            .with_inner_size([1240.0, 800.0])
            .with_min_inner_size([700.0, 500.0]),
        persist_window: shot.is_none(),
        persistence_path: epi_ui::portable::settings(&portable, "enter"),
        ..Default::default()
    };
    eframe::run_native(
        "EpiInfoEnter",
        options,
        Box::new(move |cc| {
            epi_ui::fonts::install(&cc.egui_ctx);
            if let Some(t) = theme {
                cc.egui_ctx.set_theme(t);
            }
            let shooting = shot.is_some();
            let mut app = App::new(file, form.clone(), shot);
            // the offer is shown in screenshots too (their settings folder
            // is their own); copies are only kept when someone is typing
            app.offer = recovery::waiting();
            app.recover_on = !shooting;
            if let Some(m) = import {
                app.import_from = m;
                app.import_project();
                if let (Some(f), Some(_)) = (&form, &app.entry) {
                    app.open_project(Some(f));
                }
            }
            if let Some(e) = &mut app.entry {
                e.page = page.saturating_sub(1).min(e.form.pages.len().saturating_sub(1));
            }
            if design && app.entry.is_some() {
                app.mode = Mode::Design;
            }
            if let (Some(q), Some(e)) = (&find_q, &app.entry) {
                let mut f = find::FindView::default();
                for part in q.split(';') {
                    if let Some((n, v)) = part.split_once('=') {
                        f.chosen.push((n.trim().to_string(), v.trim().to_string()));
                    }
                }
                f.run(e);
                app.find = Some(f);
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // RunTimeView.NextRecord loads before running Record Before; Assign
    // marks the view dirty and UnRollRecord saves it on departure.
    #[test]
    fn record_before_assignment_on_an_existing_record_is_saved_on_departure() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("before-existing.db");
        let _ = std::fs::remove_file(&file);
        model::create_demo(&file).unwrap();
        let mut app = App::new(Some(file.display().to_string()), Some("Outbreak".into()), None);
        let e = app.entry.as_mut().unwrap();
        let id = e.form.fields.iter().position(|f| f.def.name == "CaseID").unwrap();
        let name = e.form.fields.iter().position(|f| f.def.name == "Name").unwrap();
        e.buf[id] = "A1".into();
        assert!(e.save().unwrap());
        let gid = e.current_id().unwrap();
        e.cc = checkcode::parse(
            "Record\nBefore\nASSIGN Name = \"visited\"\nEnd-Before\nEnd-Record",
            "Outbreak",
        );
        assert!(e.go(Position::Record(0)).unwrap());
        let ctx = egui::Context::default();
        ctx.run_ui(Default::default(), |_| app.cc_events(&ctx)).textures_delta.clear();
        let e = app.entry.as_mut().unwrap();
        assert!(e.changed());
        assert!(e.go(Position::New).unwrap());
        assert_eq!(model::load(&e.project, &e.form, &gid).unwrap()[name], "visited");
    }

    #[test]
    fn dialog_needs_a_new_keypress() {
        let mut app = App::new(None, None, None);
        let ctx = egui::Context::default();
        app.cc_dialogs.push((String::new(), "Check this value".into()));
        for (key, remaining) in [(egui::Key::Enter, 1), (egui::Key::Escape, 0)] {
            let event = egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            };
            let input = egui::RawInput { events: vec![event], ..Default::default() };
            ctx.run_ui(input, |_| {
                if key == egui::Key::Enter {
                    app.cc_dialog_frame = ctx.cumulative_frame_nr();
                }
                app.cc_dialog_window(&ctx);
            })
            .textures_delta
            .clear();
            assert_eq!(app.cc_dialogs.len(), remaining);
        }
    }

    /// A message with GOTO, as CDC's samples write them: the message shows
    /// once; nothing runs while it is open; after OK the cursor is back in
    /// the field and the message does not come back by itself. A GOTO to a
    /// field on another page runs that page's Before.
    #[test]
    fn message_then_goto_is_modal_and_does_not_loop() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("modal.db");
        let _ = std::fs::remove_file(&p);
        model::create_demo(&p).unwrap();
        let app = App::new(Some(p.display().to_string()), Some("Outbreak".into()), None);
        let page2 = app.entry.as_ref().unwrap().form.pages[1].name.clone();
        let code = format!("Field Age\n\tAfter\n\t\tIF Age > 100 THEN\n\t\t\tDIALOG \"Check the age\"\n\t\t\tGOTO Age\n\t\tEND\n\tEnd-After\nEnd-Field\nField Name\n\tAfter\n\t\tGOTO Onset\n\tEnd-After\nEnd-Field\nPage [{page2}]\n\tBefore\n\t\tASSIGN Name = \"page 2 seen\"\n\tEnd-Before\nEnd-Page");
        let db = epi_data::db::Db::open(&p.display().to_string()).unwrap();
        db.exec(
            "UPDATE metaViews SET CheckCode = ?1 WHERE Name = 'Outbreak'",
            &[epi_data::db::Val::Text(code)],
        )
        .unwrap();
        drop(db);
        let mut app = App::new(Some(p.display().to_string()), Some("Outbreak".into()), None);
        let ctx = egui::Context::default();
        // a frame: the Age box drawn (as the form page draws it), then the
        // events, as in the app
        let frame = |app: &mut App, ctx: &egui::Context| {
            let mut out = ctx.run_ui(Default::default(), |ui| {
                let i = app
                    .entry
                    .as_ref()
                    .unwrap()
                    .form
                    .fields
                    .iter()
                    .position(|f| f.def.name == "Age")
                    .unwrap();
                let mut t = app.entry.as_ref().unwrap().buf[i].clone();
                ui.add(
                    egui::TextEdit::singleline(&mut t).id(egui::Id::unique(("field", "fields", i))),
                );
                app.cc_events(&ui.ctx().clone());
            });
            out.textures_delta.clear();
        };
        frame(&mut app, &ctx); // record and page Before
        let idx = |app: &App, n: &str| {
            app.entry.as_ref().unwrap().form.fields.iter().position(|f| f.def.name == n).unwrap()
        };
        let (age, name) = (idx(&app, "Age"), idx(&app, "Name"));
        app.entry.as_mut().unwrap().buf[age] = "150".into();
        app.cc_focus = Some(age); // the cursor leaves Age (no field focused now)
        frame(&mut app, &ctx);
        assert_eq!(app.cc_dialogs.len(), 1);
        assert_eq!(app.cc_goto.as_deref(), Some("Age"));
        let visit = app.entry.as_ref().unwrap().shown;
        app.act("New", |e| e.go(Position::New));
        assert_eq!(app.entry.as_ref().unwrap().shown, visit);
        assert!(!app.save_current());
        frame(&mut app, &ctx);
        frame(&mut app, &ctx);
        assert_eq!(app.cc_dialogs.len(), 1, "modal: nothing more while it is open");
        app.cc_dialogs.clear(); // OK
        frame(&mut app, &ctx); // the GOTO: focus asked for Age
        assert_eq!(app.cc_wait, Some(age));
        frame(&mut app, &ctx); // focus is in Age now: no After, no loop
        frame(&mut app, &ctx);
        assert_eq!(app.cc_focus, Some(age), "the cursor is back in Age");
        assert!(app.cc_dialogs.is_empty(), "the message must not come back by itself");
        // GOTO onto page 2 runs its Before
        app.entry.as_mut().unwrap().buf[age] = "30".into();
        app.cc_focus = Some(name);
        ctx.memory_mut(|m| m.surrender_focus(egui::Id::unique(("field", "fields", age))));
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let ctx = ui.ctx().clone();
            ctx.memory_mut(|m| m.stop_text_input());
            app.cc_events(&ctx);
        });
        out.textures_delta.clear();
        let e = app.entry.as_ref().unwrap();
        assert_eq!(e.page, 1);
        assert_eq!(e.buf[name], "page 2 seen");
    }

    /// `GOTO +1` / `GOTO -1` move relative to the current page and stay
    /// put when there is no page beyond the first/last, as CDC does.
    #[test]
    fn goto_relative_page_offsets() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("goto-relative.db");
        let _ = std::fs::remove_file(&p);
        model::create_demo(&p).unwrap();

        // `Name` is on page 1, `Onset` on page 2; leaving the field runs
        // its After block and the GOTO it contains.
        let drive = |goto: &str, from: &str| {
            let code = format!("Field Name\n\tAfter\n\t\tGOTO {goto}\n\tEnd-After\nEnd-Field\nField Onset\n\tAfter\n\t\tGOTO {goto}\n\tEnd-After\nEnd-Field");
            let db = epi_data::db::Db::open(&p.display().to_string()).unwrap();
            db.exec(
                "UPDATE metaViews SET CheckCode = ?1 WHERE Name = 'Outbreak'",
                &[epi_data::db::Val::Text(code)],
            )
            .unwrap();
            drop(db);
            let mut app = App::new(Some(p.display().to_string()), Some("Outbreak".into()), None);
            let ctx = egui::Context::default();
            let i = app
                .entry
                .as_ref()
                .unwrap()
                .form
                .fields
                .iter()
                .position(|f| f.def.name == from)
                .unwrap();
            let page = app.entry.as_ref().unwrap().form.fields[i].page_id;
            let field_page = app
                .entry
                .as_ref()
                .unwrap()
                .form
                .pages
                .iter()
                .position(|p| p.page_id == page)
                .unwrap();
            app.entry.as_mut().unwrap().page = field_page;
            let run = |app: &mut App, ctx: &egui::Context| {
                let mut out = ctx.run_ui(Default::default(), |ui| {
                    let ctx = ui.ctx().clone();
                    app.cc_events(&ctx);
                });
                out.textures_delta.clear();
            };
            run(&mut app, &ctx); // record and page Before
            app.cc_focus = Some(i); // the cursor leaves `from`
            run(&mut app, &ctx); // its After runs the GOTO
            app.entry.as_ref().unwrap().page
        };

        assert_eq!(drive("+1", "Name"), 1, "+1 from page 1 goes to page 2");
        assert_eq!(drive("+1", "Onset"), 1, "+1 past the last page stays there");
        assert_eq!(drive("-1", "Onset"), 0, "-1 from page 2 goes to page 1");
        assert_eq!(drive("-1", "Name"), 0, "-1 before the first page stays there");
    }

    /// Save right after typing: the field's After block runs first, so its
    /// value is saved with the record; a block that shows a message keeps
    /// the record where it is.
    #[test]
    fn field_after_runs_before_save() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("flush.db");
        let _ = std::fs::remove_file(&p);
        model::create_demo(&p).unwrap();
        let code = "Field Age\n\tAfter\n\t\tIF Age > 100 THEN\n\t\t\tDIALOG \"Check the age\"\n\t\tELSE\n\t\t\tASSIGN Name = \"aged \" & Age\n\t\tEND\n\tEnd-After\nEnd-Field";
        let db = epi_data::db::Db::open(&p.display().to_string()).unwrap();
        db.exec(
            "UPDATE metaViews SET CheckCode = ?1 WHERE Name = 'Outbreak'",
            &[epi_data::db::Val::Text(code.into())],
        )
        .unwrap();
        drop(db);
        let mut app = App::new(Some(p.display().to_string()), Some("Outbreak".into()), None);
        let idx = |app: &App, n: &str| {
            app.entry.as_ref().unwrap().form.fields.iter().position(|f| f.def.name == n).unwrap()
        };
        let (age, name, id) = (idx(&app, "Age"), idx(&app, "Name"), idx(&app, "CaseID"));
        let e = app.entry.as_mut().unwrap();
        e.buf[id] = "A1".into();
        e.buf[age] = "40".into();
        app.cc_focus = Some(age); // the cursor is still in Age
        app.act("Saved", Entry::save);
        let e = app.entry.as_ref().unwrap();
        assert_eq!(e.records.len(), 1, "{}", app.status);
        let stored = model::load(&e.project, &e.form, &e.records[0].global_id).unwrap();
        assert_eq!(stored[name], "aged 40");
        // a message: the save waits
        let e = app.entry.as_mut().unwrap();
        e.buf[age] = "101".into();
        app.cc_focus = Some(age);
        app.toggle_find();
        assert!(app.find.is_none());
        let e = app.entry.as_ref().unwrap();
        assert_eq!(model::load(&e.project, &e.form, &e.records[0].global_id).unwrap()[age], "40");
        assert_eq!(e.cc_out.dialogs.len(), 1);
    }

    #[test]
    fn invalid_record_survives_form_switch_and_find() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("failed-switch.db");
        let _ = std::fs::remove_file(&path);
        model::create_demo(&path).unwrap();
        let mut app = App::new(Some(path.display().to_string()), Some("Outbreak".into()), None);
        let entry = app.entry.as_mut().unwrap();
        let name = entry.form.fields.iter().position(|f| f.def.name == "Name").unwrap();
        entry.buf[name] = "unsaved name".into(); // CaseID is required
        app.path = "another.mdb".into();
        app.open_project(None);
        app.toggle_find();
        assert!(app.find.is_none());
        assert_eq!(app.path, path.display().to_string());
        let entry = app.entry.as_ref().unwrap();
        assert_eq!(entry.buf[name], "unsaved name");
        assert!(!entry.errors.is_empty());
    }

    /// Last time's unsaved typing comes back on the right record, not yet
    /// saved; if that record was removed meanwhile, as a new record.
    #[test]
    fn restore_brings_the_typing_back() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("restore.db");
        let _ = std::fs::remove_file(&p);
        model::create_demo(&p).unwrap();
        let mut app = App::new(Some(p.display().to_string()), Some("Outbreak".into()), None);
        let e = app.entry.as_mut().unwrap();
        let name = e.form.fields.iter().position(|f| f.def.name == "Name").unwrap();
        let id = e.form.fields.iter().position(|f| f.def.name == "CaseID").unwrap();
        e.go(Position::New).unwrap();
        e.buf[id] = "A1".into();
        e.buf[name] = "Aye Aye".into();
        assert!(e.save().unwrap());
        let gid = e.records[0].global_id.clone();

        let typed = |n: &str| {
            vec![("CaseID".to_string(), "A1".to_string()), ("Name".to_string(), n.to_string())]
        };
        app.offer = Some(recovery::Pending {
            project: p.display().to_string(),
            form: "Outbreak".into(),
            record: Some(gid.clone()),
            values: typed("Aye Aye Myint"),
        });
        app.restore();
        let e = app.entry.as_ref().unwrap();
        assert_eq!(e.at, Position::Record(0));
        assert_eq!(e.buf[name], "Aye Aye Myint");
        assert!(e.changed(), "restored, not saved yet");
        assert!(app.offer.is_none());

        // the record gone: the typing becomes a new record
        app.offer = Some(recovery::Pending {
            project: p.display().to_string(),
            form: "Outbreak".into(),
            record: Some("no-such-record".into()),
            values: typed("Ba Ba"),
        });
        app.restore();
        let e = app.entry.as_ref().unwrap();
        assert_eq!(e.at, Position::New);
        assert_eq!(e.buf[name], "Ba Ba");
        assert!(app.status.contains("new record"), "{}", app.status);
    }

    /// The crash of 2026-11-30: a field added while drawing (the preview
    /// below the editor) left fewer values than fields. Drawing such a page
    /// must not panic; the new field simply waits for the next frame.
    /// Create refuses an existing file and a bad form name, says so by the
    /// button, and never leaves a half-made file behind.
    #[test]
    fn create_explains_and_leaves_nothing_half_made() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("made.db");
        let _ = std::fs::remove_file(&p);
        let mut app = App::new(None, None, None);
        app.create_project(&p.display().to_string(), "bad name");
        assert!(app.designer.create_error.as_deref().unwrap().contains("Form name"));
        assert!(!p.exists());
        app.create_project(&p.display().to_string(), "Cases");
        assert!(p.exists() && app.entry.is_some() && app.mode == Mode::Design);
        let mut again = App::new(None, None, None);
        again.create_project(&p.display().to_string(), "Cases");
        assert!(again.designer.create_error.as_deref().unwrap().contains("already exists"));
        assert_eq!(again.designer.existing.as_deref(), Some(p.display().to_string().as_str()));
    }

    #[test]
    fn fewer_values_than_fields_does_not_crash() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("grid.db");
        let _ = std::fs::remove_file(&p);
        model::create_demo(&p).unwrap();
        let form = Project::open(&p).unwrap().form("Outbreak").unwrap();
        let page = Some(form.pages[0].page_id);
        let ctx = egui::Context::default();
        for len in [0, 2, form.fields.len()] {
            let mut buf = vec![String::new(); len];
            let mut out = ctx.run_ui(Default::default(), |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    fields_grid(ui, "t", &form, page, &mut buf, &[], &[], &[], &Extra::default());
                });
            });
            out.textures_delta.clear(); // headless: nothing uploads the fonts
        }
    }

    #[test]
    fn server_addresses() {
        let sv = Server {
            host: "10.0.0.5".into(),
            port: "5432".into(),
            database: "survey".into(),
            user: "mya".into(),
            ..Default::default()
        };
        assert_eq!(sv.url(), "postgresql://mya@10.0.0.5:5432/survey");
        assert_eq!(
            Server { database: "survey".into(), ..Default::default() }.url(),
            "postgresql:///survey"
        );
        let full = with_password(&sv.url(), "p@ss word");
        assert_eq!(full, "postgresql://mya:p%40ss%20word@10.0.0.5:5432/survey");
        assert_eq!(redact(&full), sv.url());
        assert_eq!(redact("survey.db"), "survey.db");
    }

    /// Enter on a PostgreSQL server (runs when EPI_PG names one, e.g.
    /// postgresql:///): make a project there, enter, reopen.
    #[test]
    fn project_on_a_server() {
        let Ok(server) = std::env::var("EPI_PG") else { return };
        let admin = epi_data::db::Db::postgres(&format!("{server}postgres")).unwrap();
        admin.batch("DROP DATABASE IF EXISTS epitest_enter WITH (FORCE)").unwrap();
        admin.batch("CREATE DATABASE epitest_enter").unwrap();
        let mut app = App::new(None, None, None);
        app.server = Server { database: "epitest_enter".into(), ..Default::default() };
        app.path = app.server.url();
        let full = app.resolved().display().to_string();
        app.create_project(&full, "Cases");
        assert!(app.designer.create_error.is_none(), "{:?}", app.designer.create_error);
        assert!(app.entry.is_some() && app.mode == Mode::Design);
        let e = app.entry.as_mut().unwrap();
        let page = e.form.pages[0].page_id;
        e.project
            .add_field(
                "Cases",
                page,
                &epi_data::project::FieldDef::new("Name", "Name", FieldType::Text),
            )
            .unwrap();
        e.reload().unwrap();
        e.buf[0] = "Ma Hla".into();
        assert!(e.save().unwrap());
        // someone else opens the same project
        let other = Project::open(std::path::Path::new(&format!("{server}epitest_enter"))).unwrap();
        let f = other.form("Cases").unwrap();
        assert_eq!(other.records(&f).unwrap().len(), 1);
        // making it again is refused: it is there already
        let mut again = App::new(None, None, None);
        again.create_project(&format!("{server}epitest_enter"), "Cases");
        assert!(again.designer.create_error.unwrap().contains("already holds"));
    }

    #[test]
    fn designer_with_templates_and_a_sheet_draws() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("draw.db");
        let _ = std::fs::remove_file(&p);
        model::create_demo(&p).unwrap();
        let mut app = App::new(Some(p.display().to_string()), None, None);
        app.mode = Mode::Design;
        app.designer.templates_open = true;
        let csv = dir.join("draw.csv");
        std::fs::write(&csv, "Name,Age\nMya,3\nHla,40\n").unwrap();
        let data = epi_data::open(&csv, None).unwrap();
        let (template, design) = templates::from_sheet(&data, "People").unwrap();
        app.designer.sheet = Some(design::SheetPlan {
            file: csv,
            form_name: "People".into(),
            template,
            design,
            data,
            bring_rows: true,
        });
        let ctx = egui::Context::default();
        for w in [800.0, 1600.0] {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(w, 900.0),
                )),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| app.design_view(ui));
            out.textures_delta.clear();
        }
        assert!(app.designer.sheet.is_some());
    }
}
