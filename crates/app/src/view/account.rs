//! The top right of the title bar, as in Spotify: the friend activity
//! button and the account button (your profile picture), and the account
//! menu that grows out of it.
use super::anchor::anchor;
use super::engine::works;
use super::settings::{action, setting};
use super::{icon, icon_button, tip_for, BOLD, GAP, SEMIBOLD};
use crate::app::account::{initial, Acc};
use crate::app::{App, Message, Pnl};
use crate::prefs::Panel;
use crate::ui::icons::Icon;
use crate::ui::line::one_line;
use crate::ui::theme;
use crate::ui::trail::trail;
use iced::mouse;
use spotidwid_core::auth::Kind;
use iced::widget::{button, column, container, image, mouse_area, opaque, row, space, stack, text, text_input, Space};
use iced::{Alignment, Background, Border, Color, ContentFit, Element, Length, Padding, Point};

/// The account menu's width.
const MENU_WIDTH: f32 = 264.0;
/// The picture inside the 32 px button: the bead shows as a ring around it.
const BUTTON_AVATAR: f32 = 26.0;

/// The friend activity button and the account button, side by side.
pub fn top_bar(app: &App) -> Element<'_, Message> {
    let friends_open = app.prefs.panel == Some(Panel::Friends) && !app.panel.full;
    let friends = icon_button(Icon::Users, "Friends and Jams", Message::Panel(Pnl::Toggle(Panel::Friends)), friends_open);
    row![].push(super::updates::badge(app)).push(friends).push(account_button(app)).spacing(theme::S1).align_y(Alignment::Center).into()
}

/// Who is signed in, as the button and the menu show it.
fn display_name(app: &App) -> &str {
    match app.user_name.as_deref() {
        Some(n) if !n.trim().is_empty() => n,
        // Signed in, with no display name set: the account id.
        _ if app.auth.web => app.me_id.as_deref().unwrap_or("Signed in"),
        _ => "Not signed in",
    }
}

fn signed_in(app: &App) -> bool {
    app.auth.web || app.demo
}

fn account_button(app: &App) -> Element<'_, Message> {
    let open = app.account.menu.is_some();
    let name = display_name(app);
    let pic: Element<'_, Message> = if signed_in(app) { avatar(app, app.account.image.as_deref(), name, BUTTON_AVATAR) } else { icon(Icon::CircleUserRound, theme::ICON_PLAYER + 2.0, theme::dim()) };
    let content = container(pic).center(32);
    let anchored = anchor(super::bead("account", 16.0, open, content), open, |bounds, _| Message::Account(Acc::Open(bounds)));
    tip_for(anchored, name)
}

/// Stand-in colours for people without a picture: quiet, and white text reads on all of them.
const STAND_INS: [Color; 6] = [
    Color::from_rgb(0.40, 0.35, 0.74),
    Color::from_rgb(0.18, 0.50, 0.58),
    Color::from_rgb(0.68, 0.36, 0.28),
    Color::from_rgb(0.27, 0.49, 0.34),
    Color::from_rgb(0.62, 0.30, 0.52),
    Color::from_rgb(0.38, 0.44, 0.56),
];

fn stand_in(name: &str) -> Color {
    let h = name.bytes().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
    STAND_INS[h as usize % STAND_INS.len()]
}

/// A round profile picture from the image cache, or the first letter of the
/// name on a quiet colour while there's none.
pub fn avatar<'a>(app: &'a App, url: Option<&str>, name: &str, size: f32) -> Element<'a, Message> {
    match url.and_then(|u| app.covers.get(u)).cloned() {
        Some(h) => image(h).width(size).height(size).content_fit(ContentFit::Cover).border_radius(size / 2.0).into(),
        None => {
            let bg = stand_in(name);
            container(text(initial(name)).size((size * 0.44).round()).font(BOLD).color(Color::WHITE))
                .center(size)
                .style(move |_| container::Style { background: Some(Background::Color(bg)), border: Border { radius: (size / 2.0).into(), ..Border::default() }, ..container::Style::default() })
                .into()
        }
    }
}

/// The account menu, under the account button, while it's open.
pub fn menu(app: &App) -> Option<Element<'_, Message>> {
    let at = app.account.menu?;
    let name = display_name(app);
    let detail = if app.demo {
        Some("Demo account".to_string())
    } else if app.auth.web {
        app.account.detail()
    } else {
        Some("Sign in from the start page".to_string())
    };
    let pic: Element<'_, Message> = if signed_in(app) { avatar(app, app.account.image.as_deref(), name, 40.0) } else { container(icon(Icon::CircleUserRound, 28.0, theme::dim())).center(40).into() };
    let mut who = column![one_line(name).size(theme::T_LABEL).font(SEMIBOLD)].spacing(1).width(Length::Fill).clip(true);
    if let Some(d) = detail {
        who = who.push(one_line(d).size(theme::T_SMALL).color(theme::dim()));
    }
    let head = row![pic, who].spacing(theme::S3).align_y(Alignment::Center).padding(Padding { top: theme::S1, right: theme::S2, bottom: theme::S2, left: theme::S2 });

    let mut entries = column![];
    if signed_in(app) {
        entries = entries.push(entry(Icon::CircleUserRound, "Account", Some(Icon::ExternalLink), false, Acc::Account));
        if app.account.profile.is_some() {
            entries = entries.push(entry(Icon::User, "Profile", Some(Icon::ExternalLink), false, Acc::Profile));
        }
        let friends_open = app.prefs.panel == Some(Panel::Friends) && !app.panel.full;
        entries = entries.push(entry(Icon::Users, "Friends and Jams", None, friends_open, Acc::FriendActivity));
    }
    entries = entries.push(entry(Icon::Settings, "Settings", None, false, Acc::Settings));
    let mut col = column![head, super::controls::divider(), trail(entries, app.motion_on())].spacing(theme::S1);
    if signed_in(app) {
        col = col.push(container(super::controls::divider()).padding([theme::S1, 0.0]));
        // Hold to confirm, as on the Settings page.
        let sign_out = row![icon(Icon::LogOut, theme::ICON_ROW, theme::dim()), crate::ui::hold::hold("Sign out", Message::SignOut).danger(true)].spacing(theme::S3).align_y(Alignment::Center);
        col = col.push(container(sign_out).padding(Padding { top: 2.0, right: theme::S1, bottom: 2.0, left: theme::S2 }));
    }

    let card = container(col).padding(theme::S2).width(MENU_WIDTH);
    let card = super::floating("popover-account", theme::radius(), card);
    // It grows out of the bottom of the button, and lines up with its right edge.
    let origin = Point::new(at.center_x(), at.y + at.height);
    let card = crate::ui::grow::grow(opaque(card), origin, app.motion_on());
    let right = (app.window_size.width - (at.x + at.width)).max(GAP);
    let placed = container(card).align_right(Length::Fill).padding(Padding { top: at.y + at.height + theme::S1 + 2.0, right, bottom: 0.0, left: 0.0 });
    let close = Message::Account(Acc::Close);
    let scrim = mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(close.clone()).on_right_press(close).interaction(mouse::Interaction::Idle);
    Some(stack![scrim, placed].into())
}

/// The setup guide, with what to enter in Spotify's dashboard.
const GUIDE: &str = "https://github.com/mdwidaar06/spotidwust/blob/native-iced/SETUP-WINDOWS.md";

/// Settings → App → Account: who is signed in, and the Client ID it goes by.
pub fn settings(app: &App) -> Vec<Element<'_, Message>> {
    let a = &app.auth;
    let inside = signed_in(app);
    let name = display_name(app);
    let pic: Element<'_, Message> = if inside { avatar(app, app.account.image.as_deref(), name, 52.0) } else { container(icon(Icon::CircleUserRound, 36.0, theme::dim())).center(52).into() };
    let mut who = column![one_line(name).size(theme::T_HEADING).font(BOLD)].spacing(2).width(Length::Fill).clip(true);
    if inside {
        let plan = if app.demo { "Spotify Premium".to_string() } else { app.account.plan.as_ref().map(|plan| format!("Spotify {plan}")).unwrap_or_else(|| "Spotify".into()) };
        who = who.push(text(plan).size(theme::T_BODY).color(theme::dim()));
        if let Some(id) = &app.me_id {
            who = who.push(one_line(format!("Connected as {id}")).size(theme::T_SMALL).color(theme::faint()));
        }
    } else {
        who = who.push(text("Authorize your Client ID below to sign in.").size(theme::T_BODY).color(theme::dim()));
    }
    let mut head = row![pic, who].spacing(theme::S4).align_y(Alignment::Center).padding([theme::S3, theme::S3]);
    if inside {
        head = head.push(crate::ui::hold::hold("Sign out", Message::SignOut).danger(true));
    }

    let id = text_input("32 letters and numbers", &app.client_id_input).on_input(Message::ClientId).on_submit(Message::SaveClientId).size(theme::T_BODY).padding([6.0, 10.0]).width(290).style(theme::input);
    let mut own = row![id].spacing(theme::S2).align_y(Alignment::Center);
    if app.client_id_input.trim() != a.client_id {
        own = own.push(action("Save", Message::SaveClientId));
    }
    let main = |label, press: Option<Message>| -> Element<'_, Message> { button(text(label).size(theme::T_BODY).font(SEMIBOLD)).padding([6.0, theme::S4]).style(theme::pill(theme::accent())).on_press_maybe(press).into() };
    let may = |kind, ready: bool| (ready && !app.demo && app.may_sign_in(kind)).then_some(Message::SignIn(kind));
    let web = if inside { works("Authorized") } else { main("Authorize", may(Kind::Web, a.client_id_valid)) };
    let player = if a.playback || app.demo { works("Authorized") } else { main("Authorize", may(Kind::Playback, true)) };
    vec![
        head.into(),
        setting("Your Client ID", "Spotidwid connects with the one you registered with Spotify.", own.into()),
        setting("Redirect address", format!("{}  The same for everyone.", a.redirect_uri), action(if app.copied.as_ref() == Some(&a.redirect_uri) { "Copied ✓" } else { "Copy" }, Message::Account(Acc::CopyRedirect))),
        setting("Register Spotidwid", "It takes about two minutes in Spotify's developer dashboard.", action("Setup guide", Message::OpenUrl(GUIDE.into()))),
        setting("Authorize your Client ID", "For your library, search and playlists. Spotify opens in your browser.", web),
        setting("Authorize the built-in player", "Also gets artists' albums and popular songs, and Spotify's lyrics, when you play with Soloist.", player),
    ]
}

/// A menu row: icon, label, and a mark on the right (opens in the browser,
/// or a tick while that panel is open).
fn entry<'a>(i: Icon, label: &'a str, trailing: Option<Icon>, on: bool, msg: Acc) -> Element<'a, Message> {
    let accent = theme::accent();
    let mut line = row![icon(i, theme::ICON_ROW, if on { accent } else { theme::dim() }), text(label).size(theme::T_BODY).color(if on { accent } else { theme::text() }), space::horizontal()]
        .spacing(theme::S3)
        .align_y(Alignment::Center);
    if let Some(t) = trailing {
        line = line.push(icon(t, 14.0, theme::faint()));
    }
    if on {
        line = line.push(icon(Icon::Check, 14.0, accent));
    }
    button(line).width(Length::Fill).padding([7.0, theme::S2]).style(theme::bare).on_press(Message::Account(msg)).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stand_in_colours_stay_the_same_for_a_name() {
        assert_eq!(stand_in("Demo"), stand_in("Demo"));
        let all: std::collections::HashSet<String> = ["Ada", "Bo", "Cy", "Dee", "Eli", "Fay", "Gus", "Hal"].iter().map(|n| format!("{:?}", stand_in(n))).collect();
        assert!(all.len() >= 3, "names spread over the colours");
    }
}
