//! The sleep timer and devices buttons of the player bar, the popovers they
//! open, and the "Playing on" line under the song's title.
use super::anchor::anchor;
use super::{icon, BAR_ROOM, GAP, SEMIBOLD};
use crate::app::controls::{Ctl, Device, Output, Popover, PopoverKind, Sleep, SleepChoice, SLEEP_MINUTES};
use crate::app::engine::Engine;
use crate::app::{App, Message};
use crate::ui::icons::Icon;
use crate::ui::line::one_line;
use crate::ui::theme;
use crate::ui::trail::trail;
use iced::mouse;
use iced::widget::{button, column, container, mouse_area, opaque, row, space, stack, text, tooltip, Space};
use iced::{Alignment, Element, Font, Length, Padding};
use std::time::Instant;

const DEVICES_WIDTH: f32 = 320.0;
const SLEEP_WIDTH: f32 = 220.0;
const PRESETS_WIDTH: f32 = 340.0;

/// The moon: sets the sleep timer, and lights up while it runs.
pub fn sleep_button(app: &App) -> Element<'_, Message> {
    let tip = stops(app).unwrap_or_else(|| "Sleep timer".to_string());
    bar_button(app, PopoverKind::Sleep, Icon::Moon, "Sleep timer", tip, app.ctl.sleep.mode != Sleep::Off)
}

/// When the sleep timer stops the music, if it runs.
fn stops(app: &App) -> Option<String> {
    let timer = &app.ctl.sleep;
    match timer.mode {
        Sleep::Off => None,
        Sleep::At { .. } => Some(format!("Stops in {} min", timer.minutes_left(Instant::now()).unwrap_or(0))),
        Sleep::EndOfSong => Some("Stops at the end of the song".to_string()),
    }
}

/// Spotify Connect: lights up while another device plays.
pub fn devices_button(app: &App) -> Element<'_, Message> {
    // Soloist is this computer.
    let remote = app.ctl.devices.elsewhere().filter(|_| !app.on_soloist());
    let tip = match remote {
        Some(d) => format!("Playing on {}", d.name),
        None => "Connect to a device".to_string(),
    };
    bar_button(app, PopoverKind::Devices, Icon::MonitorSpeaker, "Devices", tip, remote.is_some())
}

/// Built like the other player bar buttons. The press goes through an
/// anchor, so the popover knows where to open.
pub(super) fn bar_button<'a>(app: &App, kind: PopoverKind, i: Icon, key: &str, tip: String, lit: bool) -> Element<'a, Message> {
    let open = app.ctl.popover.is_some_and(|p| p.kind == kind);
    let color = if lit { theme::accent() } else if open { theme::TEXT } else { theme::DIM };
    let b = super::plain_button(icon(i, theme::ICON_PLAYER, color), 32);
    let held = lit || open;
    let anchored = anchor(super::bead(key, 16.0, held, b), held, move |bounds, window| Message::Ctl(Ctl::Open(Popover::above(kind, bounds, window))));
    tip_owned(anchored, tip)
}

pub(super) fn tip_owned<'a>(content: impl Into<Element<'a, Message>>, tip: String) -> Element<'a, Message> {
    super::tip_at(content, tip, tooltip::Position::Top)
}

/// Under the song's title while another device plays.
pub fn playing_on(app: &App) -> Option<Element<'_, Message>> {
    let d = app.ctl.devices.elsewhere().filter(|_| !app.on_soloist())?;
    let accent = theme::accent();
    Some(
        row![
            icon(device_icon(&d.kind), 12.0, accent),
            one_line(format!("Playing on {}", d.name)).size(theme::T_CAPTION).color(accent)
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
        PopoverKind::Presets => (super::milk::card(app), PRESETS_WIDTH, "popover-presets"),
    };
    let card = container(content).padding(theme::S2).width(width);
    let card = super::floating(key, theme::radius(), card);
    // It opens out of the top of its button.
    let origin = iced::Point::new(app.window_size.width - p.right, app.window_size.height - p.bottom);
    let card = crate::ui::grow::grow(opaque(card), origin, app.motion_on());
    let placed = container(card)
        .align_right(Length::Fill)
        .align_bottom(Length::Fill)
        .padding(Padding { top: 0.0, right: (p.right - width / 2.0).max(GAP), bottom: (p.bottom + theme::S2).max(BAR_ROOM), left: 0.0 });
    let close = Message::Ctl(Ctl::Close);
    let scrim = mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(close.clone()).on_right_press(close).interaction(mouse::Interaction::Idle);
    Some(stack![scrim, placed].into())
}

fn heading<'a>(title: &'a str) -> Element<'a, Message> {
    text(title).size(theme::T_LABEL).font(SEMIBOLD).into()
}

pub(super) fn divider<'a>() -> Element<'a, Message> {
    container(super::rule()).padding([0.0, theme::S2]).into()
}

fn devices_card(app: &App) -> Element<'_, Message> {
    let d = &app.ctl.devices;
    let remote = d.elsewhere();
    let pick = |to: Output| d.switching.is_none().then_some(Message::Ctl(Ctl::UseDevice(to)));
    let refresh = tip_owned(
        button(container(icon(Icon::RefreshCw, 14.0, if d.loading { theme::FAINT } else { theme::DIM })).center(Length::Fill))
            .width(28)
            .height(28)
            .padding(0)
            .style(theme::row_button(false))
            .on_press_maybe((!d.loading).then_some(Message::Ctl(Ctl::RefreshDevices))),
        "Refresh".to_string(),
    );
    let head = row![heading("Connect to a device"), space::horizontal(), refresh].align_y(Alignment::Center).padding(Padding { top: 0.0, right: 0.0, bottom: 0.0, left: theme::S2 });

    let here_status = remote.is_none().then_some(if app.player.playing { "Playing" } else { "Active" });
    let here_sub = if d.switching == Some(Output::Here) { "Connecting…".to_string() } else { "This computer".to_string() };
    // With Soloist, that's this computer.
    let soloist = (app.engine.engine == Engine::Soloist).then_some(app.engine.bound.as_ref());
    let here = match soloist {
        None => device_row(Icon::Laptop, "Spotidwid".to_string(), here_sub, here_status, pick(Output::Here)),
        Some(None) => device_row(Icon::Laptop, "Spotidwid · Soloist".to_string(), app.engine.line(), None, None),
        Some(Some(bound)) => {
            let to = Output::Device(bound.id.clone());
            let sub = if d.switching.as_ref() == Some(&to) { "Connecting…" } else { "This computer" };
            let status = app.on_soloist().then_some(if d.remote_playing { "Playing" } else { "Active" });
            device_row(Icon::Laptop, "Spotidwid · Soloist".to_string(), sub.to_string(), status, pick(to))
        }
    };
    let mut rows = column![here, divider()].spacing(2);
    let others = || d.list.iter().filter(|x| soloist.flatten().is_none_or(|bound| bound.id != x.id));
    let mut note: Option<Element<'_, Message>> = None;
    if let Some(e) = &d.error {
        note = Some(
            column![
                row![icon(Icon::CircleAlert, theme::ICON_ROW, theme::accent()), text("Couldn't load your devices").size(theme::T_BODY)].spacing(theme::S2).align_y(Alignment::Center),
                text(e.as_str()).size(theme::T_SMALL).color(theme::DIM),
                button(text("Try again").size(theme::T_BODY)).padding([5.0, theme::S3]).style(theme::ghost).on_press(Message::Ctl(Ctl::RefreshDevices)),
            ]
            .spacing(theme::S2)
            .padding([theme::S2, theme::S2])
            .into(),
        );
    } else if others().next().is_none() {
        let line = if d.loading { "Looking for devices…" } else { "Open Spotify on another device to see it here" };
        note = Some(container(text(line).size(theme::T_SMALL).color(theme::DIM)).padding([theme::S2, theme::S2]).into());
    } else {
        for dev in others() {
            let active = remote.is_some_and(|r| r.id == dev.id);
            let status = active.then_some(if d.remote_playing { "Playing" } else { "Active" });
            let target = Output::Device(dev.id.clone());
            let sub = if d.switching.as_ref() == Some(&target) { "Connecting…".to_string() } else { device_sub(dev) };
            rows = rows.push(device_row(device_icon(&dev.kind), dev.name.clone(), sub, status, pick(target)));
        }
    }
    column![head, trail(rows, app.motion_on())].push(note).spacing(2).into()
}

/// "Speaker · 35%", or just the type when Spotify doesn't know the volume.
fn device_sub(d: &Device) -> String {
    match d.volume {
        Some(v) => format!("{} · {v}%", device_label(&d.kind)),
        None => device_label(&d.kind).to_string(),
    }
}

fn device_row<'a>(i: Icon, name: String, sub: String, status: Option<&'static str>, on_press: Option<Message>) -> Element<'a, Message> {
    let active = status.is_some();
    let accent = theme::accent();
    let label = column![
        one_line(name).size(theme::T_BODY).font(if active { SEMIBOLD } else { Font::DEFAULT }).color(if active { accent } else { theme::TEXT }),
        one_line(sub).size(theme::T_SMALL).color(theme::DIM),
    ]
    .spacing(1)
    .width(Length::Fill)
    .clip(true);
    let mut line = row![icon(i, 20.0, if active { accent } else { theme::DIM }), label].spacing(theme::S3).align_y(Alignment::Center);
    if let Some(s) = status {
        line = line.push(text(s).size(theme::T_CAPTION).font(SEMIBOLD).color(accent));
    }
    button(line).width(Length::Fill).padding([theme::S2, theme::S2]).style(theme::bare).on_press_maybe(on_press).into()
}

fn sleep_card(app: &App) -> Element<'_, Message> {
    let chosen = app.ctl.sleep.choice();
    let mut col = column![container(heading("Sleep timer")).padding(Padding { top: theme::S1, right: theme::S2, bottom: 0.0, left: theme::S2 })].spacing(2);
    if let Some(s) = stops(app) {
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
        button(line).width(Length::Fill).padding([7.0, theme::S2]).style(theme::bare).on_press_maybe(enabled.then_some(Message::Ctl(Ctl::Sleep(choice)))).into()
    };
    let mut rows = column![option("Off".to_string(), SleepChoice::Off, true)].spacing(2);
    for m in SLEEP_MINUTES {
        rows = rows.push(option(format!("{m} minutes"), SleepChoice::Minutes(m), true));
    }
    // The end of a song is only seen here, on the built-in player.
    let here = app.player.item.is_some() && app.ctl.devices.elsewhere().is_none();
    rows = rows.push(option("End of song".to_string(), SleepChoice::EndOfSong, here));
    col.push(trail(rows, app.motion_on())).into()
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
