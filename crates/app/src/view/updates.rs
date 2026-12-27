//! The Updates part of Settings → App, and the small card in the corner.
use super::settings::{action, section, setting, switch};
use super::{floating, icon, BOLD, SEMIBOLD};
use crate::app::settings::Set;
use crate::app::updates::{place_id, Card, Check, Fetch, Found, Step, Upd};
use crate::app::{App, Message};
use crate::ui::icons::Icon;
use crate::ui::theme;
use iced::widget::{button, column, container, opaque, progress_bar, rich_text, row, space, span, text, Space};
use iced::{Alignment, Element, Font, Length, Padding};
use spotidwid_core::update::{Block, Span};

const VERSION: &str = concat!("Spotidwid ", env!("CARGO_PKG_VERSION"));
const CARD_WIDTH: f32 = 340.0;

/// The one thing to do, in the accent colour.
fn main_action<'a>(label: &'a str, message: Message) -> Element<'a, Message> {
    button(text(label).size(theme::T_BODY).font(SEMIBOLD)).padding([6.0, theme::S4]).style(theme::pill(theme::accent())).on_press(message).into()
}

// --- Settings -------------------------------------------------------------------------

pub fn part(app: &App) -> Element<'_, Message> {
    let updates = &app.updates;
    let note: &str = match &updates.check {
        _ if updates.checking => "Checking…",
        Check::Idle => "The version you're running.",
        Check::Newest => "You have the newest version.",
        Check::Failed(e) => e,
        Check::Found(_) => "There's a newer version.",
    };
    let busy = updates.checking || matches!(updates.fetch, Fetch::Running { .. });
    let check: Element<'_, Message> = if busy {
        let label = if updates.checking { "Checking…" } else { "Check for updates" };
        button(text(label).size(theme::T_BODY)).padding([6.0, theme::S3]).style(theme::ghost).into()
    } else {
        action(if matches!(updates.check, Check::Failed(_)) { "Try again" } else { "Check for updates" }, Upd::Check.into())
    };
    let mut rows = vec![setting(VERSION, note, check)];
    let found = match &updates.check {
        Check::Found(found) => Some(found),
        _ => None,
    };
    if let Some(found) = found {
        rows.push(fetch_row(app, found));
    }
    rows.push(setting("Look for updates automatically", if app.updates.by_itself { "Once a day. A new version is downloaded, and all it takes is a restart." } else { "Once a day. It only speaks up when there's a new version." }, switch(app, app.prefs.updates.auto, Set::AutoUpdates)));
    let mut all = column![section("Updates", rows)].spacing(theme::S5);
    if let Some(found) = found {
        all = all.push(section("What's new", vec![notes(found)]));
    }
    container(all).id(place_id()).into()
}

/// The new version: getting it, and what to do with it then.
fn fetch_row<'a>(app: &'a App, found: &'a Found) -> Element<'a, Message> {
    let title = found.title.as_str();
    let Some(file) = &found.update.file else {
        let page = Message::OpenUrl(found.update.page.clone());
        return setting(title, "There's no download for this computer here.", action("Open the release page", page));
    };
    match &app.updates.fetch {
        Fetch::Not => {
            let size = if file.size > 0 { format!("{} · {}", file.name, megabytes(file.size)) } else { file.name.to_string() };
            setting(title, size, main_action("Download", Upd::Download.into()))
        }
        Fetch::Running { done, total } => {
            let part = if *total > 0 { *done as f32 / *total as f32 } else { 0.0 };
            let amount = if *total > 0 { format!("{:.0}%", part * 100.0) } else { megabytes(*done) };
            let control = row![bar(part, 160.0.into()), text(amount).size(theme::T_SMALL).color(theme::dim()).width(48)].spacing(theme::S2).align_y(Alignment::Center);
            setting(title, if app.updates.by_itself { "Downloading…" } else { "Downloading to your Downloads folder…" }, control.into())
        }
        Fetch::Done(_) if app.updates.by_itself => setting(title, "Ready. It's also installed when you quit Spotidwid.", main_action("Restart to update", Upd::Restart.into())),
        Fetch::Done(path) => {
            let (label, note) = match Step::of(&path.to_string_lossy()) {
                Step::Install => ("Install", "Downloaded and checked. Spotidwid closes while it installs."),
                Step::Open => ("Open", "Downloaded and checked. It's in your Downloads folder."),
                Step::Show => ("Show in folder", "Downloaded and checked. It's in your Downloads folder."),
            };
            setting(title, note, main_action(label, Upd::Next.into()))
        }
        Fetch::Failed(e) => setting(title, e.as_str(), main_action("Try again", Upd::Download.into())),
    }
}

fn bar<'a>(part: f32, length: Length) -> iced::widget::ProgressBar<'a> {
    progress_bar(0.0..=1.0, part).length(length).girth(6).style(|_| progress_bar::Style {
        background: theme::well().into(),
        bar: theme::accent().into(),
        border: iced::border::rounded(3.0),
    })
}

// --- The title bar --------------------------------------------------------------------

/// "Update ready" and the like, beside the account button. A click opens the
/// card. In a narrow window there's only its icon.
pub fn badge(app: &App) -> Option<Element<'_, Message>> {
    let words = app.updates.badge()?;
    let accent = theme::accent();
    let ready = matches!(app.updates.fetch, Fetch::Done(_));
    let mut label = row![icon(Icon::RefreshCw, 14.0, accent)].spacing(6.0).align_y(Alignment::Center);
    if app.window_size.width >= 1000.0 {
        label = label.push(text(words).size(theme::T_SMALL).font(SEMIBOLD).color(accent));
    }
    let pill = button(container(label).center_y(Length::Fill)).height(28).padding([0.0, theme::S3]).style(theme::ghost).on_press(Upd::Badge.into());
    Some(super::tip_for(pill, if ready { "Restart to update" } else { "The new version" }))
}

fn megabytes(bytes: u64) -> String {
    format!("{:.0} MB", bytes as f64 / 1_000_000.0)
}

/// What's new, version by version.
fn notes(found: &Found) -> Element<'_, Message> {
    let mut list = column![].spacing(theme::S2).padding([theme::S2 + 2.0, theme::S3]);
    for (i, (title, blocks)) in found.notes.iter().enumerate() {
        let top = if i == 0 { 0.0 } else { theme::S3 };
        list = list.push(container(text(title.as_str()).size(theme::T_HEADING).font(BOLD)).padding(Padding { top, ..Padding::ZERO }));
        for block in blocks {
            list = list.push(match block {
                Block::Heading(spans) => container(words(spans, theme::T_LABEL, Some(SEMIBOLD))).padding(Padding { top: theme::S1, ..Padding::ZERO }).into(),
                Block::Paragraph(spans) => words(spans, theme::T_BODY, None),
                Block::Bullet { level, spans } => row![text("•").size(theme::T_BODY).color(theme::dim()), words(spans, theme::T_BODY, None)]
                    .spacing(theme::S2)
                    .padding(Padding { left: theme::S1 + f32::from(*level) * theme::S4, ..Padding::ZERO })
                    .into(),
            });
        }
    }
    list.width(Length::Fill).into()
}

/// A line of the notes: bold where it was marked so, or all in `font`.
fn words<'a>(spans: &'a [Span], size: f32, font: Option<Font>) -> Element<'a, Message> {
    let spans: Vec<iced::widget::text::Span<'a, (), Font>> = spans
        .iter()
        .map(|s| span(s.text.as_str()).font(font.unwrap_or(if s.bold { SEMIBOLD } else { Font::DEFAULT })))
        .collect();
    rich_text(spans).size(size).width(Length::Fill).into()
}

// --- The card -------------------------------------------------------------------------

/// The question or the news, when the window is one to show it in: signed in,
/// and neither the full-screen view nor the Winamp player.
pub fn card(app: &App) -> Option<Element<'_, Message>> {
    let card = app.updates.card.as_ref()?;
    let playback = app.auth.playback || app.engine.engine == crate::app::engine::Engine::Soloist;
    if !app.auth.web || !playback || app.mini.open || app.panel.full || app.motion.full.value > 0.001 {
        return None;
    }
    let body = match card {
        Card::Own => own(app)?,
        Card::Ask => layout(
            "Look for new versions?".into(),
            if app.updates.by_itself { "Spotidwid can check GitHub once a day and get a new one ready. Then all it takes is a restart." } else { "Spotidwid can check GitHub once a day and tell you when there's a newer one." },
            Some("You can change this in Settings → App."),
            row![main_action("Yes, check for me", Upd::Answer(true).into()), action("No thanks", Upd::Answer(false).into())],
        ),
        Card::New(version) => layout(
            format!("Spotidwid {version} is here"),
            concat!("You have ", env!("CARGO_PKG_VERSION"), "."),
            None,
            row![main_action("What's new", Upd::WhatsNew.into()), action("Not now", Upd::CloseCard.into())],
        ),
    };
    // The menus' own surface: what is under it mustn't compete with the words.
    let card = floating("update-card", theme::radius(), container(body).width(CARD_WIDTH).padding(theme::S4));
    // Nothing under it feels the pointer through it.
    Some(crate::ui::rise::rise(opaque(card), 0, super::motion()).appear().into())
}

/// The new version that installs by itself: on its way, or here.
fn own(app: &App) -> Option<iced::widget::Column<'_, Message>> {
    let Check::Found(found) = &app.updates.check else { return None };
    let version = &found.update.version;
    let news = || action("What's new", Upd::WhatsNew.into());
    Some(match &app.updates.fetch {
        Fetch::Running { done, total } => {
            let part = if *total > 0 { *done as f32 / *total as f32 } else { 0.0 };
            let amount = if *total > 0 { format!("{:.1} of {:.1} MB", *done as f64 / 1e6, *total as f64 / 1e6) } else { megabytes(*done) };
            head("Downloading update…".into())
                .push(bar(part, Length::Fill))
                .push(text(format!("{amount}. You can go on listening.")).size(theme::T_SMALL).color(theme::dim()))
                .push(row![news()])
        }
        Fetch::Done(_) => layout(
            format!("Spotidwid {version} is ready"),
            "The music stops for a moment while Spotidwid restarts.",
            Some("If you don't restart now, it's installed when you quit Spotidwid."),
            row![main_action("Restart to update", Upd::Restart.into()), news()],
        ),
        Fetch::Failed(e) => layout("The update didn't download".into(), e, None, row![main_action("Try again", Upd::Download.into()), news()]),
        Fetch::Not => layout(
            format!("Spotidwid {version} is here"),
            concat!("You have ", env!("CARGO_PKG_VERSION"), "."),
            None,
            row![main_action("Download", Upd::Download.into()), news()],
        ),
    })
}

/// The card's title and its cross.
fn head<'a>(title: String) -> iced::widget::Column<'a, Message> {
    let close = button(container(icon(Icon::X, 14.0, theme::dim())).center(Length::Fill)).width(28).height(28).padding(0).style(theme::row_button(false)).on_press(Upd::CloseCard.into());
    let head = row![icon(Icon::RefreshCw, theme::ICON_ROW, theme::accent()), text(title).size(theme::T_LABEL).font(SEMIBOLD), space::horizontal(), close]
        .spacing(theme::S2)
        .align_y(Alignment::Center);
    column![head].spacing(theme::S2)
}

fn layout<'a>(title: String, body: &'a str, small: Option<&'a str>, buttons: iced::widget::Row<'a, Message>) -> iced::widget::Column<'a, Message> {
    let mut all = head(title).push(text(body).size(theme::T_BODY));
    if let Some(small) = small {
        all = all.push(text(small).size(theme::T_SMALL).color(theme::dim()));
    }
    all.push(Space::new().height(theme::S1)).push(buttons.spacing(theme::S2).align_y(Alignment::Center))
}
