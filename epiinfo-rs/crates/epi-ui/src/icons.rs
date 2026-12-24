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
}

impl Icon {
	/// The file name (without .svg) and the drawing.
	fn asset(self) -> (&'static str, &'static str) {
		match self {
			Self::Forms => ("forms", include_str!("../assets/icons/forms.svg")),
			Self::Enter => ("enter", include_str!("../assets/icons/enter.svg")),
			Self::Classic => ("classic", include_str!("../assets/icons/classic.svg")),
			Self::Dashboard => {
				("dashboard", include_str!("../assets/icons/dashboard.svg"))
			}
			Self::Maps => ("maps", include_str!("../assets/icons/maps.svg")),
			Self::StatCalc => {
				("statcalc", include_str!("../assets/icons/statcalc.svg"))
			}
			Self::Nutrition => {
				("nutrition", include_str!("../assets/icons/nutrition.svg"))
			}
			Self::Type => ("type", include_str!("../assets/icons/type.svg")),
			Self::Text => ("text", include_str!("../assets/icons/text.svg")),
			Self::Hash => ("hash", include_str!("../assets/icons/hash.svg")),
			Self::Calendar => {
				("calendar", include_str!("../assets/icons/calendar.svg"))
			}
			Self::Clock => ("clock", include_str!("../assets/icons/clock.svg")),
			Self::CalendarClock => (
				"calendar-clock",
				include_str!("../assets/icons/calendar-clock.svg"),
			),
			Self::ToggleLeft => {
				("toggle-left", include_str!("../assets/icons/toggle-left.svg"))
			}
			Self::SquareCheck => {
				("square-check", include_str!("../assets/icons/square-check.svg"))
			}
			Self::CircleDot => {
				("circle-dot", include_str!("../assets/icons/circle-dot.svg"))
			}
			Self::List => ("list", include_str!("../assets/icons/list.svg")),
			Self::ListTree => {
				("list-tree", include_str!("../assets/icons/list-tree.svg"))
			}
			Self::Heading => ("heading", include_str!("../assets/icons/heading.svg")),
			Self::Group => ("group", include_str!("../assets/icons/group.svg")),
			Self::Table => ("table", include_str!("../assets/icons/table.svg")),
			Self::Link => ("link", include_str!("../assets/icons/link.svg")),
			Self::Image => ("image", include_str!("../assets/icons/image.svg")),
			Self::Copy => ("copy", include_str!("../assets/icons/copy.svg")),
			Self::Fingerprint => {
				("fingerprint", include_str!("../assets/icons/fingerprint.svg"))
			}
			Self::MousePointerClick => (
				"mouse-pointer-click",
				include_str!("../assets/icons/mouse-pointer-click.svg"),
			),
			Self::Phone => ("phone", include_str!("../assets/icons/phone.svg")),
			Self::CaseUpper => {
				("case-upper", include_str!("../assets/icons/case-upper.svg"))
			}
			Self::ChevronsLeft => {
				("chevrons-left", include_str!("../assets/icons/chevrons-left.svg"))
			}
			Self::ChevronLeft => {
				("chevron-left", include_str!("../assets/icons/chevron-left.svg"))
			}
			Self::ChevronRight => {
				("chevron-right", include_str!("../assets/icons/chevron-right.svg"))
			}
			Self::ChevronsRight => (
				"chevrons-right",
				include_str!("../assets/icons/chevrons-right.svg"),
			),
			Self::Search => ("search", include_str!("../assets/icons/search.svg")),
			Self::Plus => ("plus", include_str!("../assets/icons/plus.svg")),
			Self::Save => ("save", include_str!("../assets/icons/save.svg")),
			Self::Trash => ("trash-2", include_str!("../assets/icons/trash-2.svg")),
			Self::Pencil => ("pencil", include_str!("../assets/icons/pencil.svg")),
			Self::ArrowRight => {
				("arrow-right", include_str!("../assets/icons/arrow-right.svg"))
			}
			Self::ArrowLeft => {
				("arrow-left", include_str!("../assets/icons/arrow-left.svg"))
			}
			Self::X => ("x", include_str!("../assets/icons/x.svg")),
			Self::Refresh => {
				("refresh-cw", include_str!("../assets/icons/refresh-cw.svg"))
			}
			Self::Filter => ("filter", include_str!("../assets/icons/filter.svg")),
			Self::Play => ("play", include_str!("../assets/icons/play.svg")),
			Self::TextCursorInput => (
				"text-cursor-input",
				include_str!("../assets/icons/text-cursor-input.svg"),
			),
			Self::ArrowUp => ("arrow-up", include_str!("../assets/icons/arrow-up.svg")),
			Self::ArrowDown => {
				("arrow-down", include_str!("../assets/icons/arrow-down.svg"))
			}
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
