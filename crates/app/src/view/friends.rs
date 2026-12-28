//! The friend activity panel: what the people you follow are listening to,
//! newest first, as in Spotify's desktop app.
use super::account::avatar;
use super::{icon, icon_button, tip_for, SEMIBOLD};
use crate::app::friends::{item_of, page_of, Fr};
use crate::app::{App, Jm, Message};
use crate::ui::icons::Icon;
use crate::ui::line::one_line;
use crate::ui::theme;
use iced::widget::{button, column, container, row, scrollable, stack, text, text_input, Space};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Padding};
use spotidwid_core::auth::Kind;
use spotidwid_core::friends::{self, Friend, Link};

/// Spotify's green, for "listening now".
const LIVE: Color = Color::from_rgb(0.118, 0.843, 0.376);
const AVATAR: f32 = 40.0;
/// The line under the list.
const NOTE: &str = "Unofficial Spotify feed, untested on real accounts";
const SERVICE_NOTE: &str = "Friend activity comes from Spotify's own service, not the public Web API, so it can stop working whenever Spotify changes it.";

fn m(f: Fr) -> Message {
    Message::Friends(f)
}

pub fn panel(app: &App) -> Element<'_, Message> {
    let ready = app.demo || app.auth.engine_ready;
    let refresh = ready.then(|| icon_button(Icon::RefreshCw, "Refresh", m(Fr::Refresh), false));
    let f = &app.friends;
    let body = if !ready {
        set_up(app)
    } else if !f.list.is_empty() {
        list(app)
    } else if let Some(e) = &f.error {
        let retry = button(text("Try again").size(theme::T_BODY)).padding([6.0, theme::S3]).style(theme::ghost).on_press(m(Fr::Refresh));
        state(
            Icon::CircleAlert,
            "Couldn't load friend activity",
            column![text(short(e)).size(theme::T_BODY).color(theme::dim()).align_x(Alignment::Center), text(SERVICE_NOTE).size(theme::T_SMALL).color(theme::faint()).align_x(Alignment::Center)]
                .spacing(theme::S2)
                .align_x(Alignment::Center)
                .into(),
            Some(retry.into()),
        )
    } else if f.loading || f.fetched.is_none() {
        state(Icon::Users, "Looking for your friends…", Space::new().into(), None)
    } else {
        state(
            Icon::Users,
            "No friend activity yet",
            text("When people you follow listen to music, it shows here. Spotify's own Friend Activity setting has to be on for them.").size(theme::T_BODY).color(theme::dim()).align_x(Alignment::Center).into(),
            None,
        )
    };
    let note = container(text(NOTE).size(theme::T_CAPTION).color(theme::dim())).padding(Padding { top: theme::S1, right: theme::S2, bottom: 2.0, left: theme::S2 });
    column![super::panel::header("Friends and Jams", refresh)].push((ready || app.auth.playback).then(|| jam(app))).push(container(body).height(Length::Fill)).push(note).into()
}

/// The Jam that's on, or a way to start one and a place for a link to another.
fn jam(app: &App) -> Element<'_, Message> {
    let j = &app.jam;
    let small = |words: String, color: Color| text(words).size(theme::T_SMALL).color(color);
    let body = if let Some(on) = &j.on {
        let name = match (on.own, on.host.is_empty()) {
            (true, _) => "Your Jam".to_string(),
            (false, true) => "You're in a Jam".to_string(),
            (false, false) => format!("{}'s Jam", on.host),
        };
        let how = match (on.own, on.silent, on.paused_here) {
            (true, ..) if on.members.len() < 2 => "Send the link to those who should hear it too.",
            (true, ..) => "They hear what you play.",
            _ if on.stuck => "This song can't be played here. It goes on with the next one.",
            (_, true, _) => "Nothing plays in it right now",
            (_, _, true) => "Paused here. Press play to join in again.",
            _ => "You hear what everyone hears",
        };
        let leave = button(text(if on.own { "End" } else { "Leave" }).size(theme::T_BODY)).padding([5.0, theme::S3]).style(theme::ghost).on_press(Jm::Leave.into());
        let mut words = column![one_line(name).size(theme::T_LABEL).font(SEMIBOLD), small(how.into(), theme::dim())].spacing(2);
        if on.members.len() > 1 {
            words = words.push(small(on.members.join(", "), theme::faint()));
        }
        let link = (!on.link.is_empty()).then(|| {
            let label = if app.copied.as_ref() == Some(&on.link) { "Link copied ✓" } else { "Copy the link" };
            let look = if on.own { theme::pill(theme::accent()) } else { theme::pill(theme::well()) };
            button(text(label).size(theme::T_BODY).width(Length::Fill).align_x(Alignment::Center)).width(Length::Fill).padding([6.0, theme::S3]).style(look).on_press(Jm::CopyLink.into())
        });
        column![row![words.width(Length::Fill), leave].spacing(theme::S2).align_y(Alignment::Center), link].spacing(theme::S3)
    } else {
        let start = button(text(if j.starting { "Starting…" } else { "Start a Jam" }).size(theme::T_BODY).width(Length::Fill).align_x(Alignment::Center))
            .width(Length::Fill)
            .padding([6.0, theme::S3])
            .style(theme::pill(theme::accent()))
            .on_press_maybe((!j.busy()).then(|| Jm::Start.into()));
        let field = text_input("Or paste a friend's link", &j.link).on_input(|link| Jm::Link(link).into()).on_submit(Jm::Join.into()).padding([6.0, theme::S2 + 2.0]).size(theme::T_BODY).width(Length::Fill).style(theme::input);
        let may = !j.busy() && !j.link.trim().is_empty();
        let join = button(text(if j.joining { "Joining…" } else { "Join" }).size(theme::T_BODY)).padding([6.0, theme::S3]).style(theme::ghost).on_press_maybe(may.then(|| Jm::Join.into()));
        let note = match &j.error {
            Some(e) => small(short(e), theme::text()),
            None => small("Listen to the same music together. It's unofficial, and new: tell us how it goes.".into(), theme::faint()),
        };
        column![text("Jam").size(theme::T_LABEL).font(SEMIBOLD), start, row![field, join].spacing(theme::S2).align_y(Alignment::Center), note].spacing(theme::S2)
    };
    let card = container(body).padding(theme::S3).width(Length::Fill).style(theme::well_box);
    container(card).padding(Padding { top: theme::S1, bottom: theme::S3, ..Padding::ZERO }).into()
}

/// An error, cut to a line or two.
fn short(e: &str) -> String {
    let e = e.trim();
    match e.char_indices().nth(140) {
        Some((at, _)) => format!("{}…", &e[..at]),
        None => e.to_string(),
    }
}

/// A centred message: icon, heading, text and an optional button.
fn state<'a>(i: Icon, title: &'a str, body: Element<'a, Message>, action: Option<Element<'a, Message>>) -> Element<'a, Message> {
    let mut col = column![icon(i, 28.0, theme::faint()), text(title).size(theme::T_LABEL).font(SEMIBOLD).align_x(Alignment::Center), body].spacing(theme::S2).align_x(Alignment::Center);
    if let Some(a) = action {
        col = col.push(Space::new().height(theme::S1)).push(a);
    }
    container(col.max_width(280)).padding(theme::S5).center(Length::Fill).into()
}

/// Playback isn't set up: the friend feed needs its session.
fn set_up(app: &App) -> Element<'_, Message> {
    let a = &app.auth;
    let body = text("Set up playback to see what your friends are listening to.").size(theme::T_BODY).color(theme::dim()).align_x(Alignment::Center);
    let action: Element<'_, Message> = if !a.playback {
        button(text("Set up playback here").size(theme::T_BODY))
            .padding([theme::S2, theme::S4])
            .style(theme::pill(theme::accent()))
            .on_press_maybe(app.may_sign_in(Kind::Playback).then_some(Message::SignIn(Kind::Playback)))
            .into()
    } else {
        text(app.busy.unwrap_or("Playback is starting…")).size(theme::T_SMALL).color(theme::accent()).into()
    };
    let mut col = column![body].spacing(theme::S2).align_x(Alignment::Center);
    if let (false, Some(busy)) = (a.playback, app.busy) {
        col = col.push(text(busy).size(theme::T_SMALL).color(theme::accent()));
    }
    state(Icon::Users, "Playback isn't set up yet", col.into(), Some(action))
}

fn list(app: &App) -> Element<'_, Message> {
    let now = friends::now_ms();
    let mut col = column![].spacing(2);
    if let Some(e) = &app.friends.error {
        // What was there stays; say it may be out of date.
        col = col.push(container(text(format!("Couldn't refresh: {}", short(e))).size(theme::T_SMALL).color(theme::dim())).padding([theme::S1, theme::S2]));
    }
    for (i, f) in app.friends.list.iter().enumerate() {
        col = col.push(friend_row(app, i, f, now));
    }
    let list = scrollable(col.push(Space::new().height(super::foot()))).style(theme::scroll).auto_scroll(true).height(Length::Fill);
    crate::ui::bounce::bounce(list, app.motion_on()).into()
}

/// Text that does something when clicked: brighter under the pointer.
fn link<'a>(label: &'a str, size: f32, font: Font, color: Color, on_press: Option<Message>, tip: &'a str) -> Element<'a, Message> {
    let t = one_line(label).size(size).font(font);
    match on_press {
        Some(msg) => tip_for(
            button(t)
                .padding(0)
                .style(move |_, status| button::Style {
                    text_color: if matches!(status, button::Status::Hovered | button::Status::Pressed) { theme::text() } else { color },
                    ..button::Style::default()
                })
                .on_press(msg),
            tip,
        ),
        None => t.color(color).into(),
    }
}

/// The icon for where a song was played from.
fn context_icon(l: &Link) -> Icon {
    match l.kind_and_id() {
        Some(("playlist", _)) => Icon::ListMusic,
        Some(("album", _)) => Icon::Disc3,
        Some(("artist", _)) => Icon::User,
        Some(("show" | "episode", _)) => Icon::Podcast,
        Some(("user", id)) if id.ends_with(":collection") => Icon::Heart,
        _ => Icon::Music,
    }
}

fn open_tip(l: &Link) -> &'static str {
    match l.kind_and_id() {
        Some(("playlist", _)) => "Open playlist",
        Some(("album", _)) => "Go to album",
        Some(("artist", _)) => "Go to artist",
        Some(("show", _)) => "Go to podcast",
        _ => "",
    }
}

/// A friend: picture, name and how long ago, the song and artist, and
/// where it was played from.
fn friend_row<'a>(app: &'a App, index: usize, f: &'a Friend, now: u64) -> Element<'a, Message> {
    let live = friends::is_now(f.timestamp, now);
    let pic = avatar(app, f.image.as_deref(), &f.name, AVATAR);
    let pic: Element<'a, Message> = if live {
        // A green dot on the picture while they're listening.
        let ring = Color { a: 1.0, ..theme::surface() };
        let dot = container(Space::new().width(12).height(12)).style(move |_| container::Style {
            background: Some(Background::Color(LIVE)),
            border: Border { color: ring, width: 2.0, radius: theme::round(6.0).into() },
            ..container::Style::default()
        });
        stack![pic, container(dot).align_right(AVATAR).align_bottom(AVATAR)].into()
    } else {
        pic
    };

    let name = link(f.name.as_str(), theme::T_LABEL, SEMIBOLD, theme::text(), f.profile_url().map(Message::OpenUrl), "Open profile in the browser");
    let when: Element<'a, Message> = if live { text("now").size(theme::T_SMALL).color(LIVE).into() } else { text(friends::ago(f.timestamp, now)).size(theme::T_SMALL).color(theme::faint()).into() };
    let top = row![container(name).width(Length::Fill).clip(true), when].spacing(theme::S2).align_y(Alignment::Center);

    let mut col = column![top].spacing(2).width(Length::Fill);
    let mut song = row![].align_y(Alignment::Center);
    if !f.track.name.is_empty() {
        let play = item_of(f).map(|_| m(Fr::Play(index)));
        song = song.push(link(f.track.name.as_str(), theme::T_SMALL, Font::DEFAULT, theme::dim(), play, "Play"));
    }
    if !f.artist.name.is_empty() {
        if !f.track.name.is_empty() {
            song = song.push(text(" · ").size(theme::T_SMALL).color(theme::dim()));
        }
        song = song.push(link(f.artist.name.as_str(), theme::T_SMALL, Font::DEFAULT, theme::dim(), page_of(&f.artist).map(Message::Go), "Go to artist"));
    }
    if !f.track.name.is_empty() || !f.artist.name.is_empty() {
        col = col.push(container(song).width(Length::Fill).clip(true));
    }
    // Where it was played from; the album when Spotify doesn't say.
    let from = if f.context.name.is_empty() { &f.album } else { &f.context };
    if !from.name.is_empty() {
        let place = row![icon(context_icon(from), 12.0, theme::faint()), link(from.name.as_str(), theme::T_SMALL, Font::DEFAULT, theme::faint(), page_of(from).map(Message::Go), open_tip(from))]
            .spacing(theme::S1 + 2.0)
            .align_y(Alignment::Center);
        col = col.push(container(place).width(Length::Fill).clip(true));
    }
    container(row![pic, col].spacing(theme::S3).align_y(Alignment::Center)).padding([theme::S2, theme::S2]).width(Length::Fill).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_errors_are_cut_short() {
        assert_eq!(short("  nope "), "nope");
        let long = "x".repeat(300);
        let cut = short(&long);
        assert_eq!(cut.chars().count(), 141);
        assert!(cut.ends_with('…'));
    }

    #[test]
    fn places_get_their_icons() {
        let l = |uri: &str| Link { name: "X".into(), uri: uri.into() };
        assert_eq!(context_icon(&l("spotify:playlist:abc")), Icon::ListMusic);
        assert_eq!(context_icon(&l("spotify:album:abc")), Icon::Disc3);
        assert_eq!(context_icon(&l("spotify:user:someone:collection")), Icon::Heart);
        assert_eq!(context_icon(&l("")), Icon::Music);
    }
}
