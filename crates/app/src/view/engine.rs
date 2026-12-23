//! What plays the music: Settings → Playback engine, the card that sets
//! Spotify Soloist up, and the banner that says when the player needs
//! something (the state and the switching are in `app::engine`).
use super::choice::segmented;
use super::settings::setting;
use super::{icon, BOLD, SEMIBOLD};
use crate::app::engine::{self, Banner, Eng, Engine, KeyDraft, Stage, STEPS};
use crate::app::{App, Message};
use crate::ui::icons::Icon;
use crate::ui::line::one_line;
use crate::ui::progress::waiting;
use crate::ui::theme;
use iced::widget::{button, column, container, row, scrollable, text, text_input, Space};
use iced::{Alignment, Background, Border, Element, Length, Theme};
use spotidwid_core::secrets::Source;
use spotidwid_core::soloist::Failure;

/// The device name field.
const FIELD: f32 = 200.0;
/// The setup card's width.
const CARD: f32 = 480.0;

// --- Settings ------------------------------------------------------------------

/// The rows of the "Playback engine" section.
pub fn rows(app: &App) -> Vec<Element<'_, Message>> {
    let e = &app.engine;
    let choice = segmented(Engine::ALL.iter().map(|x| (x.label(), Eng::Use(*x).into())).collect(), Engine::ALL.iter().position(|x| *x == e.engine).unwrap_or(0));
    let mut rows = vec![setting("Engine", e.engine.note(), choice)];
    if e.engine == Engine::BuiltIn {
        return rows;
    }

    // One button at most: the one that helps now.
    let help = match e.stage() {
        Stage::Key(_) => Some(("Add your key", Eng::SetUp)),
        Stage::Failed(_) => Some(("Try again", Eng::Retry)),
        Stage::Pairing(_) => Some(("Connect", Eng::SetUp)),
        Stage::Ready => Some(("Pair again", Eng::PairAgain)),
        Stage::Starting | Stage::Downloading(_) | Stage::Verifying(_) => None,
    };
    let help = match help {
        Some((label, press)) => ghost(label, Some(press.into())),
        None => Space::new().into(),
    };
    rows.push(setting("Soloist", e.line(), help));

    let mut key = row![ghost("Change", Some(Eng::NewKey.into()))].spacing(theme::S2);
    if e.key == Some(Source::Keyring) {
        key = key.push(ghost("Remove", Some(Eng::RemoveKey.into())));
    }
    rows.push(setting("Soloist key", engine::key_note(e.key), key.into()));

    let name = text_input("Chosen for you", &e.device_input)
        .id(engine::device_input_id())
        .on_input(|s| Eng::DeviceName(s).into())
        .on_submit(Eng::SaveDeviceName.into())
        .size(theme::T_BODY)
        .padding([6.0, 10.0])
        .width(FIELD)
        .style(theme::input);
    rows.push(setting("Device name", "How Soloist shows up in the Spotify app.", name.into()));
    rows
}

/// A secondary button as elsewhere in Settings; greyed out without a message.
fn ghost<'a>(label: &'a str, on_press: Option<Message>) -> Element<'a, Message> {
    let enabled = on_press.is_some();
    button(text(label).size(theme::T_BODY))
        .padding([6.0, theme::S3])
        .style(move |t: &Theme, status| {
            let mut style = theme::ghost(t, status);
            if !enabled {
                style.text_color = theme::FAINT;
            }
            style
        })
        .on_press_maybe(on_press)
        .into()
}

// --- Setting Soloist up -----------------------------------------------------------

fn main_button<'a>(label: &'a str, on_press: Option<Message>) -> Element<'a, Message> {
    button(text(label).size(theme::T_LABEL).font(SEMIBOLD)).padding([10.0, 20.0]).style(theme::pill(theme::accent())).on_press_maybe(on_press).into()
}

fn link<'a>(label: &'a str, on_press: Message, main: bool) -> Element<'a, Message> {
    let color = if main { theme::accent() } else { theme::DIM };
    button(text(label).size(theme::T_BODY)).padding(0).style(move |_, _| button::Style { text_color: color, ..button::Style::default() }).on_press(on_press).into()
}

fn heading<'a>(title: &'a str, line: impl text::IntoFragment<'a>) -> Element<'a, Message> {
    column![text(title).size(24).font(BOLD).align_x(Alignment::Center), text(line).size(theme::T_LABEL).color(theme::DIM).align_x(Alignment::Center)]
        .spacing(theme::S2)
        .align_x(Alignment::Center)
        .into()
}

fn note<'a>(line: impl text::IntoFragment<'a>) -> Element<'a, Message> {
    text(line).size(theme::T_SMALL).color(theme::DIM).align_x(Alignment::Center).into()
}

/// One of the numbered things to do.
fn step<'a>(n: usize, title: &'a str, more: Option<Element<'a, Message>>) -> Element<'a, Message> {
    let badge = container(text(n).size(theme::T_SMALL).font(BOLD)).center(24).style(theme::rounded(12.0, theme::active()));
    let line = container(text(title).size(theme::T_LABEL)).padding([2.0, 0.0]);
    row![badge, column![line].push(more).spacing(theme::S2).width(Length::Fill)].spacing(theme::S3).into()
}

/// What goes on while nothing is asked of the user.
fn activity<'a>(app: &App, line: &'a str) -> Element<'a, Message> {
    row![waiting(theme::accent(), app.motion_on() && app.focused, 20.0), text(line).size(theme::T_BODY)].spacing(theme::S2).align_y(Alignment::Center).into()
}

/// The setup: one card, one job at a time. Before it starts, it asks which player to use.
pub fn setup(app: &App) -> Element<'_, Message> {
    let e = &app.engine;
    let card = if e.setup { steps(app) } else { welcome() };
    let card = container(card).padding(32).width(Length::Fill).max_width(CARD).style(theme::card);
    let mut links = column![].spacing(theme::S2).align_x(Alignment::Center);
    // Those who set it up already, or came here on their own, can turn back.
    if e.setup && e.engine == Engine::BuiltIn && app.auth.playback {
        links = links.push(link("Not now", Eng::NotNow.into(), false));
    } else if e.stage() != Stage::Ready {
        links = links.push(link("Use the built-in player", Eng::Use(Engine::BuiltIn).into(), false));
    }
    let page = column![card, links].spacing(theme::S4).align_x(Alignment::Center);
    scrollable(container(page).center_x(Length::Fill).padding(iced::Padding { top: 40.0, right: 24.0, bottom: super::foot() + 24.0, left: 24.0 })).style(theme::scroll).height(Length::Fill).into()
}

fn welcome<'a>() -> Element<'a, Message> {
    column![
        icon(Icon::Speaker, 40.0, theme::accent()),
        heading("Listen with Spotify Soloist", "Spotify's own player, running on this computer. Spotidwid sets it up and keeps it up to date."),
        column![step(1, "Get your own key from Spotify.", None), step(2, "Spotidwid downloads the player.", None), step(3, "Choose it once in the Spotify app.", None)].spacing(theme::S3),
        main_button("Set up Soloist", Some(Eng::SetUp.into())),
        note("Needs Spotify Premium."),
    ]
    .spacing(theme::S5)
    .align_x(Alignment::Center)
    .into()
}

fn steps(app: &App) -> Element<'_, Message> {
    let e = &app.engine;
    let stage = e.stage();
    let at = stage.step();
    let bars = row((1..=STEPS).map(|n| container(Space::new()).width(40).height(4).style(theme::rounded(2.0, if n <= at { theme::accent() } else { theme::active() })).into())).spacing(6);
    let mut head = column![bars].spacing(theme::S2).align_x(Alignment::Center);
    if at <= STEPS {
        head = head.push(text(format!("Step {at} of {STEPS}")).size(theme::T_SMALL).color(theme::DIM));
    }
    let body: Vec<Element<'_, Message>> = match stage {
        Stage::Key(wrong) => key(app, wrong),
        Stage::Starting => {
            let mut all = vec![heading("Starting Soloist", "Starting Spotify's player on this computer."), activity(app, "Starting…")];
            if e.slow() {
                all.push(note("This takes longer than usual. It's safe to wait."));
                all.push(ghost("Try again", Some(Eng::Retry.into())));
            }
            all
        }
        Stage::Downloading(done) => {
            let line = done.map_or("Downloading…".to_string(), |done| format!("{} %", (done * 100.0) as u32));
            vec![heading("Downloading Soloist", "Straight from Spotify, to this computer."), bar(done.unwrap_or(0.0)), text(line).size(theme::T_BODY).color(theme::DIM).into()]
        }
        Stage::Pairing(name) => pairing(app, name),
        Stage::Verifying(name) => {
            let mut all = vec![heading("Almost there", "Soloist is connected. Spotify is adding it to your devices."), device(name), activity(app, "Checking…")];
            if e.slow() {
                all.push(note("Spotify is slow to answer. Playing a song on it from the Spotify app can help. Soloist and Spotidwid have to be on the same account."));
            }
            all
        }
        Stage::Ready => vec![
            icon(Icon::CircleCheck, 40.0, theme::accent()),
            heading("Ready to listen", "Soloist plays your music on this computer now, and connects by itself each time Spotidwid starts."),
            main_button("Start listening", Some(Eng::Finish.into())),
        ],
        Stage::Failed(failure) => {
            let again = main_button("Try again", Some(Eng::Retry.into()));
            let other = if failure == Failure::BadBuild { None } else { Some(link("Enter a different key", Eng::NewKey.into(), false)) };
            let mut all = vec![icon(Icon::CircleAlert, 40.0, theme::accent()), heading("Soloist didn't start", failure.message()), again];
            all.extend(other);
            all
        }
    };
    column![head].extend(body).spacing(theme::S5).align_x(Alignment::Center).into()
}

fn key(app: &App, wrong: Option<String>) -> Vec<Element<'_, Message>> {
    let e = &app.engine;
    let save = (!e.key_input.is_blank()).then_some(Message::Engine(Eng::SaveKey));
    let field = text_input("Your Soloist key", e.key_input.as_str())
        .secure(true)
        .on_input(|s| Eng::KeyInput(KeyDraft::new(s)).into())
        .on_submit_maybe(save.clone())
        .size(theme::T_LABEL)
        .padding(10)
        .style(theme::input);
    let mut paste = column![field].spacing(theme::S1);
    if let Some(wrong) = wrong {
        paste = paste.push(text(wrong).size(theme::T_SMALL).color(theme::accent()));
    }
    let page = link("Open Spotify's Soloist page", Message::OpenUrl(engine::KEY_URL.into()), true);
    vec![
        heading("Get your Soloist key", "Spotify gives each Premium account its own. Use the account you signed in to Spotidwid with."),
        column![step(1, "Copy your key from Spotify's Soloist page.", Some(page)), step(2, "Paste it here. It's kept in this computer's keyring.", Some(paste.into()))].spacing(theme::S4).into(),
        main_button("Download Soloist", save),
    ]
}

fn pairing(app: &App, name: String) -> Vec<Element<'_, Message>> {
    let e = &app.engine;
    let mut all = vec![
        heading("Choose Soloist in Spotify", "You only do this once."),
        column![
            step(1, "Open the Spotify app on this computer, on the same account.", None),
            step(2, "Play a song. Soloist often shows up only while one plays.", None),
            step(3, "Click its devices button and choose:", Some(device(name))),
        ]
        .spacing(theme::S4)
        .into(),
        activity(app, "Waiting for Spotify…"),
        link("Soloist isn't in the list, or it says it's unavailable", Eng::Help.into(), false),
    ];
    if e.help_open() {
        let mut tips = column![].spacing(theme::S3);
        let mut lines = vec![
            "Use the Spotify app on this computer the first time, not the phone or the website. Once it has been chosen, your phone finds it too.",
            "Spotify, Spotidwid and the Soloist key have to be on the same Premium account.",
            "Turn off a VPN for this one time, and close the Spotify app and open it again.",
        ];
        if cfg!(windows) {
            lines.push("On a phone it's mostly the Windows firewall that makes it unavailable. This lets your own network reach Soloist. Windows asks you to confirm.");
        } else {
            lines.push("A firewall can keep other devices from reaching it. The Spotify app on this computer isn't stopped by it.");
        }
        for line in lines {
            tips = tips.push(text(line).size(theme::T_BODY).color(theme::DIM));
        }
        if cfg!(windows) || app.demo {
            tips = tips.push(ghost("Allow in the firewall", Some(Eng::Allow.into())));
        }
        all.push(container(tips).padding(theme::S4).width(Length::Fill).style(theme::well_box).into());
    }
    all
}

/// The name to look for in Spotify's list.
fn device<'a>(name: String) -> Element<'a, Message> {
    container(row![icon(Icon::Speaker, 18.0, theme::accent()), text(name).size(theme::T_LABEL).font(SEMIBOLD)].spacing(theme::S3).align_y(Alignment::Center))
        .padding([10.0, theme::S3])
        .width(Length::Fill)
        .style(theme::well_box)
        .into()
}

fn bar<'a>(done: f32) -> Element<'a, Message> {
    iced::widget::progress_bar(0.0..=1.0, done)
        .girth(8)
        .style(|_| iced::widget::progress_bar::Style {
            background: Background::Color(theme::active()),
            bar: Background::Color(theme::accent()),
            border: Border { radius: 4.0.into(), ..Border::default() },
        })
        .into()
}

// --- The banner -------------------------------------------------------------------

/// Over the page, when the player needs something or takes long.
pub fn banner(app: &App) -> Option<Element<'_, Message>> {
    let refused = || {
        (app.key_refused && app.engine.engine == Engine::BuiltIn).then(|| Banner {
            title: "Spotify won't let the built-in player play this",
            text: "Spotify refuses its songs to players like this one on some accounts, mostly newer ones. Nothing is wrong with your sign-in. Spotify Soloist, Spotify's own player, does play them here.".into(),
            busy: false,
            buttons: vec![("Set up Soloist", Eng::SetUp), ("Close", Eng::CloseRefused)],
        })
    };
    let banner = app.engine.banner().or_else(refused)?;
    let sign = if banner.busy { waiting(theme::accent(), app.motion_on() && app.focused, 20.0) } else { icon(Icon::CircleAlert, 20.0, theme::accent()) };
    let words = column![one_line(banner.title).size(theme::T_LABEL).font(SEMIBOLD), text(banner.text).size(theme::T_BODY).color(theme::DIM)].spacing(2).width(Length::Fill);
    let mut line = row![sign, words].spacing(theme::S3).align_y(Alignment::Center);
    for (label, press) in banner.buttons {
        line = line.push(ghost(label, Some(press.into())));
    }
    let card = container(line).padding([theme::S3, theme::S4]).width(Length::Fill).style(theme::card);
    Some(container(card).padding(iced::Padding { top: theme::S3, right: theme::S4, bottom: 0.0, left: theme::S4 }).into())
}
