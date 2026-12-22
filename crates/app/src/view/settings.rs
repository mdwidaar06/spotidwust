//! Settings, in tabs. Themes come first, one click each; the single styles
//! behind them show what they look like, and the finer settings are folded
//! away until asked for.
use super::choice::{even_rows, grid, segmented_in, tiles, Tile};
use super::{icon, viz, BOLD, SEMIBOLD};
use crate::app::panel::{LyricsGeom, Surface};
use crate::app::settings::{LyricsFrom, Set, Tab};
use crate::app::{App, Message, Page, Pnl};
use crate::gfx::glass::{self, Mode, Scene};
use crate::prefs::{
    Background, BassAt, ColorSource, CoverChange, CoverStyle, GradientColors, Look, LyricsAlign, LyricsMotion, LyricsSize, Motion, Performance, Prefs, SeekStyle, Styles, Typeface, Visualiser,
    VisualiserStyle, VizStyle, PRESETS, SWATCHES,
};
use crate::ui::icons::Icon;
use crate::ui::{lyric, theme, typeface};
use iced::font::Weight;
use iced::widget::{button, column, container, responsive, row, scrollable, space, stack, text, text_input, Space};
use iced::{Alignment, Border, Color, Element, Font, Length, Padding};
use spotidwid_core::lyrics::{Line, Lyrics, LEAD_MS};
use std::sync::LazyLock;

const PAGE: Padding = Padding { top: 20.0, right: 24.0, bottom: 16.0, left: 24.0 };
/// The widest the page's column gets.
const COLUMN: f32 = 760.0;
/// The narrowest a theme's card gets, and the space between them.
const CARD: f32 = 150.0;
const CARD_GAP: f32 = theme::S3;
/// The inner width of a row with tiles, from the column's.
const ROW_SIDES: f32 = (theme::S1 + theme::S3) * 2.0;

pub fn settings(app: &App) -> Element<'_, Message> {
    responsive(move |size| page(app, (size.width - PAGE.left - PAGE.right).min(COLUMN))).into()
}

thread_local! {
    /// Whether the page is too narrow for a control beside its name.
    static STACKED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Narrower than this, a setting's control goes under its name.
const STACK_UNDER: f32 = 520.0;

fn page(app: &App, width: f32) -> Element<'_, Message> {
    STACKED.with(|s| s.set(width < STACK_UNDER));
    let tab = app.settings.tab;
    let tabs = one_of(&Tab::ALL, tab, Tab::label, Set::Tab);
    let body = match tab {
        Tab::Look => look(app, width),
        Tab::Player => player(app, width),
        Tab::Lyrics => lyrics(app, width),
        Tab::Sound => column![section("Playback engine", super::engine::rows(app)), section("Equalizer", super::eq::rows(app))],
        Tab::App => app_tab(app),
    };
    let head = container(column![text("Settings").size(theme::T_TITLE).font(BOLD), tabs].spacing(theme::S3)).padding(Padding { bottom: theme::S4, ..PAGE });
    let body = container(body.spacing(theme::S5).max_width(COLUMN)).padding(Padding { top: theme::S1, bottom: PAGE.bottom + super::foot(), ..PAGE });
    let list = scrollable(body).id(Page::Settings.scroll_id()).on_scroll(|v| Message::Scrolled(Page::Settings, v)).width(Length::Fill).height(Length::Fill).style(theme::scroll);
    column![head, crate::ui::bounce::bounce(list, app.motion_on())].into()
}

// --- The tabs -----------------------------------------------------------------------

fn look(app: &App, width: f32) -> iced::widget::Column<'_, Message> {
    let p = &app.prefs;
    let surprise = button(row![icon(Icon::Sparkles, 14.0, theme::DIM), text("Surprise me").size(theme::T_SMALL)].spacing(theme::S1 + 2.0).align_y(Alignment::Center))
        .padding([4.0, theme::S3])
        .style(theme::ghost)
        .on_press(Set::Surprise.into());
    let themes = column![
        row![heading("Themes"), space::horizontal(), surprise].align_y(Alignment::Center),
        gallery(app, width),
        remark("A theme changes the styles below and those for the player and the lyrics. Your colours and sound stay as they are."),
    ]
    .spacing(theme::S3);

    let custom = p.color_source == ColorSource::Custom;
    let mut own = vec![
        setting("Surfaces", surfaces_note(p.look), one_of(&Look::ALL, p.look, Look::label, Set::Look)),
        setting("Font", "Other scripts use your computer's font.", fonts(p.typeface)),
        setting("Background", "How the colours behind the window move.", one_of(&Background::ALL, p.background, Background::label, Set::Background)),
        setting("Pulse with the bass", "The background swells and glows with the music.", switch(app, p.pulse, Set::Pulse)),
        setting("Colours from", "The cover of the song playing, or one you choose.", one_of(&ColorSource::ALL, p.color_source, ColorSource::label, Set::ColorSource)),
    ];
    if custom {
        own.push(setting("Your colour", "Pick one, or type a code like #1ed760.", swatches(app)));
    }
    own.push(fold(app));
    if app.settings.fine {
        own.extend(fine(app, custom));
    }
    column![themes, section("Make it yours", own)]
}

/// The rows most people never need.
fn fine(app: &App, custom: bool) -> Vec<Element<'_, Message>> {
    let p = &app.prefs;
    let mut rows = vec![setting(
        "Gradient colours",
        "How many colours the background mixes. Auto takes what the cover has.",
        one_of(&GradientColors::ALL, p.gradient_colors, GradientColors::label, Set::GradientColors),
    )];
    if !custom && p.look != Look::Material {
        rows.push(setting("Album colours on buttons", "Highlights and switches take the cover's colour too.", switch(app, p.album_colors, Set::AlbumColors)));
    }
    rows.push(setting("Colour strength", "How strongly the background colours the window.", slider(p.color_strength, format!("{:.0}%", p.color_strength * 100.0), Set::ColorStrength)));
    if p.look.floats() {
        rows.push(setting("Blur", "How soft things look through menus and the player bar.", slider(p.blur, format!("{:.0}%", p.blur * 200.0), Set::Blur)));
    }
    rows.push(setting("Panel opacity", "How solid the panels are.", slider((p.panel_opacity - 0.15) / 0.8, format!("{:.0}%", p.panel_opacity * 100.0), |v| Set::PanelOpacity(0.15 + v * 0.8))));
    rows.push(setting("Flow speed", "How fast the background moves. All the way left holds it still.", slider(p.flow_speed / 2.0, format!("{:.0}%", p.flow_speed * 100.0), |v| Set::FlowSpeed(v * 2.0))));
    rows
}

fn player(app: &App, width: f32) -> iced::widget::Column<'_, Message> {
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

fn lyrics(app: &App, width: f32) -> iced::widget::Column<'_, Message> {
    let p = &app.prefs;
    let focus = if p.performance == Performance::Low { "Off for now: Performance is set to Low." } else { "Blurs the lines that aren't being sung." };
    let preview = container(sample(app, width - theme::S1 * 2.0)).padding(theme::S1).style(theme::well_box);
    let style = vec![
        setting("Movement", movement_note(p.lyrics_motion), one_of(&LyricsMotion::ALL, p.lyrics_motion, LyricsMotion::label, Set::LyricsMotion)),
        setting("Size", "", one_of(&LyricsSize::ALL, p.lyrics_size, LyricsSize::label, Set::LyricsSize)),
        setting("Alignment", "", one_of(&LyricsAlign::ALL, p.lyrics_align, LyricsAlign::label, Set::LyricsAlign)),
        setting("Soft focus", focus, switch(app, p.lyrics_blur, Set::LyricsBlur)),
    ];
    let from = LyricsFrom::saved(&app.core.settings().lyrics_source);
    let source = vec![setting("Look for them on", "Auto asks Spotify, then LRCLIB, a free library of lyrics.", one_of(&LyricsFrom::ALL, from, LyricsFrom::label, Set::LyricsFrom))];
    let source = column![section("Source", source), remark("Words light up one by one only when the lyrics say when each is sung. Otherwise the whole line does.")].spacing(theme::S2);
    column![column![preview, section("Style", style)].spacing(theme::S4), source]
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
        clock: lyric::Clock { ms: app.settings.sample.ms, at: app.settings.sample.since, playing: app.visible, end: u32::MAX },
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

fn app_tab(app: &App) -> iced::widget::Column<'_, Message> {
    let s = app.core.settings();
    let keys = |mac: &'static str, other: &'static str| if cfg!(target_os = "macos") { mac } else { other };
    let window = vec![
        setting("Close to the tray", "The close button hides Spotidwid and the music keeps playing.", switch(app, s.close_to_tray, Set::CloseToTray)),
        setting("Song notifications", "When the song changes while Spotidwid is in the background.", switch(app, s.notifications, Set::Notifications)),
        setting(
            "Collapse Your Library",
            keys("Icons and covers only. ⌘B opens or folds it.", "Icons and covers only. Ctrl B opens or folds it."),
            switch(app, app.prefs.sidebar_collapsed, Set::SidebarCollapsed),
        ),
    ];
    let small = vec![
        setting(
            "Pop-out player",
            keys("A small window with the queue and lyrics in a drawer (⌘ Shift P).", "A small window with the queue and lyrics in a drawer (Ctrl Shift P)."),
            action(if app.widget.id.is_some() { "Close" } else { "Open" }, Message::Widget(crate::app::Wgt::Toggle)),
        ),
        setting("Winamp player", keys("The classic, always on top (⌘M).", "The classic, always on top (Ctrl M)."), super::mini::open_button()),
        setting("Winamp skin", super::mini::skin_note(app), super::mini::skin_controls(app)),
    ];
    let p = &app.prefs;
    let motion_note = if app.reduced_motion_os && p.motion == Motion::System { "Off for now: your computer asks for less motion." } else { "Springs and glides. System follows your computer." };
    let smooth = vec![
        setting("Motion", motion_note, one_of(&Motion::ALL, p.motion, Motion::label, Set::Motion)),
        setting("Performance", "Low stops blur and moving colour. Rich is the smoothest.", one_of(&Performance::ALL, p.performance, Performance::label, Set::Performance)),
    ];
    let account = if app.auth.web { "Signed in. Your sign-in is kept in the system keyring." } else { "Not signed in." };
    let about = vec![
        setting("Spotify", account, crate::ui::hold::hold("Sign out", Message::SignOut).danger(true).into()),
        setting("Keyboard shortcuts", "Press ? anywhere to see them all.", action("Show", Message::Shortcuts(true))),
        setting("Version", concat!("Spotidwid ", env!("CARGO_PKG_VERSION")), Space::new().into()),
    ];
    column![section("Window", window), section("Motion and performance", smooth), section("Small players", small), section("About", about)]
}

// --- Rows ----------------------------------------------------------------------------

fn heading<'a>(title: &'a str) -> Element<'a, Message> {
    container(text(title).size(theme::T_SMALL).color(theme::DIM).font(SEMIBOLD)).padding([0.0, theme::S1]).into()
}

/// A remark under a section.
fn remark<'a>(words: &'a str) -> Element<'a, Message> {
    container(text(words).size(theme::T_SMALL).color(theme::DIM)).padding([0.0, theme::S1]).into()
}

fn section<'a>(title: &'a str, rows: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    column![heading(title), container(column(rows)).padding(theme::S1).width(Length::Fill).style(theme::well_box)].spacing(theme::S2).into()
}

fn title<'a>(label: &'a str, note: impl text::IntoFragment<'a>) -> iced::widget::Column<'a, Message> {
    let note = note.into_fragment();
    let mut title = column![text(label).size(theme::T_LABEL)].spacing(2).width(Length::Fill);
    if !note.is_empty() {
        title = title.push(text(note).size(theme::T_SMALL).color(theme::DIM));
    }
    title
}

/// A setting: its name and what it does, with the control beside them.
pub(super) fn setting<'a>(label: &'a str, note: impl text::IntoFragment<'a>, control: Element<'a, Message>) -> Element<'a, Message> {
    if STACKED.with(|s| s.get()) {
        return column![title(label, note), control].spacing(theme::S2).padding([theme::S2 + 2.0, theme::S3]).into();
    }
    row![title(label, note), control].spacing(theme::S4).padding([theme::S2 + 2.0, theme::S3]).align_y(Alignment::Center).into()
}

/// The same with a wide control, on lines of its own under them.
fn under<'a>(label: &'a str, note: &'a str, control: Element<'a, Message>) -> Element<'a, Message> {
    column![title(label, note), control].spacing(theme::S2 + 2.0).padding([theme::S2 + 2.0, theme::S3]).into()
}

/// A segmented control with all of `options`.
fn one_of<'a, T: Copy + PartialEq>(options: &[T], chosen: T, label: fn(T) -> &'static str, set: fn(T) -> Set) -> Element<'a, Message> {
    segments(options, chosen, |o| (label(o), if o == chosen { SEMIBOLD } else { Font::DEFAULT }), set)
}

/// The same with each option's own font; closer together in a narrow page.
fn segments<'a, T: Copy + PartialEq>(options: &[T], chosen: T, name: impl Fn(T) -> (&'static str, Font), set: fn(T) -> Set) -> Element<'a, Message> {
    let named = options.iter().map(|o| {
        let (label, font) = name(*o);
        (label, font, set(*o).into())
    });
    segmented_in(named.collect(), options.iter().position(|o| *o == chosen).unwrap_or(0), if STACKED.with(|s| s.get()) { theme::S2 } else { theme::S3 })
}

/// The typefaces, each named in itself.
fn fonts<'a>(chosen: Typeface) -> Element<'a, Message> {
    segments(&Typeface::ALL, chosen, |face| (face.label(), typeface::sample(face, if face == chosen { Weight::Semibold } else { Weight::Normal })), Set::Typeface)
}

fn switch<'a>(app: &App, on: bool, set: fn(bool) -> Set) -> Element<'a, Message> {
    crate::ui::switch::switch(on, app.motion_on()).on_toggle(move |on| set(on).into()).into()
}

/// `value` is 0..1 along the track, `label` the reading.
fn slider<'a>(value: f32, label: String, set: fn(f32) -> Set) -> Element<'a, Message> {
    let track = crate::ui::slider::slider(value.clamp(0.0, 1.0), move |v| set(v).into()).on_release(|_| Set::Save.into()).width(180).height(16.0).color(theme::accent());
    row![track, text(label).size(theme::T_SMALL).color(theme::DIM).width(44).align_x(iced::alignment::Horizontal::Right)]
        .spacing(theme::S2)
        .align_y(Alignment::Center)
        .into()
}

fn action<'a>(label: &'a str, message: Message) -> Element<'a, Message> {
    button(text(label).size(theme::T_BODY)).padding([6.0, theme::S3]).style(theme::ghost).on_press(message).into()
}

/// Folds the fine-tuning rows out and in, with a way back to the standard
/// ones once they are changed.
fn fold(app: &App) -> Element<'_, Message> {
    let open = app.settings.fine;
    let arrow = icon(if open { Icon::ChevronDown } else { Icon::ChevronRight }, theme::ICON_ROW, theme::DIM);
    let label = row![arrow, title("Fine-tune", if open { "" } else { "Colour strength, blur, opacity and speed." })].spacing(theme::S2 + 2.0).align_y(Alignment::Center);
    let unfold = button(label).width(Length::Fill).padding([theme::S2 + 2.0, theme::S3]).style(theme::row_button(false)).on_press(Set::Fine(!open).into());
    let (now, start) = (&app.prefs, Prefs::default());
    let changed = (now.color_strength, now.blur, now.panel_opacity, now.flow_speed) != (start.color_strength, start.blur, start.panel_opacity, start.flow_speed);
    let mut line = row![unfold].align_y(Alignment::Center);
    if open && changed {
        line = line.push(container(action("Reset", Set::ResetFine.into())).padding([0.0, theme::S3]));
    }
    line.into()
}

fn surfaces_note(look: Look) -> &'static str {
    match look {
        Look::Glass => "Floating things bend what is under them.",
        Look::Acrylic => "Floating things are frosted, as in Windows.",
        Look::Material => "Round shapes in shades of the cover.",
        Look::Clean => "Flat panels and thin lines, no blur.",
    }
}

/// The swatches and a field for your own colour.
fn swatches(app: &App) -> Element<'_, Message> {
    let current = app.prefs.custom();
    let dots = SWATCHES.iter().map(|hex| {
        let c = spotidwid_core::color::Rgb::parse(hex).unwrap_or(spotidwid_core::color::Rgb::ROSE);
        let fill = Color::from_rgb8(c.0, c.1, c.2);
        let on = c == current;
        button(Space::new().width(18).height(18))
            .padding(0)
            .style(move |_, status| button::Style {
                background: Some(fill.into()),
                border: Border {
                    radius: 999.0.into(),
                    width: if on { 2.0 } else if matches!(status, button::Status::Hovered) { 1.5 } else { 0.0 },
                    color: if on { theme::TEXT } else { theme::with_alpha(theme::TEXT, 0.5) },
                },
                ..button::Style::default()
            })
            .on_press(Set::Color((*hex).to_string()).into())
            .into()
    });
    let typed = app.settings.colour.as_deref().unwrap_or(&app.prefs.custom_color);
    let field = text_input("#rrggbb", typed).on_input(|s| Set::ColorDraft(s).into()).padding([5.0, theme::S2]).size(theme::T_SMALL).width(84).style(theme::input);
    column![row(dots).spacing(6).align_y(Alignment::Center), field].spacing(theme::S2).align_x(Alignment::End).into()
}

/// The loudness of some song, for the seek bars in the tiles.
static WAVE: LazyLock<Vec<f32>> = LazyLock::new(|| {
    (0..240)
        .map(|i| {
            let x = i as f32 / 240.0;
            // Verses and choruses, with a beat in them.
            let part = 0.45 + 0.4 * (x * 14.0).sin().max(-0.4);
            let beat = 0.62 + 0.38 * (i as f32 * 1.9 + (i as f32 * 0.37).sin() * 2.0).sin().abs();
            (part * beat * (x * 18.0).min(1.0) * ((1.0 - x) * 12.0).min(1.0)).clamp(0.05, 1.0)
        })
        .collect()
});

// --- Themes ------------------------------------------------------------------------------

fn gallery(app: &App, width: f32) -> Element<'_, Message> {
    let now = app.prefs.styles();
    let chosen = now.preset();
    let n = PRESETS.len() + 1;
    let per_row = even_rows(n, width, CARD, CARD_GAP);
    let card_width = (width - CARD_GAP * (per_row - 1) as f32) / per_row as f32;
    let presets = PRESETS.iter().enumerate().map(|(i, p)| card(app, Some(p.styles), p.name, p.note, chosen == Some(i), card_width));
    // Last, a mix of your own: the one in use, or the one a theme replaced.
    let mine = if chosen.is_none() { Some(now) } else { app.prefs.mine };
    let note = if mine.is_some() { "A mix of your own" } else { "Change a style to begin" };
    let own = card(app, mine, "Yours", note, chosen.is_none(), card_width);
    grid(presets.chain(std::iter::once(own)), per_row, CARD_GAP)
}

fn card<'a>(app: &'a App, styles: Option<Styles>, name: &'a str, note: &'a str, on: bool, width: f32) -> Element<'a, Message> {
    let inner = width - theme::S2 * 2.0;
    let height = (inner * 0.6).round();
    let picture: Element<'a, Message> = match &styles {
        Some(styles) => picture(app, styles, height),
        None => container(icon(Icon::Palette, 22.0, theme::FAINT)).center_x(Length::Fill).center_y(height).style(theme::rounded(PICTURE_RADIUS, theme::well())).into(),
    };
    // A theme goes by its own typeface.
    let named = styles.map_or(SEMIBOLD, |s| typeface::sample(s.typeface, Weight::Semibold));
    let names = column![
        text(name).size(theme::T_BODY).font(named).wrapping(text::Wrapping::None),
        text(note).size(theme::T_CAPTION).color(theme::DIM).wrapping(text::Wrapping::None),
    ]
    .spacing(1)
    .width(Length::Fill)
    .clip(true);
    let body = column![picture, container(names).padding([0.0, 2.0])].spacing(theme::S2).width(Length::Fill);
    button(body).padding(theme::S2).width(Length::Fill).style(theme::option(on)).on_press_maybe(styles.filter(|_| !on).map(|s| Set::Styles(s).into())).into()
}

const PICTURE_RADIUS: f32 = 6.0;

/// A theme in small, drawn large enough to tell at a glance: its real
/// backdrop, a corner of a panel with a cover on it, and the player bar with
/// its own shape, material and seek bar.
fn picture<'a>(app: &App, styles: &Styles, height: f32) -> Element<'a, Message> {
    let key = super::key_of(&format!("{styles:?}"));
    app.in_styles(styles, |scene| {
        let scene = Scene { viz: if styles.visualiser.on() { 0.9 } else { 0.0 }, level: 0.35, bass: 0.0, spectrum: *viz::SAMPLE, ..scene };
        let album = theme::key(scene.album);
        let look = scene.look;
        let edged = |fill: Color, radius: f32, rim: Color| {
            move |_: &iced::Theme| container::Style { border: Border { radius: radius.into(), width: if rim.a > 0.0 { 1.0 } else { 0.0 }, color: rim }, ..theme::rounded(radius, fill)(&theme::theme()) }
        };
        let line = |length: f32, alpha: f32| container(Space::new().width(length).height(3)).style(theme::rounded(1.5, theme::with_alpha(theme::TEXT, alpha)));

        // A corner of the page: a cover, a name, and a button in the look's shape.
        let cover = container(Space::new().width(30).height(30)).style(theme::rounded(theme::radius_cover() * 0.75, album));
        let button = container(Space::new().width(24).height(9)).style(theme::rounded(theme::radius_button().min(4.5), theme::accent()));
        let names = column![line(44.0, 0.85), line(28.0, 0.4), button].spacing(5);
        let panel_line = if look == Look::Material { Color::TRANSPARENT } else { theme::border() };
        let panel = container(row![cover, names].spacing(8).align_y(Alignment::Center))
            .padding(8)
            .width(Length::Fill)
            .height(Length::Fill)
            .clip(true)
            .style(edged(theme::surface(), theme::radius() * 0.5, panel_line));

        // The player bar: the play button and the theme's own seek bar.
        let ball = container(Space::new().width(12).height(12)).style(theme::rounded(if look == Look::Material { 4.0 } else { 6.0 }, album));
        let seek = crate::ui::slider::slider(0.42, |_| Message::Set(Set::Save)).wave(&WAVE, WAVE.len()).wave_style(styles.seek_style, true, false).height(styles.seek_style.height(true).min(14.0)).color(album);
        let (fill, rim, radius) = match look {
            Look::Glass => (Color::from_rgba(1.0, 1.0, 1.0, 0.16), Color::from_rgba(1.0, 1.0, 1.0, 0.5), 12.0),
            Look::Acrylic => (theme::with_alpha(theme::surface_strong(), 0.86), Color::from_rgba(1.0, 1.0, 1.0, 0.12), 3.0),
            Look::Material => (theme::tones().container, Color::TRANSPARENT, 12.0),
            Look::Clean => (theme::surface_strong(), theme::border(), 5.0),
        };
        let bar = container(row![ball, super::choice::still(seek)].spacing(7).align_y(Alignment::Center)).padding([0.0, 8.0]).height(24).center_y(24).width(Length::Fill).style(edged(fill, radius, rim));
        // Glass floats over the page; the others sit under it.
        let window: Element<'a, Message> = if look == Look::Glass {
            stack![panel, column![space::vertical(), container(bar).padding(Padding { bottom: 5.0, left: 7.0, right: 7.0, top: 0.0 })]].into()
        } else {
            column![panel, bar].spacing(4).into()
        };
        let window = container(window).padding(6).width(Length::Fill).height(height).clip(true);
        glass::glass(key, Mode::Picture { radius: PICTURE_RADIUS }, scene, window).shadow(0.0).into()
    })
}
