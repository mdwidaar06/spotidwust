//! The floating player bar. Album colour tints only this bar and the
//! visualiser in or behind it; in Clean only the play button and the seek fill.
use super::{icon, icon_button, icon_filled, time, time_left, tip_for, PLAYER_HEIGHT};
use crate::app::menu::{Mnu, On};
use crate::app::{App, Message, Page, Pnl, Set, Sid, Wgt};
use crate::gfx::glass::{self, Mode};
use crate::prefs::{BarButton, Look, Panel};
use crate::ui::icons::Icon;
use crate::ui::slider::slider;
use crate::ui::theme;
use iced::widget::{button, column, container, image, mouse_area, rich_text, row, span, stack, text, Space};
use iced::{Alignment, Element, Length};
use spotidwid_core::queue::Repeat;
use spotidwid_core::Transport;

pub fn bar(app: &App) -> Element<'_, Message> {
    let album = theme::key(app.scene.album);
    let item = app.player.item.as_ref();

    // --- Left: cover, title, artist, heart -----------------------------------
    let cover: Element<'_, Message> = match item.and_then(|i| i.image.as_deref()).and_then(|u| app.covers.card(u)).cloned() {
        Some(handle) => image(handle).width(48).height(48).border_radius(theme::radius_cover()).into(),
        None => container(icon(Icon::Music, theme::ICON_PLAYER, theme::faint()))
            .center(48)
            .style(theme::rounded(theme::radius_cover(), theme::well()))
            .into(),
    };
    // Click the cover for the Now Playing view, as in Spotify.
    let cover = tip_for(
        mouse_area(cover).on_press(Message::Panel(Pnl::Toggle(Panel::NowPlaying))).interaction(iced::mouse::Interaction::Pointer),
        "Now playing view",
    );
    let heart = save_button(app);
    let details = row![
        cover,
        column![title_link(app), artist_links(app)].push(super::controls::playing_on(app)).spacing(2).width(Length::Fill).clip(true),
    ]
    .spacing(theme::S3)
    .align_y(Alignment::Center)
    .width(Length::Fill);
    let details = crate::ui::grab::grab(details).on_context(|at| Mnu::Open(On::Playing, at).into());
    // The next song's cover and name roll up into place.
    let song = super::key_of(item.map_or("", |i| i.uri.as_str()));
    // Swipe the song sideways to skip it: to the left for the next, to the right for the one before.
    let details = crate::ui::touch::swipe(
        crate::ui::rise::rise(details, song, super::motion()).keep_state(),
        Some(Message::Transport(Transport::Next)),
        Some(Message::Transport(Transport::Previous)),
        super::motion(),
    )
    .clip(true);
    let left = row![details, heart]
    .spacing(theme::S3)
    .align_y(Alignment::Center)
    .width(Length::FillPortion(3));

    // --- Centre: transport and the waveform seek bar --------------------------
    let shuffle = icon_button(Icon::Shuffle, "Shuffle (Ctrl S)", Message::Transport(Transport::Shuffle(!app.player.shuffle)), app.player.shuffle);
    let next_repeat = match app.player.repeat {
        Repeat::Off => Repeat::Context,
        Repeat::Context => Repeat::Track,
        Repeat::Track => Repeat::Off,
    };
    let repeat = icon_button(
        if app.player.repeat == Repeat::Track { Icon::Repeat1 } else { Icon::Repeat },
        "Repeat (Ctrl R)",
        Message::Transport(Transport::Repeat(next_repeat)),
        app.player.repeat != Repeat::Off,
    );
    let prev = transport_button(Icon::SkipBack, "Previous (Ctrl ←)", Message::Transport(Transport::Previous));
    let next = transport_button(Icon::SkipForward, "Next (Ctrl →)", Message::Transport(Transport::Next));

    // Magnetic play button: leans toward the pointer, squashes when pressed.
    let scale = app.motion.play_scale.value.clamp(0.7, 1.3);
    const BALL: f32 = 36.0;
    let d = (BALL * scale).round();
    let glyph_size = theme::ICON_PLAYER * scale;
    let color = theme::ball(album);
    let glyph = if app.player.playing { icon_filled(Icon::Pause, glyph_size, theme::on(color)) } else { icon_filled(Icon::Play, glyph_size, theme::on(color)) };
    // While the audio is on its way, a ring turns inside the button's rim.
    let face: Element<'_, Message> = if app.player.playing && app.player.buffering {
        stack![container(glyph).center(d), crate::ui::progress::waiting(theme::on(color), app.motion_on(), d)].into()
    } else {
        container(glyph).center(d).into()
    };
    let ball = container(face).center(d).style(theme::play_ball(color, d, app.motion.play_shape.value));
    // Whole-pixel offsets keep the glyph crisp while it leans.
    let (ox, oy) = (app.motion.play_x.value.round(), app.motion.play_y.value.round());
    let grow = ((d - BALL) / 2.0).round();
    let positioned = container(ball)
        .padding(iced::Padding { left: (6.0 + ox - grow).max(0.0), top: (2.0 + oy - grow).max(0.0), right: 0.0, bottom: 0.0 })
        .width(48)
        .height(40);
    let play = tip_for(
        mouse_area(positioned)
            .on_press(Message::PlayPress)
            .on_move(|p| Message::PlayHover(Some(p)))
            .on_exit(Message::PlayHover(None))
            .interaction(iced::mouse::Interaction::Pointer),
        if app.player.playing { "Pause (Space)" } else { "Play (Space)" },
    );
    // Podcasts swap shuffle and repeat for skipping back and ahead, as in Spotify.
    let (outer_left, outer_right) = if item.is_some_and(|i| i.show.is_some()) {
        (skip_button(Icon::RotateCcw, "Back 15 seconds", -15_000), skip_button(Icon::RotateCw, "Forward 15 seconds", 15_000))
    } else {
        (shuffle, repeat)
    };
    let controls = row![outer_left, prev, play, next, outer_right].spacing(theme::S1).align_y(Alignment::Center);

    let duration = item.map(|i| i.duration_ms).unwrap_or(0);
    let pos = app.seeking.map(|v| (v * duration as f32) as u32).unwrap_or_else(|| app.position_ms());
    let fraction = if duration > 0 { pos as f32 / duration as f32 } else { 0.0 };
    // A wheel notch skips five seconds.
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
    // Right-click the seek bar to change its look.
    let seek = mouse_area(seek).on_right_press(Set::SeekStyle(app.prefs.seek_style.next()).into());
    // Click the length to see the time left instead, as in Spotify.
    let left_time = app.prefs.remaining_time && duration > 0;
    // Brighter than other secondary text: the album's colour and the visualiser move behind it.
    let time_color = theme::with_alpha(theme::text(), 0.86);
    let end = if left_time { time_left(pos, duration) } else { time(duration) };
    let end = tip_for(
        mouse_area(text(end).size(theme::T_CAPTION).color(time_color).width(40))
            .on_press(Message::ToggleRemaining)
            .interaction(iced::mouse::Interaction::Pointer),
        if left_time { "Show the song's length" } else { "Show the time left" },
    );
    let seek_row = row![
        text(time(pos)).size(theme::T_CAPTION).color(time_color).width(40).align_x(iced::alignment::Horizontal::Right),
        seek,
        end
    ]
    .spacing(theme::S2)
    .align_y(Alignment::Center);
    let centre = column![controls, seek_row].spacing(0).align_x(Alignment::Center).width(Length::FillPortion(4)).max_width(620);

    // --- Right: panels and volume ---------------------------------------------
    let volume = app.volume();
    let vol_icon = if volume < 0.001 { Icon::VolumeX } else if volume < 0.5 { Icon::Volume1 } else { Icon::Volume2 };
    let fit = Fit::of(super::bar_rect(app.window_size).width);
    let mute = mouse_area(super::bead("mute", 16.0, false, super::plain_button(icon(vol_icon, theme::ICON_PLAYER, theme::dim()), 32).on_press(Message::ToggleMute)))
        .on_middle_press(Message::ToggleMute);
    let mute = match fit.slider {
        Some(_) => tip_for(mute, "Mute (Ctrl Shift M, or middle-click)"),
        // No room for the slider: the wheel over the icon sets the volume.
        None => super::controls::tip_owned(mute.on_scroll(|d| Message::Widget(Wgt::Volume(d))), volume_tip(volume)),
    };
    let open = |p: Panel| app.prefs.panel == Some(p) && !app.panel.full;
    let toggle = |p: Panel| Message::Panel(Pnl::Toggle(p));
    let shows = |b: BarButton| app.prefs.bar_shows(b);
    let mut right = row![];
    if fit.extras && shows(BarButton::NowPlaying) {
        right = right.push(icon_button(Icon::SquarePlay, "Now playing view", toggle(Panel::NowPlaying), open(Panel::NowPlaying)));
    }
    if shows(BarButton::Lyrics) {
        right = right.push(icon_button(Icon::MicVocal, "Lyrics (Ctrl Shift L)", toggle(Panel::Lyrics), open(Panel::Lyrics) || app.panel.full));
    }
    if shows(BarButton::Queue) {
        right = right.push(icon_button(Icon::ListMusic, "Queue (Ctrl Shift Q)", toggle(Panel::Queue), open(Panel::Queue)));
    }
    if shows(BarButton::Sleep) {
        right = right.push(super::controls::sleep_button(app));
    }
    if shows(BarButton::Devices) {
        right = right.push(super::controls::devices_button(app));
    }
    right = right.push(mute);
    if let Some(width) = fit.slider {
        right = right.push(slider(volume, Message::VolumePreview).on_release(Message::VolumeCommit).step(0.05).width(width).color(theme::text()));
    }
    // As in Spotify, after the volume: the compact player in a window of its own.
    if shows(BarButton::PopOut) {
        right = right.push(icon_button(Icon::PictureInPicture2, "Pop-out player (Ctrl Shift P)", Message::Widget(Wgt::Toggle), app.widget.id.is_some()));
    }
    if fit.extras && shows(BarButton::FullScreen) {
        let full = app.panel.full;
        right = right.push(icon_button(
            if full { Icon::Minimize2 } else { Icon::Maximize2 },
            if full { "Exit full screen (Esc)" } else { "Full screen (Ctrl Shift F)" },
            Message::Panel(Pnl::Full(!full)),
            full,
        ));
    }
    let right = right.spacing(fit.gap).align_y(Alignment::Center);
    // Pinned to the right edge, as in Spotify.
    let right = container(right).align_right(Length::FillPortion(3)).align_y(Alignment::Center);

    // Centred in the bar: the row is shorter than the bar.
    let content = container(row![left, centre, right].spacing(theme::S4).align_y(Alignment::Center).padding([0.0, theme::S3]))
        .height(PLAYER_HEIGHT)
        .width(Length::Fill)
        .align_y(Alignment::Center);

    // The visualiser in front: on the glass, but under the buttons and the
    // words, which stay as clear as without it. It never takes the pointer.
    let strength = app.motion.viz.value;
    let content: Element<'_, Message> = if app.prefs.visualiser.front() && strength > 0.01 && app.music_heard() {
        let surface = crate::gfx::viz::over_bar(app.prefs.visualiser_style, theme::key(app.scene.album), strength, theme::radius_bar(), app.scene.bass_left);
        stack![Space::new().width(Length::Fill).height(PLAYER_HEIGHT), surface, content].into()
    } else {
        content.into()
    };

    // No list scrolls in the bar: touches go straight to its buttons and sliders.
    crate::ui::touch::direct(glass::glass(1, bar_mode(app, theme::radius_bar()), app.scene, content).see_through())
}

/// What the player bar and the pop-out player's card are made of.
pub fn bar_mode(app: &App, radius: f32) -> Mode {
    let [r, g, b] = app.scene.album;
    match theme::look() {
        // Frosted evenly in the new design: nothing under it draws the eye.
        Look::Glass if theme::fresh() => Mode::Glass { radius, tint: theme::glass_tint().map(|c| c + if theme::light() { 0.0 } else { 0.05 }), tint_amount: 0.72, refraction: 6.0, blur: 24.0 },
        // Grey, with a breath of the cover's colour.
        // On a light window, pale with a breath of it.
        look if theme::light() => {
            let acrylic = look == Look::Acrylic;
            let tint = [r, g, b].map(|c| 0.9 + c * 0.1);
            Mode::Glass { radius, tint, tint_amount: if acrylic { 0.6 } else { 0.42 }, refraction: if acrylic { 0.0 } else { 26.0 }, blur: if acrylic { 30.0 } else { 11.0 } }
        }
        Look::Acrylic => Mode::Glass { radius, tint: [0.15 + r * 0.05, 0.15 + g * 0.05, 0.155 + b * 0.05], tint_amount: theme::if_fresh(0.8, 0.56), refraction: 0.0, blur: 30.0 },
        _ => Mode::Glass { radius, tint: [r * 0.5 + 0.5, g * 0.5 + 0.5, b * 0.5 + 0.5], tint_amount: 0.08, refraction: 26.0, blur: 11.0 },
    }
}

/// The add button for the song playing: saves it to Liked Songs, and once it
/// is saved opens the Save in picker. The tick takes the album's colour,
/// except in Clean.
pub fn save_button(app: &App) -> Element<'_, Message> {
    let color = if theme::look() == Look::Clean { theme::accent() } else { theme::key(app.scene.album) };
    super::save_in::current_button(app, theme::ICON_PLAYER, color)
}

/// The song's name; click it for its album (or an episode's show), as in Spotify.
fn title_link(app: &App) -> Element<'_, Message> {
    let item = app.player.item.as_ref();
    let name = item.map(|i| i.name.as_str()).unwrap_or("Nothing playing");
    let page = item.and_then(|i| match &i.show {
        Some(show) => Sid::new(&show.id).map(Page::Show),
        None => i.album.as_ref().and_then(|a| Sid::new(&a.id)).map(Page::Album),
    });
    let mut part = span(name);
    if let Some(page) = page {
        part = part.link(page);
    }
    rich_text([part])
        .size(theme::T_LABEL)
        .font(super::SEMIBOLD)
        .wrapping(text::Wrapping::None)
        .on_link_click(Message::Go)
        .into()
}

/// Each artist goes to their page; an episode's show goes to the show.
fn artist_links(app: &App) -> Element<'_, Message> {
    let mut parts = Vec::new();
    match app.player.item.as_ref() {
        Some(item) => match &item.show {
            Some(show) => {
                let part = span(show.name.as_str());
                parts.push(match Sid::new(&show.id) {
                    Some(id) => part.link(Page::Show(id)),
                    None => part,
                });
            }
            None => {
                for (n, artist) in item.artists.iter().enumerate() {
                    if n > 0 {
                        parts.push(span(", "));
                    }
                    let part = span(artist.name.as_str());
                    parts.push(match Sid::new(&artist.id) {
                        Some(id) => part.link(Page::Artist(id)),
                        None => part,
                    });
                }
            }
        },
        None => parts.push(span(idle_line(app))),
    }
    rich_text(parts)
        .size(theme::T_SMALL)
        .color(theme::dim())
        .wrapping(text::Wrapping::None)
        .on_link_click(Message::Go)
        .into()
}

/// Under "Nothing playing". With Soloist, Spotify's own player plays: there's
/// nothing to set up here.
pub fn idle_line(app: &App) -> String {
    if app.engine.waiting() {
        return app.engine.line();
    }
    let ready = app.auth.playback || app.demo || app.engine.engine == crate::app::engine::Engine::Soloist;
    if ready { "Pick something to play" } else { "Playback isn't set up yet" }.into()
}

/// Skip back or ahead in an episode: the arrow with "15" inside it.
fn skip_button(glyph: Icon, tip: &'static str, ms: i64) -> Element<'static, Message> {
    let face = iced::widget::stack![
        container(icon(glyph, theme::ICON_PLAYER + 4.0, theme::dim())).center(Length::Fill),
        container(text("15").size(8).font(super::SEMIBOLD).color(theme::dim())).center(Length::Fill),
    ];
    let b = button(face)
        .width(32)
        .height(32)
        .padding(0)
        .style(|_, _| button::Style::default())
        .on_press(Message::Ext(crate::platform::Ext::SeekBy(ms)));
    tip_for(super::bead(tip, 16.0, false, b), tip)
}

pub(super) fn transport_button<'a>(i: Icon, tip: &'a str, message: Message) -> Element<'a, Message> {
    let b = super::plain_button(icon_filled(i, theme::ICON_PLAYER, theme::text()), 32).on_press(message);
    tip_for(super::bead(tip, 16.0, false, b), tip)
}

/// The tooltip of a volume icon the wheel turns.
pub(super) fn volume_tip(volume: f32) -> String {
    if volume < 0.001 {
        "Muted · scroll to turn it up".into()
    } else {
        format!("Volume {}% · scroll to change, click to mute", (volume * 100.0).round())
    }
}

/// What the right part of the player bar holds in its room, three tenths of
/// the bar: the Now playing view and full-screen buttons only when wide, and
/// a volume slider as wide as fits (none: the wheel over the volume icon, and
/// the buttons closer together).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Fit {
    extras: bool,
    slider: Option<f32>,
    gap: f32,
}

impl Fit {
    fn of(bar: f32) -> Self {
        let room = (bar - 2.0 * theme::S3 - 2.0 * theme::S4) * 0.3;
        // `n` buttons 32 wide and a slider `w` wide, a small step apart.
        let gap = theme::S1;
        let need = |n: f32, w: f32| n * 32.0 + w + n * gap;
        if room >= need(8.0, 64.0) {
            Fit { extras: true, slider: Some((room - need(8.0, 0.0)).min(96.0)), gap }
        } else if room >= need(6.0, 48.0) {
            Fit { extras: false, slider: Some((room - need(6.0, 0.0)).min(72.0)), gap }
        } else {
            Fit { extras: false, slider: None, gap: gap / 2.0 }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::Size;

    #[test]
    fn the_right_of_the_bar_fits_its_room() {
        // What Liquid Glass and the other looks leave at the sides.
        for look in [Look::Glass, Look::Clean] {
            theme::set_look(look);
            let bar = |window: f32| super::super::bar_rect(Size::new(window, 800.0)).width;
            // The default window: everything, with a slightly narrower slider.
            let f = Fit::of(bar(1280.0));
            assert!(f.extras && f.slider.is_some_and(|w| (64.0..96.0).contains(&w)), "{f:?}");
            assert_eq!(Fit::of(bar(1600.0)), Fit { extras: true, slider: Some(96.0), gap: theme::S1 });
            assert_eq!(Fit::of(bar(1100.0)), Fit { extras: false, slider: Some(72.0), gap: theme::S1 });
            // The narrowest window: the wheel over the volume icon instead of a slider.
            assert_eq!(Fit::of(bar(760.0)).slider, None);
            for window in 760..2400 {
                let f = Fit::of(bar(window as f32));
                let room = (bar(window as f32) - 56.0) * 0.3;
                let buttons = if f.extras { 8.0 } else { 6.0 };
                let items = buttons + if f.slider.is_some() { 1.0 } else { 0.0 };
                let need = buttons * 32.0 + f.slider.unwrap_or(0.0) + (items - 1.0) * f.gap;
                assert!(need <= room + 0.5, "{window}: needs {need}, has {room}");
            }
        }
    }
}
