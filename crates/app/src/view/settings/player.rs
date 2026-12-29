//! The Player tab: the seek bar, the big cover, and what the player bar
//! shows, and the small players.
use super::rows::{folded, fold, one_of, section, setting, under};
use super::{ROW_SIDES, WAVE};
use crate::app::settings::{Fold, Set};
use crate::app::{App, Message};
use crate::prefs::{BarButton, CoverChange, CoverStyle, SeekStyle};
use crate::ui::theme;
use crate::view::choice::{tiles, Tile};
use iced::widget::{column, container};
use iced::Length;

pub fn tab(app: &App, width: f32) -> iced::widget::Column<'_, Message> {
    let p = &app.prefs;
    let small = super::small::players(app, width);
    let width = width - ROW_SIDES;
    let color = theme::key(app.scene.album);
    let seek = SeekStyle::ALL.into_iter().map(|style| {
        // The real seek bar, a third of the way into a song.
        let bar = crate::ui::slider::slider(0.38, |_| Message::Set(Set::Save)).wave(&WAVE, WAVE.len()).wave_style(style, true, false).height(style.height(true)).color(color).ramp(theme::ramp(color));
        Tile { picture: container(bar).center_y(Length::Fill).into(), label: style.label(), on: style == p.seek_style, message: Set::SeekStyle(style).into() }
    });
    let mut bar = vec![
        under("Seek bar", "Right-click the seek bar to go to the next one.", tiles(width, seek.collect())),
        fold(app, Fold::Player, "Buttons", "Leave out the ones you don't use.", (!p.bar_hidden.is_empty()).then(|| Set::ResetBar.into())),
    ];
    if app.settings.shows(Fold::Player) {
        let buttons = BarButton::ALL.into_iter().map(|b| setting(b.label(), shortcut(b), switch_for(app, b)));
        bar.extend(folded(app, Fold::Player, buttons.collect()));
    }
    let playing = vec![
        setting("Album cover", "Tilted turns it to the side over a glossy reflection.", one_of(&CoverStyle::ALL, p.cover_style, CoverStyle::label, Set::CoverStyle)),
        setting("Cover change", "How it moves on to the next song.", one_of(&CoverChange::ALL, p.cover_change, CoverChange::label, Set::CoverChange)),
    ];
    column![section("Player bar", bar), section("Now Playing", playing), small]
}

/// A button that is left out still answers to its keys.
fn shortcut(button: BarButton) -> &'static str {
    match button {
        BarButton::NowPlaying => "The big cover and the spectrum.",
        BarButton::Lyrics => "Ctrl Shift L opens them too.",
        BarButton::Queue => "Ctrl Shift Q opens it too.",
        BarButton::Sleep => "Stops the music after a while.",
        BarButton::Devices => "Play on another device.",
        BarButton::PopOut => "Ctrl Shift P opens it too.",
        BarButton::FullScreen => "Ctrl Shift F opens it too.",
    }
}

fn switch_for<'a>(app: &App, button: BarButton) -> iced::Element<'a, Message> {
    crate::ui::switch::switch(app.prefs.bar_shows(button), app.motion_on()).on_toggle(move |on| Set::BarButton(button, on).into()).into()
}
