//! Pages: Home, Liked Songs, Settings, onboarding.
use super::{icon, icon_filled, tracklist, BOLD, SEMIBOLD};
use crate::app::{App, Message, Page};
use crate::prefs::{CoverChange, CoverStyle, Look, Motion, Performance, SeekStyle, Visualiser, VizStyle};
use crate::ui::icons::Icon;
use crate::ui::theme;
use iced::widget::{button, column, container, row, scrollable, text, text_input, Space};
use iced::{Alignment, Background, Border, Color, Element, Length};
use spotidwid_core::auth::Kind;

/// Page padding: Spotify-like, a little tighter at the top.
const HEADER: iced::Padding = iced::Padding { top: 20.0, right: 24.0, bottom: 16.0, left: 24.0 };

fn header<'a>(eyebrow: &'a str, title: String, subtitle: String) -> Element<'a, Message> {
    column![
        text(eyebrow).size(theme::T_CAPTION).color(theme::FAINT).font(SEMIBOLD),
        text(title).size(theme::T_TITLE).font(BOLD),
        text(subtitle).size(theme::T_BODY).color(theme::DIM)
    ]
    .spacing(2)
    .into()
}

fn play_pill<'a>(label: &'a str, message: Option<Message>) -> Element<'a, Message> {
    let mut b = button(row![icon_filled(Icon::Play, 14.0, Color::WHITE), text(label).size(theme::T_LABEL).font(SEMIBOLD)].spacing(theme::S2).align_y(Alignment::Center))
        .padding([theme::S2, theme::S4 + 2.0])
        .style(theme::pill(theme::accent()));
    if let Some(m) = message {
        b = b.on_press(m);
    }
    b.into()
}

pub fn home(app: &App) -> Element<'_, Message> {
    let hour = chrono_hour();
    let greeting = match hour {
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        _ => "Good evening",
    };
    let title = match &app.user_name {
        Some(n) => format!("{greeting}, {n}"),
        None => greeting.to_string(),
    };
    let top = row![
        header("HOME", title, "Jump back in: what you played recently.".into()),
        Space::new().width(Length::Fill),
        play_pill("Play", (!app.home.items.is_empty()).then_some(Message::PlayRow(Page::Home, 0))),
    ]
    .align_y(Alignment::End);
    let tiles = container(super::browse::home_tiles()).padding(iced::Padding { top: 0.0, ..HEADER });
    column![container(top).padding(HEADER), tiles, tracklist::list(app, Page::Home, &app.home)].into()
}

fn step<'a>(n: u32, done: bool, title: &'a str, body: Element<'a, Message>) -> Element<'a, Message> {
    let badge = container(if done { icon(Icon::Check, 14.0, Color::WHITE) } else { text(n).size(13).font(BOLD).into() })
        .center(28)
        .style(move |_| container::Style {
            background: Some(Background::Color(if done { theme::accent() } else { theme::active() })),
            border: Border { radius: 14.0.into(), ..Border::default() },
            text_color: Some(theme::TEXT),
            ..container::Style::default()
        });
    row![badge, column![text(title).size(theme::T_HEADING).font(SEMIBOLD), body].spacing(theme::S2).width(Length::Fill)].spacing(16).into()
}

pub fn onboarding(app: &App) -> Element<'_, Message> {
    let a = &app.auth;
    let client = column![
        text(format!("Create an app in the Spotify developer dashboard, add the redirect URI {} and paste its Client ID here.", a.redirect_uri)).size(13).color(theme::DIM),
        row![
            text_input("32-character Client ID", &app.client_id_input).on_input(Message::ClientId).on_submit(Message::SaveClientId).padding(10).style(theme::input),
            button(text("Save").size(14)).padding([10, 18]).style(theme::ghost).on_press(Message::SaveClientId),
        ]
        .spacing(8),
        button(text("Open the developer dashboard").size(13)).padding(0).style(|_, _| button::Style { text_color: theme::accent(), ..Default::default() }).on_press(Message::OpenUrl("https://developer.spotify.com/dashboard".into())),
    ]
    .spacing(10);
    let sign_in = column![
        text("Your library, playlists and search use your own Client ID.").size(13).color(theme::DIM),
        button(text("Sign in to Spotify").size(14)).padding([10, 18]).style(theme::pill(theme::accent())).on_press_maybe((a.client_id_valid && !a.web && app.busy.is_none()).then_some(Message::SignIn(Kind::Web))),
    ]
    .spacing(10);
    let playback = column![
        text("Spotidwid plays Spotify's own streams on this computer (Premium needed).").size(13).color(theme::DIM),
        button(text("Set up playback here").size(14)).padding([10, 18]).style(theme::pill(theme::accent())).on_press_maybe((!a.playback && app.busy.is_none()).then_some(Message::SignIn(Kind::Playback))),
    ]
    .spacing(10);
    let mut card = column![
        row![iced::widget::svg(crate::ui::icons::LOGO.clone()).width(44).height(44), column![text("Welcome to Spotidwid").size(26).font(BOLD), text("Three steps and the music starts.").size(14).color(theme::DIM)].spacing(2)].spacing(16).align_y(Alignment::Center),
        step(1, a.client_id_valid, "Your Spotify app", client.into()),
        step(2, a.web, "Sign in", sign_in.into()),
        step(3, a.playback, "Playback", playback.into()),
    ]
    .spacing(26)
    .max_width(560);
    if let Some(busy) = app.busy {
        card = card.push(text(busy).size(13).color(theme::accent()));
    }
    scrollable(container(container(card).padding(32).style(theme::card)).center_x(Length::Fill).padding(40)).style(theme::scroll).into()
}

fn section<'a>(title: &'a str, rows: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    column![
        container(text(title).size(theme::T_SMALL).color(theme::FAINT).font(SEMIBOLD)).padding([0.0, theme::S1]),
        container(column(rows).spacing(0)).padding(theme::S1).style(|_| container::Style {
            background: (!theme::clean()).then(|| Background::Color(theme::well())),
            border: Border { radius: theme::RADIUS_SM.into(), width: if theme::clean() { 1.0 } else { 0.0 }, color: theme::border() },
            ..container::Style::default()
        })
    ]
    .spacing(theme::S2)
        .into()
}

pub(super) fn setting<'a>(label: &'a str, note: impl text::IntoFragment<'a>, control: Element<'a, Message>) -> Element<'a, Message> {
    row![column![text(label).size(theme::T_LABEL), text(note).size(theme::T_SMALL).color(theme::DIM)].spacing(2).width(Length::Fill), control]
        .spacing(theme::S4)
        .padding([theme::S2 + 2.0, theme::S3])
        .align_y(Alignment::Center)
        .into()
}

fn switch<'a>(app: &App, on: bool, f: fn(bool) -> Message) -> Element<'a, Message> {
    crate::ui::switch::switch(on, app.motion_on()).on_toggle(f).into()
}

/// An Apple-style segmented control; the chosen option sits on a quiet
/// frosted pill (a raised flat pill in Clean).
pub fn segmented<'a>(key: &str, options: Vec<(&'static str, Message)>, selected: usize) -> Element<'a, Message> {
    let buttons = options.into_iter().enumerate().map(|(i, (label, message))| {
        let on = i == selected;
        button(text(label).size(theme::T_BODY).font(if on { SEMIBOLD } else { iced::Font::DEFAULT }))
            .padding([5.0, theme::S3])
            .style(move |_, status| button::Style {
                background: (!on && matches!(status, button::Status::Hovered)).then_some(Background::Color(theme::hover())),
                text_color: if on { theme::TEXT } else { theme::DIM },
                border: Border { radius: 7.0.into(), ..Border::default() },
                ..button::Style::default()
            })
            .on_press(message)
            .into()
    });
    // One pill behind the chosen option, gliding to the next one chosen.
    let pill = crate::gfx::glass::glass(super::key_of(key), super::bead_mode(7.0, false), super::scene(), Space::new().width(Length::Fill).height(Length::Fill)).shadow(0.0);
    let options = crate::ui::glide::glide(pill, row(buttons).spacing(2), selected, super::motion());
    container(options).padding(2).style(theme::rounded(9.0, theme::well())).into()
}

pub fn settings(app: &App) -> Element<'_, Message> {
    let s = app.core.settings();
    let motion_note = if app.reduced_motion_os && app.prefs.motion == Motion::System {
        "Off for now: your system asks for reduced motion. Choose On to animate anyway."
    } else {
        "Springs, gliding selectors and the flowing gradient. System follows your computer's setting."
    };
    let body = column![
        header("SETTINGS", "Settings".into(), format!("Spotidwid {} (native)", env!("CARGO_PKG_VERSION"))),
        section(
            "Look and feel",
            vec![
                setting("Look", "Glass: translucent panels over the album gradient. Clean: flat, opaque and quiet.", segmented(
                    "seg-look",
                    Look::ALL.iter().map(|l| (l.label(), Message::SetLook(*l))).collect(),
                    Look::ALL.iter().position(|l| *l == app.prefs.look).unwrap_or(0)
                )),
                setting("Performance", "Low turns off blur, drift and the ambient visualisers. Rich adds blur detail and 60 fps.", segmented(
                    "seg-performance",
                    Performance::ALL.iter().map(|p| (p.label(), Message::SetPerformance(*p))).collect(),
                    Performance::ALL.iter().position(|p| *p == app.prefs.performance).unwrap_or(1)
                )),
                setting("Motion", motion_note, segmented(
                    "seg-motion",
                    Motion::ALL.iter().map(|m| (m.label(), Message::SetMotion(*m))).collect(),
                    Motion::ALL.iter().position(|m| *m == app.prefs.motion).unwrap_or(0)
                )),
                setting(
                    "Seek bar",
                    "The song's waveform in the player, or a plain line. Right-click the seek bar to switch.",
                    segmented(
                        "seg-seek",
                        SeekStyle::ALL.iter().map(|s| (s.label(), Message::SetSeekStyle(*s))).collect(),
                        SeekStyle::ALL.iter().position(|s| *s == app.prefs.seek_style).unwrap_or(0)
                    )
                ),
                setting(
                    "Visualiser",
                    "A liquid surface that moves with the music: behind the player bar, over it, or both. Drawn only while music plays.",
                    segmented(
                        "seg-visualiser",
                        Visualiser::ALL.iter().map(|v| (v.label(), Message::SetVisualiser(*v))).collect(),
                        Visualiser::ALL.iter().position(|v| *v == app.prefs.visualiser).unwrap_or(1)
                    )
                ),
                setting(
                    "Spectrum style",
                    "The spectrum in the Now Playing panel and the full-screen view.",
                    segmented(
                        "seg-viz",
                        VizStyle::ALL.iter().map(|v| (v.label(), Message::Panel(crate::app::Pnl::VizStyle(*v)))).collect(),
                        VizStyle::ALL.iter().position(|v| *v == app.prefs.viz_style).unwrap_or(2)
                    )
                ),
                setting(
                    "Album cover",
                    "The big cover in the Now Playing panel and the full-screen view. Tilted turns it to the side over a glossy reflection, like an old iPod.",
                    segmented(
                        "seg-cover",
                        CoverStyle::ALL.iter().map(|c| (c.label(), Message::SetCoverStyle(*c))).collect(),
                        CoverStyle::ALL.iter().position(|c| *c == app.prefs.cover_style).unwrap_or(0)
                    )
                ),
                setting(
                    "Cover change",
                    "How the big cover moves on to the next song. Going back plays it the other way. Off when motion is off.",
                    segmented(
                        "seg-cover-change",
                        CoverChange::ALL.iter().map(|c| (c.label(), Message::SetCoverChange(*c))).collect(),
                        CoverChange::ALL.iter().position(|c| *c == app.prefs.cover_change).unwrap_or(0)
                    )
                ),
                setting("Use album colours", "Highlights, buttons, toggles and panels take the colour of the album that's playing.", switch(app, app.prefs.album_colors, Message::SetAlbumColors)),
                setting("Pulse with the bass", "The album gradient swells and glows with the music (Glass look, motion on).", switch(app, app.prefs.pulse, Message::SetPulse)),
            ]
        ),
        section("Playback engine", super::engine::rows(app)),
        section("Audio & EQ", super::eq::rows(app)),
        section(
            "Window",
            vec![
                setting("Close to the tray", "The close button hides Spotidwid; music keeps playing.", switch(app, s.close_to_tray, Message::SetCloseToTray)),
                setting("Song notifications", "When the song changes while Spotidwid is in the background.", switch(app, s.notifications, Message::SetNotifications)),
                setting(
                    "Collapse Your Library",
                    if cfg!(target_os = "macos") {
                        "Icons and covers only in the sidebar. It also folds in a narrow window with a panel open; ⌘B opens or folds it."
                    } else {
                        "Icons and covers only in the sidebar. It also folds in a narrow window with a panel open; Ctrl B opens or folds it."
                    },
                    switch(app, app.prefs.sidebar_collapsed, Message::SetSidebarCollapsed)
                ),
                setting(
                    "Pop-out player",
                    if cfg!(target_os = "macos") {
                        "A small window with the controls and the waveform; the queue and lyrics pull down from it. ⌘ Shift P opens or closes it."
                    } else {
                        "A small window with the controls and the waveform; the queue and lyrics pull down from it. Ctrl Shift P opens or closes it."
                    },
                    button(text(if app.widget.id.is_some() { "Close" } else { "Open" }).size(theme::T_BODY))
                        .padding([6.0, theme::S3])
                        .style(theme::ghost)
                        .on_press(Message::Widget(crate::app::Wgt::Toggle))
                        .into()
                ),
                setting(
                    "Keyboard shortcuts",
                    "Press ? anywhere to see them all.",
                    button(text("Show").size(theme::T_BODY)).padding([6.0, theme::S3]).style(theme::ghost).on_press(Message::Shortcuts(true)).into()
                ),
            ]
        ),
        section(
            "Mini player",
            vec![
                setting("Winamp skin (.wsz)", super::mini::skin_note(app), super::mini::skin_controls(app)),
                setting(
                    "Mini player",
                    "A small Winamp-style player that stays on top (Ctrl M). Thousands of classic skins are free at the Winamp Skin Museum (skins.webamp.org): download a .wsz and choose it above.",
                    super::mini::open_button()
                ),
            ]
        ),
        section(
            "Account",
            vec![setting(
                "Spotify",
                if app.auth.web { "Signed in. Refresh tokens are kept in the system keyring." } else { "Not signed in." },
                crate::ui::hold::hold("Sign out", Message::SignOut).danger(true).into()
            )]
        ),
    ]
    .spacing(theme::S5)
    .padding(HEADER)
    .max_width(760);
    let list = scrollable(body).id(Page::Settings.scroll_id()).on_scroll(|v| Message::Scrolled(Page::Settings, v)).style(theme::scroll);
    crate::ui::bounce::bounce(list, app.motion_on()).into()
}

fn chrono_hour() -> u32 {
    use chrono::Timelike;
    chrono::Local::now().hour()
}
