//! The Lyrics tab, with lyrics of its own that show what the settings do.
use super::rows::{one_of, remark, section, setting, switch};
use crate::app::panel::{LyricsGeom, Surface};
use crate::app::settings::{LyricsFrom, Set, Tab};
use crate::app::{App, Message};
use crate::live::Playhead;
use crate::prefs::{LyricsAlign, LyricsMotion, LyricsSize, Performance};
use crate::ui::{lyric, theme};
use iced::widget::{column, container};
use iced::{Element, Length};
use spotidwid_core::lyrics::{Line, Lyrics, LEAD_MS};
use std::sync::LazyLock;

pub fn tab(app: &App, width: f32) -> iced::widget::Column<'_, Message> {
    let p = &app.prefs;
    let focus = if p.performance == Performance::Low { "Off for now: Performance is set to Low." } else { "Blurs the lines that aren't being sung." };
    let preview = container(sample(app, width - theme::S1 * 2.0)).padding(theme::S1).style(theme::well_box);
    let style = vec![
        setting("Movement", movement_note(p.lyrics_motion), one_of(&LyricsMotion::ALL, p.lyrics_motion, LyricsMotion::label, Set::LyricsMotion)),
        setting("Size", "", one_of(&LyricsSize::ALL, p.lyrics_size, LyricsSize::label, Set::LyricsSize)),
        setting("Alignment", "", one_of(&LyricsAlign::ALL, p.lyrics_align, LyricsAlign::label, Set::LyricsAlign)),
        setting("Soft focus", focus, switch(app, p.lyrics_blur, Set::LyricsBlur)),
    ];
    let off = "Off for now: Performance is set to Low.";
    let costs = |what: &'static str| if p.performance.visuals() { what } else { off };
    let full = vec![
        setting("Blur behind the words", costs("Softens the background around the lyrics. A little more work for the graphics card."), switch(app, p.lyrics_haze, Set::LyricsHaze)),
        setting("Light on the words", costs("They glow, and take on the colours near them. A little more work for the graphics card."), switch(app, p.lyrics_shine, Set::LyricsShine)),
    ];
    let from = LyricsFrom::saved(&app.core.settings().lyrics_source);
    let source = vec![setting("Look for them on", "Auto asks Spotify, then LRCLIB, a free library of lyrics.", one_of(&LyricsFrom::ALL, from, LyricsFrom::label, Set::LyricsFrom))];
    let source = column![section("Source", source), remark("Words light up one by one only when the lyrics say when each is sung. Otherwise the whole line does.")].spacing(theme::S2);
    column![column![preview, section("Style", style), section("In full screen", full)].spacing(theme::S4), source]
}

fn movement_note(motion: LyricsMotion) -> &'static str {
    match motion {
        LyricsMotion::Pulse => "The next line swells and glows as it starts.",
        LyricsMotion::Glide => "The lines glide up, one behind the other.",
        LyricsMotion::Fade => "The lines blur out and come back in their new places.",
        LyricsMotion::Bounce => "The lines hop up one after the other.",
        LyricsMotion::Stage => "One line at a time, and the next one waiting below.",
    }
}

/// How tall the sample lyrics' place is, and how long each of their lines takes, in ms.
const SAMPLE_HEIGHT: f32 = 176.0;
const SAMPLE_LINE: u32 = 2200;

/// Lyrics about lyrics. The last line only ends the one before it.
static SAMPLE: LazyLock<Lyrics> = LazyLock::new(|| {
    let lines = ["This is how your lyrics move", "One line at a time", "A longer one wraps when it runs out of room, and takes its time", "Then a short one", "And back to the start", ""];
    let line = |(t, text): (u32, &str)| Line { t: Some(t * SAMPLE_LINE + LEAD_MS), text: text.into(), words: Vec::new() };
    Lyrics { lines: (0..).zip(lines).map(line).collect(), source: String::new() }
});

/// A few lines that move as the settings say, over and over.
fn sample(app: &App, width: f32) -> Element<'_, Message> {
    // Scrolled away it's an empty place: nothing moves that isn't seen.
    if !app.settings.sees(Tab::Lyrics) {
        return iced::widget::Space::new().width(Length::Fill).height(SAMPLE_HEIGHT).into();
    }
    let p = &app.prefs;
    let sung = SAMPLE.active(app.settings.sample.ms).unwrap_or(0);
    let next = (sung + 1) % (SAMPLE.lines.len() - 1);
    let geom = LyricsGeom::new(p, 20.0, width, SAMPLE_HEIGHT);
    let lines = lyric::Lines {
        lyrics: &SAMPLE,
        geom,
        scrolls: false,
        motion: p.lyrics_motion,
        align: p.lyrics_align,
        active: Some(sung),
        at: Some(lyric::middle(&SAMPLE, geom, sung)),
        leaving: false,
        placed: None,
        clock: Playhead { ms: app.settings.sample.ms, at: app.settings.sample.since, playing: app.visible, end: u32::MAX },
        blur: p.lyrics_blur,
        rich: p.performance != Performance::Low,
        moving: app.motion_on(),
        scale: app.lyrics_scale(Surface::Panel),
        // The closing line is the first one again.
        on_seek: |ms| Set::Sample(ms % ((SAMPLE.lines.len() as u32 - 1) * SAMPLE_LINE)).into(),
        on_next: Set::Sample(next as u32 * SAMPLE_LINE).into(),
    };
    container(lines).width(Length::Fill).height(SAMPLE_HEIGHT).into()
}
