// a window program on Windows: no console window beside it
#![cfg_attr(windows, windows_subsystem = "windows")]
//! StatCalc — Epi Info's calculator for summary data, rebuilt with egui.
//!
//! Replaces `StatCalc/` (WinForms + WPF menu). The menu lists the same eight
//! calculators as Epi Info 7.

mod anthstat;
mod binomial;
mod case_control;
mod cohort;
mod matched_pair;
mod poisson;
mod population_survey;
mod trend;
mod two_by_two;
mod widgets;

use eframe::egui;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Calculator {
    PopulationSurvey,
    Cohort,
    UnmatchedCaseControl,
    ChiSquareForTrend,
    TwoByTwo,
    Poisson,
    Binomial,
    MatchedPair,
    AnthStat,
}

impl Calculator {
    const ALL: [Calculator; 9] = [
        Calculator::PopulationSurvey,
        Calculator::Cohort,
        Calculator::UnmatchedCaseControl,
        Calculator::ChiSquareForTrend,
        Calculator::TwoByTwo,
        Calculator::Poisson,
        Calculator::Binomial,
        Calculator::MatchedPair,
        Calculator::AnthStat,
    ];

    fn label(self) -> &'static str {
        match self {
            Calculator::PopulationSurvey => "Population survey",
            Calculator::Cohort => "Cohort or cross-sectional",
            Calculator::UnmatchedCaseControl => "Unmatched case-control",
            Calculator::ChiSquareForTrend => "Chi square for trend",
            Calculator::TwoByTwo => "Tables (2 x 2 x N)",
            Calculator::Poisson => "Poisson (rare event vs. std.)",
            Calculator::Binomial => "Binomial (proportion vs. std.)",
            Calculator::MatchedPair => "Matched pair case-control",
            Calculator::AnthStat => "Nutritional anthropometry",
        }
    }

    fn group(self) -> &'static str {
        match self {
            Calculator::PopulationSurvey
            | Calculator::Cohort
            | Calculator::UnmatchedCaseControl => "Sample size and power",
            Calculator::AnthStat => "Child growth",
            _ => "Analysis of summary data",
        }
    }
}

struct StatCalcApp {
    current: Calculator,
    anthstat: anthstat::Panel,
    two_by_two: two_by_two::TwoByTwoPanel,
    population_survey: population_survey::PopulationSurveyPanel,
    cohort: cohort::CohortPanel,
    case_control: case_control::CaseControlPanel,
    trend: trend::TrendPanel,
    poisson: poisson::PoissonPanel,
    binomial: binomial::BinomialPanel,
    matched_pair: matched_pair::MatchedPairPanel,
    shot: Option<Screenshot>,
    /// `--font-sample`: show the typography check instead of a calculator.
    font_sample: bool,
}

/// `--screenshot out.png`: fill the example, save the window as PNG, quit.
/// Used to check each calculator without clicking through it by hand.
struct Screenshot {
    path: PathBuf,
    frames: u32,
    requested: bool,
    done: Arc<AtomicBool>,
}

impl StatCalcApp {
    fn new(shot: Option<PathBuf>, start: Option<Calculator>) -> Self {
        let mut app = Self {
            current: Calculator::TwoByTwo,
            anthstat: Default::default(),
            two_by_two: Default::default(),
            population_survey: Default::default(),
            cohort: Default::default(),
            case_control: Default::default(),
            trend: Default::default(),
            poisson: Default::default(),
            binomial: Default::default(),
            matched_pair: Default::default(),
            font_sample: false,
            shot: shot.map(|path| Screenshot {
                path,
                frames: 0,
                requested: false,
                done: Arc::new(AtomicBool::new(false)),
            }),
        };
        if app.shot.is_some() {
            app.anthstat = anthstat::Panel::example();
            app.two_by_two.fill_example();
            app.trend.fill_example();
        }
        if let Some(c) = start {
            app.current = c;
        }
        app
    }

    fn screenshot_step(&mut self, ctx: &egui::Context) {
        let Some(shot) = &mut self.shot else { return };
        if shot.done.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        shot.frames += 1;
        if shot.frames >= 5 && !shot.requested {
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
}

impl eframe::App for StatCalcApp {
    /// Remember the theme between launches, but not during screenshot runs.
    fn persist_egui_memory(&self) -> bool {
        self.shot.is_none()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.screenshot_step(&ui.ctx().clone());
        egui::Panel::left("menu").resizable(false).exact_size(230.0).show(ui, |ui| {
            egui::Panel::bottom("display-footer").resizable(false).show(ui, |ui| {
                ui.horizontal(|ui| {
                    epi_ui::fonts::display_menu(ui);
                });
            });
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add_space(8.0);
                ui.heading("StatCalc");
                ui.label(egui::RichText::new("Epi Info, rebuilt in Rust").weak());
                let mut group = "";
                for calc in Calculator::ALL {
                    if calc.group() != group {
                        group = calc.group();
                        ui.add_space(12.0);
                        ui.label(egui::RichText::new(group).small().strong());
                        ui.separator();
                    }
                    if ui.selectable_label(self.current == calc, calc.label()).clicked() {
                        self.current = calc;
                    }
                }
            });
        });

        egui::CentralPanel::default().show(ui, |ui| {
            if self.font_sample {
                epi_ui::fonts::sample(ui);
                return;
            }
            egui::ScrollArea::vertical().show(ui, |ui| match self.current {
                Calculator::TwoByTwo => self.two_by_two.ui(ui),
                Calculator::PopulationSurvey => self.population_survey.ui(ui),
                Calculator::Cohort => self.cohort.ui(ui),
                Calculator::UnmatchedCaseControl => self.case_control.ui(ui),
                Calculator::ChiSquareForTrend => self.trend.ui(ui),
                Calculator::Poisson => self.poisson.ui(ui),
                Calculator::Binomial => self.binomial.ui(ui),
                Calculator::MatchedPair => self.matched_pair.ui(ui),
                Calculator::AnthStat => self.anthstat.ui(ui),
            });
        });
    }
}

fn main() -> eframe::Result {
    // portable (portable.txt beside the program): everything in Data/
    let portable = epi_ui::portable::setup();
    // a stop on a bug is written to logs/statcalc.log in the settings folder
    epi_ui::crash::install("statcalc");
    let mut args = std::env::args().skip(1);
    let mut shot = None;
    let mut start = None;
    let mut strata_example = false;
    let mut theme = None;
    let mut font_sample = false;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--screenshot" => shot = args.next().map(PathBuf::from),
            // Fill the stratified example on the Tables screen (for screenshots).
            "--strata-example" => strata_example = true,
            "--font-sample" => font_sample = true,
            // --theme light|dark: force a theme (for screenshots).
            "--theme" => {
                theme = match args.next().as_deref() {
                    Some("light") => Some(egui::ThemePreference::Light),
                    Some("dark") => Some(egui::ThemePreference::Dark),
                    _ => None,
                }
            }
            // --open <n>: start on the n-th calculator in the menu (1-9).
            "--open" => {
                start = args
                    .next()
                    .and_then(|n| n.parse::<usize>().ok())
                    .and_then(|n| Calculator::ALL.get(n.wrapping_sub(1)).copied())
            }
            _ => {}
        }
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("StatCalc — Epi Info Sieben")
            .with_inner_size([1100.0, 800.0])
            .with_min_inner_size([820.0, 580.0]),
        // Screenshot runs use the default size and leave the saved one alone.
        persist_window: shot.is_none(),
        persistence_path: epi_ui::portable::settings(&portable, "statcalc"),
        ..Default::default()
    };
    eframe::run_native(
        "StatCalc",
        options,
        Box::new(move |cc| {
            epi_ui::fonts::install(&cc.egui_ctx);
            if let Some(t) = theme {
                cc.egui_ctx.set_theme(t);
            }
            let mut app = StatCalcApp::new(shot, start);
            if strata_example {
                app.two_by_two.fill_strata_example();
            }
            app.font_sample = font_sample;
            Ok(Box::new(app))
        }),
    )
}
