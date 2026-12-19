//! The window: backdrop, title bar, sidebar, the current page, the floating
//! player bar, toasts and the invisible resize edges of the frameless window.
mod account;
mod browse;
mod controls;
mod engine;
mod eq;
mod friends;
mod library;
mod mini;
mod pages;
mod help;
mod panel;
mod viz;
mod player;
mod save_in;
mod tracklist;
mod widget;

pub use panel::queue_drop_at;

use crate::app::library::{Lib, Target};
use crate::app::{nav_index, App, Message, Page};
use crate::gfx::glass;
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use iced::widget::{button, column, container, mouse_area, row, space, stack, svg, text, text_input, tooltip, Space};
use iced::{window, Alignment, Element, Font, Length, Padding, Point, Rectangle, Size};

pub const BOLD: Font = Font { weight: iced::font::Weight::Bold, ..Font::DEFAULT };
pub const SEMIBOLD: Font = Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT };

const NAV_ITEM: f32 = 34.0;
const NAV_GAP: f32 = 2.0;
const SIDEBAR: f32 = 220.0;
/// The collapsed sidebar, as in the Tauri app.
const SIDEBAR_NARROW: f32 = 76.0;
pub const TITLE_BAR: f32 = 38.0;
/// Gap between the panels and around the window edge (Spotify-like).
pub const GAP: f32 = theme::S2;
pub const PLAYER_HEIGHT: f32 = 76.0;

/// A Lucide icon, snapped to whole pixels, one stroke width everywhere.
pub fn icon<'a>(i: Icon, size: f32, color: iced::Color) -> Element<'a, Message> {
    let size = size.round();
    svg(icons::handle(i, false, theme::STROKE))
        .width(size)
        .height(size)
        .style(move |_, _| svg::Style { color: Some(color) })
        .into()
}

/// Filled icons: only play, pause, skip and the liked heart.
pub fn icon_filled<'a>(i: Icon, size: f32, color: iced::Color) -> Element<'a, Message> {
    let size = size.round();
    svg(icons::handle(i, true, theme::STROKE))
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

/// The bead mode: a quiet frosted fill, gently tinted with the album colour
/// while `active`.
pub fn bead_mode(radius: f32, active: bool) -> glass::Mode {
    let s = scene();
    // In Clean the album colour stays on the play button, seek fill and visualiser.
    let (tint, tint_amount) = if active && !s.clean { (s.album, 0.22) } else if active { ([1.0, 1.0, 1.0], 0.12) } else { ([1.0, 1.0, 1.0], 0.0) };
    glass::Mode::Bead { radius, tint, tint_amount }
}

/// A subtle bead: fades in under the pointer, and stays while `active`.
pub fn bead<'a>(key: &str, radius: f32, active: bool, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    glass::glass(key_of(key), bead_mode(radius, active), scene(), content)
        .show(if active { glass::Show::Always } else { glass::Show::Hover })
        .shadow(0.0)
        .into()
}

/// A round icon button with a bead on hover and a hover tooltip.
pub fn icon_button<'a>(i: Icon, tip: &'a str, message: Message, active: bool) -> Element<'a, Message> {
    let color = if active { theme::TEXT } else { theme::DIM };
    let b = button(container(icon(i, theme::ICON_PLAYER, color)).center(Length::Fill))
        .width(32)
        .height(32)
        .padding(0)
        .style(|_, _| iced::widget::button::Style::default())
        .on_press(message);
    tip_for(bead(tip, 16.0, active, b), tip)
}

pub fn tip_for<'a>(content: impl Into<Element<'a, Message>>, tip: &'a str) -> Element<'a, Message> {
    tooltip(content, container(text(tip).size(theme::T_SMALL)).padding([4, 8]).style(theme::tooltip), tooltip::Position::Top)
        .gap(6)
        .delay(std::time::Duration::from_millis(450))
        .into()
}

/// Full-screen Now Playing, the album gradient behind big lyrics: a sheet that
/// rises out of the player bar and sinks back into it.
fn full_sheet(app: &App, sides: Padding) -> Element<'_, Message> {
    let progress = app.motion.full.value;
    if !app.panel.full && progress < 0.001 {
        return Space::new().into();
    }
    let (w, h) = (app.window_size.width, app.window_size.height);
    let bar = Rectangle::new(Point::new(GAP, h - GAP - PLAYER_HEIGHT), Size::new((w - GAP * 2.0).max(0.0), PLAYER_HEIGHT));
    let body = Rectangle::new(Point::new(0.0, TITLE_BAR), Size::new(w, (h - TITLE_BAR - PLAYER_HEIGHT - GAP * 2.0).max(0.0)));
    let gradient = glass::glass(key_of("full-sheet"), glass::Mode::Backdrop, app.scene, Space::new().width(Length::Fill).height(Length::Fill)).shadow(0.0);
    let content = column![
        Space::new().height(TITLE_BAR),
        container(panel::full(app)).padding(sides).height(Length::Fill),
        Space::new().height(PLAYER_HEIGHT + GAP * 2.0)
    ];
    let covering = app.panel.full && app.motion.full.settled();
    crate::ui::sheet::sheet(gradient, content, bar, body, progress).radius(theme::RADIUS).covering(covering).into()
}

pub fn time(ms: u32) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Each window's view: the main window, or the pop-out player. Touches on
/// either go through the touch layer (taps, scrolling with momentum, long holds).
pub fn window(app: &App, id: window::Id) -> Element<'_, Message> {
    if app.widget.id == Some(id) {
        return crate::ui::touch::layer(widget::view(app), app.motion_on()).into();
    }
    if app.in_tray {
        // Hidden, but still redrawn whenever the pop-out player changes.
        return Space::new().into();
    }
    crate::ui::touch::layer(view(app), app.motion_on()).into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    SCENE.with(|s| s.set(app.scene));
    MOTION.with(|m| m.set(app.motion_on()));
    theme::set_panel_alpha(app.prefs.panel_opacity);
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
        let mut body = row![row![sidebar(app), main_panel(app)].spacing(GAP).width(Length::Fill)];
        if let Some(right) = panel::right(app) {
            body = body.push(right);
        }
        body.padding(sides).height(Length::Fill).into()
    };
    let layout = column![title_bar(app), body, Space::new().height(PLAYER_HEIGHT + GAP * 2.0)];

    let player = column![space::vertical(), container(player::bar(app)).padding(GAP)];

    let mut layers = stack![layout, full_sheet(app, sides), player].width(Length::Fill).height(Length::Fill);
    // The visualiser in front of the bar, over it exactly; it never takes the pointer.
    let strength = app.motion.viz.value;
    if app.prefs.visualiser.front() && strength > 0.01 && app.ctl.devices.elsewhere().is_none() {
        let surface = viz::front(&app.scene.spectrum, theme::rgb(app.scene.album), strength, theme::RADIUS + 2.0, app.prefs.visualiser_style, app.scene.bass_left);
        layers = layers.push(column![space::vertical(), container(container(surface).height(PLAYER_HEIGHT)).padding(GAP)]);
    }
    if let Some(menu) = library::menu(app) {
        layers = layers.push(menu);
    }
    if let Some(picker) = save_in::picker(app) {
        layers = layers.push(picker);
    }
    if let Some(editor) = library::editor(app) {
        layers = layers.push(editor);
    }
    if let Some(popover) = controls::popover(app) {
        layers = layers.push(popover);
    }
    if let Some(menu) = account::menu(app) {
        layers = layers.push(menu);
    }
    if let Some(sheet) = help::shortcuts(app) {
        layers = layers.push(sheet);
    }
    if !app.toasts.is_empty() {
        layers = layers.push(toasts(app));
    }
    // The pill is drawn in whichever window the pointer is over.
    if let Some(ghost) = library::ghost(app) {
        layers = layers.push(ghost);
    }
    if !app.maximized {
        layers = layers.push(resize_edges());
    }
    glass::backdrop(app.scene, layers).into()
}

fn title_bar(app: &App) -> Element<'_, Message> {
    let logo = svg(icons::LOGO.clone()).width(18).height(18);
    let nav = row![
        icon_button(Icon::ChevronLeft, "Back (Alt ←)", Message::Back, false),
        icon_button(Icon::ChevronRight, "Forward (Alt →)", Message::Forward, false),
    ]
    .spacing(2);
    // Spotify-style: Home and the search field sit in the middle of the
    // title bar; the empty space either side still drags the window.
    let drag = || mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(Message::Drag).on_double_click(Message::ToggleMaximize);
    let home = tip_for(
        button(container(icon(Icon::House, theme::ICON_PLAYER, if app.page == Page::Home { theme::TEXT } else { theme::DIM })).center(Length::Fill))
            .width(32)
            .height(32)
            .padding(0)
            .style(|_, st| button::Style {
                background: Some(iced::Background::Color(if matches!(st, button::Status::Hovered | button::Status::Pressed) { theme::active() } else { theme::well() })),
                border: iced::Border { radius: 16.0.into(), ..iced::Border::default() },
                ..button::Style::default()
            })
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
            style.border.radius = 999.0.into();
            style
        });
    let glass_icon = container(icon(Icon::Search, theme::ICON_ROW, theme::DIM)).padding(Padding { left: 12.0, ..Padding::ZERO }).center_y(Length::Fill);
    // A small pill until it's clicked (or Ctrl K), then it springs open from
    // the middle; clicking away from an empty field folds it again.
    let open = app.search_open || !app.search.query.is_empty();
    let full = search_width(app.window_size.width);
    let width = (SEARCH_PILL + (full - SEARCH_PILL) * app.motion.search.value).clamp(SEARCH_PILL - 10.0, full + 14.0);
    let search: Element<'_, Message> = if open {
        let mut search = stack![field, glass_icon];
        if !app.search.query.is_empty() {
            let clear = button(container(icon(Icon::X, 14.0, theme::DIM)).center(Length::Fill)).width(28).height(28).padding(0).style(|_, _| button::Style::default()).on_press(Message::SearchClear);
            search = search.push(container(clear).align_right(Length::Fill).center_y(Length::Fill).padding(Padding { right: 4.0, ..Padding::ZERO }));
        }
        container(search).width(width).height(32).clip(true).into()
    } else {
        let pill = button(
            container(
                row![icon(Icon::Search, theme::ICON_ROW, theme::DIM), text("Search").size(theme::T_BODY).color(theme::DIM).wrapping(text::Wrapping::None)]
                    .spacing(theme::S2)
                    .align_y(Alignment::Center),
            )
            .center_y(Length::Fill),
        )
        .width(width)
        .height(32)
        .padding(Padding { left: 12.0, right: theme::S3, top: 0.0, bottom: 0.0 })
        .style(|_, st| button::Style {
            background: Some(iced::Background::Color(if matches!(st, button::Status::Hovered | button::Status::Pressed) { theme::active() } else { theme::well() })),
            border: iced::Border { radius: 16.0.into(), ..iced::Border::default() },
            ..button::Style::default()
        })
        .on_press(Message::SearchPill(true));
        tip_for(container(pill).clip(true), "Search (Ctrl K)")
    };
    let middle = container(row![home, search].spacing(theme::S2).align_y(Alignment::Center)).center_x(Length::FillPortion(3)).max_width(470);
    let controls = row![
        window_button(Icon::Minus, Message::Minimize, false),
        window_button(if app.maximized { Icon::Copy } else { Icon::Square }, Message::ToggleMaximize, false),
        window_button(Icon::X, Message::Close, true),
    ]
    .spacing(2);
    let bar = container(
        row![
            mouse_area(row![logo, text("Spotidwid").size(theme::T_BODY).font(SEMIBOLD)].spacing(theme::S2).align_y(Alignment::Center))
                .on_press(Message::Drag),
            nav,
            drag(),
            middle,
            drag(),
            account::top_bar(app),
            controls
        ]
        .spacing(theme::S3)
        .align_y(Alignment::Center),
    )
    .padding(Padding { top: 0.0, right: 0.0, bottom: 0.0, left: theme::S4 })
    .height(TITLE_BAR);
    // Nothing scrolls up here: a finger presses at once, and drags the window by its empty space.
    crate::ui::touch::direct(bar)
}

/// The folded search pill's width.
const SEARCH_PILL: f32 = 112.0;

/// How wide the open search field gets: up to 420, less in a narrow window
/// (the title bar gives the middle about three fifths of what's left after
/// the logo, arrows, account buttons and window buttons).
fn search_width(window: f32) -> f32 {
    ((window - 466.0) * 0.6 - 40.0).clamp(SEARCH_PILL + 60.0, 420.0)
}

fn window_button(i: Icon, message: Message, close: bool) -> Element<'static, Message> {
    let size = if i == Icon::Square || i == Icon::Copy { 12.0 } else { theme::ICON_ROW };
    button(container(icon(i, size, theme::DIM)).center(Length::Fill))
        .width(44)
        .height(TITLE_BAR)
        .padding(0)
        .style(theme::window_button(close))
        .on_press(message)
        .into()
}

fn sidebar(app: &App) -> Element<'_, Message> {
    // Past the middle of the glide the names go and only icons and covers stay.
    let narrow = app.sidebar_narrow();
    let width = (SIDEBAR - (SIDEBAR - SIDEBAR_NARROW) * app.motion.side.value).clamp(SIDEBAR_NARROW - 8.0, SIDEBAR + 8.0);
    // Liked Songs is a playlist, pinned at the top of Your playlists below.
    let items: [(Page, Icon, &str); 3] = [(Page::Home, Icon::House, "Home"), (Page::Search, Icon::Search, "Search"), (Page::Library, Icon::LibraryBig, "Your Library")];
    let nav_button = |page: Page, i: Icon, label: &'static str| -> Element<'_, Message> {
        let selected = app.page == page;
        let color = if selected { theme::TEXT } else { theme::DIM };
        let accent = if selected && !theme::clean() { theme::accent() } else { color };
        let content: Element<'_, Message> = if narrow {
            container(icon(i, 18.0, accent)).center(Length::Fill).into()
        } else {
            container(
                row![icon(i, theme::ICON_ROW, accent), text(label).size(theme::T_LABEL).color(color).font(if selected { SEMIBOLD } else { Font::DEFAULT }).wrapping(text::Wrapping::None)]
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
                border: iced::Border { radius: theme::RADIUS_SM.into(), ..Default::default() },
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

    let collapse = !app.sidebar_collapsed();
    let hint = match (collapse, cfg!(target_os = "macos")) {
        (true, true) => "Collapse to covers (⌘B)",
        (true, false) => "Collapse to covers (Ctrl+B)",
        (false, true) => "Expand Your Library (⌘B)",
        (false, false) => "Expand Your Library (Ctrl+B)",
    };
    let toggle = button(container(icon(if narrow { Icon::PanelLeftOpen } else { Icon::PanelLeftClose }, theme::ICON_ROW, theme::DIM)).center(Length::Fill))
        .width(26)
        .height(26)
        .padding(0)
        .style(theme::row_button(false))
        .on_press(Message::ToggleSidebar);
    let head: Element<'_, Message> = if narrow {
        container(tip_side(toggle, hint)).center_x(Length::Fill).into()
    } else {
        row![text("Browse").size(theme::T_CAPTION).color(theme::FAINT).font(SEMIBOLD).wrapping(text::Wrapping::None), space::horizontal(), tip_for(toggle, hint)]
            .align_y(Alignment::Center)
            .padding(Padding { top: 0.0, right: theme::S1, bottom: 0.0, left: theme::S3 })
            .into()
    };

    // Who is signed in shows at the top right of the title bar (`account.rs`).
    container(column![head, nav, sidebar_playlists(app, narrow), settings_selected].spacing(theme::S2))
        .padding(theme::S2)
        .width(width)
        .height(Length::Fill)
        .style(theme::panel)
        .clip(true)
        .into()
}

/// A tooltip beside the collapsed sidebar, where the names would be.
fn tip_side<'a>(content: impl Into<Element<'a, Message>>, tip: &'a str) -> Element<'a, Message> {
    tooltip(content, container(text(tip).size(theme::T_SMALL)).padding([4, 8]).style(theme::tooltip), tooltip::Position::Right)
        .gap(10)
        .delay(std::time::Duration::from_millis(300))
        .into()
}

fn drop_style(target: bool) -> iced::widget::container::Style {
    iced::widget::container::Style {
        border: iced::Border { color: if target { theme::accent() } else { iced::Color::TRANSPARENT }, width: if target { 1.5 } else { 0.0 }, radius: theme::RADIUS_SM.into() },
        background: target.then(|| iced::Background::Color(theme::with_alpha(theme::accent(), 0.12))),
        ..Default::default()
    }
}

/// Your playlists, under the navigation: click to open, drop songs, albums
/// or playlists on one to add them. Virtualised like every long list.
/// Collapsed, each playlist is just its cover, named in a tooltip.
fn sidebar_playlists(app: &App, narrow: bool) -> Element<'_, Message> {
    let new = button(container(icon(Icon::Plus, theme::ICON_ROW, theme::DIM)).center(Length::Fill)).width(26).height(26).padding(0).style(theme::row_button(false)).on_press(Message::Lib(Lib::NewPlaylist));
    let head: Element<'_, Message> = if narrow {
        container(tip_side(new, "New playlist")).center_x(Length::Fill).into()
    } else {
        row![text("Your playlists").size(theme::T_CAPTION).color(theme::FAINT).font(SEMIBOLD).wrapping(text::Wrapping::None), space::horizontal(), tip_for(new, "New playlist")]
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
            Some(h) => iced::widget::image(h).width(size).height(size).border_radius(radius).into(),
            None => container(icon(Icon::ListMusic, if narrow { 18.0 } else { 14.0 }, theme::FAINT)).center(size).style(theme::rounded(radius, theme::well())).into(),
        };
        let open = p.page().map(|pg| Message::Lib(Lib::Open(pg))).unwrap_or(Message::NotYet("This playlist"));
        let b: Element<'_, Message> = if narrow {
            let b = button(container(thumb).center(Length::Fill)).width(Length::Fill).height(row_h).padding(0).style(theme::row_button(active)).on_press(open);
            tip_side(b, p.name.as_str())
        } else {
            let label = column![
                text(p.name.as_str()).size(theme::T_BODY).color(if active { theme::accent() } else { theme::TEXT }).wrapping(text::Wrapping::None),
                text(p.creator.as_str()).size(theme::T_CAPTION).color(theme::DIM).wrapping(text::Wrapping::None),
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
        let mut g = crate::ui::grab::grab(area);
        if let Some(payload) = payload {
            g = g.on_drag(move |pt| Message::Lib(Lib::DragBegin(payload.clone(), pt)));
        }
        rows.push(g.into());
    }
    rows.push(Space::new().height((total - w.end) as f32 * row_h).into());
    let mut scroll = iced::widget::scrollable(column(rows)).id(crate::app::panel::sidebar_id()).on_scroll(|v| Message::Lib(Lib::SidebarScrolled(v))).style(theme::scroll).height(Length::Fill);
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
            text("Liked Songs").size(theme::T_BODY).color(if active { theme::accent() } else { theme::TEXT }).wrapping(text::Wrapping::None),
            row![icon_filled(Icon::Pin, 10.0, theme::accent()), text(sub).size(theme::T_CAPTION).color(theme::DIM).wrapping(text::Wrapping::None)].spacing(theme::S1).align_y(Alignment::Center),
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
    glass::glass(2, bead_mode(theme::RADIUS_SM, false), scene(), content).shadow(0.0).into()
}

fn main_panel(app: &App) -> Element<'_, Message> {
    // Spotify Soloist needs no sign-in of its own for playback, only the built-in player does.
    let playback_ready = app.auth.playback || app.engine.engine == crate::app::engine::Engine::Soloist;
    let content = if !app.auth.web || !playback_ready {
        if app.page == Page::Settings { pages::settings(app) } else { pages::onboarding(app) }
    } else {
        match app.page {
            Page::Home => pages::home(app),
            Page::Liked => library::collection(app, Page::Liked),
            Page::Settings => pages::settings(app),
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
    container(content).width(Length::Fill).height(Length::Fill).style(theme::panel).clip(true).into()
}

fn toasts(app: &App) -> Element<'_, Message> {
    let list = column(app.toasts.iter().map(|t| {
        let card = container(row![icon(Icon::Music, theme::ICON_ROW, theme::accent()), text(t.as_str()).size(theme::T_BODY)].spacing(theme::S3).align_y(Alignment::Center))
            .padding([theme::S3, theme::S4])
            .max_width(420)
            .style(theme::card);
        // Each toast rises in as it arrives.
        crate::ui::rise::rise(card, 0, motion()).appear().into()
    }))
    .spacing(theme::S2)
    .align_x(Alignment::End);
    container(mouse_area(list).on_press(Message::DismissToast))
        .align_right(Length::Fill)
        .align_bottom(Length::Fill)
        .padding(Padding { top: 0.0, right: theme::S5, bottom: PLAYER_HEIGHT + GAP * 2.0 + theme::S4, left: 0.0 })
        .into()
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
