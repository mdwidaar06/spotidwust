//! The sleep timer and devices buttons of the player bar, the popovers they
//! open, and the "Playing on" line under the song's title.
use super::anchor::anchor;
use super::settings::setting;
use super::{icon, BAR_ROOM, GAP, SEMIBOLD};
use crate::app::controls::{Ctl, Device, Output, Popover, PopoverKind, Sleep, SleepChoice, SLEEP_MINUTES};
use crate::app::engine::Engine;
use crate::app::{App, Message};
use crate::ui::bounce::bounce;
use crate::ui::icons::Icon;
use crate::ui::line::one_line;
use crate::ui::theme;
use crate::ui::trail::trail;
use iced::mouse;
use iced::widget::{button, column, container, mouse_area, opaque, pick_list, row, scrollable, space, stack, text, tooltip, Space};
use iced::{Alignment, Element, Font, Length, Padding};
use spotidwid_core::soloist;
use spotidwid_core::speakers::Speakers;
use std::time::Instant;

const DEVICES_WIDTH: f32 = 360.0;
const SLEEP_WIDTH: f32 = 220.0;
const PRESETS_WIDTH: f32 = 520.0;

// The devices card: its heading, a device, the tile its icon stands on, and
// one of this computer's speakers.
const HEAD: f32 = 36.0;
const TILE: f32 = 36.0;
const ROW_PAD: f32 = 6.0;
const DEVICE_ROW: f32 = TILE + ROW_PAD * 2.0;
const SPEAKER_ROW: f32 = 34.0;
const NOTE: f32 = 18.0;
const LISTENING: &str = "Listening on this device";
const SYSTEM_DEFAULT: &str = "System default";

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
    let color = if lit { theme::accent() } else if open { theme::text() } else { theme::dim() };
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
        .padding(Padding { top: 0.0, right: (p.right - width / 2.0).max(GAP), bottom: space_below(&p), left: 0.0 });
    let close = Message::Ctl(Ctl::Close);
    let scrim = mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(close.clone()).on_right_press(close).interaction(mouse::Interaction::Idle);
    Some(stack![scrim, placed].into())
}

/// The room under a popover: it stands above its button and clear of the player bar.
fn space_below(p: &Popover) -> f32 {
    (p.bottom + theme::S2).max(BAR_ROOM)
}

fn heading<'a>(title: &'a str) -> Element<'a, Message> {
    text(title).size(theme::T_LABEL).font(SEMIBOLD).into()
}

pub(super) fn divider<'a>() -> Element<'a, Message> {
    // A wash of light: a panel's hairline is lost on Clean's lighter cards.
    let line = container(Space::new().height(1)).width(Length::Fill).style(theme::rounded(0.0, theme::active()));
    container(line).padding([0.0, theme::S2]).into()
}

/// How tall the devices and the speakers may get in the devices card: the
/// whole card stays inside the window. What doesn't fit scrolls. `bottom` is
/// the room kept free under the card, `speakers` how many are listed (0: closed).
fn list_heights(window: f32, bottom: f32, devices: usize, speakers: usize) -> (f32, f32) {
    // The heading, the divider, the "Audio output" row and the spaces around them.
    const REST: f32 = theme::S2 * 2.0 + HEAD + DEVICE_ROW + theme::S1 * 2.0 + 1.0;
    let room = (window - bottom - super::TITLE_BAR - REST).max(0.0);
    // Half a row at the end shows that there's more.
    let few = |rows: usize| (rows as f32).min(2.5) * (DEVICE_ROW + 2.0);
    let most = if speakers > 6 { 6.5 } else { speakers as f32 } * (SPEAKER_ROW + 2.0);
    let speakers = most.min((room - few(devices)).max(0.0));
    (room - speakers, speakers)
}

/// Rows that scroll once they're taller than `height`.
fn rows_in<'a>(content: impl Into<Element<'a, Message>>, height: f32, motion: bool) -> Element<'a, Message> {
    // Thin enough to run beside the dots and check marks at the end of the rows.
    let bar = scrollable::Scrollbar::new().width(4).scroller_width(4);
    let list = scrollable(content).direction(scrollable::Direction::Vertical(bar)).width(Length::Fill).style(theme::scroll).auto_scroll(true);
    container(bounce(list, motion)).max_height(height).into()
}

fn devices_card(app: &App) -> Element<'_, Message> {
    let d = &app.ctl.devices;
    let remote = d.elsewhere();
    let pick = |to: Output| d.switching.is_none().then_some(Message::Ctl(Ctl::UseDevice(to)));
    let refresh = tip_owned(
        button(container(icon(Icon::RefreshCw, 14.0, if d.loading { theme::faint() } else { theme::dim() })).center(Length::Fill))
            .width(28)
            .height(28)
            .padding(0)
            .style(theme::row_button(false))
            .on_press_maybe((!d.loading).then_some(Message::Ctl(Ctl::RefreshDevices))),
        "Refresh".to_string(),
    );
    // Its icon stands right over the marks at the end of the rows.
    let head = row![heading("Connect to a device"), space::horizontal(), refresh].height(HEAD).align_y(Alignment::Center).padding(Padding { top: 0.0, right: 2.0, bottom: 0.0, left: theme::S2 });

    let this = |name: &str| format!("{name} (this computer)");
    let here_sub = |to: &Output, active: bool| {
        if d.switching.as_ref() == Some(to) {
            "Connecting…"
        } else if active {
            LISTENING
        } else {
            "Play here"
        }
    };
    // With Soloist, that's this computer.
    let soloist = (app.engine.engine == Engine::Soloist).then_some(app.engine.bound.as_ref());
    let here = match soloist {
        None => {
            let active = remote.is_none();
            device_row(Icon::Laptop, this("Spotidwid"), here_sub(&Output::Here, active).to_string(), active, pick(Output::Here))
        }
        Some(None) => device_row(Icon::Laptop, this("Spotidwid"), app.engine.line(), false, None),
        Some(Some(bound)) => {
            let to = Output::Device(bound.id.clone());
            let active = app.on_soloist();
            // The name Spotidwid gives it ends in a code that only gets in the way here.
            let name = if app.engine.device_saved.is_empty() { "Spotidwid" } else { &bound.name };
            device_row(Icon::Laptop, this(name), here_sub(&to, active).to_string(), active, pick(to))
        }
    };
    let mut rows = column![here].spacing(2);
    let others = || d.list.iter().filter(|x| soloist.flatten().is_none_or(|bound| bound.id != x.id));
    let mut note: Option<Element<'_, Message>> = None;
    if let Some(e) = &d.error {
        note = Some(
            column![
                row![icon(Icon::CircleAlert, theme::ICON_ROW, theme::accent()), text("Couldn't load your devices").size(theme::T_BODY)].spacing(theme::S2).align_y(Alignment::Center),
                text(e.as_str()).size(theme::T_SMALL).color(theme::dim()),
                button(text("Try again").size(theme::T_BODY)).padding([5.0, theme::S3]).style(theme::ghost).on_press(Message::Ctl(Ctl::RefreshDevices)),
            ]
            .spacing(theme::S2)
            .padding([theme::S2, theme::S2])
            .into(),
        );
    } else if others().next().is_none() {
        let line = if d.loading { "Looking for devices…" } else { "Open Spotify on another device to see it here" };
        note = Some(container(text(line).size(theme::T_SMALL).color(theme::dim())).padding([theme::S2, theme::S2]).into());
    } else {
        for dev in others() {
            let active = remote.is_some_and(|r| r.id == dev.id);
            let target = Output::Device(dev.id.clone());
            let sub = if d.switching.as_ref() == Some(&target) {
                "Connecting…".to_string()
            } else if active {
                LISTENING.to_string()
            } else {
                device_sub(dev)
            };
            rows = rows.push(device_row(device_icon(&dev.kind), dev.name.clone(), sub, active, pick(target)));
        }
    }

    let open = d.show_speakers && speakers_can_be_chosen(app);
    // A second line under the name of speakers that aren't connected.
    let more = if speakers_can_be_chosen(app) && output_line(app.core.settings().speakers, &d.speakers).1 { NOTE } else { 0.0 };
    let bottom = app.ctl.popover.map_or(BAR_ROOM, |p| space_below(&p)) + more;
    let listed = if open { d.speakers.len() + 1 } else { 0 };
    let (devices_height, speakers_height) = list_heights(app.window_size.height, bottom, 1 + others().count(), listed);
    let motion = app.motion_on();
    column![
        head,
        rows_in(column![trail(rows, motion)].push(note).spacing(2), devices_height, motion),
        container(divider()).padding([theme::S1, 0.0]),
        trail(column![audio_output(app, open)], motion),
    ]
    .push(open.then(|| rows_in(trail(speakers_list(app), motion), speakers_height, motion)))
    .into()
}

/// Soloist takes the speakers to play on only on Windows.
fn speakers_can_be_chosen(app: &App) -> bool {
    app.engine.engine == Engine::BuiltIn || soloist::chooses_speakers()
}

/// The row that says which speakers or headphones this computer plays on, and
/// opens the list of them under it.
fn audio_output(app: &App, open: bool) -> Element<'_, Message> {
    let mut label = column![text("Audio output").size(theme::T_BODY)].spacing(1).width(Length::Fill).clip(true);
    let can = speakers_can_be_chosen(app);
    let (name, missing) = if can { output_line(app.core.settings().speakers, &app.ctl.devices.speakers) } else { ("Soloist uses the system default".to_string(), false) };
    label = label.push(one_line(name).size(theme::T_SMALL).color(theme::dim()));
    if missing {
        label = label.push(one_line("Not connected: using the system default").size(theme::T_SMALL).color(theme::dim()));
    }
    let chevron = icon(if open { Icon::ChevronDown } else { Icon::ChevronRight }, theme::ICON_ROW, theme::dim());
    let line = row![tile(Icon::Speaker, false), label].push(can.then(|| at_end(chevron))).spacing(theme::S3).align_y(Alignment::Center);
    let row = button(line).width(Length::Fill).padding([ROW_PAD, theme::S2]).style(theme::bare);
    row.on_press_maybe(can.then_some(Message::Ctl(Ctl::ShowSpeakers))).into()
}

/// The name of what this computer plays on, and whether that isn't connected.
/// An empty list only says that it hasn't been read yet.
fn output_line(chosen: Option<Speakers>, list: &[Speakers]) -> (String, bool) {
    match chosen {
        None => (SYSTEM_DEFAULT.to_string(), false),
        Some(chosen) => {
            let missing = !list.is_empty() && list.iter().all(|s| s.id != chosen.id);
            (chosen.name, missing)
        }
    }
}

/// The row in Settings that says what this computer plays on, and changes it.
pub(super) fn output_row(app: &App) -> Element<'_, Message> {
    const LABEL: &str = "Play on";
    if !speakers_can_be_chosen(app) {
        return setting(LABEL, "Soloist plays on what your computer uses.", text(SYSTEM_DEFAULT).size(theme::T_BODY).color(theme::faint()).into());
    }
    let (chosen, list) = (app.core.settings().speakers, &app.ctl.devices.speakers);
    let missing = output_line(chosen.clone(), list).1;
    let note = if missing { "Not connected now: it plays on what your computer uses until they're back." } else { "The headphones or speakers for your music. Other apps stay where they are." };
    // Ones that aren't connected are listed too, as they are in use.
    let gone = chosen.iter().filter(|c| list.iter().all(|s| s.id != c.id));
    let options: Vec<Speaker> = std::iter::once(Speaker(None)).chain(gone.chain(list).cloned().map(|s| Speaker(Some(s)))).collect();
    let on = options.iter().find(|o| o.0.as_ref().map(|s| &s.id) == chosen.as_ref().map(|s| &s.id)).cloned();
    // As high as it needs to be; a long list scrolls.
    let menu = if options.len() > 9 { Length::Fixed(280.0) } else { Length::Shrink };
    let pick = pick_list(options, on, |o: Speaker| Message::Ctl(Ctl::UseSpeakers(o.0)))
        .on_open(Message::Ctl(Ctl::FindSpeakers))
        .text_size(theme::T_BODY)
        .padding([6.0, theme::S3])
        .width(280)
        .menu_height(menu)
        .style(theme::pick)
        .menu_style(theme::pick_menu);
    setting(LABEL, note, pick.into())
}

/// Speakers to choose, or the computer's default ones.
#[derive(Debug, Clone, PartialEq)]
struct Speaker(Option<Speakers>);

impl std::fmt::Display for Speaker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        /// The longest name that fits on the line, in letters.
        const FITS: usize = 30;
        let name = self.0.as_ref().map_or(SYSTEM_DEFAULT, |s| &s.name);
        match name.char_indices().nth(FITS) {
            Some((end, _)) => write!(f, "{}…", name[..end].trim_end()),
            None => f.write_str(name),
        }
    }
}

fn speakers_list(app: &App) -> iced::widget::Column<'_, Message> {
    let chosen = app.core.settings().speakers.map(|s| s.id);
    let option = |name: String, to: Option<Speakers>| -> Element<'_, Message> {
        let on = chosen == to.as_ref().map(|s| s.id.clone());
        let color = if on { theme::accent() } else { theme::text() };
        let name = one_line(name).size(theme::T_BODY).color(color).font(if on { SEMIBOLD } else { Font::DEFAULT });
        let line = row![container(name).width(Length::Fill).clip(true)].push(on.then(|| at_end(icon(Icon::Check, 14.0, color)))).spacing(theme::S2).height(Length::Fill).align_y(Alignment::Center);
        // The names line up with the ones above.
        let padding = Padding { top: 0.0, right: theme::S2, bottom: 0.0, left: theme::S2 + TILE + theme::S3 };
        button(line).width(Length::Fill).height(SPEAKER_ROW).padding(padding).style(theme::bare).on_press(Message::Ctl(Ctl::UseSpeakers(to))).into()
    };
    let first = option(SYSTEM_DEFAULT.to_string(), None);
    column(std::iter::once(first).chain(app.ctl.devices.speakers.iter().map(|s| option(s.name.clone(), Some(s.clone()))))).spacing(2)
}

/// "Speaker · 35%", or just the type when Spotify doesn't know the volume.
fn device_sub(d: &Device) -> String {
    match d.volume {
        Some(v) => format!("{} · {v}%", device_label(&d.kind)),
        None => device_label(&d.kind).to_string(),
    }
}

/// An icon on a soft rounded tile, tinted for the one in use.
fn tile<'a>(i: Icon, active: bool) -> Element<'a, Message> {
    let (color, ground) = if active { (theme::accent(), theme::with_alpha(theme::accent(), 0.16)) } else { (theme::dim(), theme::hover()) };
    container(icon(i, theme::ICON_PLAYER, color)).center(TILE).style(theme::rounded(theme::radius_row(), ground)).into()
}

/// What stands at the end of a row, all of them on one line.
fn at_end<'a>(mark: Element<'a, Message>) -> Element<'a, Message> {
    container(mark).center_x(16).into()
}

fn device_row<'a>(i: Icon, name: String, sub: String, active: bool, on_press: Option<Message>) -> Element<'a, Message> {
    let accent = theme::accent();
    let label = column![
        one_line(name).size(theme::T_BODY).font(if active { SEMIBOLD } else { Font::DEFAULT }).color(if active { accent } else { theme::text() }),
        one_line(sub).size(theme::T_SMALL).color(if active { accent } else { theme::dim() }),
    ]
    .spacing(1)
    .width(Length::Fill)
    .clip(true);
    let dot = active.then(|| at_end(container(Space::new().width(8).height(8)).style(theme::rounded(4.0, accent)).into()));
    let line = row![tile(i, active), label].push(dot).spacing(theme::S3).align_y(Alignment::Center);
    button(line).width(Length::Fill).height(DEVICE_ROW).padding([ROW_PAD, theme::S2]).style(theme::bare).on_press_maybe(on_press).into()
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
        let color = if on { theme::accent() } else if enabled { theme::text() } else { theme::faint() };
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
    // The end of a song is only heard of in time from this computer's own
    // players. Soloist counts as a device in use, though it's here.
    let here = app.player.item.is_some() && (app.ctl.devices.elsewhere().is_none() || app.on_soloist());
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

    #[test]
    fn a_long_name_stays_on_its_line() {
        let named = |name: &str| Speaker(Some(Speakers { id: "1".into(), name: name.into() })).to_string();
        assert_eq!(Speaker(None).to_string(), "System default");
        assert_eq!(named("Kopfhörer"), "Kopfhörer");
        assert_eq!(named("Kopfhörer (Momentum 4 Wireless Stereo)"), "Kopfhörer (Momentum 4 Wireless…");
    }

    #[test]
    fn the_speakers_in_use_are_named_even_when_unplugged() {
        let speakers = |name: &str| Speakers { id: name.into(), name: name.into() };
        let list = [speakers("Desk"), speakers("TV")];
        assert_eq!(output_line(None, &list), ("System default".into(), false));
        assert_eq!(output_line(Some(speakers("TV")), &list), ("TV".into(), false));
        assert_eq!(output_line(Some(speakers("Headphones")), &list), ("Headphones".into(), true));
        assert_eq!(output_line(Some(speakers("Headphones")), &[]), ("Headphones".into(), false), "not listed yet");
    }

    #[test]
    fn the_devices_card_stays_inside_the_window() {
        let rest = theme::S2 * 2.0 + HEAD + DEVICE_ROW + theme::S1 * 2.0 + 1.0;
        for window in [crate::app::MIN_SIZE.height, 800.0, 1400.0] {
            for devices in [1, 5, 30] {
                for speakers in [0, 1, 4, 30] {
                    let (d, s) = list_heights(window, BAR_ROOM, devices, speakers);
                    assert!(d + s + rest + BAR_ROOM + super::super::TITLE_BAR <= window + 0.01);
                    assert!(d >= (DEVICE_ROW + 2.0) * (devices as f32).min(2.5) - 0.01, "devices stay in sight");
                    assert!(s <= 6.5 * (SPEAKER_ROW + 2.0));
                    assert!(speakers == 0 || s >= SPEAKER_ROW + 2.0, "and so do the speakers");
                }
            }
        }
        assert_eq!(list_heights(800.0, BAR_ROOM, 5, 4).1, 4.0 * (SPEAKER_ROW + 2.0), "all of a few");
    }
}
