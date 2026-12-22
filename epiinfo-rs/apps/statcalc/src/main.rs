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
mod result_export;
mod trend;
mod two_by_two;
mod widgets;

use eframe::egui;
use epi_ui::fonts::{SPACE, SPACE_L};
use epi_ui::lang::tr;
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
}

impl Calculator {
	const ALL: [Calculator; 8] = [
		Calculator::PopulationSurvey,
		Calculator::Cohort,
		Calculator::UnmatchedCaseControl,
		Calculator::ChiSquareForTrend,
		Calculator::TwoByTwo,
		Calculator::Poisson,
		Calculator::Binomial,
		Calculator::MatchedPair,
	];

	fn label(self) -> &'static str {
		match self {
			Calculator::PopulationSurvey => tr("Population survey"),
			Calculator::Cohort => tr("Cohort or cross-sectional"),
			Calculator::UnmatchedCaseControl => tr("Unmatched case-control"),
			Calculator::ChiSquareForTrend => tr("Chi square for trend"),
			Calculator::TwoByTwo => tr("Tables (2 x 2 x N)"),
			Calculator::Poisson => "Poisson (rare event vs. std.)",
			Calculator::Binomial => "Binomial (proportion vs. std.)",
			Calculator::MatchedPair => tr("Matched pair case-control"),
		}
	}

	fn group(self) -> &'static str {
		match self {
			Calculator::PopulationSurvey
			| Calculator::Cohort
			| Calculator::UnmatchedCaseControl => tr("Sample size and power"),
			_ => tr("Analysis of summary data"),
		}
	}
}

struct StatCalcApp {
	current: Calculator,
	anthstat: Option<anthstat::Panel>,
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
	result_export: result_export::ResultExport,
	result_menu_example: bool,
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
	fn new(shot: Option<PathBuf>, start: Option<Calculator>, nutrition: bool) -> Self {
		let mut app = Self {
			current: Calculator::TwoByTwo,
			anthstat: nutrition.then(|| {
				if shot.is_some() {
					anthstat::Panel::example()
				} else {
					Default::default()
				}
			}),
			two_by_two: Default::default(),
			population_survey: Default::default(),
			cohort: Default::default(),
			case_control: Default::default(),
			trend: Default::default(),
			poisson: Default::default(),
			binomial: Default::default(),
			matched_pair: Default::default(),
			font_sample: false,
			result_export: Default::default(),
			result_menu_example: false,
			shot: shot.map(|path| Screenshot {
				path,
				frames: 0,
				requested: false,
				done: Arc::new(AtomicBool::new(false)),
			}),
		};
		if app.shot.is_some() {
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
			let (path, done, ctx2) =
				(shot.path.clone(), shot.done.clone(), ctx.clone());
			ctx.request_screenshot(move |img| {
				let [w, h] = img.size;
				let bytes: Vec<u8> =
					img.pixels.iter().flat_map(|c| c.to_array()).collect();
				match image::save_buffer(
					&path,
					&bytes,
					w as u32,
					h as u32,
					image::ColorType::Rgba8,
				) {
					Ok(()) => eprintln!("saved {}", path.display()),
					Err(e) => {
						eprintln!("could not save {}: {e}", path.display())
					}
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

	#[cfg(target_os = "macos")]
	fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
		epi_ui::lifecycle::close_shortcuts(ctx);
	}

	fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
		epi_ui::options::windows(ui.ctx(), false);
		epi_ui::report::bar(ui, "statcalc");
		self.screenshot_step(&ui.ctx().clone());
		egui::Panel::top("app-bar").show(ui, |ui| {
			ui.add_space(SPACE);
			epi_ui::app_bar(ui, "StatCalc", |_| {});
			ui.add_space(SPACE);
		});
		if let Some(panel) = &mut self.anthstat {
			egui::CentralPanel::default().show(ui, |ui| {
				egui::ScrollArea::vertical().show(ui, |ui| panel.ui(ui));
			});
			return;
		}
		egui::Panel::left("menu").resizable(false).exact_size(230.0).show_separator_line(false).show(ui, |ui| {
			egui::ScrollArea::vertical().show(ui, |ui| {
				ui.add_space(SPACE);
				calculator_list(ui, &mut self.current);
			});
		});

		self.result_export.poll(ui.ctx(), frame);
		if !self.result_export.status.is_empty() {
			egui::Panel::bottom("result-export-status").show(ui, |ui| {
				ui.label(&self.result_export.status);
			});
		}
		egui::CentralPanel::default().show(ui, |ui| {
			if self.font_sample {
				epi_ui::fonts::sample(ui);
				return;
			}
			if self.current == Calculator::TwoByTwo {
				egui::ScrollArea::vertical().show(ui, |ui| {
					self.two_by_two.ui(ui, &mut self.result_export, self.result_menu_example);
				});
				return;
			}
			self.result_export.buttons(ui);
			let calculator = ui.scope(|ui| {
				egui::ScrollArea::vertical().show(ui, |ui| match self.current {
					Calculator::TwoByTwo => unreachable!(),
					Calculator::PopulationSurvey => {
						self.population_survey.ui(ui)
					}
					Calculator::Cohort => self.cohort.ui(ui),
					Calculator::UnmatchedCaseControl => {
						self.case_control.ui(ui)
					}
					Calculator::ChiSquareForTrend => self.trend.ui(ui, frame),
					Calculator::Poisson => self.poisson.ui(ui),
					Calculator::Binomial => self.binomial.ui(ui),
					Calculator::MatchedPair => self.matched_pair.ui(ui),
				})
			});
			self.result_export.menu(
				&calculator.response,
				calculator.inner.inner_rect.intersect(ui.clip_rect()),
				self.result_menu_example,
			);
		});
	}
}

/// The calculators under their group headings; a click picks one.
fn calculator_list(ui: &mut egui::Ui, current: &mut Calculator) {
	let mut group = "";
	for calc in Calculator::ALL {
		if calc.group() != group {
			group = calc.group();
			ui.add_space(SPACE_L);
			epi_ui::section(ui, egui::RichText::new(group).weak());
			ui.separator();
		}
		if ui.selectable_label(*current == calc, calc.label()).clicked() {
			*current = calc;
		}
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
	let mut nutrition = false;
	let mut strata_example = false;
	let mut theme = None;
	let mut font_sample = false;
	let mut result_menu_example = false;
	while let Some(a) = args.next() {
		match a.as_str() {
			"--screenshot" => shot = args.next().map(PathBuf::from),
			// Fill the stratified example on the Tables screen (for screenshots).
			"--strata-example" => strata_example = true,
			"--anthstat" => nutrition = true,
			"--font-sample" => font_sample = true,
			"--result-menu-example" => result_menu_example = true,
			// --theme light|dark: force a theme (for screenshots).
			"--theme" => {
				theme = match args.next().as_deref() {
					Some("light") => Some(egui::ThemePreference::Light),
					Some("dark") => Some(egui::ThemePreference::Dark),
					_ => None,
				}
			}
			// --open <n>: start on the n-th calculator in the menu (1-8).
			"--open" => {
				start = args.next().and_then(|n| n.parse::<usize>().ok()).and_then(
					|n| Calculator::ALL.get(n.wrapping_sub(1)).copied(),
				)
			}
			_ => {}
		}
	}
	let (name, key) = if nutrition {
		("Nutritional anthropometry", "anthstat")
	} else {
		("StatCalc", "statcalc")
	};
	let options = eframe::NativeOptions {
		viewport: epi_ui::viewport()
			.with_title(format!("{name} — Epi Info Sieben"))
			.with_inner_size([1200.0, 750.0])
			.with_min_inner_size([820.0, 580.0]),
		// Screenshot runs use the default size and leave the saved one alone.
		persist_window: shot.is_none(),
		persistence_path: epi_ui::portable::settings(&portable, key),
		..epi_ui::lifecycle::native_options()
	};
	eframe::run_native(
		name,
		options,
		Box::new(move |cc| {
			epi_ui::fonts::install(&cc.egui_ctx);
			epi_ui::lifecycle::started(&cc.egui_ctx);
			epi_ui::fonts::load_theme(&cc.egui_ctx, theme);
			let mut app = StatCalcApp::new(shot, start, nutrition);
			if strata_example {
				app.two_by_two.fill_strata_example();
			}
			app.font_sample = font_sample;
			app.result_menu_example = result_menu_example && app.shot.is_some();
			Ok(Box::new(app))
		}),
	)?;
	epi_ui::report::clean_exit("statcalc");
	Ok(())
}
