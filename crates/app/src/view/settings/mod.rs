//! Settings, in tabs. Themes come first, one click each; the single styles
//! behind them show what they look like, and the finer settings are folded
//! away until asked for. One file per tab; `rows` has what they are made of.
mod colours;
mod general;
mod look;
mod lyrics;
mod player;
mod rows;
mod fonts;

pub(super) use rows::{action, section, setting, switch};

use super::BOLD;
use crate::app::settings::{Set, Tab};
use crate::app::{App, Message, Page};
use crate::ui::theme;
use iced::widget::{column, container, responsive, scrollable, text};
use iced::{Element, Length, Padding};
use std::sync::LazyLock;

const PAGE: Padding = Padding { top: 20.0, right: 24.0, bottom: 16.0, left: 24.0 };
/// The widest the page's column gets.
const COLUMN: f32 = 760.0;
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
    let tabs = rows::one_of(&Tab::ALL, tab, Tab::label, Set::Tab);
    let body = match tab {
        Tab::Look => look::tab(app, width),
        Tab::Colours => colours::tab(app, width),
        Tab::Text => fonts::tab(app),
        Tab::Player => player::tab(app, width),
        Tab::Lyrics => lyrics::tab(app, width),
        Tab::Sound => column![section("Playback engine", super::engine::rows(app)), section("Equalizer", super::eq::rows(app))],
        Tab::App => general::tab(app),
    };
    let head = container(column![text("Settings").size(theme::T_TITLE).font(BOLD), tabs].spacing(theme::S3)).padding(Padding { bottom: theme::S4, ..PAGE });
    let body = container(body.spacing(theme::S5).max_width(COLUMN)).padding(Padding { top: theme::S1, bottom: PAGE.bottom + super::foot(), ..PAGE });
    let list = scrollable(body).id(Page::Settings.scroll_id()).on_scroll(|v| Message::Scrolled(Page::Settings, v)).width(Length::Fill).height(Length::Fill).style(theme::scroll);
    column![head, crate::ui::bounce::bounce(list, app.motion_on())].into()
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
