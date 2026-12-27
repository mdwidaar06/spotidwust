//! Mica / Acrylic behind the window on Windows 11 / 10. Elsewhere the app
//! draws its own backdrop.
use iced::window;

/// Applies the material; returns true when the window is now see-through
/// (so the app should draw a translucent base instead of an opaque one).
#[allow(unused_variables)]
pub fn apply(window: &dyn window::Window, effect: &str, light: bool) -> bool {
    #[cfg(windows)]
    {
        let tint = if light { (240, 240, 244, 150) } else { (18, 18, 24, 120) };
        let result = match effect {
            "acrylic" => window_vibrancy::apply_acrylic(window, Some(tint)).map_err(|e| e.to_string()),
            "none" => return false,
            _ => window_vibrancy::apply_mica(window, Some(!light))
                .or_else(|_| window_vibrancy::apply_acrylic(window, Some(tint)))
                .map_err(|e| e.to_string()),
        };
        match result {
            Ok(()) => return true,
            Err(e) => log::info!("window material unavailable: {e}"),
        }
    }
    false
}
