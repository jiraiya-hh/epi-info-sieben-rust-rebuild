// a window program on Windows: no console window beside it
#![cfg_attr(windows, windows_subsystem = "windows")]
//! Epi Info Analysis, rebuilt in Rust with egui.
//!
//! The window of Epi Info's "Classic Analysis": a command list on the left
//! (click to insert a template), the program editor below, and the output
//! above it — results as Epi Info lays them out, graphs drawn in place.
//! The current dataset's variables are listed under the commands; clicking
//! one inserts its name at the cursor.
//!
//! Programs run with the same interpreter as `epi run`
//! (`epi_analysis::program`). Run with Ctrl+Enter.
//!
//!   epi-analysis [program.pgm] [--run] [--theme light|dark] [--screenshot out.png]
//!                [--dialog COMMAND]   (open a command's dialog at start, e.g. LOGISTIC; SAVE: the save box)
//!                [--save-output]      (with --run: also save the output as a web page)

use eframe::egui;

mod dialogs;
use dialogs::{Dialog, Vars};
use epi_analysis::program::{parse, Ask, AskKind, Asker, RunError, Session, Stmt};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

/// Command templates, grouped as in Epi Info's command tree. CAPITALS are
/// for the user to replace.
const COMMANDS: &[(&str, &[(&str, &str)])] = &[
    (
        "Data",
        &[
            ("READ", "READ {data.csv}"),
            ("LIST", "LIST *"),
            ("SELECT", "SELECT <variable> > 18"),
            ("SORT", "SORT <variable>"),
            ("DEFINE", "DEFINE <new_variable> NUMERIC"),
            ("ASSIGN", "ASSIGN <new_variable> = <variable> * 2"),
            ("RECODE", "RECODE <variable> TO <new_group>\n  LOVALUE - 14 = \"Child\"\n  15 - HIVALUE = \"Adult\"\nEND"),
            ("IF", "IF <variable> >= 15 THEN\n  ASSIGN <new_variable> = (+)\nELSE\n  ASSIGN <new_variable> = (-)\nEND"),
            ("TYPEOUT", "TYPEOUT \"Note\""),
            ("WRITE", "WRITE REPLACE \"Text\" {out.csv} *"),
            ("SUMMARIZE", "SUMMARIZE N::COUNT() TO Summary"),
            ("MERGE", "MERGE {other.csv} <key>::<key>"),
            ("RELATE", "RELATE {lab.csv} <key>::<related_key>"),
            ("DISPLAY", "DISPLAY DBVARIABLES"),
            ("HIDE", "HIDE <variable>"),
            ("UNHIDE", "UNHIDE *"),
            ("UNDEFINE", "UNDEFINE <new_variable>"),
            ("DELETE", "DELETE <variable> < 0"),
            ("UNDELETE", "UNDELETE *"),
            ("CANCEL SORT", "CANCEL SORT"),
        ],
    ),
    (
        "Output",
        &[
            ("ROUTEOUT", "ROUTEOUT {~/Documents/EpiInfo/report.html} REPLACE"),
            ("CLOSEOUT", "CLOSEOUT"),
            ("HEADER", "HEADER 1 \"Report title\""),
            ("DIALOG", "DIALOG \"Oldest age to include?\" MAXAGE NUMERIC TITLETEXT=\"Filter\"\nSELECT <variable> <= MAXAGE"),
            ("SET", "SET PROCESS = UNDELETED MISSING = OFF PERCENTS = ON STATISTICS = COMPLETE YN = \"Yes\", \"No\", \"(.)\""),
            ("RUNPGM", "RUNPGM {other.pgm}"),
            ("QUIT", "QUIT"),
        ],
    ),
    (
        "Statistics",
        &[
            ("FREQ", "FREQ <variable>"),
            ("TABLES", "TABLES <exposure> OUTCOME"),
            ("MEANS", "MEANS <variable> GROUP"),
            ("MATCH", "MATCH <exposure> <case> MATCHVAR = <matched_set>"),
            ("MAP (areas)", "MAP COUNT(<key>) <area> :: {~/Documents/EpiInfo/districts.kml} : <map_key>"),
            ("MAP (points)", "MAP POINTS <latitude> <longitude> * <group>"),
        ],
    ),
    (
        "Advanced statistics",
        &[
            ("LOGISTIC", "LOGISTIC OUTCOME = <exposure> <variable>"),
            ("LOGISTIC (matched)", "LOGISTIC <case> = <exposure> MATCHVAR=<matched_set>"),
            ("REGRESS", "REGRESS OUTCOME = PREDICTOR"),
            ("KMSURVIVAL", "KMSURVIVAL TIME = GROUP * STATUS (1)"),
            ("COXPH", "COXPH TIME = TERM * STATUS (1)"),
        ],
    ),
    (
        "Graphs",
        &[
            ("Epi curve", "GRAPH ONSET GRAPHTYPE=\"Epi Curve\" INTERVAL=\"1 Days\""),
            ("Column", "GRAPH <variable> * GROUP GRAPHTYPE=\"Column\""),
            ("Bar", "GRAPH <variable> GRAPHTYPE=\"Bar\""),
            ("Line", "GRAPH <variable> GRAPHTYPE=\"Line\""),
            ("Pie", "GRAPH <variable> GRAPHTYPE=\"Pie\""),
            ("Box Plot", "GRAPH <variable> GRAPHTYPE=\"Box Plot\""),
            ("Scatter", "GRAPH X Y GRAPHTYPE=\"Scatter\""),
        ],
    ),
];

/// A piece of output: text, an error, or graph `n` of the last run.
enum Block {
    Text(String),
    Frequency(epi_analysis::report::FrequencyOutput, String),
    /// A TYPEOUT with formatting: the styled web-page fragment, plus the
    /// plain text for the window.
    Typeout {
        html: String,
        plain: String,
    },
    /// A quiet marker, e.g. "Ran lines 3–4".
    Note(String),
    Error(String),
    Graph(usize),
}

/// A structured piece of output waiting to be placed in the right order.
enum Piece {
    Freq(epi_analysis::report::FrequencyOutput),
    Typeout(String),
}

struct App {
    program: String,
    /// The program file (open / save), as typed.
    path: String,
    output: Vec<Block>,
    graphs: Vec<epi_graph::Chart>,
    /// Increases with every run, so graph images are never served stale.
    run_id: u64,
    /// "Oswego: 75 records, 22 variables" and the variables, after a run.
    dataset: Option<(String, Vec<(String, &'static str)>)>,
    status: String,
    /// The open command dialog, if any.
    dialog: Option<Dialog>,
    /// What the dialogs offer: the dataset's variables and values.
    vars: Vars,
    preview: Option<Receiver<Result<(Vars, String), String>>>,
    vars_from_session: bool,
    /// The session of the last run: running a selection continues it
    /// (data read, records selected, sorted), as in Epi Info.
    session: Option<Session>,
    /// Filter for the variables list.
    var_filter: String,
    /// The "Save as web page" box, open with this file name.
    save_as: Option<String>,
    /// The page saved last, for Open page / Open folder.
    last_saved: Option<PathBuf>,
    shot: Option<Screenshot>,
    /// A program running in the background (DIALOG can pause it).
    running: Option<Running>,
    /// A DIALOG box waiting for the user.
    asking: Option<Asking>,
    /// For waking the window from the running program.
    ctx: Option<egui::Context>,
    /// The system's Open / Save window.
    files: epi_ui::files::FileWindow,
}

struct Running {
    done: Receiver<(Session, Result<(), RunError>, Option<Vars>)>,
    questions: Receiver<(Ask, Sender<Option<String>>)>,
    before: usize,
    label: Option<String>,
}

struct Asking {
    ask: Ask,
    reply: Sender<Option<String>>,
    answer: String,
}

struct Screenshot {
    path: PathBuf,
    frames: u32,
    requested: bool,
    done: Arc<AtomicBool>,
}

/// The default folder for saved output.
const OUTPUT_FOLDER: &str = "~/Documents/EpiInfo";

/// The editor's id, stable across frames (to read its cursor).
fn editor_id() -> egui::Id {
    egui::Id::unique("program-editor")
}

impl App {
    fn new(file: Option<PathBuf>, run: bool, shot: Option<PathBuf>) -> App {
        let mut app = App {
            program: String::new(),
            path: String::new(),
            output: Vec::new(),
            graphs: Vec::new(),
            run_id: 0,
            dataset: None,
            status:
                "Write a program below, or pick a command on the left. Choose Run all to run it."
                    .into(),
            dialog: None,
            vars: Vars::default(),
            preview: None,
            vars_from_session: false,
            session: None,
            var_filter: String::new(),
            save_as: None,
            last_saved: None,
            shot: shot.map(|path| Screenshot {
                path,
                frames: 0,
                requested: false,
                done: Arc::new(AtomicBool::new(false)),
            }),
            running: None,
            asking: None,
            ctx: None,
            files: Default::default(),
        };
        if let Some(f) = file {
            if is_program(&f) {
                app.path = f.display().to_string();
                app.open();
            } else {
                // a project or data file (from the start window): read it
                if !cfg!(test) {
                    epi_ui::recent::add(&f);
                }
                // a project with several forms: start with the first; the
                // status names the others
                let parts = epi_data::parts(&f).unwrap_or_default();
                app.program = match parts.first() {
                    Some(form) if parts.len() > 1 => format!("READ {{{}}}:{form}\n", f.display()),
                    _ => format!("READ {{{}}}\n", f.display()),
                };
                app.status = if parts.len() > 1 {
                    format!(
                        "Choose Run all to read the data. Other forms here: {}.",
                        parts[1..].join(", ")
                    )
                } else {
                    "Choose Run all to read the data, then add commands below.".into()
                };
            }
        }
        if run {
            app.run();
        }
        app
    }

    fn base_dir(&self) -> PathBuf {
        let p = PathBuf::from(self.path.trim());
        match p.parent() {
            Some(d) if !self.path.trim().is_empty() && !d.as_os_str().is_empty() => d.to_path_buf(),
            _ => std::env::current_dir().unwrap_or_default(),
        }
    }

    fn open(&mut self) {
        match std::fs::read_to_string(self.path.trim()) {
            Ok(s) => {
                self.program = s;
                self.status = format!("Opened {}", self.path.trim());
            }
            Err(e) => self.status = format!("Could not open {}: {e}", self.path.trim()),
        }
    }

    fn save(&mut self) {
        if self.path.trim().is_empty() {
            self.status = "Type a file name (e.g. outbreak.pgm) in the box first.".into();
            return;
        }
        match std::fs::write(self.path.trim(), &self.program) {
            Ok(()) => self.status = format!("Saved {}", self.path.trim()),
            Err(e) => self.status = format!("Could not save {}: {e}", self.path.trim()),
        }
    }

    /// Run the whole program in a fresh session (output cleared).
    fn run(&mut self) {
        let src = self.program.clone();
        self.execute(&src, true, None);
    }

    /// Run the selected lines (or the cursor's line) in the current session,
    /// adding to the output. The lines keep their numbers in error messages.
    fn run_selection(&mut self, ctx: &egui::Context) {
        let chars = self.program.chars().count();
        let (a, b) = egui::text_edit::TextEditState::load(ctx, editor_id())
            .and_then(|s| s.cursor.char_range())
            .map(|r| {
                let (x, y) = (r.primary.index.0.min(chars), r.secondary.index.0.min(chars));
                (x.min(y), x.max(y))
            })
            .unwrap_or((chars, chars));
        let Some((src, label)) = selected_lines(&self.program, a, b) else {
            self.status = "Nothing to run on this line; select some commands.".into();
            return;
        };
        let needs_read = self.session.as_ref().is_none_or(|s| s.data.is_none())
            && parse(&src).is_ok_and(|p| p.first().is_some_and(|cmd| needs_data(&cmd.stmt)));
        if needs_read {
            if let Some(read) = self.program.lines().find(|l| parse(l).is_ok_and(|p| matches!(p.as_slice(), [cmd] if matches!(cmd.stmt, epi_analysis::program::Stmt::Read { .. })))) {
                self.execute(&format!("{read}\n{src}"), false, Some(format!("the first READ, then {label}")));
                return;
            }
        }
        self.execute(&src, false, Some(label));
    }

    fn execute(&mut self, src: &str, fresh: bool, label: Option<String>) {
        if self.running.is_some() {
            self.status = "Still running the last program…".into();
            return;
        }
        self.preview = None;
        if fresh {
            self.output.clear();
            self.session = None;
            self.vars_from_session = false;
        }
        self.run_id += 1;
        let program = match parse(src) {
            Ok(p) => p,
            Err(e) => {
                self.output.push(Block::Error(format!("{e}. No commands ran in this run.")));
                self.status = "Syntax error. See Output.".into();
                return;
            }
        };
        let base = self.base_dir();
        let mut session = self.session.take().unwrap_or_else(|| Session::new(base));
        if let Some(l) = &label {
            self.output.push(Block::Note(format!("Ran {l}")));
        }
        session.frequency_output = Some(Vec::new());
        session.typeout_output = Some(Vec::new());
        let before = session.output.len();
        // DIALOG questions come to the window; the program waits for the answer
        let (qtx, qrx) = channel::<(Ask, Sender<Option<String>>)>();
        let wake = self.ctx.clone();
        session.asker = Some(Asker(Box::new(move |q: &Ask| {
            let (tx, rx) = channel();
            qtx.send((q.clone(), tx)).ok()?;
            if let Some(c) = &wake {
                c.request_repaint();
            }
            rx.recv().ok().flatten()
        })));
        let (dtx, drx) = channel();
        let wake = self.ctx.clone();
        // These commands leave column names, types and source values unchanged.
        let reuse_vars = self.vars_from_session
            && program.iter().all(|cmd| {
                matches!(
                    cmd.stmt,
                    Stmt::Freq { .. }
                        | Stmt::Select(_)
                        | Stmt::Sort { .. }
                        | Stmt::Tables { .. }
                        | Stmt::Means { .. }
                )
            });
        let cached = reuse_vars.then(|| self.vars.clone());
        std::thread::spawn(move || {
            let r = session.run(&program);
            let vars = cached.or_else(|| session.data.as_ref().map(vars_of));
            let _ = dtx.send((session, r, vars));
            if let Some(c) = wake {
                c.request_repaint();
            }
        });
        self.running = Some(Running { done: drx, questions: qrx, before, label });
        self.status = "Running…".into();
    }

    /// Pick up a question or the end of the running program.
    fn poll_run(&mut self) {
        let Some(run) = &self.running else { return };
        if self.asking.is_none() {
            if let Ok((ask, reply)) = run.questions.try_recv() {
                let answer = match &ask.kind {
                    AskKind::Choice(c) => c.first().cloned().unwrap_or_default(),
                    _ => String::new(),
                };
                self.asking = Some(Asking { ask, reply, answer });
            }
        }
        let Ok((session, result, vars)) = run.done.try_recv() else { return };
        let run = self.running.take().expect("running");
        self.asking = None;
        self.vars_from_session = vars.is_some();
        if let Some(vars) = vars {
            self.vars = vars;
        }
        self.finish(session, result, run.before, run.label);
    }

    /// The DIALOG box.
    fn dialog_box(&mut self, ctx: &egui::Context) {
        let Some(a) = &mut self.asking else { return };
        let mut done: Option<Option<String>> = None;
        egui::Window::new(a.ask.title.clone())
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(&a.ask.prompt);
                ui.add_space(6.0);
                let mut enter = false;
                match &a.ask.kind {
                    AskKind::Message => {}
                    AskKind::YesNo => {
                        ui.horizontal(|ui| {
                            for v in ["Yes", "No"] {
                                if ui.button(v).clicked() {
                                    done = Some(Some(v.to_string()));
                                }
                            }
                        });
                    }
                    AskKind::Choice(c) => {
                        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                            for v in c {
                                ui.radio_value(&mut a.answer, v.clone(), v);
                            }
                        });
                    }
                    k => {
                        let hint = match k {
                            AskKind::Number => "a number".to_string(),
                            AskKind::Date => "YYYY-MM-DD".to_string(),
                            AskKind::DateTime => "YYYY-MM-DD HH:MM".to_string(),
                            AskKind::Time => "HH:MM".to_string(),
                            AskKind::File { write: true, extensions } => {
                                if extensions.is_empty() {
                                    "file to write, e.g. ~/Documents/EpiInfo/out.csv".to_string()
                                } else {
                                    format!("file to write ({})", extensions.join(", "))
                                }
                            }
                            AskKind::File { write: false, extensions } => {
                                if extensions.is_empty() {
                                    "file to read, e.g. ~/Documents/EpiInfo/data.csv".to_string()
                                } else {
                                    format!("file to read ({})", extensions.join(", "))
                                }
                            }
                            _ => String::new(),
                        };
                        ui.horizontal(|ui| {
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut a.answer)
                                    .hint_text(hint.as_str())
                                    .desired_width(240.0),
                            );
                            r.request_focus();
                            enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if let AskKind::File { write, extensions } = k {
                                if ui
                                    .button("Choose…")
                                    .on_hover_text("Open the file window")
                                    .clicked()
                                {
                                    let exts: Vec<&str> = if extensions.is_empty() {
                                        (if *write {
                                            epi_ui::files::OUTPUT.1
                                        } else {
                                            epi_ui::files::DATA.1
                                        })
                                        .to_vec()
                                    } else {
                                        extensions.iter().map(String::as_str).collect()
                                    };
                                    let label =
                                        if *write { "Files to write" } else { "Data files" };
                                    let name = if *write {
                                        Some(epi_ui::files::file_name(&a.answer, "out.csv"))
                                    } else {
                                        None
                                    };
                                    self.files.show(
                                        ui.ctx(),
                                        "dialog",
                                        &a.ask.title,
                                        epi_ui::files::start_dir(&a.answer),
                                        (label, &exts),
                                        name.as_deref(),
                                    );
                                }
                            }
                        });
                    }
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if !matches!(a.ask.kind, AskKind::YesNo) && (ui.button("OK").clicked() || enter)
                    {
                        done = Some(Some(a.answer.clone()));
                    }
                    if !matches!(a.ask.kind, AskKind::Message) && ui.button("Cancel").clicked() {
                        done = Some(None);
                    }
                });
            });
        if let Some(answer) = done {
            let a = self.asking.take().expect("asking");
            let _ = a.reply.send(answer);
        }
    }

    /// Show what a finished run printed and drew.
    fn finish(
        &mut self,
        mut session: Session,
        result: Result<(), RunError>,
        before: usize,
        label: Option<String>,
    ) {
        session.asker = None;
        // "[graph n: title]" lines mark where each graph goes; FREQ and
        // TYPEOUT ranges carry their own richer pieces, in the order they ran.
        let mut start = before;
        let mut pieces: Vec<(std::ops::Range<usize>, Piece)> = Vec::new();
        for table in session.frequency_output.take().unwrap_or_default() {
            let range = table.range.clone();
            pieces.push((range, Piece::Freq(table)));
        }
        for typed in session.typeout_output.take().unwrap_or_default() {
            let range = typed.range.clone();
            pieces.push((range, Piece::Typeout(typed.html)));
        }
        pieces.sort_by(|a, b| a.0.start.cmp(&b.0.start));
        for (range, piece) in pieces {
            append_output(&mut self.output, &session.output[start..range.start]);
            match piece {
                Piece::Freq(table) => {
                    let plain = session.output[range.clone()].to_owned();
                    self.output.push(Block::Frequency(table, plain));
                }
                Piece::Typeout(html) => {
                    let plain = session.output[range.clone()].to_owned();
                    self.output.push(Block::Typeout { html, plain });
                }
            }
            start = range.end;
        }
        append_output(&mut self.output, &session.output[start..]);
        self.graphs = session.graphs.clone();
        self.dataset = session.data.as_ref().map(|d| {
            let vars = d.columns.iter().map(|c| (c.name.clone(), kind_name(&c.data))).collect();
            let records = match &session.selected {
                Some(mask) => format!(
                    "{} of {} records selected",
                    mask.iter().filter(|v| **v).count(),
                    d.rows()
                ),
                None => format!("{} records", d.rows()),
            };
            (
                format!(
                    "{}{records}, {} variables",
                    session.data_name.as_ref().map(|s| format!("{s} · ")).unwrap_or_default(),
                    d.columns.len()
                ),
                vars,
            )
        });
        match result {
            Ok(()) => {
                let what = label.unwrap_or_else(|| "the program".into());
                self.status = format!(
                    "Ran {what}. {} graph{} so far.",
                    self.graphs.len(),
                    if self.graphs.len() == 1 { "" } else { "s" }
                );
            }
            Err(e) => {
                self.output.push(Block::Error(e.to_string()));
                self.status = "Stopped at an error.".into();
            }
        }
        self.session = Some(session);
    }

    /// Save the output (results and graphs) as a web page that opens in any
    /// browser and prints: next to the program, or in the working folder.
    /// Where saved output goes by default, always the same folder so it is
    /// easy to find: ~/Documents/EpiInfo/<program>-output.html.
    fn suggested_output_path(&self) -> String {
        let stem = PathBuf::from(self.path.trim())
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .filter(|s| !s.is_empty());
        format!("{OUTPUT_FOLDER}/{}-output.html", stem.as_deref().unwrap_or("analysis"))
    }

    /// Save the output as a web page at `written` (as typed: ~ allowed,
    /// ".html" added when missing, folders created).
    fn save_output_to(&mut self, written: &str) -> bool {
        if self.output.is_empty() {
            self.status = "Nothing to save yet: run something first.".into();
            return false;
        }
        let file = output_file(&self.base_dir(), written);
        if let Some(dir) = file.parent() {
            if let Err(e) = std::fs::create_dir_all(dir) {
                self.status = format!("Could not make the folder {}: {e}", dir.display());
                return false;
            }
        }
        let title = file
            .file_stem()
            .map(|s| s.to_string_lossy().trim_end_matches("-output").to_string())
            .unwrap_or_else(|| "Analysis output".into());
        let html = output_html(&title, &self.output, &self.graphs, &self.program);
        match std::fs::write(&file, html) {
            Ok(()) => {
                self.status = format!("Output saved to {}", file.display());
                self.last_saved = Some(file);
                true
            }
            Err(e) => {
                self.status = format!("Could not save the output: {e}");
                false
            }
        }
    }

    /// The "Save as web page" box: an editable file name, Save / Cancel.
    fn save_window(&mut self, ctx: &egui::Context) {
        let Some(mut written) = self.save_as.take() else { return };
        let (mut keep, mut save) = (true, false);
        egui::Window::new("Save as web page")
            .collapsible(false)
            .resizable(false)
            .min_width(520.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, -40.0])
            .show(ctx, |ui| {
                ui.label("File name (results, graphs and the program in one .html):");
                let r = ui.add(egui::TextEdit::singleline(&mut written).desired_width(500.0));
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    save = true;
                }
                let file = output_file(&self.base_dir(), &written);
                ui.label(
                    egui::RichText::new(format!("Saves to {}", file.display())).small().weak(),
                );
                if file.exists() {
                    ui.label(
                        egui::RichText::new("A file with this name exists and will be replaced.")
                            .small()
                            .color(ui.visuals().warn_fg_color),
                    );
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(!written.trim().is_empty(), egui::Button::new("Save"))
                        .clicked()
                    {
                        save = true;
                    }
                    if ui.button("Cancel").clicked()
                        || ui.input(|i| i.key_pressed(egui::Key::Escape))
                    {
                        keep = false;
                    }
                });
            });
        if save && !written.trim().is_empty() {
            keep = !self.save_output_to(&written); // stay open if it failed
        }
        if keep {
            self.save_as = Some(written);
        }
    }

    /// Insert text at the editor's cursor (or at the end), on its own line
    /// for commands.
    fn insert(&mut self, ctx: &egui::Context, text: &str, own_line: bool) {
        let id = editor_id();
        let state = egui::text_edit::TextEditState::load(ctx, id);
        let at = state
            .as_ref()
            .and_then(|s| s.cursor.char_range())
            .map_or(self.program.chars().count(), |r| {
                r.primary.index.0.min(self.program.chars().count())
            });
        let byte = self.program.char_indices().nth(at).map_or(self.program.len(), |(b, _)| b);
        let mut piece = text.to_string();
        if own_line {
            if byte > 0 && !self.program[..byte].ends_with('\n') {
                piece.insert(0, '\n');
            }
            piece.push('\n');
        }
        self.program.insert_str(byte, &piece);
        if let Some(mut s) = state {
            let new = at + piece.chars().count();
            s.cursor
                .set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(new))));
            s.store(ctx, id);
        }
        ctx.memory_mut(|m| m.request_focus(id));
    }

    fn preview_read(&mut self, ctx: &egui::Context, r: &dialogs::ReadD) {
        let path = epi_data::resolve(&self.base_dir(), &r.path);
        let part = r.part.clone();
        let (tx, rx) = channel();
        let wake = ctx.clone();
        std::thread::spawn(move || {
            let what = (!part.is_empty()).then_some(part.as_str());
            let preview = epi_data::open(&path, what)
                .map(|data| {
                    let status = format!(
                        "{}: {} records, {} variables",
                        path.display(),
                        data.rows(),
                        data.columns.len()
                    );
                    (vars_of(&data), status)
                })
                .map_err(|e| format!("Could not read it: {e}"));
            let _ = tx.send(preview);
            wake.request_repaint();
        });
        self.preview = Some(rx);
        self.status = "Reading variables…".into();
    }

    /// The open command dialog: fields, the command it writes, and Insert /
    /// Insert & Run / Cancel.
    fn dialog_window(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.dialog.take() else { return };
        let (mut keep, mut insert, mut run) = (true, false, false);
        egui::Window::new(d.title())
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, -40.0])
            .show(ctx, |ui| {
                if self.vars.list.is_empty() && !matches!(d, Dialog::Read(_)) {
                    ui.label(
                        egui::RichText::new(
                            "No data yet: READ a file and run, or type variable names.",
                        )
                        .weak(),
                    );
                    ui.add_space(4.0);
                }
                d.ui(ui, &self.vars);
                match &mut d {
                    Dialog::Read(r) if r.browse => {
                        r.browse = false;
                        self.files.show(
                            ui.ctx(),
                            "read",
                            "Choose the data",
                            epi_ui::files::start_dir(&r.path),
                            epi_ui::files::DATA,
                            None,
                        );
                    }
                    Dialog::Write(w) if w.browse => {
                        w.browse = false;
                        let name = epi_ui::files::file_name(&w.path, "out.csv");
                        self.files.show(
                            ui.ctx(),
                            "write",
                            "Write the data to",
                            epi_ui::files::start_dir(&w.path),
                            epi_ui::files::OUTPUT,
                            Some(&name),
                        );
                    }
                    _ => {}
                }
                ui.add_space(8.0);
                ui.separator();
                let cmd = d.command();
                match &cmd {
                    Ok(c) => {
                        ui.label(egui::RichText::new(c).monospace());
                    }
                    Err(e) => {
                        ui.label(egui::RichText::new(format!("To finish: {e}")).weak());
                    }
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let ok = cmd.is_ok();
                    if ui.add_enabled(ok, egui::Button::new("Insert")).clicked() {
                        insert = true;
                    }
                    if ui.add_enabled(ok, egui::Button::new("Insert & Run")).clicked() {
                        insert = true;
                        run = true;
                    }
                    if ui.button("Cancel").clicked()
                        || ui.input(|i| i.key_pressed(egui::Key::Escape))
                    {
                        keep = false;
                    }
                });
            });
        if insert {
            if let Ok(c) = d.command() {
                if let Dialog::Read(r) = &d {
                    if !run {
                        self.preview_read(ctx, r);
                    }
                }
                self.insert(ctx, &c, true);
                if run {
                    self.run();
                }
            }
            keep = false;
        }
        if keep {
            self.dialog = Some(d);
        }
    }

    fn screenshot_step(&mut self, ctx: &egui::Context) {
        let Some(shot) = &mut self.shot else { return };
        if shot.done.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        shot.frames += 1;
        // a few frames for the graphs to load
        if shot.frames >= 12 && !shot.requested && self.running.is_none() {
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

    fn graph_image(&self, ui: &egui::Ui, n: usize) -> Option<egui::Image<'static>> {
        let chart = self.graphs.get(n)?;
        let dark = ui.visuals().dark_mode;
        let theme = if dark { epi_graph::Theme::Dark } else { epi_graph::Theme::Light };
        let uri = format!(
            "bytes://graph-{}-{n}-{}.svg",
            self.run_id,
            if dark { "dark" } else { "light" }
        );
        // built once: a map with its street tiles is large
        if ui.ctx().try_load_bytes(&uri).is_ok() {
            return Some(egui::Image::new(uri));
        }
        let svg = epi_graph::svg(chart, theme, 900.0, 480.0);
        Some(egui::Image::from_bytes(uri, svg.into_bytes()))
    }
}

/// The lines a selection touches (chars `a..b` of `program`), whole, with
/// blank lines in front so the parser numbers them as the editor does; and
/// a label ("line 3", "lines 3–5"). `None` when they are empty.
fn needs_data(stmt: &epi_analysis::program::Stmt) -> bool {
    use epi_analysis::program::Stmt::*;
    matches!(
        stmt,
        Select(Some(_))
            | Assign { .. }
            | If { .. }
            | Recode { .. }
            | Freq { .. }
            | Tables { .. }
            | Means { .. }
            | CsFreq { .. }
            | CsTables { .. }
            | CsMeans { .. }
            | Logistic { .. }
            | KmSurvival { .. }
            | Graph(_)
            | Display { .. }
            | Hide { .. }
            | MapAreas { .. }
            | MapPoints { .. }
            | Match { .. }
            | Delete { .. }
            | Undelete(_)
            | Summarize { .. }
            | Merge { .. }
            | Relate { .. }
            | Write { .. }
            | CoxPh { .. }
            | Regress { .. }
            | List { .. }
            | Sort { .. }
    )
}

fn selected_lines(program: &str, a: usize, b: usize) -> Option<(String, String)> {
    let chars: Vec<char> = program.chars().collect();
    let (a, b) = (a.min(b).min(chars.len()), a.max(b).min(chars.len()));
    // a selection ending at the start of a line does not take that line
    let b = if b > a && chars.get(b - 1) == Some(&'\n') { b - 1 } else { b };
    let start = chars[..a].iter().rposition(|c| *c == '\n').map_or(0, |i| i + 1);
    let end = chars[b..].iter().position(|c| *c == '\n').map_or(chars.len(), |i| b + i);
    let lines: String = chars[start..end].iter().collect();
    if lines.trim().is_empty() {
        return None;
    }
    let first = chars[..start].iter().filter(|c| **c == '\n').count();
    let count = lines.split('\n').count();
    let label = if count == 1 {
        format!("line {}", first + 1)
    } else {
        format!("lines {}–{}", first + 1, first + count)
    };
    Some((format!("{}{lines}", "\n".repeat(first)), label))
}

/// Open a file or folder with the desktop's default application
/// (`xdg-open` on Linux, `open` on macOS, `explorer` on Windows).
fn open_with_desktop(path: &std::path::Path) -> String {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    };
    match std::process::Command::new(program)
        .arg(path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        Ok(_) => format!("Opened {}", path.display()),
        Err(e) => format!("Could not open {} ({program}: {e})", path.display()),
    }
}

/// The output file for a typed name: ~ expanded, relative to `base`, and
/// ".html" added unless it already ends in .html/.htm.
fn output_file(base: &std::path::Path, written: &str) -> PathBuf {
    let p = epi_data::resolve(base, written);
    let ext = p.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
    if matches!(ext.as_deref(), Some("html") | Some("htm")) {
        p
    } else {
        PathBuf::from(format!("{}.html", p.display()))
    }
}

/// The output as a standalone web page: results, graphs (light theme) and
/// the program at the end.
fn output_html(
    title: &str,
    blocks: &[Block],
    graphs: &[epi_graph::Chart],
    program: &str,
) -> String {
    let esc = |t: &str| t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let mut body = String::new();
    for b in blocks {
        match b {
            Block::Frequency(t, plain) => {
                body.push_str("<table>");
                for (i, row) in t.rows.iter().enumerate() {
                    let tag = if i == 0 { "th" } else { "td" };
                    body.push_str("<tr>");
                    for cell in row {
                        body.push_str(&format!("<{tag}>{}</{tag}>", esc(cell)));
                    }
                    body.push_str("</tr>");
                }
                body.push_str("</table>");
                if t.missing > 0 {
                    body.push_str(&format!("<p>{} missing, excluded</p>", t.missing));
                }
                body.push_str(&format!(
                    "<details><summary>Plain text</summary><pre>{}</pre></details>",
                    esc(plain)
                ));
            }
            Block::Text(t) => body.push_str(&format!("<pre>{}</pre>\n", esc(t.trim_end()))),
            Block::Typeout { html, .. } => body.push_str(&format!("{html}\n")),
            Block::Note(t) => body.push_str(&format!("<p class=\"note\">{}</p>\n", esc(t))),
            Block::Error(e) => {
                body.push_str(&format!("<p class=\"error\">Error: {}</p>\n", esc(e)))
            }
            Block::Graph(n) => {
                if let Some(c) = graphs.get(*n) {
                    body.push_str(&format!(
                        "<figure>{}</figure>\n",
                        epi_graph::svg(c, epi_graph::Theme::Light, 900.0, 480.0)
                    ));
                }
            }
        }
    }
    let (title, program) = (esc(title), esc(program.trim_end()));
    format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{title}</title>\n<style>\nbody {{ background:#fcfcfb; color:#0b0b0b; font-family: 'Noto Sans', sans-serif; max-width: 980px; margin: 24px auto; padding: 0 16px; }}\nh1 {{ font-family: 'Noto Sans', sans-serif; font-weight:600; font-size: 22px; }}\npre {{ font-size: 13px; line-height: 1.35; overflow-x: auto; }}\nfigure {{ margin: 12px 0; }} figure svg {{ max-width: 100%; height: auto; }}\n.note {{ color:#66645e; font-size: 12px; border-top: 1px solid #e1e0d9; padding-top: 6px; }}\n.error {{ color:#c0392b; }}\ndetails {{ color:#52514e; margin-top: 24px; }}\n</style></head><body>\n<h1>{title}</h1>\n{body}<details><summary>Program</summary><pre>{program}</pre></details>\n</body></html>\n"
    )
}

/// Variables and their first distinct values, for the dialogs.
fn vars_of(d: &epi_data::Dataset) -> Vars {
    Vars {
        list: d.columns.iter().map(|c| (c.name.clone(), kind_name(&c.data))).collect(),
        values: d
            .columns
            .iter()
            .map(|c| {
                let mut v: Vec<String> = Vec::new();
                for i in 0..d.rows() {
                    if let Some(l) = c.label(i) {
                        if !v.contains(&l) {
                            v.push(l);
                            if v.len() >= 30 {
                                break;
                            }
                        }
                    }
                }
                v.sort();
                (c.name.clone(), v)
            })
            .collect(),
    }
}

fn kind_name(d: &epi_data::ColumnData) -> &'static str {
    use epi_data::ColumnData::*;
    match d {
        Number(_) => "number",
        Text(_) => "text",
        YesNo(_) => "yes/no",
        Date(_) => "date",
        DateTime(_) => "date-time",
    }
}

impl eframe::App for App {
    fn persist_egui_memory(&self) -> bool {
        self.shot.is_none()
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.files.set_parent(frame);
        let ctx = ui.ctx().clone();
        self.ctx = Some(ctx.clone());
        if let Some((tag, p)) = self.files.take() {
            let path = p.display().to_string();
            match tag.as_str() {
                "open" => {
                    self.preview = None;
                    self.path = path;
                    self.open();
                }
                "save" => {
                    self.path = if p.extension().is_none() { format!("{path}.pgm") } else { path };
                    self.save();
                }
                "read" => {
                    if let Some(Dialog::Read(r)) = &mut self.dialog {
                        r.path = path;
                        r.look();
                    }
                }
                "write" => {
                    if let Some(Dialog::Write(w)) = &mut self.dialog {
                        w.path = path;
                    }
                }
                "dialog" => {
                    if let Some(a) = &mut self.asking {
                        a.answer = path;
                    }
                }
                _ => {}
            }
        }
        if let Some(result) = self.preview.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.preview = None;
            match result {
                Ok((vars, status)) => {
                    self.vars = vars;
                    self.vars_from_session = false;
                    self.status = status;
                }
                Err(message) => self.status = message,
            }
        }
        self.poll_run();
        if self.running.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        self.dialog_box(&ctx);
        self.screenshot_step(&ctx);
        // Ctrl+Shift+Enter: run the selection; Ctrl+Enter: run all
        if ctx.input_mut(|i| {
            i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::Enter)
        }) {
            self.run_selection(&ctx);
        } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter)) {
            self.run();
        }

        egui::Panel::left("commands").resizable(true).default_size(240.0).show(ui, |ui| {
            ui.add_space(8.0);
            ui.heading("Analysis");
            ui.label(egui::RichText::new("Epi Info, rebuilt in Rust").weak());
            let mut insert = None;
            let height = ui.available_height();
            egui::Panel::top(("variables-panel", self.dataset.is_some()))
                .resizable(self.dataset.is_some())
                .default_size(if self.dataset.is_some() { height * 0.55 } else { 72.0 })
                .min_size(64.0)
                .max_size((height - 96.0).max(64.0))
                .show(ui, |ui| {
                    // the dataset's variables first: what the commands work on
                    if let Some((summary, vars)) = &self.dataset {
                        ui.add_space(8.0);
                        egui::CollapsingHeader::new(
                            egui::RichText::new(format!("Variables ({})", vars.len())).strong(),
                        )
                        .id_salt("vars")
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new(summary).small().weak());
                            if vars.len() > 12 {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.var_filter)
                                        .hint_text("find a variable")
                                        .desired_width(f32::INFINITY),
                                );
                            }
                            let f = self.var_filter.to_lowercase();
                            egui::ScrollArea::vertical()
                                .id_salt("vars-scroll")
                                .max_height(ui.available_height())
                                .show(ui, |ui| {
                                    for (name, kind) in vars.iter().filter(|(n, _)| {
                                        f.is_empty() || n.to_lowercase().contains(&f)
                                    }) {
                                        let r = ui
                                            .selectable_label(
                                                false,
                                                egui::RichText::new(name).monospace(),
                                            )
                                            .on_hover_text(format!("{kind} — click to insert"));
                                        if r.clicked() {
                                            insert = Some((name.clone(), false));
                                        }
                                    }
                                });
                        });
                    } else {
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new(
                                "No data yet. Use READ to open a file; its variables appear here.",
                            )
                            .small()
                            .weak(),
                        );
                    }
                });
            egui::ScrollArea::vertical().id_salt("commands-scroll").show(ui, |ui| {
                for (group, cmds) in COMMANDS {
                    ui.add_space(6.0);
                    egui::CollapsingHeader::new(egui::RichText::new(*group).strong())
                        .id_salt(*group)
                        .default_open(true)
                        .show(ui, |ui| {
                            for (label, template) in *cmds {
                                if ui
                                    .selectable_label(false, *label)
                                    .on_hover_text(*template)
                                    .clicked()
                                {
                                    match Dialog::for_command(label) {
                                        Some(d) => self.dialog = Some(d),
                                        None => insert = Some((template.to_string(), true)),
                                    }
                                }
                            }
                        });
                }
                if let Some((t, own_line)) = insert {
                    self.insert(&ctx, &t, own_line);
                }
                ui.add_space(14.0);
                ui.separator();
                ui.horizontal(|ui| {
                    epi_ui::fonts::display_menu(ui);
                });
            });
        });

        egui::Panel::bottom("editor").resizable(true).default_size(260.0).show(ui, |ui| {
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("Program").strong());
                if ui
                    .button("▶ Run all")
                    .on_hover_text(if cfg!(target_os = "macos") {
                        "Run the whole program (⌘+Return)"
                    } else {
                        "Run the whole program (Ctrl+Enter)"
                    })
                    .clicked()
                {
                    self.run();
                }
                if ui
                    .button("▶ Run selection")
                    .on_hover_text(if cfg!(target_os = "macos") {
                        "Run the selection or current line (⌘+Shift+Return)"
                    } else {
                        "Run the selection or current line (Ctrl+Shift+Enter)"
                    })
                    .clicked()
                {
                    self.run_selection(&ctx);
                }
                ui.separator();
                if ui.button("Open…").on_hover_text("Open a program (.pgm)").clicked() {
                    self.files.show(
                        &ctx,
                        "open",
                        "Open a program",
                        epi_ui::files::start_dir(&self.path),
                        epi_ui::files::PROGRAM,
                        None,
                    );
                }
                if ui
                    .button("Save")
                    .on_hover_text(if self.path.trim().is_empty() {
                        "Choose where to save".to_string()
                    } else {
                        format!("Save to {}", self.path.trim())
                    })
                    .clicked()
                {
                    if self.path.trim().is_empty() {
                        self.files.show(
                            &ctx,
                            "save",
                            "Save the program",
                            epi_ui::files::start_dir(""),
                            epi_ui::files::PROGRAM,
                            Some("analysis.pgm"),
                        );
                    } else {
                        self.save();
                    }
                }
                ui.menu_button("More", |ui| {
                    if ui.button("Save as…").clicked() {
                        let name = epi_ui::files::file_name(&self.path, "analysis.pgm");
                        self.files.show(
                            &ctx,
                            "save",
                            "Save the program",
                            epi_ui::files::start_dir(&self.path),
                            epi_ui::files::PROGRAM,
                            Some(&name),
                        );
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut self.path)
                            .hint_text("no file yet")
                            .desired_width(220.0),
                    );
                    if ui.button("New").clicked() {
                        self.preview = None;
                        self.program.clear();
                        self.path.clear();
                    }
                });
                ui.separator();
                ui.label(egui::RichText::new(&self.status).weak());
            });
            ui.add_space(4.0);
            egui::ScrollArea::vertical().id_salt("editor-scroll").show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut self.program)
                        .id(editor_id())
                        .code_editor()
                        .desired_width(f32::INFINITY)
                        .desired_rows(10)
                        .hint_text("READ {oswego.csv}\nFREQ ILL\nTABLES VANILLA ILL"),
                );
            });
        });

        self.dialog_window(&ctx);
        self.save_window(&ctx);

        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Output");
                if !self.output.is_empty() {
                    if ui
                        .small_button("Save as web page")
                        .on_hover_text("Results and graphs as an .html file, next to the program")
                        .clicked()
                    {
                        self.save_as = Some(self.suggested_output_path());
                    }
                    if ui.small_button("Clear").clicked() {
                        self.output.clear();
                    }
                }
                if let Some(f) = self.last_saved.clone() {
                    ui.separator();
                    let name =
                        f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    ui.label(egui::RichText::new(format!("Saved: {name}")).small().weak())
                        .on_hover_text(f.display().to_string());
                    if ui
                        .small_button("Open page")
                        .on_hover_text("Open it in the web browser")
                        .clicked()
                    {
                        self.status = open_with_desktop(&f);
                    }
                    if ui
                        .small_button("Open folder")
                        .on_hover_text(
                            f.parent().map(|p| p.display().to_string()).unwrap_or_default(),
                        )
                        .clicked()
                    {
                        self.status = open_with_desktop(f.parent().unwrap_or(&f));
                    }
                }
            });
            ui.separator();
            ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
            egui::ScrollArea::both().auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
                if self.output.is_empty() {
                    ui.label(
                        egui::RichText::new("Results appear here when the program runs.").weak(),
                    );
                }
                for b in &self.output {
                    match b {
                        Block::Text(t) => {
                            ui.add(
                                egui::Label::new(egui::RichText::new(t.trim_end()).monospace())
                                    .extend(),
                            );
                        }
                        Block::Typeout { html: _, plain } => {
                            ui.add(
                                egui::Label::new(egui::RichText::new(plain.trim_end()).monospace())
                                    .extend(),
                            );
                        }
                        Block::Frequency(t, plain) => {
                            ui.push_id(t.range.start, |ui| {
                                epi_ui::report(ui, &t.rows, t.missing, plain)
                            });
                        }
                        Block::Error(e) => {
                            ui.colored_label(ui.visuals().error_fg_color, format!("Error: {e}"));
                        }
                        Block::Note(t) => {
                            ui.add_space(4.0);
                            ui.separator();
                            ui.label(egui::RichText::new(t).small().weak());
                        }
                        Block::Graph(n) => {
                            if let Some(img) = self.graph_image(ui, *n) {
                                let w = ui.available_width().min(900.0);
                                ui.add(img.fit_to_exact_size(egui::vec2(w, w * 480.0 / 900.0)));
                            }
                        }
                    }
                }
            });
        });
    }
}

fn append_output(blocks: &mut Vec<Block>, output: &str) {
    let mut text = String::new();
    for line in output.lines() {
        let n = line
            .trim()
            .strip_prefix("[graph ")
            .and_then(|r| r.split(':').next())
            .and_then(|n| n.parse::<usize>().ok());
        match n {
            Some(n) if n > 0 => {
                if !text.trim().is_empty() {
                    blocks.push(Block::Text(std::mem::take(&mut text)));
                }
                text.clear();
                blocks.push(Block::Graph(n - 1));
            }
            _ => {
                text.push_str(line);
                text.push('\n');
            }
        }
    }
    if !text.trim().is_empty() {
        blocks.push(Block::Text(text));
    }
}

/// An Analysis program (.pgm or plain text), not data to read.
fn is_program(f: &std::path::Path) -> bool {
    !matches!(
        f.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref(),
        Some("db" | "sqlite" | "mdb" | "accdb" | "csv" | "xlsx" | "xls" | "xlsm" | "ods")
    )
}

fn main() -> eframe::Result {
    // portable (portable.txt beside the program): everything in Data/
    let portable = epi_ui::portable::setup();
    // a stop on a bug is written to logs/analysis.log in the settings folder
    epi_ui::crash::install("analysis");
    let mut args = std::env::args().skip(1);
    let (mut file, mut run, mut shot, mut theme, mut dialog, mut save_output) =
        (None, false, None, None, None, false);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--run" => run = true,
            "--dialog" => dialog = args.next(),
            "--save-output" => save_output = true,
            "--screenshot" => shot = args.next().map(PathBuf::from),
            "--theme" => {
                theme = match args.next().as_deref() {
                    Some("light") => Some(egui::ThemePreference::Light),
                    Some("dark") => Some(egui::ThemePreference::Dark),
                    _ => None,
                }
            }
            f => file = Some(PathBuf::from(f)),
        }
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Analysis — Epi Info Sieben")
            .with_inner_size([1280.0, 860.0])
            .with_min_inner_size([900.0, 600.0]),
        persist_window: shot.is_none(),
        persistence_path: epi_ui::portable::settings(&portable, "analysis"),
        ..Default::default()
    };
    eframe::run_native(
        "EpiInfoAnalysis",
        options,
        Box::new(move |cc| {
            epi_ui::fonts::install(&cc.egui_ctx);
            egui_extras::install_image_loaders(&cc.egui_ctx);
            if let Some(t) = theme {
                cc.egui_ctx.set_theme(t);
            }
            let mut app = App::new(file, run, shot);
            app.dialog = dialog.as_deref().and_then(Dialog::for_command);
            if dialog.as_deref() == Some("SAVE") {
                app.save_as = Some(app.suggested_output_path());
            }
            if save_output {
                let p = app.suggested_output_path();
                app.save_output_to(&p);
                eprintln!("{}", app.status);
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROG: &str = "READ {a.csv}\nFREQ ILL\nTABLES A B\n\nMEANS AGE";

    #[test]
    fn cursor_runs_its_line() {
        // cursor inside "FREQ ILL" (line 2), no selection
        let at = PROG.find("ILL").unwrap();
        let (src, label) = selected_lines(PROG, at, at).unwrap();
        assert_eq!(label, "line 2");
        assert_eq!(src, "\nFREQ ILL");
    }

    #[test]
    fn selection_widens_to_whole_lines() {
        let a = PROG.find("ILL").unwrap();
        let b = PROG.find(" B").unwrap();
        let (src, label) = selected_lines(PROG, b, a).unwrap(); // either direction
        assert_eq!(label, "lines 2–3");
        assert_eq!(src, "\nFREQ ILL\nTABLES A B");
        // parsed, the commands keep the editor's line numbers
        let p = epi_analysis::program::parse(&src).unwrap();
        assert_eq!(p.iter().map(|l| l.line).collect::<Vec<_>>(), [2, 3]);
    }

    #[test]
    fn selection_ending_at_a_line_start_stops_before_it() {
        let a = 0;
        let b = PROG.find("FREQ").unwrap(); // start of line 2
        assert_eq!(selected_lines(PROG, a, b).unwrap().1, "line 1");
    }

    #[test]
    fn blank_line_runs_nothing() {
        let at = PROG.find("\n\n").unwrap() + 1;
        assert!(selected_lines(PROG, at, at).is_none());
    }

    #[test]
    fn output_file_names() {
        let base = std::path::Path::new("/work");
        assert_eq!(output_file(base, "report"), PathBuf::from("/work/report.html"));
        assert_eq!(output_file(base, "out/Oswego.HTML"), PathBuf::from("/work/out/Oswego.HTML"));
        let home = PathBuf::from(std::env::var_os("HOME").unwrap());
        assert_eq!(
            output_file(base, "~/Documents/EpiInfo/a"),
            home.join("Documents/EpiInfo/a.html")
        );
    }

    #[test]
    fn output_page_has_results_graphs_and_program() {
        let chart = epi_graph::Chart {
            title: "Onset".into(),
            x_title: String::new(),
            y_title: String::new(),
            kind: epi_graph::Kind::Pie { slices: vec![("A".into(), 1.0)] },
        };
        let blocks = [
            Block::Note("Ran line 2".into()),
            Block::Text("ILL  <Yes>\n".into()),
            Block::Graph(0),
            Block::Error("x".into()),
        ];
        let html = output_html("oswego", &blocks, &[chart], "FREQ ILL");
        assert!(html.starts_with("<!doctype html>"));
        assert!(html.contains("<pre>ILL  &lt;Yes&gt;</pre>"));
        assert!(html.contains("<figure><svg"));
        assert!(html.contains("<p class=\"error\">Error: x</p>"));
        assert!(html.contains("<summary>Program</summary><pre>FREQ ILL</pre>"));
    }

    #[test]
    fn output_page_keeps_typeout_styling() {
        let blocks = [Block::Typeout {
            html: "<FONT SIZE=\"12\" COLOR=\"RED\"><B>Hi</B></FONT><BR/>".into(),
            plain: "Hi".into(),
        }];
        let html = output_html("t", &blocks, &[], "");
        assert!(html.contains("<FONT SIZE=\"12\" COLOR=\"RED\"><B>Hi</B></FONT><BR/>"), "{html}");
    }

    #[test]
    fn dialog_waits_for_the_answer() {
        let cases = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/epi-analysis/tests/cases.csv");
        let mut app = App::new(None, false, None);
        app.program = format!("READ {{{}}}\nDIALOG \"Which village?\" V DBVALUES cases VILLAGE\nSELECT VILLAGE = V\nLIST NAME\n", cases.display());
        let ctx = egui::Context::default();
        let frame = |app: &mut App| {
            let mut out = ctx.run_ui(Default::default(), |ui| {
                app.ctx = Some(ui.ctx().clone());
                app.poll_run();
                app.dialog_box(ui.ctx());
            });
            out.textures_delta.clear();
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        app.run();
        for _ in 0..200 {
            frame(&mut app);
            if app.asking.is_some() {
                break;
            }
        }
        let a = app.asking.as_ref().expect("the box is up");
        assert_eq!(a.ask.kind, AskKind::Choice(vec!["Demoso".into(), "Loikaw".into()]));
        // it waits, however many frames pass
        for _ in 0..30 {
            frame(&mut app);
        }
        assert!(app.asking.is_some() && app.running.is_some());
        let a = app.asking.take().unwrap();
        a.reply.send(Some("Loikaw".into())).unwrap();
        for _ in 0..400 {
            frame(&mut app);
            if app.running.is_none() {
                break;
            }
        }
        assert!(app.running.is_none());
        let text: String = app
            .output
            .iter()
            .filter_map(|b| if let Block::Text(t) = b { Some(t.as_str()) } else { None })
            .collect();
        assert!(
            text.contains("V = Loikaw") && text.contains("Daw Mya") && !text.contains("Ko Aung"),
            "{text}"
        );
        // the session goes on: running a selection uses V
        assert!(app.session.as_ref().unwrap().data.as_ref().unwrap().column("V").is_some());
    }
}
