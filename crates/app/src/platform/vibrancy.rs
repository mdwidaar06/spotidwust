//! Mica / Acrylic behind the window on Windows 11 / 10. Elsewhere the app
//! draws its own backdrop.
use iced::window;

/// Applies the material; returns true when the window is now see-through
/// (so the app should draw a translucent base instead of an opaque one).
#[allow(unused_variables)]
pub fn apply(window: &dyn window::Window, effect: &str) -> bool {
    #[cfg(windows)]
    {
        let result = match effect {
            "acrylic" => window_vibrancy::apply_acrylic(window, Some((18, 18, 24, 120))).map_err(|e| e.to_string()),
            "none" => return false,
            _ => window_vibrancy::apply_mica(window, Some(true))
                .or_else(|_| window_vibrancy::apply_acrylic(window, Some((18, 18, 24, 120))))
                .map_err(|e| e.to_string()),
        };
        match result {
            Ok(()) => return true,
            Err(e) => log::info!("window material unavailable: {e}"),
        }
    }
    false
}
