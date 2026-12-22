//! The App tab: the window, motion and performance, the small players.
use super::rows::{action, one_of, section, setting, switch};
use crate::app::settings::Set;
use crate::app::{App, Message};
use crate::prefs::{Motion, Performance};
use crate::ui::theme;
use crate::view::{keyed, mini, updates};
use iced::widget::{column, text};

pub fn tab(app: &App) -> iced::widget::Column<'_, Message> {
    let s = app.core.settings();
    let window = vec![
        setting("Close to the tray", "The close button hides Spotidwid and the music keeps playing.", switch(app, s.close_to_tray, Set::CloseToTray)),
        setting("Song notifications", "When the song changes while Spotidwid is in the background.", switch(app, s.notifications, Set::Notifications)),
        setting(
            "Collapse Your Library",
            keyed("Icons and covers only. Ctrl B opens or folds it."),
            switch(app, app.prefs.sidebar_collapsed, Set::SidebarCollapsed),
        ),
    ];
    let small = vec![
        setting(
            "Pop-out player",
            keyed("A small window with the queue and lyrics in a drawer (Ctrl Shift P)."),
            action(if app.widget.id.is_some() { "Close" } else { "Open" }, Message::Widget(crate::app::Wgt::Toggle)),
        ),
        setting("Winamp player", keyed("The classic, always on top (Ctrl M)."), mini::open_button()),
        setting("Winamp skin", mini::skin_note(app), mini::skin_controls(app)),
    ];
    let p = &app.prefs;
    let motion_note = if app.reduced_motion_os && p.motion == Motion::System { "Off for now: your computer asks for less motion." } else { "Springs and glides. System follows your computer." };
    let smooth = vec![
        setting("Motion", motion_note, one_of(&Motion::ALL, p.motion, Motion::label, Set::Motion)),
        setting("Performance", "Low stops blur and moving colour. Rich is the smoothest.", one_of(&Performance::ALL, p.performance, Performance::label, Set::Performance)),
        setting("In use now", "By Spotidwid, of all this computer has.", text(app.usage.words()).size(theme::T_BODY).color(theme::DIM).into()),
    ];
    let account = if app.auth.web { "Signed in. Your sign-in is kept in the system keyring." } else { "Not signed in." };
    let about = vec![
        setting("Spotify", account, crate::ui::hold::hold("Sign out", Message::SignOut).danger(true).into()),
        setting("Keyboard shortcuts", "Press ? anywhere to see them all.", action("Show", Message::Shortcuts(true))),
    ];
    column![section("Window", window), section("Motion and performance", smooth), section("Small players", small), section("About", about), updates::part(app)]
}
