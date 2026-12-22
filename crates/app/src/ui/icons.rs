//! Lucide icons (ISC licence, lucide.dev), embedded as SVG. Each icon is
//! parsed once and cached; `fill` variants give the solid transport look.
use iced::widget::svg;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

/// The whole set the interface will use; screens still to be ported use the rest.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    ArrowUpDown,
    AudioLines,
    Car,
    Cast,
    ChartColumn,
    Check,
    ChevronDown,
    ChevronLeft,
    ChevronRight,
    CircleAlert,
    Clock,
    Copy,
    Disc3,
    Ellipsis,
    Gamepad2,
    Gauge,
    GripVertical,
    Heart,
    House,
    Laptop,
    LibraryBig,
    Link,
    ListFilter,
    ListMusic,
    LogIn,
    Maximize2,
    MicVocal,
    Minimize2,
    Minus,
    Monitor,
    MonitorSpeaker,
    Moon,
    Music,
    Paintbrush,
    Palette,
    Pause,
    Pencil,
    PictureInPicture2,
    Play,
    Plus,
    Podcast,
    RefreshCw,
    Repeat,
    Repeat1,
    Search,
    Settings,
    Shuffle,
    RotateCcw,
    RotateCw,
    SkipBack,
    SkipForward,
    SlidersHorizontal,
    Sparkles,
    Smartphone,
    Speaker,
    Square,
    SquarePlay,
    Tablet,
    Timer,
    Trash2,
    Tv,
    User,
    Volume1,
    Volume2,
    VolumeX,
    CircleCheck,
    Circle,
    CirclePlus,
    LoaderCircle,
    Pin,
    PinOff,
    AppWindow,
    Globe,
    ImagePlus,
    LayoutGrid,
    List,
    ListPlus,
    ListStart,
    ListX,
    Lock,
    PanelLeftClose,
    PanelLeftOpen,
    Type,
    Users,
    X,
    CircleUserRound,
    ExternalLink,
    LogOut,
    // The window's own buttons (drawn for Spotidwid: one size, one line width).
    WindowMinimize,
    WindowMaximize,
    WindowRestore,
    WindowClose,
}

impl Icon {
    fn source(self) -> &'static str {
        match self {
            Icon::ArrowUpDown => include_str!("../../assets/icons/arrow-up-down.svg"),
            Icon::AudioLines => include_str!("../../assets/icons/audio-lines.svg"),
            Icon::Car => include_str!("../../assets/icons/car.svg"),
            Icon::Cast => include_str!("../../assets/icons/cast.svg"),
            Icon::ChartColumn => include_str!("../../assets/icons/chart-column.svg"),
            Icon::Check => include_str!("../../assets/icons/check.svg"),
            Icon::ChevronDown => include_str!("../../assets/icons/chevron-down.svg"),
            Icon::ChevronLeft => include_str!("../../assets/icons/chevron-left.svg"),
            Icon::ChevronRight => include_str!("../../assets/icons/chevron-right.svg"),
            Icon::CircleAlert => include_str!("../../assets/icons/circle-alert.svg"),
            Icon::Clock => include_str!("../../assets/icons/clock.svg"),
            Icon::Copy => include_str!("../../assets/icons/copy.svg"),
            Icon::Disc3 => include_str!("../../assets/icons/disc-3.svg"),
            Icon::Ellipsis => include_str!("../../assets/icons/ellipsis.svg"),
            Icon::Gamepad2 => include_str!("../../assets/icons/gamepad-2.svg"),
            Icon::Gauge => include_str!("../../assets/icons/gauge.svg"),
            Icon::GripVertical => include_str!("../../assets/icons/grip-vertical.svg"),
            Icon::Heart => include_str!("../../assets/icons/heart.svg"),
            Icon::House => include_str!("../../assets/icons/house.svg"),
            Icon::Laptop => include_str!("../../assets/icons/laptop.svg"),
            Icon::LibraryBig => include_str!("../../assets/icons/library-big.svg"),
            Icon::Link => include_str!("../../assets/icons/link.svg"),
            Icon::ListFilter => include_str!("../../assets/icons/list-filter.svg"),
            Icon::ListMusic => include_str!("../../assets/icons/list-music.svg"),
            Icon::LogIn => include_str!("../../assets/icons/log-in.svg"),
            Icon::Maximize2 => include_str!("../../assets/icons/maximize-2.svg"),
            Icon::MicVocal => include_str!("../../assets/icons/mic-vocal.svg"),
            Icon::Minimize2 => include_str!("../../assets/icons/minimize-2.svg"),
            Icon::Minus => include_str!("../../assets/icons/minus.svg"),
            Icon::Monitor => include_str!("../../assets/icons/monitor.svg"),
            Icon::MonitorSpeaker => include_str!("../../assets/icons/monitor-speaker.svg"),
            Icon::Moon => include_str!("../../assets/icons/moon.svg"),
            Icon::Music => include_str!("../../assets/icons/music.svg"),
            Icon::Palette => include_str!("../../assets/icons/palette.svg"),
            Icon::Pause => include_str!("../../assets/icons/pause.svg"),
            Icon::Pencil => include_str!("../../assets/icons/pencil.svg"),
            Icon::PictureInPicture2 => include_str!("../../assets/icons/picture-in-picture-2.svg"),
            Icon::Play => include_str!("../../assets/icons/play.svg"),
            Icon::Plus => include_str!("../../assets/icons/plus.svg"),
            Icon::Podcast => include_str!("../../assets/icons/podcast.svg"),
            Icon::RefreshCw => include_str!("../../assets/icons/refresh-cw.svg"),
            Icon::Repeat => include_str!("../../assets/icons/repeat.svg"),
            Icon::Repeat1 => include_str!("../../assets/icons/repeat-1.svg"),
            Icon::Search => include_str!("../../assets/icons/search.svg"),
            Icon::Settings => include_str!("../../assets/icons/settings.svg"),
            Icon::Shuffle => include_str!("../../assets/icons/shuffle.svg"),
            Icon::RotateCcw => include_str!("../../assets/icons/rotate-ccw.svg"),
            Icon::RotateCw => include_str!("../../assets/icons/rotate-cw.svg"),
            Icon::SkipBack => include_str!("../../assets/icons/skip-back.svg"),
            Icon::SkipForward => include_str!("../../assets/icons/skip-forward.svg"),
            Icon::SlidersHorizontal => include_str!("../../assets/icons/sliders-horizontal.svg"),
            Icon::Sparkles => include_str!("../../assets/icons/sparkles.svg"),
            Icon::Smartphone => include_str!("../../assets/icons/smartphone.svg"),
            Icon::Speaker => include_str!("../../assets/icons/speaker.svg"),
            Icon::Square => include_str!("../../assets/icons/square.svg"),
            Icon::Tablet => include_str!("../../assets/icons/tablet.svg"),
            Icon::Timer => include_str!("../../assets/icons/timer.svg"),
            Icon::Trash2 => include_str!("../../assets/icons/trash-2.svg"),
            Icon::Tv => include_str!("../../assets/icons/tv.svg"),
            Icon::User => include_str!("../../assets/icons/user.svg"),
            Icon::Volume1 => include_str!("../../assets/icons/volume-1.svg"),
            Icon::Volume2 => include_str!("../../assets/icons/volume-2.svg"),
            Icon::VolumeX => include_str!("../../assets/icons/volume-x.svg"),
            Icon::CircleCheck => include_str!("../../assets/icons/circle-check.svg"),
            Icon::Circle => include_str!("../../assets/icons/circle.svg"),
            Icon::CirclePlus => include_str!("../../assets/icons/circle-plus.svg"),
            Icon::LoaderCircle => include_str!("../../assets/icons/loader-circle.svg"),
            Icon::Pin => include_str!("../../assets/icons/pin.svg"),
            Icon::PinOff => include_str!("../../assets/icons/pin-off.svg"),
            Icon::AppWindow => include_str!("../../assets/icons/app-window.svg"),
            Icon::Globe => include_str!("../../assets/icons/globe.svg"),
            Icon::ImagePlus => include_str!("../../assets/icons/image-plus.svg"),
            Icon::LayoutGrid => include_str!("../../assets/icons/layout-grid.svg"),
            Icon::List => include_str!("../../assets/icons/list.svg"),
            Icon::ListPlus => include_str!("../../assets/icons/list-plus.svg"),
            Icon::ListStart => include_str!("../../assets/icons/list-start.svg"),
            Icon::ListX => include_str!("../../assets/icons/list-x.svg"),
            Icon::Lock => include_str!("../../assets/icons/lock.svg"),
            Icon::PanelLeftClose => include_str!("../../assets/icons/panel-left-close.svg"),
            Icon::PanelLeftOpen => include_str!("../../assets/icons/panel-left-open.svg"),
            Icon::Users => include_str!("../../assets/icons/users.svg"),
            Icon::Paintbrush => include_str!("../../assets/icons/paintbrush.svg"),
            Icon::Type => include_str!("../../assets/icons/type.svg"),
            Icon::X => include_str!("../../assets/icons/x.svg"),
            Icon::SquarePlay => include_str!("../../assets/icons/square-play.svg"),
            Icon::CircleUserRound => include_str!("../../assets/icons/circle-user-round.svg"),
            Icon::ExternalLink => include_str!("../../assets/icons/external-link.svg"),
            Icon::LogOut => include_str!("../../assets/icons/log-out.svg"),
            Icon::WindowMinimize => include_str!("../../assets/icons/window-minimize.svg"),
            Icon::WindowMaximize => include_str!("../../assets/icons/window-maximize.svg"),
            Icon::WindowRestore => include_str!("../../assets/icons/window-restore.svg"),
            Icon::WindowClose => include_str!("../../assets/icons/window-close.svg"),
        }
    }
}

type Key = (Icon, bool, u8);
static CACHE: LazyLock<Mutex<HashMap<Key, svg::Handle>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// The icon as an SVG handle. `fill` paints shapes solid; `stroke` is the
/// line width in tenths of a pixel at 24 px (Lucide's default is 20).
pub fn handle(icon: Icon, fill: bool, stroke: u8) -> svg::Handle {
    let key = (icon, fill, stroke);
    let mut cache = CACHE.lock().unwrap();
    cache
        .entry(key)
        .or_insert_with(|| {
            let mut text = icon.source().replace("currentColor", "#ffffff");
            if fill {
                text = text.replacen("fill=\"none\"", "fill=\"#ffffff\"", 1);
            }
            let width = format!("stroke-width=\"{}\"", stroke as f32 / 10.0);
            text = text.replacen("stroke-width=\"2\"", &width, 1);
            svg::Handle::from_memory(text.into_bytes())
        })
        .clone()
}

pub static LOGO: LazyLock<svg::Handle> = LazyLock::new(|| svg::Handle::from_memory(include_bytes!("../../assets/logo.svg").as_slice()));

/// The logo for the title bar, and how big it is there. On a screen that shows
/// `scale` pixels for each of ours it's one of the small drawings, pixel for
/// pixel.
pub fn title_logo(scale: f32) -> (svg::Handle, f32) {
    const SIZE: f32 = 20.0;
    static DRAWINGS: LazyLock<[(f32, svg::Handle); 4]> = LazyLock::new(|| {
        let drawing = |bytes: &'static [u8]| svg::Handle::from_memory(bytes);
        [
            (20.0, drawing(include_bytes!("../../assets/logo-20.svg"))),
            (24.0, drawing(include_bytes!("../../assets/logo-24.svg"))),
            (32.0, drawing(include_bytes!("../../assets/logo-32.svg"))),
            (40.0, drawing(include_bytes!("../../assets/logo-40.svg"))),
        ]
    });
    let wanted = SIZE * scale;
    if wanted > 44.0 {
        return (LOGO.clone(), wanted.round() / scale);
    }
    let off = |(px, _): &&(f32, svg::Handle)| (px - wanted).abs();
    let (px, drawing) = DRAWINGS.iter().min_by(|a, b| off(a).total_cmp(&off(b))).expect("there are four");
    (drawing.clone(), px / scale)
}
