//! The floating player bar: the one piece with strong liquid glass (a solid
//! bar in the Clean look). Album colour tints only this bar and the
//! visualiser behind it; in Clean only the play button and the seek fill.
use super::{icon, icon_button, icon_filled, time, tip_for, PLAYER_HEIGHT};
use crate::app::{App, Message, Pnl};
use crate::prefs::Panel;
use crate::gfx::glass::{self, Mode};
use crate::ui::icons::Icon;
use crate::ui::slider::slider;
use crate::ui::theme;
use iced::widget::{button, column, container, image, mouse_area, row, text, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Shadow, Vector};
use spotidwid_core::queue::Repeat;
use spotidwid_core::Transport;

pub fn bar(app: &App) -> Element<'_, Message> {
    let album = theme::rgb(app.scene.album);
    let item = app.player.item.as_ref();

    // --- Left: cover, title, artist, heart -----------------------------------
    let cover: Element<'_, Message> = match item.and_then(|i| i.image.as_deref()).map(|u| spotidwid_core::web::thumb(u, 64)).and_then(|u| app.covers.get(&u).cloned()) {
        Some(handle) => image(handle).width(48).height(48).border_radius(8).into(),
        None => container(icon(Icon::Music, theme::ICON_PLAYER, theme::FAINT))
            .center(48)
            .style(theme::rounded(8.0, theme::well()))
            .into(),
    };
    // Click the cover for the Now Playing view, as in Spotify.
    let cover = tip_for(
        mouse_area(cover).on_press(Message::Panel(Pnl::Toggle(Panel::NowPlaying))).interaction(iced::mouse::Interaction::Pointer),
        "Now playing view",
    );
    let title = item.map(|i| i.name.as_str()).unwrap_or("Nothing playing");
    let subtitle = item
        .map(|i| match &i.show {
            Some(show) => show.name.clone(),
            None => i.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", "),
        })
        .unwrap_or_else(|| if app.auth.engine_ready { "Pick something to play".into() } else { "Playback isn't set up yet".into() });
    let heart_scale = app.motion.heart.value.max(0.3);
    let heart_color = if theme::clean() { theme::TEXT } else { album };
    let heart: Element<'_, Message> = if item.is_some() {
        let size = theme::ICON_PLAYER * heart_scale;
        let (i, c) = if app.liked_current { (icon_filled(Icon::Heart, size, heart_color), true) } else { (icon(Icon::Heart, size, theme::DIM), false) };
        tip_for(
            super::bead("heart", 16.0, c, button(container(i).center(Length::Fill)).width(32).height(32).padding(0).style(|_, _| button::Style::default()).on_press(Message::ToggleLike)),
            if app.liked_current { "Remove from Liked Songs" } else { "Save to Liked Songs" },
        )
    } else {
        Space::new().into()
    };
    let left = row![
        cover,
        column![
            text(title).size(theme::T_LABEL).font(super::SEMIBOLD).wrapping(text::Wrapping::None),
            text(subtitle).size(theme::T_SMALL).color(theme::DIM).wrapping(text::Wrapping::None)
        ]
        .push(super::controls::playing_on(app))
        .spacing(2)
        .width(Length::Fill)
        .clip(true),
        heart,
    ]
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
    let glyph = if app.player.playing { icon_filled(Icon::Pause, glyph_size, theme::on(album)) } else { icon_filled(Icon::Play, glyph_size, theme::on(album)) };
    let clean = theme::clean();
    let ball = container(glyph).center(d).style(move |_| container::Style {
        background: Some(Background::Color(album)),
        border: Border { radius: (d / 2.0).into(), ..Border::default() },
        shadow: if clean { Shadow::default() } else { Shadow { color: theme::with_alpha(album, 0.4), offset: Vector::new(0.0, 3.0), blur_radius: 12.0 } },
        ..container::Style::default()
    });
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
    let controls = row![shuffle, prev, play, next, repeat].spacing(theme::S1).align_y(Alignment::Center);

    let duration = item.map(|i| i.duration_ms).unwrap_or(0);
    let pos = app.seeking.map(|v| (v * duration as f32) as u32).unwrap_or_else(|| app.position_ms());
    let fraction = if duration > 0 { pos as f32 / duration as f32 } else { 0.0 };
    // A wheel notch skips five seconds.
    let step = if duration > 0 { 5000.0 / duration as f32 } else { 0.0 };
    let seek = slider(fraction, Message::SeekPreview)
        .on_release(Message::SeekCommit)
        .step(step)
        .height(if app.waveform.is_empty() || app.prefs.seek_style == crate::prefs::SeekStyle::Line { 12.0 } else { 18.0 })
        .color(album)
        .wave(&app.waveform)
        .wave_style(app.prefs.seek_style);
    // Right-click the seek bar to change its look.
    let seek = mouse_area(seek).on_right_press(Message::SetSeekStyle(app.prefs.seek_style.next()));
    let seek_row = row![
        text(time(pos)).size(theme::T_CAPTION).color(theme::DIM).width(36).align_x(iced::alignment::Horizontal::Right),
        seek,
        text(time(duration)).size(theme::T_CAPTION).color(theme::DIM).width(36)
    ]
    .spacing(theme::S2)
    .align_y(Alignment::Center);
    let centre = column![controls, seek_row].spacing(0).align_x(Alignment::Center).width(Length::FillPortion(4)).max_width(620);

    // --- Right: panels and volume ---------------------------------------------
    let volume = app.volume();
    let vol_icon = if volume < 0.001 { Icon::VolumeX } else if volume < 0.5 { Icon::Volume1 } else { Icon::Volume2 };
    let mute = tip_for(
        mouse_area(super::bead("mute", 16.0, false, button(container(icon(vol_icon, theme::ICON_PLAYER, theme::DIM)).center(Length::Fill)).width(32).height(32).padding(0).style(|_, _| button::Style::default()).on_press(Message::ToggleMute)))
            .on_middle_press(Message::ToggleMute),
        "Mute (Ctrl Shift M, or middle-click)",
    );
    let wide = app.window_size.width >= 1100.0;
    let vol = slider(volume, Message::VolumePreview).on_release(Message::VolumeCommit).step(0.05).width(if wide { 96 } else { 72 }).color(Color::WHITE);
    let open = |p: Panel| app.prefs.panel == Some(p) && !app.panel.full;
    let toggle = |p: Panel| Message::Panel(Pnl::Toggle(p));
    let mut right = row![];
    if wide {
        right = right.push(icon_button(Icon::SquarePlay, "Now playing view", toggle(Panel::NowPlaying), open(Panel::NowPlaying)));
    }
    right = right
        .push(icon_button(Icon::MicVocal, "Lyrics (Ctrl Shift L)", toggle(Panel::Lyrics), open(Panel::Lyrics) || app.panel.full))
        .push(icon_button(Icon::ListMusic, "Queue (Ctrl Shift Q)", toggle(Panel::Queue), open(Panel::Queue)))
        .push(super::controls::sleep_button(app))
        .push(super::controls::devices_button(app))
        .push(mute)
        .push(vol);
    if wide {
        let full = app.panel.full;
        right = right.push(icon_button(
            if full { Icon::Minimize2 } else { Icon::Maximize2 },
            if full { "Exit full screen (Esc)" } else { "Full screen (Ctrl Shift F)" },
            Message::Panel(Pnl::Full(!full)),
            full,
        ));
    }
    let right = right.spacing(theme::S1).align_y(Alignment::Center);
    // Pinned to the right edge, as in Spotify.
    let right = container(right).align_right(Length::FillPortion(3)).align_y(Alignment::Center);

    let content = container(row![left, centre, right].spacing(theme::S4).align_y(Alignment::Center).padding([0.0, theme::S3]))
        .height(PLAYER_HEIGHT)
        .width(Length::Fill);

    let tint = [app.scene.album[0] * 0.5 + 0.5, app.scene.album[1] * 0.5 + 0.5, app.scene.album[2] * 0.5 + 0.5];
    let mode = match Mode::glass(theme::RADIUS + 2.0) {
        Mode::Glass { radius, refraction, blur, .. } => Mode::Glass { radius, tint, tint_amount: 0.09, refraction, blur },
        m => m,
    };
    glass::glass(1, mode, app.scene, content).into()
}

fn transport_button<'a>(i: Icon, tip: &'a str, message: Message) -> Element<'a, Message> {
    tip_for(
        super::bead(tip, 16.0, false, button(container(icon_filled(i, theme::ICON_PLAYER, theme::TEXT)).center(Length::Fill)).width(32).height(32).padding(0).style(|_, _| button::Style::default()).on_press(message)),
        tip,
    )
}
