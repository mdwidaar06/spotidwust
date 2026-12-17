//! The sleep timer and devices buttons of the player bar, the popovers they
//! open, and the "Playing on" line under the song's title.
use super::{icon, key_of, scene, GAP, PLAYER_HEIGHT, SEMIBOLD};
use crate::app::controls::{Ctl, Device, Output, Popover, PopoverKind, Sleep, SleepChoice, SLEEP_MINUTES};
use crate::app::{App, Message};
use crate::gfx::glass::{self, Mode};
use crate::ui::icons::Icon;
use crate::ui::theme;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Shell};
use iced::widget::{button, column, container, mouse_area, opaque, row, space, stack, text, tooltip, Space};
use iced::{window, Alignment, Background, Element, Event, Font, Length, Padding, Point, Rectangle, Size, Vector};
use std::time::{Duration, Instant};

const DEVICES_WIDTH: f32 = 320.0;
const SLEEP_WIDTH: f32 = 220.0;
/// From the window's bottom edge to a popover's: clear of the player bar,
/// with the same gap as between the bar and the panels above it.
const ABOVE_BAR: f32 = PLAYER_HEIGHT + GAP * 2.0;
/// Floating glass, darker than the player bar so rows of text read well.
const POPOVER_GLASS: Mode = Mode::Glass { radius: theme::RADIUS, tint: [0.06, 0.06, 0.075], tint_amount: 0.55, refraction: 14.0, blur: 18.0 };

/// The moon: sets the sleep timer, and lights up while it runs.
pub fn sleep_button(app: &App) -> Element<'_, Message> {
    let timer = &app.ctl.sleep;
    let tip = match timer.mode {
        Sleep::Off => "Sleep timer".to_string(),
        Sleep::At { .. } => format!("Stops in {} min", timer.minutes_left(Instant::now()).unwrap_or(0)),
        Sleep::EndOfSong => "Stops at the end of the song".to_string(),
    };
    bar_button(app, PopoverKind::Sleep, Icon::Moon, "Sleep timer", tip, timer.mode != Sleep::Off)
}

/// Spotify Connect: lights up while another device plays.
pub fn devices_button(app: &App) -> Element<'_, Message> {
    let remote = app.ctl.devices.elsewhere(app.player.playing);
    let tip = match remote {
        Some(d) => format!("Playing on {}", d.name),
        None => "Connect to a device".to_string(),
    };
    bar_button(app, PopoverKind::Devices, Icon::MonitorSpeaker, "Devices", tip, remote.is_some())
}

/// Built like the other player bar buttons. The press goes through an
/// anchor, so the popover knows where to open.
fn bar_button<'a>(app: &App, kind: PopoverKind, i: Icon, key: &str, tip: String, lit: bool) -> Element<'a, Message> {
    let open = app.ctl.popover.is_some_and(|p| p.kind == kind);
    let color = if lit { theme::accent() } else if open { theme::TEXT } else { theme::DIM };
    let b = button(container(icon(i, theme::ICON_PLAYER, color)).center(Length::Fill)).width(32).height(32).padding(0).style(|_, _| button::Style::default());
    let held = lit || open;
    tip_owned(Element::new(Anchor { content: super::bead(key, 16.0, held, b), kind, held }), tip)
}

fn tip_owned<'a>(content: impl Into<Element<'a, Message>>, tip: String) -> Element<'a, Message> {
    tooltip(content, container(text(tip).size(theme::T_SMALL)).padding([4, 8]).style(theme::tooltip), tooltip::Position::Top)
        .gap(6)
        .delay(Duration::from_millis(450))
        .into()
}

/// Under the song's title while another device plays.
pub fn playing_on(app: &App) -> Option<Element<'_, Message>> {
    let d = app.ctl.devices.elsewhere(app.player.playing)?;
    let accent = theme::accent();
    Some(
        row![
            icon(device_icon(&d.kind), 12.0, accent),
            text(format!("Playing on {}", d.name)).size(theme::T_CAPTION).color(accent).wrapping(text::Wrapping::None)
        ]
        .spacing(theme::S1)
        .align_y(Alignment::Center)
        .into(),
    )
}

/// The open popover, if any: a card above its button, on a layer that
/// closes it when you click anywhere else.
pub fn popover(app: &App) -> Option<Element<'_, Message>> {
    let p = app.ctl.popover?;
    let (content, width, key) = match p.kind {
        PopoverKind::Devices => (devices_card(app), DEVICES_WIDTH, "popover-devices"),
        PopoverKind::Sleep => (sleep_card(app), SLEEP_WIDTH, "popover-sleep"),
    };
    let card = container(content).padding(theme::S2).width(width);
    let card: Element<'_, Message> = if theme::clean() { card.style(theme::popup).into() } else { glass::glass(key_of(key), POPOVER_GLASS, scene(), card).into() };
    // It opens out of the top of its button.
    let origin = iced::Point::new(app.window_size.width - p.right, app.window_size.height - p.bottom);
    let card = crate::ui::grow::grow(opaque(card), origin, app.motion_on());
    let placed = container(card)
        .align_right(Length::Fill)
        .align_bottom(Length::Fill)
        .padding(Padding { top: 0.0, right: (p.right - width / 2.0).max(GAP), bottom: (p.bottom + theme::S2).max(ABOVE_BAR), left: 0.0 });
    let close = Message::Ctl(Ctl::Close);
    let scrim = mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(close.clone()).on_right_press(close).interaction(mouse::Interaction::Idle);
    Some(stack![scrim, placed].into())
}

/// A row in a popover. In Clean the popover is itself a raised surface, so
/// hover and selection step up one more.
fn menu_row(selected: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    let row = theme::row_button(selected);
    move |t, status| {
        let mut style = row(t, status);
        if theme::clean() {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            style.background = (hovered || selected).then_some(Background::Color(theme::CLEAN_BEAD));
        }
        style
    }
}

fn heading<'a>(title: &'a str) -> Element<'a, Message> {
    text(title).size(theme::T_LABEL).font(SEMIBOLD).into()
}

fn divider<'a>() -> Element<'a, Message> {
    let line = container(Space::new().width(Length::Fill).height(1)).style(|_| container::Style { background: Some(Background::Color(theme::border())), ..container::Style::default() });
    container(line).padding([0.0, theme::S2]).into()
}

fn devices_card(app: &App) -> Element<'_, Message> {
    let d = &app.ctl.devices;
    let remote = d.elsewhere(app.player.playing);
    let pick = |to: Output| d.switching.is_none().then_some(Message::Ctl(Ctl::UseDevice(to)));
    let refresh = tip_owned(
        button(container(icon(Icon::RefreshCw, 14.0, if d.loading { theme::FAINT } else { theme::DIM })).center(Length::Fill))
            .width(28)
            .height(28)
            .padding(0)
            .style(menu_row(false))
            .on_press_maybe((!d.loading).then_some(Message::Ctl(Ctl::RefreshDevices))),
        "Refresh".to_string(),
    );
    let head = row![heading("Connect to a device"), space::horizontal(), refresh].align_y(Alignment::Center).padding(Padding { top: 0.0, right: 0.0, bottom: 0.0, left: theme::S2 });

    let here_status = remote.is_none().then_some(if app.player.playing { "Playing" } else { "Active" });
    let here_sub = if d.switching == Some(Output::Here) { "Connecting…".to_string() } else { "This computer".to_string() };
    let mut col = column![head, device_row(Icon::Laptop, "Spotidwid".to_string(), here_sub, here_status, pick(Output::Here)), divider()].spacing(2);

    let soloist = soloist_name(app);
    if let Some(e) = &d.error {
        col = col.push(
            column![
                row![icon(Icon::CircleAlert, theme::ICON_ROW, theme::accent()), text("Couldn't load your devices").size(theme::T_BODY)].spacing(theme::S2).align_y(Alignment::Center),
                text(e.as_str()).size(theme::T_SMALL).color(theme::DIM),
                button(text("Try again").size(theme::T_BODY)).padding([5.0, theme::S3]).style(theme::ghost).on_press(Message::Ctl(Ctl::RefreshDevices)),
            ]
            .spacing(theme::S2)
            .padding([theme::S2, theme::S2]),
        );
    } else if d.list.is_empty() {
        let note = if d.loading { "Looking for devices…" } else { "Open Spotify on another device to see it here" };
        col = col.push(container(text(note).size(theme::T_SMALL).color(theme::DIM)).padding([theme::S2, theme::S2]));
    } else {
        for dev in &d.list {
            let active = remote.is_some_and(|r| r.id == dev.id);
            let status = active.then_some(if d.remote_playing { "Playing" } else { "Active" });
            let target = Output::Device(dev.id.clone());
            let sub = if d.switching.as_ref() == Some(&target) { "Connecting…".to_string() } else { device_sub(dev) };
            let name = if soloist.as_deref() == Some(dev.name.as_str()) { "This computer · Spotify Soloist".to_string() } else { dev.name.clone() };
            col = col.push(device_row(device_icon(&dev.kind), name, sub, status, pick(target)));
        }
    }
    col.into()
}

/// "Speaker · 35%", or just the type when Spotify doesn't know the volume.
fn device_sub(d: &Device) -> String {
    match d.volume {
        Some(v) => format!("{} · {v}%", device_label(&d.kind)),
        None => device_label(&d.kind).to_string(),
    }
}

/// With Spotify Soloist as the engine, the name it shows up under.
fn soloist_name(app: &App) -> Option<String> {
    let s = app.core.settings();
    (s.engine == "soloist").then(|| {
        let name = s.soloist_device_name.trim();
        if name.is_empty() { "Spotidwid".to_string() } else { name.to_string() }
    })
}

fn device_row<'a>(i: Icon, name: String, sub: String, status: Option<&'static str>, on_press: Option<Message>) -> Element<'a, Message> {
    let active = status.is_some();
    let accent = theme::accent();
    let label = column![
        text(name).size(theme::T_BODY).font(if active { SEMIBOLD } else { Font::DEFAULT }).color(if active { accent } else { theme::TEXT }).wrapping(text::Wrapping::None),
        text(sub).size(theme::T_SMALL).color(theme::DIM).wrapping(text::Wrapping::None),
    ]
    .spacing(1)
    .width(Length::Fill)
    .clip(true);
    let mut line = row![icon(i, 20.0, if active { accent } else { theme::DIM }), label].spacing(theme::S3).align_y(Alignment::Center);
    if let Some(s) = status {
        line = line.push(text(s).size(theme::T_CAPTION).font(SEMIBOLD).color(accent));
    }
    button(line).width(Length::Fill).padding([theme::S2, theme::S2]).style(menu_row(active)).on_press_maybe(on_press).into()
}

fn sleep_card(app: &App) -> Element<'_, Message> {
    let timer = &app.ctl.sleep;
    let chosen = timer.choice();
    let mut col = column![container(heading("Sleep timer")).padding(Padding { top: theme::S1, right: theme::S2, bottom: 0.0, left: theme::S2 })].spacing(2);
    let status = match timer.mode {
        Sleep::Off => None,
        Sleep::At { .. } => Some(format!("Stops in {} min", timer.minutes_left(Instant::now()).unwrap_or(0))),
        Sleep::EndOfSong => Some("Stops at the end of the song".to_string()),
    };
    if let Some(s) = status {
        col = col.push(container(text(s).size(theme::T_SMALL).color(theme::accent())).padding([0.0, theme::S2]));
    }
    col = col.push(container(divider()).padding([theme::S1, 0.0]));
    let option = |label: String, choice: SleepChoice, enabled: bool| -> Element<'_, Message> {
        let on = chosen == choice;
        let color = if on { theme::accent() } else if enabled { theme::TEXT } else { theme::FAINT };
        let mut line = row![text(label).size(theme::T_BODY).color(color).font(if on { SEMIBOLD } else { Font::DEFAULT }), space::horizontal()].align_y(Alignment::Center);
        if on {
            line = line.push(icon(Icon::Check, 14.0, theme::accent()));
        }
        button(line).width(Length::Fill).padding([7.0, theme::S2]).style(menu_row(false)).on_press_maybe(enabled.then_some(Message::Ctl(Ctl::Sleep(choice)))).into()
    };
    col = col.push(option("Off".to_string(), SleepChoice::Off, true));
    for m in SLEEP_MINUTES {
        col = col.push(option(format!("{m} minutes"), SleepChoice::Minutes(m), true));
    }
    // The end of a song is only seen here, on the built-in player.
    let here = app.player.item.is_some() && app.ctl.devices.elsewhere(app.player.playing).is_none();
    col = col.push(option("End of song".to_string(), SleepChoice::EndOfSong, here));
    col.into()
}

/// The icon for one of Spotify's device types.
pub fn device_icon(kind: &str) -> Icon {
    match kind.to_ascii_lowercase().as_str() {
        "computer" => Icon::Laptop,
        "smartphone" => Icon::Smartphone,
        "tablet" => Icon::Tablet,
        "speaker" | "avr" | "audiodongle" => Icon::Speaker,
        "tv" | "stb" => Icon::Tv,
        "castvideo" | "castaudio" => Icon::Cast,
        "gameconsole" => Icon::Gamepad2,
        "automobile" => Icon::Car,
        _ => Icon::MonitorSpeaker,
    }
}

/// One of Spotify's device types, in plain words.
pub fn device_label(kind: &str) -> &'static str {
    match kind.to_ascii_lowercase().as_str() {
        "computer" => "Computer",
        "smartphone" => "Phone",
        "tablet" => "Tablet",
        "speaker" => "Speaker",
        "tv" => "TV",
        "avr" => "AV receiver",
        "stb" => "Set-top box",
        "audiodongle" => "Audio dongle",
        "castvideo" | "castaudio" => "Cast device",
        "gameconsole" => "Game console",
        "automobile" => "Car",
        _ => "Device",
    }
}

/// Wraps a bar button, bead and all, and when it's pressed reports where
/// it is on screen.
struct Anchor<'a> {
    content: Element<'a, Message>,
    kind: PopoverKind,
    /// The bead inside is held on (lit, or its popover is open).
    held: bool,
}

impl Widget<Message, iced::Theme, iced::Renderer> for Anchor<'_> {
    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        self.content.as_widget_mut().layout(tree, renderer, limits)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        self.content.as_widget_mut().operate(tree, layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if !self.held && matches!(event, Event::Window(window::Event::RedrawRequested(_))) {
            // A held bead stops following the pointer, so once let go it may
            // still think the pointer is over it: have it look again.
            let moved = Event::Mouse(mouse::Event::CursorMoved { position: cursor.position().unwrap_or(Point::ORIGIN) });
            self.content.as_widget_mut().update(tree, &moved, layout, cursor, renderer, clipboard, shell, viewport);
        }
        self.content.as_widget_mut().update(tree, event, layout, cursor, renderer, clipboard, shell, viewport);
        if shell.is_event_captured() {
            return;
        }
        if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event {
            if cursor.is_over(layout.bounds()) {
                // The viewport here is the window.
                shell.publish(Message::Ctl(Ctl::Open(Popover::above(self.kind, layout.bounds(), viewport.size()))));
                shell.capture_event();
            }
        }
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &iced::Renderer) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            self.content.as_widget().mouse_interaction(tree, layout, cursor, viewport, renderer)
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(tree, layout, renderer, viewport, translation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_spotify_device_type_has_an_icon_and_a_name() {
        let types = ["Computer", "Tablet", "Smartphone", "Speaker", "TV", "AVR", "STB", "AudioDongle", "GameConsole", "CastVideo", "CastAudio", "Automobile"];
        for t in types {
            assert_ne!(device_icon(t), Icon::MonitorSpeaker, "{t}");
            assert_ne!(device_label(t), "Device", "{t}");
        }
        assert_eq!(device_icon("Smartphone"), Icon::Smartphone);
        assert_eq!(device_icon("smartphone"), Icon::Smartphone, "any case");
        assert_eq!(device_icon("Speaker"), Icon::Speaker);
        assert_eq!(device_icon("AVR"), Icon::Speaker);
        assert_eq!(device_icon("TV"), Icon::Tv);
        assert_eq!(device_icon("CastAudio"), Icon::Cast);
        assert_eq!(device_icon("Automobile"), Icon::Car);
        assert_eq!(device_icon("Unknown"), Icon::MonitorSpeaker);
        assert_eq!(device_icon(""), Icon::MonitorSpeaker);
        assert_eq!(device_label("Smartphone"), "Phone");
    }

    #[test]
    fn device_lines_show_the_volume_when_known() {
        let d = Device { id: "a".into(), name: "Kitchen".into(), kind: "Speaker".into(), volume: Some(35), active: false };
        assert_eq!(device_sub(&d), "Speaker · 35%");
        assert_eq!(device_sub(&Device { volume: None, ..d }), "Speaker");
    }
}
