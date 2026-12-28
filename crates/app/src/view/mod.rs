//! The window: backdrop, title bar, sidebar, the current page, the floating
//! player bar, toasts and the invisible resize edges of the frameless window.
mod account;
mod anchor;
mod browse;
mod choice;
mod controls;
mod engine;
mod eq;
mod friends;
mod library;
mod menu;
mod milk;
mod mini;
mod pages;
mod help;
mod panel;
pub mod viz;
mod player;
mod save_in;
mod settings;
mod tracklist;
mod updates;
mod widget;

pub use mini::text_width as mini_text_width;
pub use panel::queue_drop_at;

use help::keyed;

use crate::app::library::{Entry, Lib, Target};
use crate::app::menu::{Mnu, On};
use crate::app::{nav_index, App, Message, Page};
use crate::gfx::glass::{self, Mode};
use crate::gfx::milk::Spot;
use crate::live;
use crate::prefs::{Background, Look};
use crate::ui::icons::{self, Icon};
use crate::ui::line::one_line;
use crate::ui::theme;
use iced::widget::{button, column, container, mouse_area, row, space, stack, svg, text, text_input, tooltip, Space};
use crate::app::panel::{Tab, SIDEBAR_NARROW};
use crate::ui::edge::{edge, Side};
use iced::{window, Alignment, Element, Font, Length, Padding, Point, Rectangle, Size};

pub const BOLD: Font = Font { weight: iced::font::Weight::Bold, ..Font::DEFAULT };
pub const SEMIBOLD: Font = Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT };

const NAV_ITEM: f32 = 34.0;
const NAV_GAP: f32 = 2.0;
pub const TITLE_BAR: f32 = 38.0;
/// Gap between the panels and around the window edge (Spotify-like).
pub const GAP: f32 = theme::S2;
pub const PLAYER_HEIGHT: f32 = 76.0;
/// The room at the bottom of the window that the player bar stands in.
pub const BAR_ROOM: f32 = PLAYER_HEIGHT + GAP * 2.0;

/// The player bar's place in a window of this size.
pub fn bar_rect(window: Size) -> Rectangle {
    // Liquid Glass stands clear of the panels it floats over.
    let side = if theme::look() == Look::Glass { GAP * 2.0 } else { GAP };
    Rectangle::new(Point::new(side, window.height - GAP - PLAYER_HEIGHT), Size::new((window.width - side * 2.0).max(0.0), PLAYER_HEIGHT))
}

/// Puts `content` where the player bar is, in a layer over the window.
fn in_bar_place<'a>(app: &App, content: Element<'a, Message>) -> Element<'a, Message> {
    let side = bar_rect(app.window_size).x;
    let padding = Padding { top: 0.0, right: side, bottom: GAP, left: side };
    column![space::vertical(), container(container(content).height(PLAYER_HEIGHT)).padding(padding)].into()
}

/// The space under the last row of a list. Where the panels run on under the
/// player bar, it is enough to scroll that row clear of it.
pub fn foot() -> f32 {
    if theme::look().floats() { BAR_ROOM + theme::S1 } else { theme::S3 }
}

/// The same, for what must stay clear of the bar without scrolling.
pub fn under_bar() -> f32 {
    if theme::look().floats() { BAR_ROOM } else { 0.0 }
}

/// A Lucide icon, snapped to whole pixels, one stroke width everywhere.
pub fn icon<'a>(i: Icon, size: f32, color: iced::Color) -> Element<'a, Message> {
    glyph(i, false, size, color)
}

/// Filled icons: only play, pause, skip and the liked heart.
pub fn icon_filled<'a>(i: Icon, size: f32, color: iced::Color) -> Element<'a, Message> {
    glyph(i, true, size, color)
}

fn glyph<'a>(i: Icon, filled: bool, size: f32, color: iced::Color) -> Element<'a, Message> {
    let size = size.round();
    svg(icons::handle(i, filled, theme::STROKE))
        .width(size)
        .height(size)
        .style(move |_, _| svg::Style { color: Some(color) })
        .into()
}

thread_local! {
    /// The scene of the frame being built, for glass beads inside widgets
    /// that don't otherwise see the app state.
    static SCENE: std::cell::Cell<glass::Scene> = std::cell::Cell::new(glass::Scene::default());
    /// The motion setting, for the same widgets.
    static MOTION: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

/// Whether the interface animates, for widgets that don't see the app state.
pub fn motion() -> bool {
    MOTION.with(|m| m.get())
}

pub fn scene() -> glass::Scene {
    SCENE.with(|s| s.get())
}

pub fn key_of(value: &(impl std::hash::Hash + ?Sized)) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut h);
    h.finish() | 1 << 63
}

/// The bead mode: a quiet fill, gently tinted with the album colour while `active`.
pub fn bead_mode(radius: f32, active: bool) -> Mode {
    // In Clean the album colour stays on the play button, seek fill and visualiser.
    let (tint, tint_amount) = match (active, theme::look()) {
        (false, _) => ([1.0; 3], 0.0),
        (true, Look::Clean) => ([1.0; 3], 0.12),
        (true, _) => (scene().album, 0.22),
    };
    Mode::Bead { radius: theme::round(radius), tint, tint_amount }
}

/// Clicking a playlist, an album, an artist or a podcast opens its page.
fn open(e: &Entry) -> Message {
    e.page().map_or(Message::CantOpen, |page| Message::Lib(Lib::Open(page)))
}

/// Right-clicking a playlist, an album, an artist or a podcast opens its menu.
/// The entry is one the page holds or one made for this: it's copied only then.
fn on_entry<'a>(e: impl std::borrow::Borrow<Entry> + 'a) -> impl Fn(Point) -> Message + 'a {
    move |at| Mnu::Open(On::Entry(e.borrow().clone()), at).into()
}

/// Floats a menu, a popover or a dialog over everything: on glass that shows
/// what is under it, or on a raised card in the looks without glass.
/// `key` must be unique among the glass on screen at once.
pub fn floating<'a>(key: &str, radius: f32, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    let mode = match theme::look() {
        Look::Acrylic => Mode::Glass { radius, tint: theme::glass_tint(), tint_amount: 0.76, refraction: 0.0, blur: 24.0 },
        _ if theme::fresh() => Mode::Glass { radius, tint: theme::glass_tint().map(|c| c + if theme::light() { 0.0 } else { 0.035 }), tint_amount: 0.84, refraction: 6.0, blur: 24.0 },
        _ => Mode::Glass { radius, tint: theme::glass_tint(), tint_amount: 0.58, refraction: 22.0, blur: 14.0 },
    };
    glass::glass(key_of(key), mode, scene(), content).into()
}

/// A subtle bead: fades in under the pointer, and stays while `active`.
pub fn bead<'a>(key: &str, radius: f32, active: bool, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    glass::glass(key_of(key), bead_mode(radius, active), scene(), content)
        .show(if active { glass::Show::Always } else { glass::Show::Hover })
        .shadow(0.0)
        .into()
}

/// A button of `size` px a side with nothing of its own to see: `content` in
/// the middle, usually in a bead.
fn plain_button<'a>(content: impl Into<Element<'a, Message>>, size: u32) -> button::Button<'a, Message> {
    button(container(content).center(Length::Fill)).width(size).height(size).padding(0).style(|_, _| button::Style::default())
}

/// A round icon button with a bead on hover and a hover tooltip.
pub fn icon_button<'a>(i: Icon, tip: &'a str, message: Message, active: bool) -> Element<'a, Message> {
    let color = if active { theme::text() } else { theme::dim() };
    let b = plain_button(icon(i, theme::ICON_PLAYER, color), 32).on_press(message);
    tip_for(bead(tip, 16.0, active, b), tip)
}

/// Copies the link of what a page shows; a tick once it has.
fn copy_link<'a>(app: &App, uri: &str) -> Element<'a, Message> {
    let url = spotidwid_core::web::open_url_of(uri);
    let done = app.copied.as_ref() == Some(&url);
    icon_button(if done { Icon::Check } else { Icon::Link }, if done { "Link copied" } else { "Copy link" }, Message::Lib(Lib::CopyLink(url)), done)
}

/// Whether a message says that something went well: it gets a tick.
fn went_well(message: &str) -> bool {
    ["Added", "Saved", "Removed", "Copied", "Link copied", "Plays next"].iter().any(|start| message.starts_with(start))
}

/// A hairline between the parts of a card.
fn rule<'a>() -> Element<'a, Message> {
    container(Space::new().height(1)).width(Length::Fill).style(|_| container::Style { background: Some(iced::Background::Color(theme::border())), ..Default::default() }).into()
}

/// The line that shows where dragged songs will land.
fn drop_line<'a>() -> Element<'a, Message> {
    container(Space::new().height(2)).width(Length::Fill).style(theme::rounded(1.0, theme::accent())).into()
}

pub fn tip_for<'a>(content: impl Into<Element<'a, Message>>, tip: &'a str) -> Element<'a, Message> {
    tip_at(content, keyed(tip), tooltip::Position::Top)
}

/// A tooltip on that side of `content`, or on the other one where it has no room.
fn tip_at<'a>(content: impl Into<Element<'a, Message>>, tip: impl text::IntoFragment<'a>, side: tooltip::Position) -> Element<'a, Message> {
    // Beside the collapsed sidebar it stands for the name, and comes sooner.
    let (gap, delay) = if side == tooltip::Position::Right { (10, 300) } else { (6, 450) };
    tooltip(content, container(text(tip).size(theme::T_SMALL)).padding([4, 8]).style(theme::tooltip), side)
        .gap(gap)
        .delay(std::time::Duration::from_millis(delay))
        .into()
}

/// What the backdrop is drawn from: one quiet colour where MilkDrop goes on top of it.
fn ground(app: &App) -> glass::Scene {
    if app.milk_behind() { glass::Scene { background: Background::Solid, pulse: 0.0, ..app.scene } } else { app.scene }
}

/// Full-screen Now Playing, the album gradient behind big lyrics: a sheet that
/// rises out of the player bar and sinks back into it.
fn full_sheet(app: &App, sides: Padding) -> Element<'_, Message> {
    let progress = app.motion.full.value;
    if !app.panel.full && progress < 0.001 {
        return Space::new().into();
    }
    let (w, h) = (app.window_size.width, app.window_size.height);
    let bar = bar_rect(app.window_size);
    let body = Rectangle::new(Point::new(0.0, TITLE_BAR), Size::new(w, (h - TITLE_BAR - BAR_ROOM + under_bar()).max(0.0)));
    let gradient = glass::glass(key_of("full-sheet"), glass::Mode::Backdrop, ground(app), Space::new().width(Length::Fill).height(Length::Fill)).shadow(0.0).under(milk::behind(app, Spot::Sheet));
    let content = column![
        Space::new().height(TITLE_BAR),
        container(panel::full(app)).padding(sides).height(Length::Fill),
        Space::new().height(BAR_ROOM)
    ];
    let covering = app.panel.full && app.motion.full.settled();
    crate::ui::sheet::sheet(gradient, content, bar, body, progress).radius(theme::radius()).covering(covering).into()
}

pub fn time(ms: u32) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

/// What is left of a song, in whole seconds: it changes together with the
/// time played, and the two always add up to the song's length.
fn time_left(ms: u32, duration: u32) -> String {
    format!("-{}", time((duration / 1000).saturating_sub(ms / 1000) * 1000))
}

/// Each window's view: the main window, or the pop-out player. Touches on
/// either go through the touch layer (taps, scrolling with momentum, long holds).
pub fn window(app: &App, id: window::Id) -> Element<'_, Message> {
    let _step = crate::slow::Step::new("building the window");
    let pop_out = app.widget.id == Some(id);
    if app.in_tray && !pop_out {
        // Hidden, but still redrawn whenever the pop-out player changes.
        return Space::new().into();
    }
    let pacer = live::pacer(app.core.clone(), app.pace(pop_out));
    let content = if pop_out { widget::view(app) } else { view(app) };
    column![pacer, crate::ui::touch::layer(content, app.motion_on())].into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    SCENE.with(|s| s.set(app.scene));
    MOTION.with(|m| m.set(app.motion_on()));
    theme::set_panel_alpha(app.prefs.panel_opacity);
    theme::set_panel_tint(app.prefs.panel_tint * 4.0);
    theme::set_corners(app.prefs.corners.scale());
    theme::set_look(app.prefs.look);
    theme::set_accent(app.accent_source());
    if app.mini.open {
        return mini::view(app);
    }
    let sides = Padding { top: 0.0, right: GAP, bottom: 0.0, left: GAP };
    // Once the full-screen view covers the window, the window under it isn't drawn.
    let covered = app.panel.full && app.motion.full.settled();
    let body: Element<'_, Message> = if covered {
        Space::new().height(Length::Fill).into()
    } else {
        // Folded to covers, Your Library has one width only.
        let beside: Element<'_, Message> = if app.sidebar_collapsed() {
            Space::new().width(GAP).into()
        } else {
            edge(GAP, Side::Left, app.sidebar_width(), |pull| Message::PullEdge(false, pull)).into()
        };
        let mut body = row![row![sidebar(app), beside, main_panel(app)].width(Length::Fill)];
        if let Some(right) = panel::right(app) {
            body = body.push(right);
        }
        body.padding(sides).height(Length::Fill).into()
    };
    let layout = column![title_bar(app), body, Space::new().height(if theme::look().floats() { GAP } else { BAR_ROOM })];

    // Opaque: what is under the bar must not feel the pointer through it.
    let player = in_bar_place(app, iced::widget::opaque(player::bar(app)));

    let mut layers = stack![layout, full_sheet(app, sides), player].width(Length::Fill).height(Length::Fill);
    // The update card keeps out of the way of anything opened over the window.
    let mut covered_over = app.drag.is_some();
    let open_over = [menu::menu(app), save_in::picker(app), library::editor(app), controls::popover(app), account::menu(app), help::shortcuts(app)];
    for over in open_over.into_iter().flatten() {
        layers = layers.push(over);
        covered_over = true;
    }
    let card = if covered_over { None } else { updates::card(app) };
    if card.is_some() || !app.toasts.is_empty() {
        layers = layers.push(corner(app, card));
    }
    // The pill is drawn in whichever window the pointer is over.
    if let Some(ghost) = library::ghost(app) {
        layers = layers.push(ghost);
    }
    if !app.maximized {
        layers = layers.push(resize_edges());
    }
    // MilkDrop's own page covers it.
    let under = if covered && app.panel.tab == Tab::MilkDrop { None } else { milk::behind(app, Spot::Window) };
    glass::backdrop(ground(app), layers).under(under).into()
}

fn title_bar(app: &App) -> Element<'_, Message> {
    let (logo, size) = icons::title_logo(app.mini.os_scale() * app.interface_scale());
    let logo = svg(logo).width(size).height(size);
    let nav = row![
        icon_button(Icon::ChevronLeft, "Back (Alt ←)", Message::Back, false),
        icon_button(Icon::ChevronRight, "Forward (Alt →)", Message::Forward, false),
    ]
    .spacing(2);
    // Spotify-style: Home and the search field sit in the middle of the
    // title bar.
    let free = || Space::new().width(Length::Fill);
    let home = tip_for(
        button(container(icon(Icon::House, theme::ICON_PLAYER, if app.page == Page::Home { theme::text() } else { theme::dim() })).center(Length::Fill))
            .width(32)
            .height(32)
            .padding(0)
            .style(title_button)
            .on_press(Message::Go(Page::Home)),
        "Home",
    );
    let field = text_input("What do you want to play?", &app.search.query)
        .id(crate::app::library::Search::input_id())
        .on_input(|q| Message::Lib(Lib::Query(q)))
        .on_submit(Message::Lib(Lib::Submit))
        .padding(Padding { top: 6.0, right: theme::S3, bottom: 6.0, left: 34.0 })
        .size(theme::T_BODY)
        .style(|t, st| {
            let mut style = theme::input(t, st);
            style.border.radius = theme::round(999.0).into();
            style
        });
    let glass_icon = container(icon(Icon::Search, theme::ICON_ROW, theme::dim())).padding(Padding { left: 12.0, ..Padding::ZERO }).center_y(Length::Fill);
    // A small pill until it's clicked (or Ctrl K), then it springs open from
    // the middle; clicking away from an empty field folds it again.
    let open = app.search_open || !app.search.query.is_empty();
    let full = search_width(app.window_size.width);
    let width = (SEARCH_PILL + (full - SEARCH_PILL) * app.motion.search.value).clamp(SEARCH_PILL - 10.0, full + 14.0);
    let search: Element<'_, Message> = if open {
        let mut search = stack![field, glass_icon];
        if !app.search.query.is_empty() {
            let clear = plain_button(icon(Icon::X, 14.0, theme::dim()), 28).on_press(Message::SearchClear);
            search = search.push(container(clear).align_right(Length::Fill).center_y(Length::Fill).padding(Padding { right: 4.0, ..Padding::ZERO }));
        }
        container(search).width(width).height(32).clip(true).into()
    } else {
        let pill = button(
            container(
                row![icon(Icon::Search, theme::ICON_ROW, theme::dim()), one_line("Search").size(theme::T_BODY).color(theme::dim())]
                    .spacing(theme::S2)
                    .align_y(Alignment::Center),
            )
            .center_y(Length::Fill),
        )
        .width(width)
        .height(32)
        .padding(Padding { left: 12.0, right: theme::S3, top: 0.0, bottom: 0.0 })
        .style(title_button)
        .on_press(Message::SearchPill(true));
        tip_for(container(pill).clip(true), "Search (Ctrl K)")
    };
    let middle = container(row![home, search].spacing(theme::S2).align_y(Alignment::Center)).center_x(Length::FillPortion(3)).max_width(470);
    let mac = app.prefs.window_buttons.mac();
    // On the left they come before the logo, on the right after everything.
    let lights = mac.then(|| crate::ui::lights::lights([Message::Close, Message::Minimize, Message::ToggleMaximize], app.focused, TITLE_BAR));
    let controls = (!mac).then(|| row![
        window_button(Icon::WindowMinimize, Message::Minimize, false),
        window_button(if app.maximized { Icon::WindowRestore } else { Icon::WindowMaximize }, Message::ToggleMaximize, false),
        window_button(Icon::WindowClose, Message::Close, true),
    ]
    .spacing(BUTTON_GAP));
    let bar = container(
        row![
            lights,
            row![logo, text("Spotidwid").size(theme::T_BODY).font(SEMIBOLD)].spacing(theme::S2).align_y(Alignment::Center),
            nav,
            free(),
            middle,
            free(),
            account::top_bar(app),
            controls
        ]
        .spacing(theme::S3)
        .align_y(Alignment::Center),
    )
    .padding(Padding { top: 0.0, right: if mac { theme::S4 } else { 0.0 }, bottom: 0.0, left: if mac { theme::S3 } else { theme::S4 } })
    .height(TITLE_BAR);
    // All of it that isn't a button or the field moves the window, down to the
    // last pixel between them.
    let bar = mouse_area(bar).on_press(Message::Drag);
    // Nothing scrolls up here: a finger drags the window by its empty space.
    crate::ui::touch::zone(bar, crate::ui::touch::Zone::Handle { menu: false })
}

/// Home and the folded search pill.
fn title_button(_: &iced::Theme, status: button::Status) -> button::Style {
    button::Style {
        background: Some(iced::Background::Color(if matches!(status, button::Status::Hovered | button::Status::Pressed) { theme::active() } else { theme::well() })),
        border: iced::Border { radius: theme::round(16.0).into(), ..iced::Border::default() },
        ..button::Style::default()
    }
}

/// The folded search pill's width.
const SEARCH_PILL: f32 = 112.0;

/// How wide the open search field gets: up to 420, less in a narrow window
/// (the title bar gives the middle about three fifths of what's left after
/// the logo, arrows, account buttons and window buttons).
fn search_width(window: f32) -> f32 {
    ((window - 466.0) * 0.6 - 40.0).clamp(SEARCH_PILL + 60.0, 420.0)
}

const BUTTON_WIDTH: f32 = 44.0;
const BUTTON_GAP: f32 = 2.0;

/// Where `title_bar` puts the maximise button: the last but one.
pub const MAXIMIZE_BUTTON: crate::platform::frame::Button = crate::platform::frame::Button { from_right: BUTTON_WIDTH + BUTTON_GAP, width: BUTTON_WIDTH, height: TITLE_BAR };

fn window_button(i: Icon, message: Message, close: bool) -> Element<'static, Message> {
    button(container(icon(i, theme::ICON_ROW, theme::dim())).center(Length::Fill))
        .width(BUTTON_WIDTH)
        .height(TITLE_BAR)
        .padding(0)
        .style(theme::window_button(close))
        .on_press(message)
        .into()
}

fn sidebar(app: &App) -> Element<'_, Message> {
    // Past the middle of the glide the names go and only icons and covers stay.
    let narrow = app.sidebar_narrow();
    let wide = app.sidebar_width();
    let width = (wide - (wide - SIDEBAR_NARROW) * app.motion.side.value).clamp(SIDEBAR_NARROW - 8.0, wide + 8.0);
    // Liked Songs is a playlist, pinned at the top of Your playlists below.
    let items: [(Page, Icon, &str); 3] = [(Page::Home, Icon::House, "Home"), (Page::Search, Icon::Search, "Search"), (Page::Library, Icon::LibraryBig, "Your Library")];
    let nav_button = |page: Page, i: Icon, label: &'static str| -> Element<'_, Message> {
        let selected = app.page == page;
        let color = if selected { theme::text() } else { theme::dim() };
        let accent = if selected && theme::look() != Look::Clean { theme::accent() } else { color };
        let content: Element<'_, Message> = if narrow {
            container(icon(i, 18.0, accent)).center(Length::Fill).into()
        } else {
            container(
                row![icon(i, theme::ICON_ROW, accent), one_line(label).size(theme::T_LABEL).color(color).font(if selected { SEMIBOLD } else { Font::DEFAULT })]
                    .spacing(theme::S3)
                    .align_y(Alignment::Center),
            )
            .center_y(Length::Fill)
            .clip(true)
            .into()
        };
        let b = button(content)
            .width(Length::Fill)
            .height(NAV_ITEM)
            .padding(if narrow { Padding::ZERO } else { Padding::from([0.0, theme::S3]) })
            .style(move |_, status| iced::widget::button::Style {
                background: matches!(status, iced::widget::button::Status::Hovered).then_some(iced::Background::Color(theme::fade(theme::hover(), 0.75))),
                border: iced::Border { radius: theme::radius_sm().into(), ..Default::default() },
                text_color: color,
                ..Default::default()
            })
            .on_press(Message::Go(page));
        if narrow {
            tip_side(b, label)
        } else {
            b.into()
        }
    };
    let list = column(items.into_iter().map(|(p, i, l)| nav_button(p, i, l))).spacing(NAV_GAP);

    // The selector glides between items on a spring (Apple Music style).
    let pos = app.motion.nav.value;
    let selector: Element<'_, Message> = if pos <= 2.5 {
        column![
            Space::new().height(pos.max(0.0) * (NAV_ITEM + NAV_GAP)),
            nav_glass(Space::new().width(Length::Fill).height(NAV_ITEM))
        ]
        .into()
    } else {
        Space::new().into()
    };
    let nav = stack![list].push_under(selector);

    let settings = nav_button(Page::Settings, Icon::Settings, "Settings");
    let settings_selected: Element<'_, Message> = if (pos - nav_index(Page::Settings)).abs() < 0.5 {
        stack![nav_glass(Space::new().width(Length::Fill).height(NAV_ITEM)), settings].into()
    } else {
        settings
    };

    // A quiet dot until a found version has been looked at.
    let settings_selected: Element<'_, Message> = if app.update_dot() {
        let dot = container(Space::new().width(8).height(8)).style(theme::rounded(4.0, theme::accent()));
        let place = if narrow {
            container(dot).center(Length::Fill).padding(Padding { left: 20.0, bottom: 16.0, ..Padding::ZERO })
        } else {
            container(dot).align_right(Length::Fill).center_y(Length::Fill).padding(Padding { right: theme::S3, ..Padding::ZERO })
        };
        stack![settings_selected, place.height(NAV_ITEM)].into()
    } else {
        settings_selected
    };

    let collapse = !app.sidebar_collapsed();
    let hint = if collapse { "Collapse to covers (Ctrl B)" } else { "Expand Your Library (Ctrl B)" };
    let toggle = button(container(icon(if narrow { Icon::PanelLeftOpen } else { Icon::PanelLeftClose }, theme::ICON_ROW, theme::dim())).center(Length::Fill))
        .width(26)
        .height(26)
        .padding(0)
        .style(theme::row_button(false))
        .on_press(Message::ToggleSidebar);
    let head: Element<'_, Message> = if narrow {
        container(tip_side(toggle, hint)).center_x(Length::Fill).into()
    } else {
        row![one_line("Browse").size(theme::T_CAPTION).color(theme::dim()).font(SEMIBOLD), space::horizontal(), tip_for(toggle, hint)]
            .align_y(Alignment::Center)
            .padding(Padding { top: 0.0, right: theme::S1, bottom: 0.0, left: theme::S3 })
            .into()
    };

    // Who is signed in shows at the top right of the title bar (`account.rs`).
    container(column![head, nav, sidebar_playlists(app, narrow), settings_selected].spacing(theme::S2))
        .padding(Padding { bottom: theme::S2.max(under_bar() - GAP), ..Padding::from(theme::S2) })
        .width(width)
        .height(Length::Fill)
        .style(theme::panel)
        .clip(true)
        .into()
}

/// A tooltip beside the collapsed sidebar, where the names would be.
fn tip_side<'a>(content: impl Into<Element<'a, Message>>, tip: &'a str) -> Element<'a, Message> {
    tip_at(content, keyed(tip), tooltip::Position::Right)
}

/// A place to drop songs: outlined while something is dragged over it.
fn drop_style(target: bool) -> iced::widget::container::Style {
    iced::widget::container::Style {
        border: iced::Border { color: if target { theme::accent() } else { iced::Color::TRANSPARENT }, width: if target { 1.5 } else { 0.0 }, radius: theme::radius_sm().into() },
        background: target.then(|| iced::Background::Color(theme::with_alpha(theme::accent(), 0.12))),
        ..Default::default()
    }
}

/// Your playlists, under the navigation: click to open, drop songs, albums
/// or playlists on one to add them. Virtualised like every long list.
/// Collapsed, each playlist is just its cover, named in a tooltip.
fn sidebar_playlists(app: &App, narrow: bool) -> Element<'_, Message> {
    let new = button(container(icon(Icon::Plus, theme::ICON_ROW, theme::dim())).center(Length::Fill)).width(28).height(28).padding(0).style(theme::row_button(false)).on_press(Message::Lib(Lib::NewPlaylist));
    let head: Element<'_, Message> = if narrow {
        container(tip_side(new, "New playlist")).center_x(Length::Fill).into()
    } else {
        row![one_line("Your playlists").size(theme::T_CAPTION).color(theme::dim()).font(SEMIBOLD), space::horizontal(), tip_for(new, "New playlist")]
            .align_y(Alignment::Center)
            .padding(Padding { top: 0.0, right: theme::S1, bottom: 0.0, left: theme::S3 })
            .into()
    };
    let list = app.library.playlists();
    let row_h = app.sidebar_row();
    // Row 0 is Liked Songs, pinned above the playlists.
    let total = list.len() + 1;
    let w = app.library.sidebar.window(total, row_h);
    let mut rows: Vec<Element<'_, Message>> = vec![Space::new().height(w.start as f32 * row_h).into()];
    if w.start == 0 {
        rows.push(sidebar_liked(app, narrow, row_h));
    }
    for p in &list[w.start.saturating_sub(1)..w.end.saturating_sub(1)] {
        let active = p.page() == Some(app.page);
        let target = app.drag.as_ref().is_some_and(|d| d.target.as_ref() == Some(&Target::Playlist(p.id.clone())));
        let (size, radius) = if narrow { (48.0, 6.0) } else { (32.0, 4.0) };
        let thumb: Element<'_, Message> = match p.thumb().and_then(|u| app.covers.get(&u).cloned()) {
            Some(h) => iced::widget::image(h).width(size).height(size).border_radius(theme::round(radius)).into(),
            None => container(icon(Icon::ListMusic, if narrow { 18.0 } else { 14.0 }, theme::faint())).center(size).style(theme::rounded(radius, theme::well())).into(),
        };
        let open = open(p);
        let b: Element<'_, Message> = if narrow {
            let b = button(container(thumb).center(Length::Fill)).width(Length::Fill).height(row_h).padding(0).style(theme::row_button(active)).on_press(open);
            tip_side(b, p.name.as_str())
        } else {
            let label = column![
                one_line(p.name.as_str()).size(theme::T_BODY).color(if active { theme::accent() } else { theme::text() }),
                one_line(p.creator.as_str()).size(theme::T_CAPTION).color(theme::dim()),
            ]
            .width(Length::Fill)
            .clip(true);
            button(container(row![thumb, label].spacing(theme::S2 + 2.0).align_y(Alignment::Center)).height(row_h).align_y(Alignment::Center))
                .width(Length::Fill)
                .padding([0.0, theme::S2])
                .style(theme::row_button(active))
                .on_press(open)
                .into()
        };
        let b = container(b).style(move |_| drop_style(target));
        let t = Target::Playlist(p.id.clone());
        let area = mouse_area(b).on_enter(Message::Lib(Lib::DropEnter(t.clone()))).on_exit(Message::Lib(Lib::DropLeave(t)));
        let payload = p.payload();
        let mut g = crate::ui::grab::grab(area).on_context(on_entry(p));
        if let Some(payload) = payload {
            g = g.on_drag(move |pt| Message::Lib(Lib::DragBegin(payload.clone(), pt)));
        }
        rows.push(g.into());
    }
    // The Settings button under the list keeps clear of the player bar, so the list does too.
    rows.push(Space::new().height((total - w.end) as f32 * row_h).into());
    let mut scroll = iced::widget::scrollable(column(rows)).id(crate::app::panel::sidebar_id()).on_scroll(|v| Message::Lib(Lib::SidebarScrolled(v))).style(theme::scroll).auto_scroll(true).height(Length::Fill);
    if narrow {
        // A hairline in the 6 px beside the covers, so it never sits on one.
        use iced::widget::scrollable::{Direction, Scrollbar};
        scroll = scroll.direction(Direction::Vertical(Scrollbar::new().width(3).scroller_width(3)));
    }
    column![head, crate::ui::bounce::bounce(scroll, app.motion_on())].spacing(theme::S1).height(Length::Fill).into()
}

/// Liked Songs in the sidebar, pinned first among the playlists like in
/// Spotify: open it, or drop songs on it to save them.
fn sidebar_liked(app: &App, narrow: bool, row_h: f32) -> Element<'_, Message> {
    let active = app.page == Page::Liked;
    let target = app.drag.as_ref().is_some_and(|d| d.target == Some(Target::Liked));
    let b: Element<'_, Message> = if narrow {
        let b = button(container(library::liked_art(48.0)).center(Length::Fill)).width(Length::Fill).height(row_h).padding(0).style(theme::row_button(active)).on_press(Message::Go(Page::Liked));
        tip_side(b, "Liked Songs")
    } else {
        let count = app.liked_count();
        let sub = if count == 1 { "Playlist · 1 song".to_string() } else { format!("Playlist · {count} songs") };
        let label = column![
            one_line("Liked Songs").size(theme::T_BODY).color(if active { theme::accent() } else { theme::text() }),
            row![icon_filled(Icon::Pin, 10.0, theme::accent()), one_line(sub).size(theme::T_CAPTION).color(theme::dim())].spacing(theme::S1).align_y(Alignment::Center),
        ]
        .width(Length::Fill)
        .clip(true);
        button(container(row![library::liked_art(32.0), label].spacing(theme::S2 + 2.0).align_y(Alignment::Center)).height(row_h).align_y(Alignment::Center))
            .width(Length::Fill)
            .padding([0.0, theme::S2])
            .style(theme::row_button(active))
            .on_press(Message::Go(Page::Liked))
            .into()
    };
    let b = container(b).style(move |_| drop_style(target));
    mouse_area(b).on_enter(Message::Lib(Lib::DropEnter(Target::Liked))).on_exit(Message::Lib(Lib::DropLeave(Target::Liked))).into()
}

/// The sidebar selector: a quiet frosted pill that glides between items.
fn nav_glass<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    let content = content.into();
    // In Acrylic the chosen page also has Windows' accent bar at its left.
    let content: Element<'a, Message> = match theme::marker() {
        Some((length, thick, color)) => {
            let bar = container(Space::new().width(thick).height(length)).style(theme::rounded(thick / 2.0, color));
            stack![content, container(bar).center_y(NAV_ITEM)].into()
        }
        None => content,
    };
    glass::glass(2, bead_mode(theme::radius_sm(), false), scene(), content).shadow(0.0).into()
}

fn main_panel(app: &App) -> Element<'_, Message> {
    // Spotify Soloist needs no sign-in of its own for playback, only the built-in player does.
    let playback_ready = app.auth.playback || app.engine.engine == crate::app::engine::Engine::Soloist;
    let content = if app.engine.setup {
        engine::setup(app)
    } else if !app.auth.web || !playback_ready {
        match app.page {
            Page::Settings => settings::settings(app),
            // First which player to use, then what that one needs.
            _ if app.soloist_welcome() => engine::setup(app),
            _ => pages::onboarding(app),
        }
    } else {
        match app.page {
            Page::Home => pages::home(app),
            Page::Liked => library::collection(app, Page::Liked),
            Page::Settings => settings::settings(app),
            Page::Search => library::search(app),
            Page::Library => library::library(app),
            Page::Playlist(_) | Page::Album(_) => library::collection(app, app.page),
            Page::Artist(_) => browse::artist(app, app.page),
            Page::Show(_) => browse::show(app, app.page),
            Page::Episodes => browse::episodes(app),
            Page::Top => browse::top(app),
        }
    };
    // A new page rises into place, as a new panel does on the right.
    let content = crate::ui::rise::rise(content, key_of(&app.page), motion()).keep_state();
    let content = column![engine::banner(app), content];
    let colour = app.page_colour();
    container(content).width(Length::Fill).height(Length::Fill).style(move |t| theme::page(t, colour)).clip(true).into()
}

/// The bottom right corner above the player bar: toasts, and under them the
/// update card.
fn corner<'a>(app: &'a App, card: Option<Element<'a, Message>>) -> Element<'a, Message> {
    let mut stacked = column![].spacing(theme::S2).align_x(Alignment::End);
    if !app.toasts.is_empty() {
        stacked = stacked.push(toasts(app));
    }
    if let Some(card) = card {
        stacked = stacked.push(card);
    }
    container(stacked)
        .align_right(Length::Fill)
        .align_bottom(Length::Fill)
        .padding(Padding { top: 0.0, right: theme::S5, bottom: BAR_ROOM + theme::S4, left: 0.0 })
        .into()
}

fn toasts(app: &App) -> Element<'_, Message> {
    let list = column(app.toasts.iter().map(|t| {
        let card = container(row![icon(if went_well(t) { Icon::Check } else { Icon::Music }, theme::ICON_ROW, theme::accent()), text(t.as_str()).size(theme::T_BODY)].spacing(theme::S3).align_y(Alignment::Center))
            .padding([theme::S3, theme::S4])
            .max_width(420)
            .style(theme::card);
        // Each toast rises in as it arrives.
        crate::ui::rise::rise(card, 0, motion()).appear().into()
    }))
    .spacing(theme::S2)
    .align_x(Alignment::End);
    mouse_area(list).on_press(Message::DismissToast).into()
}

/// Thin invisible strips along the edges of the frameless window.
fn resize_edges() -> Element<'static, Message> {
    use window::Direction as D;
    let edge = |w: Length, h: Length, d: D, cursor: iced::mouse::Interaction| -> Element<'static, Message> {
        mouse_area(Space::new().width(w).height(h)).on_press(Message::ResizeFrom(d)).interaction(cursor).into()
    };
    use iced::mouse::Interaction as I;
    let t = 5.0;
    let top = row![edge(t.into(), t.into(), D::NorthWest, I::ResizingDiagonallyDown), edge(Length::Fill, t.into(), D::North, I::ResizingVertically), edge(t.into(), t.into(), D::NorthEast, I::ResizingDiagonallyUp)];
    let bottom = row![edge(t.into(), t.into(), D::SouthWest, I::ResizingDiagonallyUp), edge(Length::Fill, t.into(), D::South, I::ResizingVertically), edge(t.into(), t.into(), D::SouthEast, I::ResizingDiagonallyDown)];
    let middle = row![edge(t.into(), Length::Fill, D::West, I::ResizingHorizontally), space::horizontal(), edge(t.into(), Length::Fill, D::East, I::ResizingHorizontally)];
    column![top, middle.height(Length::Fill), bottom].into()
}
