//! The Lyrics tab, with lyrics of its own that show what the settings do.
use super::rows::{one_of, section, setting, switch};
use crate::app::panel::{LyricsGeom, Surface};
use crate::app::settings::{LyricsFrom, Set, Tab, MOST_LATER};
use crate::app::{App, Message};
use crate::live::Playhead;
use crate::prefs::{LyricsAlign, LyricsMotion, LyricsSize, Performance};
use crate::ui::drop::drop;
use crate::ui::slider::slider;
use crate::ui::{lyric, theme};
use iced::alignment::Horizontal;
use iced::widget::{column, container, row, text};
use iced::{Alignment, Element, Length};
use spotidwid_core::lyrics::{Line, Lyrics, LEAD_MS};
use std::sync::LazyLock;

pub fn tab(app: &App, width: f32) -> iced::widget::Column<'_, Message> {
    let p = &app.prefs;
    let focus = if p.performance == Performance::Low { "Off for now: Performance is set to Low." } else { "Blurs the lines that aren't being sung." };
    let preview = container(sample(app, width - theme::S1 * 2.0)).padding(theme::S1).style(theme::well_box);
    let style = vec![
        setting("Movement", movement_note(p.lyrics_motion), drop(LyricsMotion::ALL.to_vec(), Some(p.lyrics_motion), |motion| Set::LyricsMotion(motion).into(), 150.0, app.motion_on()).into()),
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
    let by_word = match from {
        LyricsFrom::Spotify => "Spotify times whole lines, not words. Choose Auto to get the words' times from LRCLIB.",
        _ => "Each word lights up as it's sung, for songs whose words somebody has timed on LRCLIB. Nothing is guessed: other lines light up whole.",
    };
    let source = vec![
        setting("Look for them on", "Auto asks Spotify, then LRCLIB, a free library of lyrics.", one_of(&LyricsFrom::ALL, from, LyricsFrom::label, Set::LyricsFrom)),
        setting("Word by word", by_word, switch(app, app.core.settings().lyrics_words, Set::LyricsWords)),
    ];
    let source = section("Source", source);
    column![column![preview, section("Style", style), section("Timing", vec![timing(p.lyrics_later)]), section("In full screen", full)].spacing(theme::S4), source]
}

/// Moves the lyrics earlier or later. The middle is where they are by themselves.
fn timing<'a>(later: i32) -> Element<'a, Message> {
    let all = MOST_LATER * 2.0;
    let track = slider((later as f32 / all + 0.5).clamp(0.0, 1.0), move |v| Set::LyricsLater((v - 0.5) * all).into())
        .on_release(|_| Set::Save.into())
        .step(100.0 / all)
        .centered()
        .width(180)
        .height(16.0)
        .color(theme::accent());
    let reading = text(timing_reading(later)).size(theme::T_SMALL).color(theme::dim()).width(84).align_x(Horizontal::Right);
    let control = row![track, reading].spacing(theme::S2).align_y(Alignment::Center);
    setting("Lyrics timing", "To the left if they light up too late, to the right if too soon.", control.into())
}

/// "0.4 s earlier", or "In time" as they came.
fn timing_reading(later: i32) -> String {
    match later {
        0 => "In time".into(),
        _ => format!("{:.1} s {}", later.unsigned_abs() as f32 / 1000.0, if later < 0 { "earlier" } else { "later" }),
    }
}

fn movement_note(motion: LyricsMotion) -> &'static str {
    match motion {
        LyricsMotion::Pulse => "The next line swells and glows as it starts.",
        LyricsMotion::Glide => "The lines glide up, one behind the other.",
        LyricsMotion::Fade => "The lines fade out and come back in their new places. Nothing moves.",
        LyricsMotion::Bounce => "The lines hop up one after the other.",
        LyricsMotion::Stage => "One line at a time, and the next one waiting below.",
        LyricsMotion::Slide => "The lines leave to one side as the next ones come in from the other.",
        LyricsMotion::Grow => "The line being sung grows, and stays large until it's over.",
        LyricsMotion::Sweep => "The light runs along the next line as it starts.",
        LyricsMotion::Depth => "The lines get smaller and fainter the further away they are.",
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
        clock: Playhead { ms: app.settings.sample.ms, at: app.settings.sample.since, playing: app.visible && app.settings.sees(Tab::Lyrics), end: u32::MAX },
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

#[cfg(test)]
mod tests {
    #[test]
    fn the_timing_is_said_in_words() {
        assert_eq!([0, -400, 3000].map(super::timing_reading), ["In time", "0.4 s earlier", "3.0 s later"]);
    }
}
