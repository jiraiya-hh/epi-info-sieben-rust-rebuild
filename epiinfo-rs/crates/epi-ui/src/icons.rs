//! Shared Lucide icons. See the notices in assets/icons.

use eframe::egui;

macro_rules! icons {
	($($variant:ident => $file:literal),+ $(,)?) => {
		#[derive(Clone, Copy)]
		pub enum Icon { $($variant),+ }

		impl Icon {
			fn asset(self) -> (&'static str, &'static str) {
				match self {
					$(Self::$variant => ($file, include_str!(concat!("../assets/icons/", $file, ".svg")))),+
				}
			}
		}
	};
}

icons! {
	Forms => "forms",
	Enter => "enter",
	Classic => "classic",
	Dashboard => "dashboard",
	Maps => "maps",
	StatCalc => "statcalc",
	Nutrition => "nutrition",
	Type => "type",
	Text => "text",
	Hash => "hash",
	Calendar => "calendar",
	Clock => "clock",
	CalendarClock => "calendar-clock",
	ToggleLeft => "toggle-left",
	SquareCheck => "square-check",
	CircleDot => "circle-dot",
	List => "list",
	ListTree => "list-tree",
	Heading => "heading",
	Group => "group",
	Table => "table",
	Link => "link",
	Image => "image",
	Copy => "copy",
	Fingerprint => "fingerprint",
	MousePointerClick => "mouse-pointer-click",
	Phone => "phone",
	CaseUpper => "case-upper",
	ChevronsLeft => "chevrons-left",
	ChevronLeft => "chevron-left",
	ChevronRight => "chevron-right",
	ChevronsRight => "chevrons-right",
	Search => "search",
	Plus => "plus",
	Save => "save",
	Trash => "trash-2",
	Pencil => "pencil",
	ArrowRight => "arrow-right",
	ArrowLeft => "arrow-left",
	X => "x",
	Refresh => "refresh-cw",
	Filter => "filter",
	Play => "play",
	TextCursorInput => "text-cursor-input",
	ArrowUp => "arrow-up",
	ArrowDown => "arrow-down",
}

#[derive(Clone, Copy)]
pub enum Size {
	Small,
	Medium,
	Large,
}

impl Size {
	pub const fn points(self) -> f32 {
		match self {
			Self::Small => 16.0,
			Self::Medium => 20.0,
			Self::Large => 24.0,
		}
	}
}

pub fn install(ctx: &egui::Context) {
	egui_extras::install_image_loaders(ctx);
}

/// The icon in the theme's text colour.
pub fn image(ui: &egui::Ui, icon: Icon, size: Size) -> egui::Image<'static> {
	tinted(ui, icon, size, ui.visuals().text_color())
}

/// The icon in a chosen colour (white on the start window's coloured circles).
pub fn tinted(ui: &egui::Ui, icon: Icon, size: Size, ink: egui::Color32) -> egui::Image<'static> {
	let (name, svg) = icon.asset();
	let color = format!("{:02x}{:02x}{:02x}", ink.r(), ink.g(), ink.b());
	let uri = format!("bytes://sieben-icon-{name}-{color}.svg");
	let ctx = ui.ctx();
	if ctx.try_load_bytes(&uri).is_err() {
		let color = format!("#{color}");
		let svg = svg.replace("currentColor", &color).replace("#ffffff", &color);
		ctx.include_bytes(uri.clone(), svg.into_bytes());
	}
	egui::Image::new(uri).fit_to_exact_size(egui::Vec2::splat(size.points()))
}

/// A toolbar button with a symbol and a visible label.
pub fn button(
	ui: &egui::Ui,
	icon: Icon,
	label: impl Into<egui::WidgetText>,
) -> egui::Button<'static> {
	egui::Button::new((image(ui, icon, Size::Small), label.into()))
}

/// A compact button for cases where the surrounding UI supplies context.
pub fn icon_button(ui: &egui::Ui, icon: Icon) -> egui::Button<'static> {
	egui::Button::new(image(ui, icon, Size::Small)).small()
}
