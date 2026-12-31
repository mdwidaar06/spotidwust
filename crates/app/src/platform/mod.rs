//! Operating-system integration: single instance, tray, media overlay and
//! media keys, taskbar play buttons, the window's frame and icon, the screen's
//! rate, notifications, reduced motion, window materials, what the app uses.
//! Everything here reports back through one channel (`Bus`) that the app
//! drains.
pub mod firewall;
pub mod frame;
pub mod hotkeys;
pub mod icon;
#[cfg(target_os = "macos")]
pub mod mac;
pub mod media;
pub mod motion;
pub mod notify;
pub mod screen;
pub mod shade;
pub mod single;
pub mod taskbar;
pub mod tray;
pub mod usage;
pub mod vibrancy;

use futures::channel::mpsc::{unbounded, UnboundedReceiver, UnboundedSender};
use std::sync::OnceLock;

/// What the outside world asks of the app.
#[derive(Debug, Clone)]
pub enum Ext {
    Core(Box<spotidwid_core::Event>),
    /// Bring the window forward (second launch, tray click, media overlay).
    Show,
    Quit,
    /// Other windows cover one of ours by now, or don't any more. Only Macs tell.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Covered,
    Toggle,
    Play,
    Pause,
    Next,
    Previous,
    SeekBy(i64),
    SeekTo(u64),
    Volume(f64),
    MiniPlayer,
    /// Open or close the pop-out player.
    PopOut,
    /// The menu bar's icon was clicked: the player under it.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Bar(crate::app::widget::Icon),
}

static BUS: OnceLock<UnboundedSender<Ext>> = OnceLock::new();

/// Creates the channel. Call once; the receiver goes to the app.
pub fn bus() -> UnboundedReceiver<Ext> {
    let (tx, rx) = unbounded();
    let _ = BUS.set(tx);
    rx
}

pub fn send(event: Ext) {
    if let Some(tx) = BUS.get() {
        let _ = tx.unbounded_send(event);
    }
}

/// Whether the top edge of a window at this place (logical pixels) would be
/// on a screen. Only Windows opens windows where there is none, for instance
/// where a screen was before it was unplugged.
#[cfg(windows)]
pub fn on_a_screen(x: f32, y: f32, width: f32) -> bool {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{MonitorFromRect, MONITOR_DEFAULTTONULL};
    use windows::Win32::UI::HiDpi::GetDpiForSystem;
    // SAFETY: plain queries; the rectangle lives through the call.
    unsafe {
        let scale = GetDpiForSystem() as f32 / 96.0;
        let px = |v: f32| (v * scale) as i32;
        // Less than the whole edge: enough has to be there to take hold of.
        let grip = RECT { left: px(x + 40.0), top: px(y + 8.0), right: px(x + width - 40.0), bottom: px(y + 40.0) };
        !MonitorFromRect(&grip, MONITOR_DEFAULTTONULL).is_invalid()
    }
}

#[cfg(not(windows))]
pub fn on_a_screen(_x: f32, _y: f32, _width: f32) -> bool {
    true
}

/// There's a menu bar with the app's icon in it. (Debug builds can say so to test its settings.)
pub fn menu_bar() -> bool {
    cfg!(target_os = "macos") || cfg!(debug_assertions) && std::env::var_os("SPOTIDWID_TEST_MENU_BAR").is_some()
}

/// The windowing system really hides a window that asks to be hidden.
/// Wayland has no such request (winit ignores it), so there a window
/// "closed to the tray" stays on screen and has to keep drawing.
pub fn hides_windows() -> bool {
    let set = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty());
    // Debug builds can take the Wayland path on X11, to test it.
    if cfg!(debug_assertions) && set("SPOTIDWID_TEST_NO_HIDE") {
        return false;
    }
    // winit picks Wayland whenever either of these is set.
    !(cfg!(all(unix, not(target_os = "macos"))) && (set("WAYLAND_DISPLAY") || set("WAYLAND_SOCKET")))
}
