//! The keyboard shortcuts sheet: press ? (or Ctrl /) anywhere, Esc to close.
use super::BOLD;
use crate::app::{App, Message};
use crate::ui::theme;
use iced::widget::{button, column, container, mouse_area, row, scrollable, stack, text, Space};
use iced::{Alignment, Background, Border, Element, Font, Length};

/// What each key does, in the groups the sheet shows. "Ctrl" reads ⌘ on macOS.
const GROUPS: [(&str, &[(&str, &str)]); 4] = [
    (
        "Playback",
        &[
            ("Space", "Play or pause"),
            ("Ctrl →", "Next song"),
            ("Ctrl ←", "Previous song"),
            ("Shift → / ←", "Skip 10 seconds"),
            ("Ctrl ↑ / ↓", "Volume"),
            ("Ctrl Shift M", "Mute"),
            ("Ctrl S", "Shuffle"),
            ("Ctrl R", "Repeat"),
            ("Alt Shift B", "Save the song to Liked Songs"),
        ],
    ),
    (
        "Navigation",
        &[("Ctrl K or Ctrl L", "Search"), ("Alt ← / →", "Back or forward"), ("Ctrl ,", "Settings"), ("↑ / ↓", "Pick a song in the list"), ("Enter", "Play the song picked"), ("Middle mouse button", "Scroll by moving the mouse")],
    ),
    (
        "Views",
        &[
            ("Ctrl Shift Q", "Queue"),
            ("Ctrl Shift L", "Lyrics"),
            ("Ctrl Shift F", "Full-screen view"),
            ("Ctrl B", "Collapse Your Library"),
            ("Ctrl M", "Winamp player"),
            ("Ctrl D", "Winamp player size"),
            ("Z X C V B", "Winamp player: back, play, pause, stop, next"),
            ("K", "Winamp player: next skin"),
            ("Ctrl Shift P", "Pop-out player"),
            ("?", "This list"),
            ("Esc", "Close"),
        ],
    ),
    (
        "Mouse",
        &[
            ("Back / Forward", "Back or forward"),
            ("Double-click", "Play a song"),
            ("Right-click", "A song's menu"),
            ("Middle-click", "Mute (volume button)"),
            ("Wheel", "Move a slider"),
            ("Drag", "Add to a playlist or the queue"),
            ("+ beside a song", "Save it, then pick playlists"),
        ],
    ),
];

/// A text with its shortcut the way this computer writes it: on a Mac,
/// "Queue (Ctrl Shift Q)" is "Queue (⇧⌘Q)".
pub fn keyed(text: &str) -> std::borrow::Cow<'_, str> {
    if cfg!(target_os = "macos") { mac_keys(text).into() } else { text.into() }
}

fn mac_keys(text: &str) -> String {
    text.replace("Ctrl Shift ", "⇧⌘").replace("Ctrl ", "⌘")
}

fn platform_key(part: &str) -> &str {
    if cfg!(target_os = "macos") {
        match part {
            "Ctrl" => "⌘",
            "Alt" => "⌥",
            other => other,
        }
    } else {
        part
    }
}

/// Key caps for "Ctrl Shift M", with "or" and "/" as plain words between them.
/// Mouse actions (`words`) are whole names: "Back / Forward" is two caps.
fn keys(spec: &str, words: bool) -> Element<'_, Message> {
    let mut caps = row![].spacing(theme::S1).align_y(Alignment::Center);
    let parts: Vec<&str> = if words { spec.split(" / ").flat_map(|p| ["/", p]).skip(1).collect() } else { spec.split(' ').collect() };
    for part in parts {
        caps = if part == "or" || part == "/" {
            caps.push(text(part).size(theme::T_SMALL).color(theme::dim()))
        } else {
            caps.push(container(text(platform_key(part)).size(theme::T_SMALL).font(Font { weight: iced::font::Weight::Semibold, ..Font::MONOSPACE })).padding([3.0, theme::S2]).style(|_| container::Style {
                background: Some(Background::Color(theme::well())),
                border: Border { color: theme::border(), width: 1.0, radius: theme::round(6.0).into() },
                ..Default::default()
            }))
        };
    }
    caps.into()
}

fn group<'a>(title: &'a str, rows: &'a [(&'a str, &'a str)]) -> Element<'a, Message> {
    let words = title == "Mouse";
    let mut col = column![text(title.to_uppercase()).size(theme::T_SMALL).font(BOLD).color(theme::accent())].spacing(theme::S2);
    for (k, what) in rows {
        let line = row![text(*what).size(theme::T_BODY).color(theme::dim()).width(Length::Fill), keys(k, words)].spacing(theme::S3).align_y(Alignment::Center);
        col = col.push(column![container(line).padding([5.0, 0.0]), super::rule()]);
    }
    col.width(Length::Fill).into()
}

pub fn shortcuts(app: &App) -> Option<Element<'_, Message>> {
    if !app.shortcuts {
        return None;
    }
    let width = (app.window_size.width * 0.92).min(920.0);
    let inner = width - theme::S5 * 2.0 - 4.0;
    let gap = 28.0;
    // As many columns of at least 240 px as fit; each group goes to the shortest one.
    let count = (((inner + gap) / (240.0 + gap)).floor() as usize).clamp(1, GROUPS.len());
    let mut columns: Vec<(f32, Vec<Element<'_, Message>>)> = (0..count).map(|_| (0.0, Vec::new())).collect();
    for (title, rows) in GROUPS {
        let shortest = columns.iter_mut().min_by(|a, b| a.0.total_cmp(&b.0)).expect("at least one column");
        shortest.0 += rows.len() as f32 + 2.0;
        shortest.1.push(group(title, rows));
    }
    let grid = row(columns.into_iter().map(|(_, groups)| column(groups).spacing(gap).width(Length::Fill).into())).spacing(gap);
    let head = row![
        text("Keyboard shortcuts").size(26).font(BOLD).width(Length::Fill),
        button(text("Close").size(theme::T_BODY)).padding([6.0, theme::S3]).style(theme::ghost).on_press(Message::Shortcuts(false)),
    ]
    .align_y(Alignment::Center);
    let foot = text("Media keys and headset buttons work even when Spotidwid is in the background.").size(theme::T_SMALL).color(theme::dim());
    let body = column![head, grid, foot].spacing(theme::S4);
    let sheet = container(crate::ui::bounce::bounce(scrollable(container(body).padding(theme::S5)).style(theme::scroll).auto_scroll(true), app.motion_on())).width(width).max_height(app.window_size.height * 0.86);
    let sheet = super::floating("shortcuts", theme::radius(), sheet);
    // A cursor over the sheet keeps clicks on its empty parts from reaching the scrim.
    let sheet = mouse_area(sheet).interaction(iced::mouse::Interaction::Idle);
    let scrim = mouse_area(container(Space::new()).width(Length::Fill).height(Length::Fill).style(theme::scrim)).on_press(Message::Shortcuts(false));
    Some(stack![scrim, container(sheet).center(Length::Fill)].into())
}

#[cfg(test)]
mod tests {
    use super::mac_keys;

    #[test]
    fn a_mac_shows_its_own_keys() {
        assert_eq!(mac_keys("Queue (Ctrl Shift Q)"), "Queue (⇧⌘Q)");
        assert_eq!(mac_keys("Mute (Ctrl Shift M, or middle-click)"), "Mute (⇧⌘M, or middle-click)");
        assert_eq!(mac_keys("Icons and covers only. Ctrl B opens or folds it."), "Icons and covers only. ⌘B opens or folds it.");
    }
}
