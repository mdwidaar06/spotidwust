//! The Player tab: the seek bar, the visualisers and the big cover.
use super::rows::{one_of, section, setting, under};
use super::{ROW_SIDES, WAVE};
use crate::app::settings::Set;
use crate::app::{App, Message, Pnl};
use crate::prefs::{BassAt, CoverChange, CoverStyle, SeekStyle, Visualiser, VisualiserStyle, VizStyle};
use crate::ui::theme;
use crate::view::choice::{tiles, Tile};
use crate::view::viz;
use iced::widget::{column, container};
use iced::Length;

pub fn tab(app: &App, width: f32) -> iced::widget::Column<'_, Message> {
    let p = &app.prefs;
    let width = width - ROW_SIDES;
    let color = theme::key(app.scene.album);
    let seek = SeekStyle::ALL.into_iter().map(|style| {
        // The real seek bar, a third of the way into a song.
        let bar = crate::ui::slider::slider(0.38, |_| Message::Set(Set::Save)).wave(&WAVE, WAVE.len()).wave_style(style, true, false).height(style.height(true)).color(color);
        Tile { picture: container(bar).center_y(Length::Fill).into(), label: style.label(), on: style == p.seek_style, message: Set::SeekStyle(style).into() }
    });
    let mut bar = vec![
        under("Seek bar", "Right-click the seek bar to go to the next one.", tiles(width, seek.collect())),
        setting("Visualiser", "Moves with the music, in the player bar.", one_of(&Visualiser::ALL, p.visualiser, Visualiser::label, Set::Visualiser)),
    ];
    if p.visualiser.on() {
        let left = p.visualiser_bass == BassAt::Left;
        let styles = VisualiserStyle::ALL.into_iter().map(|style| Tile {
            picture: viz::picture(color, style, left),
            label: style.label(),
            on: style == p.visualiser_style,
            message: Set::VisualiserStyle(style).into(),
        });
        bar.push(under("Visualiser style", "", tiles(width, styles.collect())));
        bar.push(setting("Bass", "In the middle, or on the left with the treble on the right.", one_of(&BassAt::ALL, p.visualiser_bass, BassAt::label, Set::Bass)));
    }
    let spectra = VizStyle::ALL.into_iter().map(|style| Tile {
        picture: viz::spectrum(&viz::SAMPLE[..], &viz::SAMPLE[..], 20, style, theme::accent()),
        label: style.label(),
        on: style == p.viz_style,
        message: Message::Panel(Pnl::VizStyle(style)),
    });
    let playing = vec![
        under("Spectrum", "In the Now Playing panel and the full-screen view.", tiles(width, spectra.collect())),
        setting("Album cover", "Tilted turns it to the side over a glossy reflection.", one_of(&CoverStyle::ALL, p.cover_style, CoverStyle::label, Set::CoverStyle)),
        setting("Cover change", "How it moves on to the next song.", one_of(&CoverChange::ALL, p.cover_change, CoverChange::label, Set::CoverChange)),
    ];
    column![section("Player bar", bar), section("Now Playing", playing)]
}
