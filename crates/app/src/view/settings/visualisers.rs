//! The Visualisers tab: everything that moves with the music, in one place.
//! One section for each place a visualiser lives in.
use super::rows::{one_of, section, setting, switch, under};
use super::ROW_SIDES;
use crate::app::settings::Set;
use crate::app::{App, Message, Pnl};
use crate::prefs::{BassAt, Visualiser, VisualiserStyle, VizStyle};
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
        picture: viz::spectrum(&viz::SAMPLE[..], &viz::SAMPLE[..], 20, style, theme::accent()),
        label: style.label(),
        on: style == p.viz_style,
        message: Message::Panel(Pnl::VizStyle(style)),
    });
    let playing = vec![under("Spectrum", "Under the big cover, and in the full-screen view.", tiles(width, spectra.collect()))];

    let pulse = if p.performance.viz_fps() == 0 { "Off for now: Performance is set to Low." } else { "The background swells and glows with the music." };
    let behind = vec![setting("Pulse with the bass", pulse, switch(app, p.pulse, Set::Pulse))];
    column![section("In the player bar", bar), section("In Now Playing", playing), section("Behind the window", behind)]
}
