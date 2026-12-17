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

const NAV_ITEM: f32 = 40.0;
const NAV_GAP: f32 = 4.0;
pub const PLAYER_HEIGHT: f32 = 92.0;

pub fn icon<'a>(i: Icon, size: f32, color: iced::Color) -> Element<'a, Message> {
    svg(icons::handle(i, false, 20))
        .width(size)
        .height(size)
        .style(move |_, _| svg::Style { color: Some(color) })
        .into()
}

pub fn icon_filled<'a>(i: Icon, size: f32, color: iced::Color) -> Element<'a, Message> {
    svg(icons::handle(i, true, 15))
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

/// A liquid-glass bead: appears under the pointer, and stays (tinted with the
/// album colour) while `active`.
pub fn bead<'a>(key: &str, radius: f32, active: bool, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    let s = scene();
    let (tint, amount) = if active { ([s.album[0] * 0.6 + 0.4, s.album[1] * 0.6 + 0.4, s.album[2] * 0.6 + 0.4], 0.16) } else { ([1.0, 1.0, 1.0], 0.10) };
    let mode = glass::Mode::Glass { radius, tint, tint_amount: amount, refraction: 9.0, blur: 9.0 };
    glass::glass(key_of(key), mode, s, content)
        .show(if active { glass::Show::Always } else { glass::Show::Hover })
        .shadow(8.0)
        .into()
}

/// A round icon button with a glass bead on hover and a hover tooltip.
pub fn icon_button<'a>(i: Icon, tip: &'a str, message: Message, active: bool) -> Element<'a, Message> {
    let color = if active { theme::TEXT } else { theme::DIM };
    let b = button(container(icon(i, 18.0, color)).center(Length::Fill))
        .width(34)
        .height(34)
        .padding(0)
        .style(|_, _| iced::widget::button::Style::default())
        .on_press(message);
    tip_for(bead(tip, 17.0, active, b), tip)
}

pub fn tip_for<'a>(content: impl Into<Element<'a, Message>>, tip: &'a str) -> Element<'a, Message> {
    tooltip(content, container(text(tip).size(12)).padding([5, 9]).style(theme::tooltip), tooltip::Position::Top)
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
    let body = row![sidebar(app), main_panel(app)].spacing(10).padding(Padding { top: 0.0, right: 10.0, bottom: 0.0, left: 10.0 }).height(Length::Fill);
    let layout = column![title_bar(app), body, Space::new().height(PLAYER_HEIGHT + 22.0)];

    let player = column![
        space::vertical(),
        container(player::bar(app)).padding(Padding { top: 0.0, right: 12.0, bottom: 12.0, left: 12.0 })
    ];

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
    let logo = svg(icons::LOGO.clone()).width(20).height(20);
    let nav = row![
        icon_button(Icon::ChevronLeft, "Back (Alt ←)", Message::Back, false),
        icon_button(Icon::ChevronRight, "Forward (Alt →)", Message::Forward, false),
    ]
    .spacing(2);
    let drag = mouse_area(
        container(text(if app.player.playing { app.player.item.as_ref().map(|i| i.name.as_str()).unwrap_or("") } else { "" }).size(12).color(theme::FAINT))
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
            mouse_area(row![logo, text("Spotidwid").size(13).font(SEMIBOLD)].spacing(8).align_y(Alignment::Center))
                .on_press(Message::Drag),
            nav,
            drag,
            controls
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding(Padding { top: 6.0, right: 8.0, bottom: 6.0, left: 16.0 })
    .height(46)
    .into()
}

fn window_button(i: Icon, message: Message, close: bool) -> Element<'static, Message> {
    let size = if i == Icon::Square || i == Icon::Copy { 13.0 } else { 16.0 };
    button(container(icon(i, size, theme::TEXT)).center(Length::Fill))
        .width(40)
        .height(30)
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
        button(container(row![icon(i, 18.0, if selected { theme::ROSE } else { color }), text(label).size(14).color(color).font(if selected { SEMIBOLD } else { Font::DEFAULT })].spacing(12).align_y(Alignment::Center)).center_y(Length::Fill))
            .width(Length::Fill)
            .height(NAV_ITEM)
            .padding([0, 12])
            .style(move |_, status| iced::widget::button::Style {
                background: matches!(status, iced::widget::button::Status::Hovered).then_some(iced::Background::Color(theme::with_alpha(theme::HOVER, 0.5))),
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
            text("Browse").size(11).color(theme::FAINT).font(SEMIBOLD),
            nav,
            space::vertical(),
            row![icon(Icon::User, 16.0, theme::DIM), text(user).size(13).color(theme::DIM)].spacing(10).padding([0, 12]).align_y(Alignment::Center),
            settings_selected,
        ]
        .spacing(10),
    )
    .padding(12)
    .width(232)
    .height(Length::Fill)
    .style(theme::panel)
    .into()
}

/// The sidebar selector: a glass pill that glides between items.
fn nav_glass<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    let mode = glass::Mode::Glass { radius: theme::RADIUS_SM, tint: [1.0, 1.0, 1.0], tint_amount: 0.12, refraction: 10.0, blur: 10.0 };
    glass::glass(2, mode, scene(), content).shadow(10.0).into()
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
        container(row![icon(Icon::Music, 16.0, theme::ROSE), text(t.as_str()).size(13)].spacing(10).align_y(Alignment::Center))
            .padding([10, 14])
            .max_width(420)
            .style(theme::card)
            .into()
    }))
    .spacing(8)
    .align_x(Alignment::End);
    container(mouse_area(list).on_press(Message::DismissToast))
        .align_right(Length::Fill)
        .align_bottom(Length::Fill)
        .padding(Padding { top: 0.0, right: 24.0, bottom: PLAYER_HEIGHT + 36.0, left: 0.0 })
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
