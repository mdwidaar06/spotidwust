//! The window: backdrop, title bar, sidebar, the current page, the floating
//! player bar, toasts and the invisible resize edges of the frameless window.
mod pages;
mod player;
mod tracklist;

use crate::app::{nav_index, App, Message, Page};
use crate::gfx::glass;
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use iced::widget::{button, column, container, mouse_area, row, space, stack, svg, text, tooltip, Space};
use iced::{window, Alignment, Element, Font, Length, Padding};

pub const BOLD: Font = Font { weight: iced::font::Weight::Bold, ..Font::DEFAULT };
pub const SEMIBOLD: Font = Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT };

const NAV_ITEM: f32 = 34.0;
const NAV_GAP: f32 = 2.0;
const SIDEBAR: f32 = 220.0;
const TITLE_BAR: f32 = 38.0;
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
}

pub fn scene() -> glass::Scene {
    SCENE.with(|s| s.get())
}

pub fn key_of(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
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

pub fn time(ms: u32) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

pub fn view(app: &App) -> Element<'_, Message> {
    SCENE.with(|s| s.set(app.scene));
    theme::set_look(app.prefs.look);
    let body = row![sidebar(app), main_panel(app)].spacing(GAP).padding(Padding { top: 0.0, right: GAP, bottom: 0.0, left: GAP }).height(Length::Fill);
    let layout = column![title_bar(app), body, Space::new().height(PLAYER_HEIGHT + GAP * 2.0)];

    let player = column![space::vertical(), container(player::bar(app)).padding(GAP)];

    let mut layers = stack![layout, player].width(Length::Fill).height(Length::Fill);
    if !app.toasts.is_empty() {
        layers = layers.push(toasts(app));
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
    let drag = mouse_area(
        container(text(if app.player.playing { app.player.item.as_ref().map(|i| i.name.as_str()).unwrap_or("") } else { "" }).size(theme::T_SMALL).color(theme::FAINT))
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .on_press(Message::Drag)
    .on_double_click(Message::ToggleMaximize);
    let controls = row![
        window_button(Icon::Minus, Message::Minimize, false),
        window_button(if app.maximized { Icon::Copy } else { Icon::Square }, Message::ToggleMaximize, false),
        window_button(Icon::X, Message::Close, true),
    ]
    .spacing(2);
    container(
        row![
            mouse_area(row![logo, text("Spotidwid").size(theme::T_BODY).font(SEMIBOLD)].spacing(theme::S2).align_y(Alignment::Center))
                .on_press(Message::Drag),
            nav,
            drag,
            controls
        ]
        .spacing(theme::S3)
        .align_y(Alignment::Center),
    )
    .padding(Padding { top: 0.0, right: 0.0, bottom: 0.0, left: theme::S4 })
    .height(TITLE_BAR)
    .into()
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
    let items: [(Page, Icon, &str); 4] =
        [(Page::Home, Icon::House, "Home"), (Page::Search, Icon::Search, "Search"), (Page::Library, Icon::LibraryBig, "Your Library"), (Page::Liked, Icon::Heart, "Liked Songs")];
    let nav_button = |page: Page, i: Icon, label: &'static str| -> Element<'_, Message> {
        let selected = app.page == page;
        let color = if selected { theme::TEXT } else { theme::DIM };
        let accent = if selected && !theme::clean() { theme::ROSE } else { color };
        button(container(row![icon(i, theme::ICON_ROW, accent), text(label).size(theme::T_LABEL).color(color).font(if selected { SEMIBOLD } else { Font::DEFAULT })].spacing(theme::S3).align_y(Alignment::Center)).center_y(Length::Fill))
            .width(Length::Fill)
            .height(NAV_ITEM)
            .padding([0.0, theme::S3])
            .style(move |_, status| iced::widget::button::Style {
                background: matches!(status, iced::widget::button::Status::Hovered).then_some(iced::Background::Color(theme::with_alpha(theme::hover(), 0.5))),
                border: iced::Border { radius: theme::RADIUS_SM.into(), ..Default::default() },
                text_color: color,
                ..Default::default()
            })
            .on_press(Message::Go(page))
            .into()
    };
    let list = column(items.into_iter().map(|(p, i, l)| nav_button(p, i, l))).spacing(NAV_GAP);

    // The selector glides between items on a spring (Apple Music style).
    let pos = app.motion.nav.value;
    let selector: Element<'_, Message> = if pos <= 3.5 {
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

    let user = app.user_name.as_deref().unwrap_or(if app.auth.web { "Signed in" } else { "Not signed in" });
    container(
        column![
            container(text("Browse").size(theme::T_CAPTION).color(theme::FAINT).font(SEMIBOLD)).padding([0.0, theme::S3]),
            nav,
            space::vertical(),
            row![icon(Icon::User, theme::ICON_ROW, theme::DIM), text(user).size(theme::T_BODY).color(theme::DIM)].spacing(theme::S3).padding([0.0, theme::S3]).align_y(Alignment::Center),
            settings_selected,
        ]
        .spacing(theme::S2),
    )
    .padding(theme::S2)
    .width(SIDEBAR)
    .height(Length::Fill)
    .style(theme::panel)
    .into()
}

/// The sidebar selector: a quiet frosted pill that glides between items.
fn nav_glass<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    glass::glass(2, bead_mode(theme::RADIUS_SM, false), scene(), content).shadow(0.0).into()
}

fn main_panel(app: &App) -> Element<'_, Message> {
    let content = if !app.auth.web || !app.auth.playback {
        if app.page == Page::Settings { pages::settings(app) } else { pages::onboarding(app) }
    } else {
        match app.page {
            Page::Home => pages::home(app),
            Page::Liked => pages::liked(app),
            Page::Settings => pages::settings(app),
            Page::Search => pages::later(app, Icon::Search, "Search", "Search with tabs, top result, recent searches and pasted links is the next step of the port."),
            Page::Library => pages::later(app, Icon::LibraryBig, "Your Library", "Playlists, albums, artists and podcasts with filter and sort are the next step of the port."),
        }
    };
    container(content).width(Length::Fill).height(Length::Fill).style(theme::panel).clip(true).into()
}

fn toasts(app: &App) -> Element<'_, Message> {
    let list = column(app.toasts.iter().map(|t| {
        container(row![icon(Icon::Music, theme::ICON_ROW, theme::ROSE), text(t.as_str()).size(theme::T_BODY)].spacing(theme::S3).align_y(Alignment::Center))
            .padding([theme::S3, theme::S4])
            .max_width(420)
            .style(theme::card)
            .into()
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
