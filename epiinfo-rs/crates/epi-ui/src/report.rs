//! Offer the local crash report on the next launch.
use eframe::egui;
use std::fs;
use std::sync::OnceLock;

static REPORT: OnceLock<Option<String>> = OnceLock::new();

fn changed_log(program: &str) -> Option<String> {
	let path = crate::crash::log_file(program)?;
	let size = fs::metadata(&path).ok()?.len();
	if size == 0
		|| fs::read_to_string(path.with_extension("seen")).ok() == Some(size.to_string())
	{
		return None;
	}
	fs::read_to_string(path).ok()
}

pub fn clean_exit(program: &str) {
	let Some(path) = crate::crash::log_file(program) else { return };
	if let Ok(meta) = fs::metadata(&path) {
		let noted = fs::write(path.with_extension("seen"), meta.len().to_string());
		epi_data::files::report("note that the crash log was seen", noted);
	}
}

/// GitHub refuses issue links much over 8 KB, so the body is cut until the
/// encoded link fits (a backtrace grows about threefold when encoded).
fn issue_url(title: &str, body: &str) -> String {
	let mut keep = 6000;
	loop {
		let mut url = url::Url::parse(
			"https://github.com/jiraiya-hh/epi-info-sieben-rust-rebuild/issues/new",
		)
		.unwrap();
		url.query_pairs_mut()
			.append_pair("title", title)
			.append_pair("body", &body.chars().take(keep).collect::<String>());
		if url.as_str().len() <= 8000 || keep == 0 {
			return url.into();
		}
		keep = keep * 3 / 4;
	}
}

fn issue(ctx: &egui::Context, title: &str, body: &str) {
	ctx.open_url(egui::OpenUrl::new_tab(issue_url(title, body)));
}

pub fn problem(ctx: &egui::Context) {
	issue(
		ctx,
		"Epi Info Sieben problem",
		&format!(
			"Version {}\nOS: {} {}",
			env!("CARGO_PKG_VERSION"),
			std::env::consts::OS,
			std::env::consts::ARCH
		),
	);
}

fn last_entry<'a>(log: &'a str, program: &str) -> &'a str {
	let header = format!(" UTC {program} ");
	let start = log
		.rmatch_indices('\n')
		.map(|(i, _)| i + 1)
		.find(|&i| log[i..].get(19..).is_some_and(|s| s.starts_with(&header)))
		.unwrap_or(0);
	&log[start..]
}

pub fn bar(ui: &mut egui::Ui, program: &str) {
	let Some(log) = REPORT.get_or_init(|| changed_log(program)) else { return };
	let ctx = ui.ctx().clone();
	let id = egui::Id::unique("show crash report");
	let mut open = ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
	egui::Panel::top("crash notice").show(ui, |ui| {
		ui.horizontal_wrapped(|ui| {
			ui.label("Epi Info Sieben closed unexpectedly last time.");
			if ui.button("Show report").clicked() {
				open = true;
			}
			if ui.button("Report on GitHub").clicked() {
				issue(
					&ctx,
					&format!("Epi Info Sieben {program} crash"),
					last_entry(log, program),
				);
			}
		});
	});
	egui::Window::new("Crash report").open(&mut open).show(&ctx, |ui| {
		if ui.button("Copy").clicked() {
			ctx.copy_text(log.clone());
		}
		egui::ScrollArea::both().show(ui, |ui| {
			ui.monospace(log);
		});
	});
	ctx.data_mut(|d| d.insert_temp(id, open));
}

#[cfg(test)]
mod tests {
	#[test]
	fn issue_link_fits_github() {
		let body = "at epi_ui::crash::write_to (src/crash.rs:41)\n".repeat(500);
		let url = super::issue_url("Crash", &body);
		assert!(url.len() <= 8000);
		assert!(url.contains("body=at+epi_ui"));
	}
}
