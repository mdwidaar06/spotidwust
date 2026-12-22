//! Windows 11 rounds the corners of windows and edges them with a thin line,
//! which would cut into a skin's picture. The mini player asks for square
//! corners and no line, as Winamp's windows have. The big window asks for
//! round ones (also when it opens, see `window_settings`): left to itself,
//! Windows may keep a window without a title bar square. Older Windows has
//! neither and refuses the requests, which changes nothing.

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_DEFAULT, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND,
};

/// Square corners and no edge line while `square`, round ones with the system's line otherwise.
pub fn set<W: HasWindowHandle + ?Sized>(window: &W, square: bool) {
    let Ok(handle) = window.window_handle() else { return };
    let RawWindowHandle::Win32(h) = handle.as_raw() else { return };
    let hwnd = h.hwnd.get() as HWND;
    let corners: i32 = if square { DWMWCP_DONOTROUND } else { DWMWCP_ROUND };
    let border: u32 = if square { DWMWA_COLOR_NONE } else { DWMWA_COLOR_DEFAULT };
    // SAFETY: `hwnd` is this window's, alive while the handle is borrowed;
    // DWM reads each attribute as the 4 bytes given, from values that
    // outlive the calls.
    unsafe {
        DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE as u32, std::ptr::from_ref(&corners).cast(), size_of::<i32>() as u32);
        DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR as u32, std::ptr::from_ref(&border).cast(), size_of::<u32>() as u32);
    }
}
