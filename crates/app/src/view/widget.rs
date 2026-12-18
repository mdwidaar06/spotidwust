//! The pop-out player's window: a glass card with the song, the controls and
//! the waveform, and a drawer with the queue or the lyrics that slides out
//! from under it. The logic and the sizes are in app/widget.rs.
//!
//! The window itself is transparent: only the card and the drawer are drawn,
//! as floating glass (flat panels in the Clean look), with a little room
//! around them for their shadows.
use super::{bead, icon, icon_filled, key_of, time, tip_for, SCENE, SEMIBOLD};
use crate::app::panel::{self as p, Surface};
use crate::app::saving::Save;
use crate::app::widget::{self as w, Phase};
use crate::app::{App, Message, Wgt};
use crate::gfx::glass::{self, Mode, Scene};
use crate::prefs::DrawerTab;
use crate::ui::icons::Icon;
use crate::ui::pull::pull;
use crate::ui::slide::slide;
use crate::ui::slider::slider;
use crate::ui::theme;
use iced::widget::{button, column, container, image, mouse_area, row, text, tooltip, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Shadow, Vector};
use spotidwid_core::queue::Repeat;
use spotidwid_core::Transport;

fn m(message: Wgt) -> Message {
    Message::Widget(message)
}

/// The cover on the card.
const COVER: f32 = 72.0;
const CARD_RADIUS: f32 = theme::RADIUS + 2.0;
const PLAY: f32 = 34.0;

pub fn view(app: &App) -> Element<'_, Message> {
    // This window's glass reads the album gradient laid out for the window
    // at its tallest, so its colours stay put while the drawer opens, and
    // without the liquid visualiser (that one lives behind the main window's bar).
    let scene = Scene { viz: 0.0, canvas: Some([w::WIDTH, w::EXPANDED]), ..app.scene };
    SCENE.with(|s| s.set(scene));
    theme::set_look(app.prefs.look);
    theme::set_accent((app.prefs.album_colors && app.player.item.is_some()).then_some(app.scene.album));

    let card = container(card(app, scene))
        .padding(Padding { top: w::MARGIN, right: w::MARGIN, bottom: 0.0, left: w::MARGIN })
        .height(w::MARGIN + w::CARD);
    let mut layout = column![card];
    let d = &app.widget.drawer;
    if d.phase != Phase::Closed {
        // The drawer comes out from under the card's bottom edge.
        let sheet = column![Space::new().height(w::GAP), container(drawer(app, scene)).padding([0.0, w::MARGIN])];
        layout = layout.push(slide(sheet, d.hidden()));
    }
    let mut layers = iced::widget::stack![layout].width(Length::Fill).height(Length::Fill);
    if app.widget.dragging {
        if let Some(ghost) = super::library::ghost_in(app, iced::Size::new(w::WIDTH, w::EXPANDED)) {
            layers = layers.push(ghost);
        }
    }
    layers.into()
}

// --- The card ------------------------------------------------------------------------

fn card(app: &App, scene: Scene) -> Element<'_, Message> {
    let album = theme::rgb(app.scene.album);
    let item = app.player.item.as_ref();

    // The bigger cover once it has loaded, the bar's small one until then.
    let handle = item
        .and_then(|i| i.image.as_deref())
        .and_then(|u| app.covers.get(&spotidwid_core::web::thumb(u, 300)).or_else(|| app.covers.get(&spotidwid_core::web::thumb(u, 64))))
        .cloned();
    let cover: Element<'_, Message> = match handle {
        Some(h) => image(h).width(COVER).height(COVER).border_radius(10).into(),
        None => container(icon(Icon::Music, 24.0, theme::FAINT)).center(COVER).style(theme::rounded(10.0, theme::well())).into(),
    };

    let title = item.map(|i| i.name.as_str()).unwrap_or("Nothing playing");
    let subtitle = item
        .map(|i| match &i.show {
            Some(show) => show.name.clone(),
            None => i.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", "),
        })
        .unwrap_or_else(|| if app.auth.engine_ready || app.demo { "Pick something to play".into() } else { "Playback isn't set up yet".into() });
    let names = column![
        text(title).size(theme::T_LABEL).font(SEMIBOLD).wrapping(text::Wrapping::None),
        text(subtitle).size(theme::T_SMALL).color(theme::DIM).wrapping(text::Wrapping::None),
    ]
    .spacing(2)
    .width(Length::Fill)
    .clip(true);

    let pinned = app.prefs.widget.pinned;
    let chrome = row![
        chrome_button(Icon::AppWindow, "Open Spotidwid", m(Wgt::ShowMain), false),
        chrome_button(if pinned { Icon::Pin } else { Icon::PinOff }, if pinned { "Stop keeping on top" } else { "Keep on top of other windows" }, m(Wgt::Pin), pinned),
        chrome_button(Icon::X, "Close (Ctrl Shift P)", m(Wgt::Close), false),
    ]
    .spacing(2);
    let top = row![names, chrome].spacing(theme::S2).align_y(Alignment::Start);

    // --- Transport, the add button and the volume ---------------------------------
    let next_repeat = match app.player.repeat {
        Repeat::Off => Repeat::Context,
        Repeat::Context => Repeat::Track,
        Repeat::Track => Repeat::Off,
    };
    let shuffle = toggle_button(Icon::Shuffle, "Shuffle (Ctrl S)", Message::Transport(Transport::Shuffle(!app.player.shuffle)), app.player.shuffle);
    let repeat = toggle_button(
        if app.player.repeat == Repeat::Track { Icon::Repeat1 } else { Icon::Repeat },
        "Repeat (Ctrl R)",
        Message::Transport(Transport::Repeat(next_repeat)),
        app.player.repeat != Repeat::Off,
    );
    let prev = transport_button(Icon::SkipBack, "Previous (Ctrl ←)", Message::Transport(Transport::Previous));
    let next = transport_button(Icon::SkipForward, "Next (Ctrl →)", Message::Transport(Transport::Next));
    // The same add button as the player bar. A saved song's tick opens Save
    // in, which lives in the main window: the pop-out player brings it up there.
    let save = super::player::save_button(app).map(|message| match message {
        Message::Save(Save::Current(_)) => m(Wgt::Save),
        other => other,
    });
    let controls = row![shuffle, prev, play_button(app, album), next, repeat, Space::new().width(Length::Fill), save, volume(app)]
        .spacing(2)
        .align_y(Alignment::Center);

    let head = row![cover, column![top, controls].spacing(theme::S1).width(Length::Fill)].spacing(theme::S3).align_y(Alignment::Center);

    // --- The waveform, as in the player bar ------------------------------------------
    let duration = item.map(|i| i.duration_ms).unwrap_or(0);
    let pos = app.seeking.map(|v| (v * duration as f32) as u32).unwrap_or_else(|| app.position_ms());
    let fraction = if duration > 0 { pos as f32 / duration as f32 } else { 0.0 };
    let step = if duration > 0 { 5000.0 / duration as f32 } else { 0.0 };
    let seek = slider(fraction, Message::SeekPreview)
        .on_release(Message::SeekCommit)
        .step(step)
        .height(if app.waveform.is_empty() || app.prefs.seek_style == crate::prefs::SeekStyle::Line { 12.0 } else { 18.0 })
        .color(album)
        .wave(&app.waveform)
        .wave_style(app.prefs.seek_style);
    // Right-click it to change its look, as in the bar.
    let seek = mouse_area(seek).on_right_press(Message::SetSeekStyle(app.prefs.seek_style.next()));
    let remaining = if duration > 0 { format!("-{}", time(duration.saturating_sub(pos))) } else { time(0) };
    let seek_row = row![
        text(time(pos)).size(theme::T_CAPTION).color(theme::DIM).width(36).align_x(iced::alignment::Horizontal::Right),
        seek,
        text(remaining).size(theme::T_CAPTION).color(theme::DIM).width(36),
    ]
    .spacing(theme::S2)
    .align_y(Alignment::Center);

    let content = column![head, seek_row, strip(app)].spacing(theme::S1).padding(Padding { top: theme::S3, right: theme::S3, bottom: 2.0, left: theme::S3 });
    // Pressed anywhere else on the card, the window moves.
    let body = mouse_area(container(content).width(Length::Fill).height(Length::Fill)).on_press(m(Wgt::Drag));

    let tint = [app.scene.album[0] * 0.5 + 0.5, app.scene.album[1] * 0.5 + 0.5, app.scene.album[2] * 0.5 + 0.5];
    let mode = Mode::Glass { radius: CARD_RADIUS, tint, tint_amount: 0.09, refraction: 22.0, blur: 16.0 };
    glass::glass(key_of("widget-card"), mode, scene, body).shadow(w::MARGIN).into()
}

/// The plain play button: it squashes when pressed and doesn't lean toward the pointer.
fn play_button(app: &App, album: Color) -> Element<'_, Message> {
    let scale = app.widget.press.value.clamp(0.7, 1.3);
    let d = (PLAY * scale).round();
    let glyph_size = theme::ICON_PLAYER * scale;
    let glyph = if app.player.playing { icon_filled(Icon::Pause, glyph_size, theme::on(album)) } else { icon_filled(Icon::Play, glyph_size, theme::on(album)) };
    let clean = theme::clean();
    let ball = container(glyph).center(d).style(move |_| container::Style {
        background: Some(Background::Color(album)),
        border: Border { radius: (d / 2.0).into(), ..Border::default() },
        shadow: if clean { Shadow::default() } else { Shadow { color: theme::with_alpha(album, 0.4), offset: Vector::new(0.0, 3.0), blur_radius: 10.0 } },
        ..container::Style::default()
    });
    // A fixed slot, so the squash doesn't move its neighbours.
    let slot = container(ball).center(PLAY + 6.0);
    tip_for(
        mouse_area(slot).on_press(m(Wgt::Play)).interaction(iced::mouse::Interaction::Pointer),
        if app.player.playing { "Pause (Space)" } else { "Play (Space)" },
    )
}

fn transport_button<'a>(i: Icon, tip: &'a str, message: Message) -> Element<'a, Message> {
    let b = button(container(icon_filled(i, theme::ICON_PLAYER, theme::TEXT)).center(Length::Fill)).width(32).height(32).padding(0).style(|_, _| button::Style::default()).on_press(message);
    tip_for(bead(tip, 16.0, false, b), tip)
}

/// Shuffle and repeat: a little smaller than in the bar, lit while on.
fn toggle_button<'a>(i: Icon, tip: &'a str, message: Message, on: bool) -> Element<'a, Message> {
    let color = if on { theme::TEXT } else { theme::DIM };
    let b = button(container(icon(i, 16.0, color)).center(Length::Fill)).width(30).height(30).padding(0).style(|_, _| button::Style::default()).on_press(message);
    tip_for(bead(tip, 15.0, on, b), tip)
}

/// Open the main window, keep on top, close: small, at the top right.
fn chrome_button<'a>(i: Icon, tip: &'a str, message: Message, on: bool) -> Element<'a, Message> {
    let color = if on { theme::TEXT } else { theme::DIM };
    let b = button(container(icon(i, 14.0, color)).center(Length::Fill)).width(24).height(24).padding(0).style(|_, _| button::Style::default()).on_press(message);
    // Below: above the top of the window there is no room.
    tooltip(bead(tip, 12.0, on, b), container(text(tip).size(theme::T_SMALL)).padding([4, 8]).style(theme::tooltip), tooltip::Position::Bottom)
        .gap(6)
        .delay(std::time::Duration::from_millis(450))
        .into()
}

/// The volume: its icon and a short level line. The wheel changes it, a
/// click or a middle-click mutes.
fn volume(app: &App) -> Element<'_, Message> {
    let v = app.volume().clamp(0.0, 1.0);
    let i = if v < 0.001 { Icon::VolumeX } else if v < 0.5 { Icon::Volume1 } else { Icon::Volume2 };
    const LINE: f32 = 16.0;
    let fill = container(Space::new().width(LINE * v).height(2)).style(theme::rounded(1.0, theme::DIM));
    let line = container(fill).width(LINE).height(2).style(theme::rounded(1.0, theme::with_alpha(theme::FAINT, 0.25)));
    let glyph = column![icon(i, 16.0, theme::DIM), line].spacing(3).align_x(Alignment::Center);
    let b = button(container(glyph).center(Length::Fill)).width(32).height(32).padding(0).style(|_, _| button::Style::default()).on_press(Message::ToggleMute);
    let area = mouse_area(bead("widget-volume", 16.0, false, b)).on_middle_press(Message::ToggleMute).on_scroll(|delta| m(Wgt::Volume(delta)));
    let label = if v < 0.001 { "Muted · scroll to turn it up".to_string() } else { format!("Volume {}% · scroll to change, click to mute", (v * 100.0).round()) };
    tooltip(area, container(text(label).size(theme::T_SMALL)).padding([4, 8]).style(theme::tooltip), tooltip::Position::Top)
        .gap(6)
        .delay(std::time::Duration::from_millis(450))
        .into()
}

/// Under the card: the drawer's two tabs and the handle between them.
fn strip(app: &App) -> Element<'_, Message> {
    let open = app.widget.drawer.is_open();
    let grip = container(Space::new().width(32).height(4)).style(theme::rounded(2.0, if open { theme::DIM } else { theme::FAINT }));
    let handle = pull(container(grip).center_x(64).center_y(20)).on_click(m(Wgt::Handle)).on_pull(|down| m(Wgt::Pull(down)));
    let handle = tip_for(handle, if open { "Pull up or click to close" } else { "Pull down for the queue and lyrics" });
    row![tab(app, DrawerTab::Queue), Space::new().width(Length::Fill), handle, Space::new().width(Length::Fill), tab(app, DrawerTab::Lyrics)]
        .align_y(Alignment::Center)
        .height(24)
        .into()
}

fn tab(app: &App, tab: DrawerTab) -> Element<'_, Message> {
    let d = &app.widget.drawer;
    let on = d.is_open() && d.tab == tab;
    let (i, label, tip) = match tab {
        DrawerTab::Queue => (Icon::ListMusic, "Queue", "Queue (Ctrl Shift Q)"),
        DrawerTab::Lyrics => (Icon::MicVocal, "Lyrics", "Lyrics (Ctrl Shift L)"),
    };
    let color = if on { theme::TEXT } else { theme::DIM };
    let b = button(row![icon(i, 13.0, color), text(label).size(theme::T_SMALL).color(color)].spacing(5).align_y(Alignment::Center))
        .padding([3.0, theme::S2])
        .style(move |_, status| button::Style {
            background: match status {
                button::Status::Hovered | button::Status::Pressed => Some(Background::Color(theme::active())),
                _ if on => Some(Background::Color(theme::hover())),
                _ => None,
            },
            text_color: color,
            border: Border { radius: 999.0.into(), ..Border::default() },
            ..button::Style::default()
        })
        .on_press(m(Wgt::Tab(tab)));
    tip_for(b, tip)
}

// --- The drawer --------------------------------------------------------------------

fn drawer(app: &App, scene: Scene) -> Element<'_, Message> {
    let body: Element<'_, Message> = match app.widget.drawer.tab {
        DrawerTab::Queue => super::panel::queue_body(app, Surface::Drawer),
        DrawerTab::Lyrics => {
            let source = &app.panel.lyrics.lyrics.source;
            let foot: Element<'_, Message> = if source.is_empty() || app.panel.lyrics.uri.is_empty() {
                Space::new().height(w::DRAWER_FOOT).into()
            } else {
                container(text(format!("Lyrics from {source}")).size(theme::T_CAPTION).color(theme::FAINT))
                    .padding(Padding { left: p::LINE_PAD_X, ..Padding::ZERO })
                    .height(w::DRAWER_FOOT)
                    .center_y(w::DRAWER_FOOT)
                    .into()
            };
            column![container(super::panel::lyrics_body(app, w::lyrics_geom(), Surface::Drawer)).height(Length::Fill), foot].into()
        }
    };
    let content = container(body).padding(w::DRAWER_PAD).width(Length::Fill).height(w::DRAWER);
    // Darker than the card, so many lines of text read easily over the gradient.
    let mode = Mode::Glass { radius: theme::RADIUS, tint: [0.06, 0.06, 0.075], tint_amount: 0.45, refraction: 14.0, blur: 18.0 };
    glass::glass(key_of("widget-drawer"), mode, scene, content).shadow(w::MARGIN).into()
}
