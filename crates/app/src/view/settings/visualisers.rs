//! The Visualisers tab: everything that moves with the music, in one place.
//! One section for each place a visualiser lives in.
use super::rows::{one_of, section, setting, switch, under};
use super::ROW_SIDES;
use crate::app::settings::Set;
use crate::app::{App, Message, Pnl};
use crate::live;
use crate::prefs::{BassAt, FrameRate, Visualiser, VisualiserStyle, VizStyle};
use crate::ui::theme;
use crate::view::choice::{tiles, Tile};
use crate::view::viz;
use iced::widget::column;

pub fn tab(app: &App, width: f32) -> iced::widget::Column<'_, Message> {
    let p = &app.prefs;
    let width = width - ROW_SIDES;
    let color = theme::key(app.scene.album);

    let mut bar = vec![setting("Visualiser", "Moves with the music, in the player bar.", one_of(&Visualiser::ALL, p.visualiser, Visualiser::label, Set::Visualiser))];
    if p.visualiser.on() {
        let left = p.visualiser_bass == BassAt::Left;
        let styles = VisualiserStyle::ALL.into_iter().map(|style| Tile { picture: viz::picture(color, style, left), label: style.label(), on: style == p.visualiser_style, message: Set::VisualiserStyle(style).into() });
        bar.push(under("Style", "", tiles(width, styles.collect())));
        bar.push(setting("Bass", "In the middle, or on the left with the treble on the right.", one_of(&BassAt::ALL, p.visualiser_bass, BassAt::label, Set::Bass)));
    }

    let spectra = VizStyle::ALL.into_iter().map(|style| Tile {
        picture: viz::spectrum(viz::Music::Sample, 20, style, theme::accent()),
        label: style.label(),
        on: style == p.viz_style,
        message: Message::Panel(Pnl::VizStyle(style)),
    });
    let playing = vec![under("Spectrum", "Under the big cover, and in the full-screen view.", tiles(width, spectra.collect()))];

    let pulse = if p.performance.visuals() { "The background swells and glows with the music." } else { "Off for now: Performance is set to Low." };
    let behind = vec![setting("Pulse with the bass", pulse, switch(app, p.pulse, Set::Pulse))];
    let rate = match p.frame_rate {
        FrameRate::Auto => "60, or 30 in the background and when the computer is busy.",
        FrameRate::Thirty => "Easy on the computer and the battery.",
        FrameRate::Sixty => "Smooth on most screens.",
        FrameRate::OneTwenty => "For fast screens. Twice the work of 60.",
        FrameRate::Screen => "As many as your screen shows: the smoothest, and the most work.",
    };
    let now = live::rate().map(|rate| format!(" Right now: {rate:.0}.")).unwrap_or_default();
    let smooth = vec![setting("Frames per second", format!("{rate}{now}"), one_of(&FrameRate::ALL, p.frame_rate, FrameRate::label, Set::FrameRate))];
    column![section("In the player bar", bar), section("In Now Playing", playing), section("Behind the window", behind), section("How smooth", smooth)]
}
