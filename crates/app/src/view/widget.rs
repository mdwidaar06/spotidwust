//! The pop-out player's window: a glass card with the song, the controls and
//! the waveform, and a drawer with the queue or the lyrics that slides out
//! from under it. The logic and the sizes are in app/widget.rs.
//!
//! The window itself is transparent: only the card and the drawer are drawn,
//! as floating glass (flat panels in the Clean look), with a little room
//! around them for their shadows.
use super::{bead, icon, icon_filled, key_of, time, time_left, tip_for, SCENE, SEMIBOLD};
use crate::app::panel::{self as p, Surface};
use crate::app::saving::Save;
use crate::app::widget::{self as w, Phase};
use crate::app::{App, Message, Set, Wgt};
use crate::gfx::glass::{self, Mode, Scene};
use crate::prefs::DrawerTab;
use crate::ui::icons::Icon;
use crate::ui::pull::pull;
use crate::ui::slide::slide;
use crate::ui::slider::slider;
use crate::ui::line::one_line;
use crate::ui::theme;
use crate::ui::touch::{zone, Zone};
use iced::widget::{button, column, container, image, mouse_area, row, text, tooltip, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding};
use spotidwid_core::queue::Repeat;
use spotidwid_core::Transport;

fn m(message: Wgt) -> Message {
    Message::Widget(message)
}

/// The cover on the card.
const COVER: f32 = 72.0;
const PLAY: f32 = 34.0;

pub fn view(app: &App) -> Element<'_, Message> {
    // This window's glass reads the album gradient laid out for the window
    // at its tallest, so its colours stay put while the drawer opens, and
    // without the liquid visualiser (that one lives behind the main window's bar).
    let scene = Scene { viz: 0.0, canvas: Some([w::WIDTH, w::EXPANDED]), ..app.scene };
    SCENE.with(|s| s.set(scene));
    theme::set_look(app.prefs.look);
    theme::set_accent(app.accent_source());

    if app.widget.drawer.bar {
        return with_ghost(app, container(bar(app, scene)).padding(w::MARGIN).into());
    }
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
    with_ghost(app, layout.into())
}

fn with_ghost<'a>(app: &'a App, layout: Element<'a, Message>) -> Element<'a, Message> {
    let mut layers = iced::widget::stack![layout].width(Length::Fill).height(Length::Fill);
    // A drag from this window, or one from the main window over it.
    if let Some(ghost) = super::library::widget_ghost(app) {
        layers = layers.push(ghost);
    }
    layers.into()
}

// --- Under the menu bar's icon ---------------------------------------------------------

/// The big cover, or the queue or the lyrics over it, then the song and everything that drives it.
fn bar(app: &App, scene: Scene) -> Element<'_, Message> {
    let album = theme::key(app.scene.album);
    let item = app.player.item.as_ref();
    let d = &app.widget.drawer;

    // Behind the queue or the lyrics nothing of the cover shows, so it isn't drawn.
    let covered = d.phase == Phase::Open && d.hidden() < 0.5;
    // Something stays in its place, or the list over it would forget how far it's scrolled.
    let under: Element<'_, Message> = if covered { Space::new().into() } else { container(super::panel::big_cover(app, w::STAGE, 12.0, w::STAGE)).center_x(Length::Fill).into() };
    let mut stage = iced::widget::stack![under].width(Length::Fill).height(w::STAGE);
    if d.phase != Phase::Closed {
        let sheet = container(sheet(app)).width(Length::Fill).height(w::STAGE).clip(true).style(theme::rounded(12.0, theme::surface_strong()));
        stage = stage.push(slide(sheet, d.hidden()));
    }

    let title = item.map(|i| i.name.as_str()).unwrap_or("Nothing playing");
    let subtitle = item.map(crate::app::mini::artists).unwrap_or_else(|| super::player::idle_line(app));
    let names = column![one_line(title).size(18.0).font(SEMIBOLD), one_line(subtitle).size(theme::T_LABEL).color(theme::dim())].spacing(2).width(Length::Fill).clip(true);
    let head = row![names, save(app)].spacing(theme::S2).align_y(Alignment::Center);

    let buttons = row![shuffle(app), Space::new().width(theme::S2), previous(), play_button(app, album, 46.0), next(), Space::new().width(theme::S2), repeat(app)].spacing(theme::S1).align_y(Alignment::Center);

    let v = app.volume().clamp(0.0, 1.0);
    let sound = if v < 0.001 { Icon::VolumeX } else if v < 0.5 { Icon::Volume1 } else { Icon::Volume2 };
    let mute = super::plain_button(icon(sound, 16.0, theme::dim()), 30).on_press(Message::ToggleMute);
    let mute = super::controls::tip_owned(mute, super::player::volume_tip(v));
    let level = slider(v, Message::VolumePreview).on_release(Message::VolumeCommit).step(0.05).width(84.0).color(theme::text());
    let foot = row![
        tab(app, DrawerTab::Queue),
        tab(app, DrawerTab::Lyrics),
        Space::new().width(Length::Fill),
        mouse_area(row![mute, level].align_y(Alignment::Center)).on_scroll(|delta| m(Wgt::Volume(delta))),
        above_button(Icon::AppWindow, "Open Spotidwid", m(Wgt::ShowMain)),
    ]
    .spacing(2)
    .align_y(Alignment::Center);

    let inset = w::BAR_PAD - w::DRAWER_PAD;
    let below = column![head, seek_row(app, album), container(buttons).center_x(Length::Fill), foot].spacing(6.0).padding([0.0, inset]);
    let content = column![stage, below].spacing(theme::S3).padding(Padding { top: w::BAR_PAD, bottom: theme::S2, ..Padding::from([0.0, w::DRAWER_PAD]) });
    let tint = theme::glass_tint();
    let mode = Mode::Glass { radius: theme::radius(), tint, tint_amount: 0.35, refraction: 0.0, blur: 0.0 };
    glass::glass(key_of("widget-bar"), mode, scene, container(content).width(Length::Fill).height(Length::Fill)).shadow(w::MARGIN).painted().into()
}

// --- The card ------------------------------------------------------------------------

fn card(app: &App, scene: Scene) -> Element<'_, Message> {
    let album = theme::key(app.scene.album);
    let item = app.player.item.as_ref();

    // The bigger cover once it has loaded, the bar's small one until then.
    let handle = item
        .and_then(|i| i.image.as_deref())
        .and_then(|u| app.covers.card(u))
        .cloned();
    let cover: Element<'_, Message> = match handle {
        Some(h) => image(h).width(COVER).height(COVER).border_radius(theme::radius_cover()).into(),
        None => container(icon(Icon::Music, 24.0, theme::faint())).center(COVER).style(theme::rounded(theme::radius_cover(), theme::well())).into(),
    };

    let title = item.map(|i| i.name.as_str()).unwrap_or("Nothing playing");
    let subtitle = item
        .map(crate::app::mini::artists)
        .unwrap_or_else(|| super::player::idle_line(app));
    let names = column![
        one_line(title).size(theme::T_LABEL).font(SEMIBOLD),
        one_line(subtitle).size(theme::T_SMALL).color(theme::dim()),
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
    let controls = row![shuffle(app), previous(), play_button(app, album, PLAY), next(), repeat(app), Space::new().width(Length::Fill), save(app), volume(app)]
        .spacing(2)
        .align_y(Alignment::Center);

    let head = row![cover, column![top, controls].spacing(theme::S1).width(Length::Fill)].spacing(theme::S3).align_y(Alignment::Center);

    let content = column![head, seek_row(app, album), strip(app)].spacing(theme::S1).padding(Padding { top: theme::S3, right: theme::S3, bottom: 2.0, left: theme::S3 });
    // Pressed anywhere else on the card, the window moves.
    let body = mouse_area(container(content).width(Length::Fill).height(Length::Fill)).on_press(m(Wgt::Drag));

    let mode = super::player::bar_mode(app, theme::radius());
    glass::glass(key_of("widget-card"), mode, scene, zone(body, Zone::Handle { menu: false })).shadow(w::MARGIN).painted().into()
}

fn shuffle(app: &App) -> Element<'_, Message> {
    toggle_button(Icon::Shuffle, "Shuffle (Ctrl S)", Message::Transport(Transport::Shuffle(!app.player.shuffle)), app.player.shuffle)
}

fn repeat(app: &App) -> Element<'_, Message> {
    let next_repeat = match app.player.repeat {
        Repeat::Off => Repeat::Context,
        Repeat::Context => Repeat::Track,
        Repeat::Track => Repeat::Off,
    };
    toggle_button(
        if app.player.repeat == Repeat::Track { Icon::Repeat1 } else { Icon::Repeat },
        "Repeat (Ctrl R)",
        Message::Transport(Transport::Repeat(next_repeat)),
        app.player.repeat != Repeat::Off,
    )
}

fn previous<'a>() -> Element<'a, Message> {
    super::player::transport_button(Icon::SkipBack, "Previous (Ctrl ←)", Message::Transport(Transport::Previous))
}

fn next<'a>() -> Element<'a, Message> {
    super::player::transport_button(Icon::SkipForward, "Next (Ctrl →)", Message::Transport(Transport::Next))
}

fn save(app: &App) -> Element<'_, Message> {
    // The same add button as the player bar. A saved song's tick opens Save
    // in, which lives in the main window: the pop-out player brings it up there.
    super::player::save_button(app).map(|message| match message {
        Message::Save(Save::Current(_)) => m(Wgt::Save),
        other => other,
    })
}

/// The waveform, as in the player bar.
fn seek_row(app: &App, album: Color) -> Element<'_, Message> {
    let duration = app.player.item.as_ref().map(|i| i.duration_ms).unwrap_or(0);
    let pos = app.seeking.map(|v| (v * duration as f32) as u32).unwrap_or_else(|| app.position_ms());
    let fraction = if duration > 0 { pos as f32 / duration as f32 } else { 0.0 };
    let step = if duration > 0 { 5000.0 / duration as f32 } else { 0.0 };
    let seek = slider(fraction, Message::SeekPreview)
        .on_release(Message::SeekCommit)
        .playhead(app.seeking.is_none().then(|| app.playhead()))
        .step(step)
        .height(app.prefs.seek_style.height(!app.waveform.is_empty()))
        .color(album)
        .ramp(theme::ramp(album))
        .wave(&app.waveform, duration as usize / 100)
        .wave_style(app.prefs.seek_style, app.player.playing, app.motion_on());
    // Right-click it to change its look, as in the bar.
    let seek = mouse_area(seek).on_right_press(Set::SeekStyle(app.prefs.seek_style.next()).into());
    let remaining = if duration > 0 { time_left(pos, duration) } else { time(0) };
    row![
        text(time(pos)).size(theme::T_CAPTION).color(theme::dim()).width(36).align_x(iced::alignment::Horizontal::Right),
        seek,
        text(remaining).size(theme::T_CAPTION).color(theme::dim()).width(36),
    ]
    .spacing(theme::S2)
    .align_y(Alignment::Center)
    .into()
}

/// The plain play button: it squashes when pressed and doesn't lean toward the pointer.
fn play_button(app: &App, album: Color, size: f32) -> Element<'_, Message> {
    let scale = app.widget.press.value.clamp(0.7, 1.3);
    let d = (size * scale).round();
    let glyph_size = theme::ICON_PLAYER * scale * size / PLAY;
    let color = theme::ball(album);
    let glyph = if app.player.playing { icon_filled(Icon::Pause, glyph_size, theme::on(color)) } else { icon_filled(Icon::Play, glyph_size, theme::on(color)) };
    let ball = container(glyph).center(d).style(theme::play_ball(color, d, app.motion.play_shape.value));
    // A fixed slot, so the squash doesn't move its neighbours.
    let slot = container(ball).center(size + 6.0);
    tip_for(
        mouse_area(slot).on_press(m(Wgt::Play)).interaction(iced::mouse::Interaction::Pointer),
        if app.player.playing { "Pause (Space)" } else { "Play (Space)" },
    )
}

/// Shuffle and repeat: a little smaller than in the bar, lit while on.
fn toggle_button<'a>(i: Icon, tip: &'a str, message: Message, on: bool) -> Element<'a, Message> {
    let color = if on { theme::text() } else { theme::dim() };
    let b = super::plain_button(icon(i, 16.0, color), 30).on_press(message);
    tip_for(bead(tip, 15.0, on, b), tip)
}

/// Open the main window, keep on top, close: small, at the top right.
fn chrome_button<'a>(i: Icon, tip: &'a str, message: Message, on: bool) -> Element<'a, Message> {
    let color = if on { theme::text() } else { theme::dim() };
    let b = super::plain_button(icon(i, 14.0, color), 28).on_press(message);
    // Below: above the top of the window there is no room.
    super::tip_at(bead(tip, 12.0, on, b), super::keyed(tip), tooltip::Position::Bottom)
}

fn above_button<'a>(i: Icon, tip: &'a str, message: Message) -> Element<'a, Message> {
    let b = super::plain_button(icon(i, 16.0, theme::dim()), 30).on_press(message);
    tip_for(bead(tip, 15.0, false, b), tip)
}

/// The volume: its icon and a short level line. The wheel changes it, and
/// so does a finger dragged up or down; a
/// click or a middle-click mutes.
fn volume(app: &App) -> Element<'_, Message> {
    let v = app.volume().clamp(0.0, 1.0);
    let i = if v < 0.001 { Icon::VolumeX } else if v < 0.5 { Icon::Volume1 } else { Icon::Volume2 };
    const LINE: f32 = 16.0;
    let fill = container(Space::new().width(LINE * v).height(2)).style(theme::rounded(1.0, theme::dim()));
    let line = container(fill).width(LINE).height(2).style(theme::rounded(1.0, theme::with_alpha(theme::faint(), 0.25)));
    let glyph = column![icon(i, 16.0, theme::dim()), line].spacing(3).align_x(Alignment::Center);
    let b = super::plain_button(glyph, 32).on_press(Message::ToggleMute);
    let area = mouse_area(bead("widget-volume", 16.0, false, b)).on_middle_press(Message::ToggleMute).on_scroll(|delta| m(Wgt::Volume(delta)));
    super::controls::tip_owned(zone(area, Zone::Dial), super::player::volume_tip(v))
}

/// Under the card: the drawer's two tabs and the handle between them.
fn strip(app: &App) -> Element<'_, Message> {
    let open = app.widget.drawer.is_open();
    let grip = container(Space::new().width(32).height(4)).style(theme::rounded(2.0, if open { theme::dim() } else { theme::faint() }));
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
    let color = if on { theme::text() } else { theme::dim() };
    let b = button(row![icon(i, 13.0, color), text(label).size(theme::T_SMALL).color(color)].spacing(5).align_y(Alignment::Center))
        .padding([3.0, theme::S2])
        .style(move |_, status| button::Style {
            background: match status {
                button::Status::Hovered | button::Status::Pressed => Some(Background::Color(theme::active())),
                _ if on => Some(Background::Color(theme::hover())),
                _ => None,
            },
            text_color: color,
            border: Border { radius: theme::round(999.0).into(), ..Border::default() },
            ..button::Style::default()
        })
        .on_press(m(Wgt::Tab(tab)));
    tip_for(b, tip)
}

// --- The drawer --------------------------------------------------------------------

/// The queue or the lyrics.
fn sheet(app: &App) -> Element<'_, Message> {
    match app.widget.drawer.tab {
        DrawerTab::Queue => super::panel::queue_body(app, Surface::Drawer),
        DrawerTab::Lyrics => {
            let foot = super::panel::lyrics_source(app, p::LINE_PAD_X, w::DRAWER_FOOT);
            column![container(super::panel::lyrics_body(app, w::lyrics_geom(&app.prefs), Surface::Drawer)).height(Length::Fill), foot].into()
        }
    }
}

fn drawer(app: &App, scene: Scene) -> Element<'_, Message> {
    let content = container(sheet(app)).padding(w::DRAWER_PAD).width(Length::Fill).height(w::DRAWER);
    // Plainer than the card, so many lines of text read easily over the gradient.
    let tint = theme::glass_tint();
    let mode = Mode::Glass { radius: theme::radius(), tint, tint_amount: 0.45, refraction: 0.0, blur: 0.0 };
    glass::glass(key_of("widget-drawer"), mode, scene, content).shadow(w::MARGIN).painted().into()
}
