//! The Visualisers tab: everything that moves with the music, in one place.
//! One section for each place a visualiser lives in, the finer choices folded away.
use super::rows::{folded, action, fold, one_of, section, setting, slider, switch, under};
use super::ROW_SIDES;
use crate::app::milk::{Mlk, EVERY};
use crate::app::settings::{Fold, Set};
use crate::app::{App, Message, Pnl};
use crate::live;
use crate::prefs::{BassAt, FrameRate, Liveliness, NowShows, Reaction, Sharpness, Visualiser, VisualiserStyle, VizStyle};
use crate::ui::theme;
use crate::view::choice::{tiles, Tile};
use crate::gfx::viz;
use iced::widget::column;

pub fn tab(app: &App, width: f32) -> iced::widget::Column<'_, Message> {
    let p = &app.prefs;
    let width = width - ROW_SIDES;
    let color = theme::key(app.scene.album);

    let percent = |v: f32| format!("{:.0}%", v * 100.0);

    let mut bar = vec![setting("Visualiser", "Moves with the music: behind the app, in front of the player bar, or both.", one_of(&Visualiser::ALL, p.visualiser, Visualiser::label, Set::Visualiser))];
    if p.visualiser.on() {
        let left = p.visualiser_bass == BassAt::Left;
        let styles = VisualiserStyle::ALL.into_iter().map(|style| Tile { picture: viz::bar_picture(style, color, left).into(), label: style.label(), on: style == p.visualiser_style, message: Set::VisualiserStyle(style).into() });
        bar.push(under("Style", "", tiles(width, styles.collect())));
        if p.visualiser.behind() {
            let look = if p.viz_custom { None } else { Some(p.viz_soft) };
            let name = |look: Option<bool>| match look {
                Some(true) => "Blurred",
                Some(false) => "Clear",
                None => "Custom",
            };
            bar.push(setting("Look behind the app", "Blurred: soft light. Clear: sharp shapes that rise from behind the player bar. Custom: you set it.", one_of(&[Some(true), Some(false), None], look, name, Set::SoftVisualiser)));
            if p.viz_custom {
                bar.push(setting("Blur", "From sharp to soft light.", slider(p.viz_blur, percent(p.viz_blur), Set::VizBlur)));
                bar.push(setting("Visibility", "Lower keeps text over it easy to read, higher makes it stand out.", slider(p.viz_seen / 2.0, percent(p.viz_seen), |v| Set::VizSeen(v * 2.0))));
            }
        }
    }

    let spectra = VizStyle::ALL.into_iter().map(|style| Tile {
        picture: viz::spectrum(viz::Place::Tile, style, theme::accent()).into(),
        label: style.label(),
        on: style == p.viz_style,
        message: Message::Panel(Pnl::VizStyle(style)),
    });
    let shows = one_of(&NowShows::ALL, p.now_shows, NowShows::label, Set::NowShows);
    let mut playing = vec![
        setting("Now playing shows", "Under the cover, in the panel on the right.", shows),
        under("Spectrum", "Under the big cover, and in the full-screen view.", tiles(width, spectra.collect())),
        setting("Go wild when it's loud", format!("Loud parts make the spectrum burst, in Now playing and full screen.{}", if app.motion_on() { "" } else { " Not while motion is off." }), switch(app, p.viz_wild, Set::Wild)),
    ];
    if p.viz_wild {
        playing.push(fold(app, Fold::Bursts, "Fine-tune", "How easily it bursts, and how strong the colours get.", None));
    }
    if p.viz_wild && app.settings.shows(Fold::Bursts) {
        let easily = slider(p.wild_sensitivity / 2.0, percent(p.wild_sensitivity), |v| Set::WildSensitivity(v * 2.0));
        let easily = setting("How easily it bursts", "Low: only the very loudest parts. High: nearly every song.", easily);
        let colours = slider(p.wild_colours / 2.0, percent(p.wild_colours), |v| Set::WildColours(v * 2.0));
        playing.extend(folded(app, Fold::Bursts, vec![easily, setting("Sharper colours", "How strong the colours get in a burst.", colours)]));
    }

    let seconds = |every| match every {
        15 => "15 s",
        30 => "30 s",
        60 => "60 s",
        _ => "Never",
    };
    let behind = if !p.performance.visuals() {
        "Off for now: Performance is set to Low."
    } else if !app.motion_on() {
        "Off for now: motion is off."
    } else {
        "In place of the moving colours. More work for the computer."
    };
    let mut milk = vec![setting("Behind the whole app", behind, switch(app, p.milk.behind, |on| Set::Milk(Mlk::Behind(on))))];
    if p.milk.behind {
        milk.push(setting("Strength", "How clearly you see it behind the app.", slider(p.milk.strength, percent(p.milk.strength), |v| Set::Milk(Mlk::Strength(v)))));
    }
    milk.push(setting("Colours from MilkDrop", "While you see it, the app's buttons, highlights and background take its colours.", switch(app, p.milk.colours, |on| Set::Milk(Mlk::Colours(on)))));
    let sharp = match p.milk.sharpness {
        Sharpness::Auto => "Goes with the Performance setting: soft, and easy on the computer.",
        Sharpness::P360 | Sharpness::P720 => "Sharper is more work for the graphics card.",
        Sharpness::P1080 | Sharpness::P1440 => "Sharp. Needs a good graphics card. Never more than the window has.",
        Sharpness::Screen => "Every pixel of the window: the sharpest, and the most work.",
    };
    let rate = match p.milk.frame_rate {
        FrameRate::Auto => "As the other visualisers. Behind the app 30, which is easier on the computer.",
        FrameRate::Thirty => "Easy on the computer and the battery.",
        FrameRate::Sixty => "Smooth on most screens.",
        FrameRate::OneTwenty => "For fast screens. Twice the work of 60.",
        FrameRate::Screen => "As many as your screen shows: the smoothest, and the most work.",
    };
    milk.extend([
        setting("Your own presets", "Put .milk files in the folder that opens.", action("Open folder", Message::Milk(Mlk::Folder))),
        fold(app, Fold::Milk, "Fine-tune", "How sharp and smooth it is, and when presets change.", None),
    ]);
    if app.settings.shows(Fold::Milk) {
        milk.extend(folded(app, Fold::Milk, vec![
        setting("MilkDrop resolution", sharp, one_of(&Sharpness::ALL, p.milk.sharpness, Sharpness::label, |s| Set::Milk(Mlk::Sharpness(s)))),
        setting("MilkDrop frames per second", rate, one_of(&FrameRate::ALL, p.milk.frame_rate, FrameRate::label, |rate| Set::Milk(Mlk::FrameRate(rate)))),
        setting("Change presets", "By themselves, while music plays.", one_of(&EVERY, p.milk.every, seconds, |every| Set::Milk(Mlk::Every(every)))),
        setting("Shuffle presets", "Otherwise one after the other, as in the library.", switch(app, p.milk.shuffle, |on| Set::Milk(Mlk::Shuffle(on)))),
        ]));
    }

    let pulse = if p.performance.visuals() { "The background swells and glows with the bass." } else { "Off for now: Performance is set to Low." };
    let reaction = match p.viz_reaction {
        Reaction::Calm => "A little behind the music, and never jumpy.",
        Reaction::Normal => "Follows the music as you hear it.",
        Reaction::Lively => "Leans into every hit.",
        Reaction::Custom => "As lively as you like, with the slider below.",
    };
    // With motion off they are calm whatever is chosen here.
    let still = if app.motion_on() { "" } else { " Motion is off, so they stay calm." };
    let mut music = vec![
        setting("Sensitivity", "How high they rise for the same music.", slider(p.viz_sensitivity / 2.0, percent(p.viz_sensitivity), |v| Set::Sensitivity(v * 2.0))),
        setting("Light on the background", "How strongly the music colours the window behind the app.", slider(p.viz_light / 2.0, percent(p.viz_light), |v| Set::MusicLight(v * 2.0))),
        setting("Reaction", format!("{reaction}{still}"), one_of(&Reaction::ALL, p.viz_reaction, Reaction::label, Set::Reaction)),
    ];
    if p.viz_reaction == Reaction::Custom {
        let word = match p.viz_lively {
            l if l < 0.5 => "Calm",
            l if l < 1.5 => "Normal",
            l if l < 2.5 => "Lively",
            _ => "Wild",
        };
        music.push(setting("How lively", "From calm to far past Lively.", slider(p.viz_lively / Liveliness::MOST, word.into(), |v| Set::Lively(v * Liveliness::MOST))));
    }
    music.push(setting("Pulse with the bass", pulse, switch(app, p.pulse, Set::Pulse)));
    if p.pulse {
        music.push(setting("Bass pulse", "How hard it hits, from not at all to really wild.", slider(p.pulse_strength / 2.0, percent(p.pulse_strength), |v| Set::PulseStrength(v * 2.0))));
    }
    music.push(fold(app, Fold::Lights, "Fine-tune", "Where the bass is, how they light up, and colours that move.", None));
    if app.settings.shows(Fold::Lights) {
        let mut lights = vec![
            setting("Bass", "In the middle, or on the left with the treble on the right.", one_of(&BassAt::ALL, p.visualiser_bass, BassAt::label, Set::Bass)),
        setting("Light up with the beat", "Tips brighten and the glow widens, gently.", switch(app, p.viz_beat, Set::BeatLight)),
        setting("Light up when they're high", format!("The tall ones shine brighter.{still}"), switch(app, p.viz_light_high, Set::LightHigh)),
        setting("Light up with the bass", format!("They flare with every deep note, most where the bass is.{still}"), switch(app, p.viz_light_bass, Set::LightBass)),
        setting("Colours that move", "They drift a little with the bass, the treble and the time.", switch(app, p.viz_colours, Set::MovingColours)),
        ];
        if p.viz_light_high || p.viz_light_bass {
            lights.push(setting("How bright", "How strongly they light up. Blurred behind the app it stays softer.", slider(p.viz_light_up / 2.0, percent(p.viz_light_up), |v| Set::LightUp(v * 2.0))));
        }
        music.extend(folded(app, Fold::Lights, lights));
    }
    let rate = match p.frame_rate {
        FrameRate::Auto => "60, or 30 in the background and when the computer is busy.",
        FrameRate::Thirty => "Easy on the computer and the battery.",
        FrameRate::Sixty => "Smooth on most screens.",
        FrameRate::OneTwenty => "For fast screens. Twice the work of 60.",
        FrameRate::Screen => "As many as your screen shows: the smoothest, and the most work.",
    };
    // More than the screen shows would only be work.
    let most = match (p.frame_rate, app.screen_rate()) {
        (FrameRate::Sixty | FrameRate::OneTwenty | FrameRate::Screen, Some(most)) => format!(" Your screen shows {most:.0} at most."),
        _ => String::new(),
    };
    let now = live::rate().map(|rate| format!(" Right now: {rate:.0}.")).unwrap_or_default();
    let smooth = vec![setting("Frames per second", format!("{rate}{most}{now}"), one_of(&FrameRate::ALL, p.frame_rate, FrameRate::label, Set::FrameRate))];
    column![section("In the player bar and behind the app", bar), section("With the music", music), section("In Now Playing", playing), section("MilkDrop", milk), section("How smooth", smooth)]
}
