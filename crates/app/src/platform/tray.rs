//! The tray icon (a click on a Mac's opens the player under it): show, play/pause, next, previous, mini player, pop-out
//! player, quit.
//!
//! Windows and macOS want the tray created on the event-loop thread once
//! the loop runs; Linux (libappindicator) wants a GTK main loop, so there it
//! gets a thread of its own.
use super::{send, Ext};
use crate::logo::Logo;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

/// Drawn for the size Windows shows; one colour for the Mac's menu bar, which
/// makes it light or dark itself.
fn icon(logo: Logo) -> Option<tray_icon::Icon> {
    #[cfg(target_os = "macos")]
    let (rgba, width, height) = {
        let _ = logo;
        super::icon::decoded(include_bytes!("../../assets/tray-mac.png"))?
    };
    #[cfg(not(target_os = "macos"))]
    let (rgba, width, height) = {
        #[cfg(windows)]
        let size = super::icon::tray_size();
        #[cfg(not(windows))]
        let size = 64;
        (logo.picture(size)?, size, size)
    };
    tray_icon::Icon::from_rgba(rgba, width, height).ok()
}

fn build(logo: Logo) -> Option<TrayIcon> {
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
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, rect, .. } = event {
            #[cfg(target_os = "macos")]
            if let Some(icon) = super::mac::icon_at(rect) {
                return send(Ext::Bar(icon));
            }
            let _ = rect;
            send(Ext::Show);
        }
    }));
    let mut builder = TrayIconBuilder::new().with_tooltip("Spotidwid").with_menu(Box::new(menu)).with_menu_on_left_click(false);
    if let Some(icon) = icon(logo) {
        builder = builder.with_icon(icon).with_icon_as_template(cfg!(target_os = "macos"));
    }
    builder.build().map_err(|e| log::warn!("tray unavailable: {e}")).ok()
}

pub struct Tray {
    #[allow(dead_code)]
    icon: Option<TrayIcon>,
}

#[cfg(target_os = "linux")]
thread_local! {
    /// The icon, on the thread it lives on.
    static ICON: std::cell::RefCell<Option<TrayIcon>> = const { std::cell::RefCell::new(None) };
}

impl Tray {
    /// Shows another logo.
    pub fn set_logo(&self, logo: Logo) {
        #[cfg(target_os = "linux")]
        gtk::glib::idle_add_once(move || {
            ICON.with_borrow(|tray| {
                if let Some(tray) = tray {
                    let _ = tray.set_icon(icon(logo));
                }
            })
        });
        #[cfg(windows)]
        if let Some(tray) = &self.icon {
            let _ = tray.set_icon(icon(logo));
        }
        #[cfg(target_os = "macos")]
        let _ = logo;
    }

    /// The words beside the icon. Only a Mac's menu bar has room for any.
    pub fn set_text(&self, text: Option<&str>) {
        #[cfg(target_os = "macos")]
        if let Some(icon) = &self.icon {
            icon.set_title(Some(text.map(|t| format!(" {t}")).unwrap_or_default()));
        }
        #[cfg(not(target_os = "macos"))]
        let _ = text;
    }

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
pub fn start(logo: Logo) -> Tray {
    #[cfg(target_os = "linux")]
    {
        std::thread::Builder::new()
            .name("tray".into())
            .spawn(move || {
                if gtk::init().is_err() {
                    log::warn!("tray unavailable: GTK didn't start");
                    return;
                }
                ICON.set(build(logo));
                gtk::main();
            })
            .ok();
        Tray { icon: None }
    }
    #[cfg(not(target_os = "linux"))]
    {
        Tray { icon: build(logo) }
    }
}
