//! Pages: Home, Liked Songs, onboarding.
use super::{icon, icon_filled, BOLD, SEMIBOLD};
use crate::app::{App, Message, Page};
use crate::ui::icons::Icon;
use crate::ui::line::one_line;
use crate::ui::theme;
use iced::widget::{button, column, container, row, scrollable, text, text_input};
use iced::{Alignment, Background, Border, Element, Length};
use spotidwid_core::auth::Kind;

/// Page padding: Spotify-like, a little tighter at the top.
const HEADER: iced::Padding = iced::Padding { top: 20.0, right: 24.0, bottom: 16.0, left: 24.0 };

/// `short` is what the title comes down to where there is no room for all of it.
fn header<'a>(eyebrow: &'a str, title: String, short: &'a str, subtitle: String) -> Element<'a, Message> {
    column![
        text(eyebrow).size(theme::T_CAPTION).color(theme::dim()).font(SEMIBOLD),
        one_line(title).size(theme::T_TITLE).font(BOLD).or(short),
        one_line(subtitle).size(theme::T_BODY).color(theme::dim())
    ]
    .spacing(2)
    // In a narrow page the words are cut short, not the button beside them.
    .width(Length::Fill)
    .clip(true)
    .into()
}

/// The Play pill beside a page's title.
pub fn play_pill<'a>(playing: bool, message: Option<Message>) -> Element<'a, Message> {
    let (i, label) = if playing { (Icon::Pause, "Pause") } else { (Icon::Play, "Play") };
    button(row![icon_filled(i, 14.0, theme::on(theme::accent())), text(label).size(theme::T_LABEL).font(SEMIBOLD)].spacing(theme::S2).align_y(Alignment::Center))
        .padding([theme::S2, theme::S4 + 2.0])
        .style(theme::pill(theme::accent()))
        .on_press_maybe(message)
        .into()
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
    let playing = app.player.playing && app.context_is(Page::Home);
    let press = if playing { Some(Message::PlayPress) } else { (!app.home.items.is_empty()).then_some(Message::PlayRow(Page::Home, 0)) };
    let top = row![header("HOME", title, greeting, "Your mixes, what's new, and what you played recently.".into()), play_pill(playing, press)].spacing(theme::S3).align_y(Alignment::End);
    let tiles = container(super::browse::home_tiles()).padding(iced::Padding { top: 0.0, ..HEADER });
    super::browse::home(app, column![container(top).padding(HEADER), tiles].into())
}

fn step<'a>(n: u32, done: bool, title: &'a str, body: Element<'a, Message>) -> Element<'a, Message> {
    let badge = container(if done { icon(Icon::Check, 14.0, theme::on(theme::accent())) } else { text(n).size(13).font(BOLD).into() })
        .center(28)
        .style(move |_| container::Style {
            background: Some(Background::Color(if done { theme::accent() } else { theme::active() })),
            border: Border { radius: theme::round(14.0).into(), ..Border::default() },
            text_color: Some(theme::text()),
            ..container::Style::default()
        });
    row![badge, column![text(title).size(theme::T_HEADING).font(SEMIBOLD), body].spacing(theme::S2).width(Length::Fill)].spacing(16).into()
}

pub fn onboarding(app: &App) -> Element<'_, Message> {
    let a = &app.auth;
    let client = column![
        text(format!("Create an app in the Spotify developer dashboard, add the redirect URI {} and paste its Client ID here.", a.redirect_uri)).size(13).color(theme::dim()),
        row![
            text_input("32-character Client ID", &app.client_id_input).on_input(Message::ClientId).on_submit(Message::SaveClientId).padding(10).style(theme::input),
            button(text("Save").size(14)).padding([10, 18]).style(theme::ghost).on_press(Message::SaveClientId),
        ]
        .spacing(8),
        button(text("Open the developer dashboard").size(13)).padding(0).style(|_, _| button::Style { text_color: theme::accent(), ..Default::default() }).on_press(Message::OpenUrl("https://developer.spotify.com/dashboard".into())),
    ]
    .spacing(10);
    let sign_in = column![
        text("Your library, playlists and search use your own Client ID.").size(13).color(theme::dim()),
        button(text("Sign in to Spotify").size(14)).padding([10, 18]).style(theme::pill(theme::accent())).on_press_maybe((a.client_id_valid && !a.web && app.may_sign_in(Kind::Web)).then_some(Message::SignIn(Kind::Web))),
    ]
    .spacing(10);
    let playback = column![
        text("Spotidwid plays Spotify's own streams on this computer (Premium needed).").size(13).color(theme::dim()),
        button(text("Set up playback here").size(14)).padding([10, 18]).style(theme::pill(theme::accent())).on_press_maybe((!a.playback && app.may_sign_in(Kind::Playback)).then_some(Message::SignIn(Kind::Playback))),
    ]
    .spacing(10);
    let mut card = column![
        row![iced::widget::svg(crate::ui::icons::logo(crate::logo::chosen(), 88.0).0).width(44).height(44), column![text("Welcome to Spotidwid").size(26).font(BOLD), text("Three steps and the music starts.").size(14).color(theme::dim())].spacing(2)].spacing(16).align_y(Alignment::Center),
        step(1, a.client_id_valid, "Your Spotify app", client.into()),
        step(2, a.web, "Sign in", sign_in.into()),
        step(3, a.playback, "Playback", playback.into()),
    ]
    .spacing(26)
    .max_width(560);
    if let Some(busy) = app.busy {
        card = card.push(text(busy).size(13).color(theme::accent()));
    }
    let page = scrollable(container(super::rimmed("onboarding", container(card).padding(32).style(theme::card))).center_x(Length::Fill).padding(40)).style(theme::scroll).auto_scroll(true);
    crate::ui::bounce::bounce(page, app.motion_on()).into()
}

fn chrono_hour() -> u32 {
    use chrono::Timelike;
    chrono::Local::now().hour()
}
