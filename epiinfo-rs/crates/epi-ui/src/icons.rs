//! Shared Lucide icons. See the notices in assets/icons.

use eframe::egui;

/// Every icon of the programs; the drawing is in `assets/icons`.
#[derive(Clone, Copy)]
pub enum Icon {
	Forms,
	Enter,
	Classic,
	Dashboard,
	Maps,
	StatCalc,
	Nutrition,
	Type,
	Text,
	Hash,
	Calendar,
	Clock,
	CalendarClock,
	ToggleLeft,
	SquareCheck,
	CircleDot,
	List,
	ListTree,
	Heading,
	Group,
	Table,
	Link,
	Image,
	Copy,
	Fingerprint,
	MousePointerClick,
	Phone,
	CaseUpper,
	ChevronsLeft,
	ChevronLeft,
	ChevronRight,
	ChevronsRight,
	Search,
	Plus,
	Save,
	Trash,
	Pencil,
	ArrowRight,
	ArrowLeft,
	X,
	Refresh,
	Filter,
	Play,
	TextCursorInput,
	ArrowUp,
	ArrowDown,
	Smartphone,
	Laptop,
	Wifi,
	Globe,
	FileLock,
	FileCheck,
}

/// The file name (without .svg) and the drawing.
macro_rules! svg {
	($name:literal) => {
		($name, include_str!(concat!("../assets/icons/", $name, ".svg")))
	};
}

impl Icon {
	/// The file name (without .svg) and the drawing.
	fn asset(self) -> (&'static str, &'static str) {
		match self {
			Self::Forms => svg!("forms"),
			Self::Enter => svg!("enter"),
			Self::Classic => svg!("classic"),
			Self::Dashboard => svg!("dashboard"),
			Self::Maps => svg!("maps"),
			Self::StatCalc => svg!("statcalc"),
			Self::Nutrition => svg!("nutrition"),
			Self::Type => svg!("type"),
			Self::Text => svg!("text"),
			Self::Hash => svg!("hash"),
			Self::Calendar => svg!("calendar"),
			Self::Clock => svg!("clock"),
			Self::CalendarClock => svg!("calendar-clock"),
			Self::ToggleLeft => svg!("toggle-left"),
			Self::SquareCheck => svg!("square-check"),
			Self::CircleDot => svg!("circle-dot"),
			Self::List => svg!("list"),
			Self::ListTree => svg!("list-tree"),
			Self::Heading => svg!("heading"),
			Self::Group => svg!("group"),
			Self::Table => svg!("table"),
			Self::Link => svg!("link"),
			Self::Image => svg!("image"),
			Self::Copy => svg!("copy"),
			Self::Fingerprint => svg!("fingerprint"),
			Self::MousePointerClick => svg!("mouse-pointer-click"),
			Self::Phone => svg!("phone"),
			Self::CaseUpper => svg!("case-upper"),
			Self::ChevronsLeft => svg!("chevrons-left"),
			Self::ChevronLeft => svg!("chevron-left"),
			Self::ChevronRight => svg!("chevron-right"),
			Self::ChevronsRight => svg!("chevrons-right"),
			Self::Search => svg!("search"),
			Self::Plus => svg!("plus"),
			Self::Save => svg!("save"),
			Self::Trash => svg!("trash-2"),
			Self::Pencil => svg!("pencil"),
			Self::ArrowRight => svg!("arrow-right"),
			Self::ArrowLeft => svg!("arrow-left"),
			Self::X => svg!("x"),
			Self::Refresh => svg!("refresh-cw"),
			Self::Filter => svg!("filter"),
			Self::Play => svg!("play"),
			Self::TextCursorInput => svg!("text-cursor-input"),
			Self::ArrowUp => svg!("arrow-up"),
			Self::ArrowDown => svg!("arrow-down"),
			Self::Smartphone => svg!("smartphone"),
			Self::Laptop => svg!("laptop"),
			Self::Wifi => svg!("wifi"),
			Self::Globe => svg!("globe"),
			Self::FileLock => svg!("file-lock"),
			Self::FileCheck => svg!("file-check"),
		}
	}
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

/// What goes from where to where, in pictures with arrows between them.
pub fn way(ui: &mut egui::Ui, stops: &[Icon]) -> egui::Response {
	ui.horizontal(|ui| {
		ui.spacing_mut().item_spacing.x = 4.0;
		for (i, stop) in stops.iter().enumerate() {
			if i > 0 {
				let faint = ui.visuals().weak_text_color();
				ui.add(tinted(ui, Icon::ArrowRight, Size::Small, faint));
			}
			ui.add(image(ui, *stop, Size::Medium));
		}
	})
	.response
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
