//! The tray icon: show, play/pause, next, previous, mini player, pop-out
//! player, quit.
//!
//! Windows and macOS want the tray created on the event-loop thread once
//! the loop runs; Linux (libappindicator) wants a GTK main loop, so there it
//! gets a thread of its own.
use super::{send, Ext};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

/// Drawn for the size Windows shows; one colour for the Mac's menu bar, which
/// makes it light or dark itself.
fn icon() -> Option<tray_icon::Icon> {
    #[cfg(windows)]
    {
        let size = super::icon::tray_size();
        if let Ok(icon) = tray_icon::Icon::from_resource(super::icon::RESOURCE, Some((size, size))) {
            return Some(icon);
        }
    }
    #[cfg(target_os = "macos")]
    let file = include_bytes!("../../assets/tray-mac.png").as_slice();
    #[cfg(not(target_os = "macos"))]
    let file = include_bytes!("../../assets/icon-64.png").as_slice();
    let img = image::load_from_memory(file).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    tray_icon::Icon::from_rgba(img.into_raw(), w, h).ok()
}

fn build() -> Option<TrayIcon> {
    let menu = Menu::new();
    let items = [
        ("show", "Show Spotidwid"),
        ("-", ""),
        ("toggle", "Play / pause"),
        ("next", "Next"),
        ("previous", "Previous"),
        ("mini", "Winamp player"),
        ("popout", "Pop-out player"),
        ("-", ""),
        ("quit", "Quit Spotidwid"),
    ];
    for (id, label) in items {
        let result = if id == "-" {
            menu.append(&PredefinedMenuItem::separator())
        } else {
            menu.append(&MenuItem::with_id(id, label, true, None))
        };
        if let Err(e) = result {
            log::warn!("tray menu: {e}");
        }
    }
    MenuEvent::set_event_handler(Some(|event: MenuEvent| {
        send(match event.id.as_ref() {
            "show" => Ext::Show,
            "toggle" => Ext::Toggle,
            "next" => Ext::Next,
            "previous" => Ext::Previous,
            "mini" => Ext::MiniPlayer,
            "popout" => Ext::PopOut,
            "quit" => Ext::Quit,
            _ => return,
        })
    }));
    TrayIconEvent::set_event_handler(Some(|event: TrayIconEvent| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
            send(Ext::Show);
        }
    }));
    let mut builder = TrayIconBuilder::new().with_tooltip("Spotidwid").with_menu(Box::new(menu)).with_menu_on_left_click(false);
    if let Some(icon) = icon() {
        builder = builder.with_icon(icon).with_icon_as_template(cfg!(target_os = "macos"));
    }
    builder.build().map_err(|e| log::warn!("tray unavailable: {e}")).ok()
}

pub struct Tray {
    #[allow(dead_code)]
    icon: Option<TrayIcon>,
}

impl Tray {
    pub fn set_tooltip(&self, text: &str) {
        // Windows limits tray tooltips to 127 characters.
        let text: String = text.chars().take(120).collect();
        if let Some(icon) = &self.icon {
            let _ = icon.set_tooltip(Some(text));
        }
        #[cfg(target_os = "linux")]
        let _ = text;
    }
}

/// Creates the tray. On Linux it runs on its own GTK thread and the returned
/// handle can't change the tooltip.
pub fn start() -> Tray {
    #[cfg(target_os = "linux")]
    {
        std::thread::Builder::new()
            .name("tray".into())
            .spawn(|| {
                if gtk::init().is_err() {
                    log::warn!("tray unavailable: GTK didn't start");
                    return;
                }
                let _icon = build();
                gtk::main();
            })
            .ok();
        Tray { icon: None }
    }
    #[cfg(not(target_os = "linux"))]
    {
        Tray { icon: build() }
    }
}
