//! The App tab: the window, motion and performance, updates, the account.
use super::rows::{action, one_of, section, setting, switch};
use crate::app::settings::Set;
use crate::app::{App, Message};
use crate::prefs::{BarClick, BarLength, BarText, Motion, Performance, WindowButtons};
use crate::ui::theme;
use crate::view::{account, keyed, updates};
use iced::widget::{column, text};

pub fn tab(app: &App) -> iced::widget::Column<'_, Message> {
    let s = app.core.settings();
    let shortcuts = setting("Keyboard shortcuts", "Press ? anywhere to see them all.", action("Show", Message::Shortcuts(true)));
    let window = vec![
        setting("Window buttons", "To close, minimise and enlarge the window. Automatic has those of your computer.", one_of(&WindowButtons::ALL, app.prefs.window_buttons, WindowButtons::label, Set::WindowButtons)),
        setting("Close to the tray", "The close button hides Spotidwid and the music keeps playing.", switch(app, s.close_to_tray, Set::CloseToTray)),
        setting("Song notifications", "When the song changes while Spotidwid is in the background.", switch(app, s.notifications, Set::Notifications)),
        setting(
            "Collapse Your Library",
            keyed("Icons and covers only. Ctrl B opens or folds it."),
            switch(app, app.prefs.sidebar_collapsed, Set::SidebarCollapsed),
        ),
    ];
    let p = &app.prefs;
    let motion_note = if app.reduced_motion_os && p.motion == Motion::System { "Off for now: your computer asks for less motion." } else { "Springs and glides. System follows your computer." };
    let smooth = vec![
        setting("Motion", motion_note, one_of(&Motion::ALL, p.motion, Motion::label, Set::Motion)),
        setting("Performance", "Low stops blur and moving colour. Rich is the smoothest.", one_of(&Performance::ALL, p.performance, Performance::label, Set::Performance)),
        setting("In use now", "By Spotidwid, of all this computer has.", text(app.usage.words()).size(theme::T_BODY).color(theme::dim()).into()),
    ];
    let bar = crate::platform::menu_bar().then(|| {
        let bar = p.menu_bar;
        let mut rows = vec![
            setting("A click on the icon opens", "The player drops down from the menu bar. Right-click the icon for its menu.", one_of(&BarClick::ALL, bar.click, BarClick::label, Set::BarClick)),
            setting("Beside the icon", "What the menu bar says about the song.", one_of(&BarText::ALL, bar.text, BarText::label, Set::BarText)),
        ];
        if bar.text != BarText::Off {
            rows.push(setting("Length", "If the icon disappears, the menu bar is full: choose a shorter one.", one_of(&BarLength::ALL, bar.length, BarLength::label, Set::BarLength)));
            rows.push(setting("Keep it while paused", "Off: only the icon stays while nothing plays.", switch(app, bar.paused, Set::BarPaused)));
        }
        section("Menu bar", rows)
    });
    let help = vec![
        setting("Report a bug", "Opens a page on GitHub with the version filled in. You need a free account there, and everyone can read it.", action("Report", Message::OpenUrl(crate::app::report::page(app)))),
        shortcuts,
    ];
    column![section("Window", window)].push(bar).extend([section("Motion and performance", smooth), updates::part(app), section("Help", help), section("Account", account::settings(app))])
}
