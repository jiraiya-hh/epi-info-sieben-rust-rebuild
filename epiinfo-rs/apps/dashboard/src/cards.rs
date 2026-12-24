//! The cards: their heads, results and layout.

use super::*;

/// A card's text result, with its frequency and means tables drawn as tables.
pub(super) fn card_text(ui: &mut egui::Ui, o: &model::CardOut) {
	ui.vertical(|ui| {
		let mut start = 0;
		for table in &o.frequencies {
			let prefix = o.text[start..table.range.start].trim();
			if !prefix.is_empty() {
				ui.monospace(prefix);
			}
			ui.push_id(table.range.start, |ui| {
				epi_ui::report(
					ui,
					&table.rows,
					table.missing,
					&o.text[table.range.clone()],
					&table.header_rows,
					&table.tail,
					&table.statistic,
				)
			});
			start = table.range.end;
		}
		let tail = o.text[start..].trim();
		if !tail.is_empty() {
			ui.add(egui::Label::new(egui::RichText::new(tail).monospace()).extend());
		}
	});
}

/// The status line's button for its file; returns a new status on error.
pub(super) fn status_file_button(
	ui: &mut egui::Ui,
	file: Option<&(PathBuf, StatusFile)>,
) -> Option<String> {
	let (path, kind) = file?;
	match kind {
		StatusFile::Saved => {
			let folder = path.parent()?;
			ui.small_button(tr("Show folder"))
				.clicked()
				.then(|| epi_ui::files::open_with_desktop(folder))
				.filter(|m| !m.is_empty())
		}
		StatusFile::Program => {
			if !ui.small_button(tr("Open in Analysis")).clicked() {
				return None;
			}
			let args = [path.display().to_string()];
			epi_ui::launch::launch("epi-analysis", "Epi Info Analysis", &args).err()
		}
	}
}

/// Turn a new Chart card into a daily epi curve of `date`, if known.
pub(super) fn epi_curve_card(c: &mut Card, date: Option<String>) {
	c.chart = "Epi Curve".into();
	c.interval = "1 day".into();
	if let Some(d) = date {
		c.a = d;
	}
}

/// A card's title, its filter, and the Edit and Remove buttons. Returns the
/// button clicked, and the title when the card can be dragged by it.
pub(super) fn card_header(
	ui: &mut egui::Ui,
	card: &Card,
	i: usize,
	movable: bool,
) -> (Option<CardAction>, Option<egui::Response>) {
	let mut action = None;
	let mut handle = None;
	ui.horizontal(|ui| {
		let title = epi_ui::section(ui, card.title());
		if movable {
			handle = Some(title
				.interact(egui::Sense::drag())
				.on_hover_and_drag_cursor(egui::CursorIcon::Grab)
				.on_hover_text(tr("Drag to move")));
		}
		if !card.filter.trim().is_empty() {
			ui.label(egui::RichText::new(format!("where {}", card.filter.trim()))
				.small()
				.weak());
		}
		ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
			if ui.add(icons::icon_button(ui, Icon::X))
				.on_hover_text(tr("Remove the card"))
				.clicked()
			{
				action = Some((i, "remove"));
			}
			if ui.add(egui::Button::new((
				icons::image(ui, Icon::Pencil, icons::Size::Small),
				tr("Edit"),
			))
			.small())
				.on_hover_text(tr("Change the card"))
				.clicked()
			{
				action = Some((i, "edit"));
			}
			if card.kind == Kind::Map
				&& ui.small_button(tr("Big map"))
					.on_hover_text(tr(
						"Fill the window: move, zoom and point at places",
					))
					.clicked()
			{
				action = Some((i, "big-map"));
			}
		});
	});
	(action, handle)
}

impl App {
	/// A card's settings; changes are run at once. Returns a file asked for.
	pub(super) fn card_settings(&mut self, ui: &mut egui::Ui, i: usize) -> Option<CardAction> {
		let mut action = None;
		let vars = self.results.as_ref().map(|r| r.vars.clone()).unwrap_or_default();
		let (facilities, file) = {
			let c = &self.dash.cards[i];
			(c.facilities.clone(), c.file.clone())
		};
		let site_attrs = (!facilities.is_empty()).then(|| self.attrs(&facilities));
		let map_attrs = (!file.trim().is_empty()).then(|| self.attrs(&file));
		let card = &mut self.dash.cards[i];
		let areas = card.kind == Kind::Map && card.chart != "Points";
		let attrs = map_attrs.filter(|_| areas);
		let out = self.results.as_ref().and_then(|r| r.cards.get(i));
		let children = out.map_or(&[][..], |o| o.children.as_slice());
		let groups = out.map_or(&[][..], |o| o.groups.as_slice());
		let dates = self.results.as_ref().map_or(&[][..], |r| r.date_vars.as_slice());
		let (changed, browse) =
			edit_card(ui, i, card, &vars, (children, groups, dates), attrs.as_ref());
		if changed {
			self.time_index.remove(&i);
			if self.playing == Some(i) {
				self.playing = None;
			}
			self.dirty = true;
		}
		if card.kind == Kind::Map {
			let (changed, pick_file) = facility_settings(
				ui,
				i,
				&mut card.facilities,
				&mut card.facility_name,
				site_attrs.as_ref(),
			);
			self.dirty |= changed;
			if pick_file {
				action = Some((i, "facility-file"));
			}
		}
		if browse {
			action = Some((i, "map-file"));
		}
		action
	}
}
