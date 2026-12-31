//! How many pictures a second the screen shows.

#[cfg(windows)]
thread_local! {
    /// The screen last asked about, and its answer.
    static LAST: std::cell::Cell<Option<(usize, Option<f32>)>> = const { std::cell::Cell::new(None) };
}

/// That of the screen a window is on, where the system tells. While it stays
/// on the same one this costs next to nothing.
#[cfg(windows)]
pub fn refresh_rate(hwnd: Option<usize>) -> Option<f32> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{EnumDisplaySettingsW, GetMonitorInfoW, MonitorFromWindow, DEVMODEW, ENUM_CURRENT_SETTINGS, MONITORINFOEXW, MONITOR_DEFAULTTONEAREST};
    let hwnd = HWND(hwnd? as *mut _);
    // SAFETY: a plain query.
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let key = monitor.0 as usize;
    if let Some((_, rate)) = LAST.get().filter(|(last, _)| *last == key) {
        return rate;
    }
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    // SAFETY: plain queries, and what they fill in lives through the calls.
    let known = unsafe {
        GetMonitorInfoW(monitor, (&raw mut info).cast()).as_bool() && EnumDisplaySettingsW(PCWSTR(info.szDevice.as_ptr()), ENUM_CURRENT_SETTINGS, &mut mode).as_bool()
    };
    let rate = known.then(|| told(mode.dmDisplayFrequency)).flatten();
    LAST.set(Some((key, rate)));
    rate
}

/// Asks anew next time: the screen's rate may have been changed.
pub fn forget() {
    #[cfg(windows)]
    LAST.set(None);
}

/// The main screen's. The system doesn't say for one whose rate it varies.
#[cfg(target_os = "macos")]
pub fn refresh_rate(_: Option<usize>) -> Option<f32> {
    use std::ffi::c_void;
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGMainDisplayID() -> u32;
        fn CGDisplayCopyDisplayMode(display: u32) -> *mut c_void;
        fn CGDisplayModeGetRefreshRate(mode: *mut c_void) -> f64;
        fn CGDisplayModeRelease(mode: *mut c_void);
    }
    // SAFETY: plain queries; the mode is ours to release, and may be null.
    let hz = unsafe {
        let mode = CGDisplayCopyDisplayMode(CGMainDisplayID());
        if mode.is_null() {
            return None;
        }
        let hz = CGDisplayModeGetRefreshRate(mode);
        CGDisplayModeRelease(mode);
        hz
    };
    (hz > 1.0).then_some(hz as f32)
}

#[cfg(target_os = "macos")]
fn native(window: &dyn iced::window::Window) -> Option<objc2::rc::Retained<objc2_app_kit::NSWindow>> {
    use raw_window_handle::RawWindowHandle;
    let RawWindowHandle::AppKit(handle) = window.window_handle().ok()?.as_raw() else { return None };
    // SAFETY: the view lives as long as its window, and iced calls this on the main thread.
    let view: &objc2_app_kit::NSView = unsafe { handle.ns_view.cast().as_ref() };
    view.window()
}

/// Whether a window fills its screen, but for the menu bar and the Dock.
#[cfg(target_os = "macos")]
pub fn filled_by(window: &dyn iced::window::Window) -> bool {
    let Some(window) = native(window) else { return false };
    let Some(screen) = window.screen() else { return false };
    let (window, free) = (window.frame(), screen.visibleFrame());
    let near = |a: f64, b: f64| (a - b).abs() < 2.0;
    near(window.origin.x, free.origin.x) && near(window.origin.y, free.origin.y) && near(window.size.width, free.size.width) && near(window.size.height, free.size.height)
}

/// Over everything, also on other desktops and over an app in full screen, as
/// what opens under the menu bar is on a Mac.
#[allow(unused_variables)]
pub fn in_front(window: &dyn iced::window::Window) {
    #[cfg(target_os = "macos")]
    if let Some(w) = native(window) {
        use objc2_app_kit::{NSPopUpMenuWindowLevel, NSWindowCollectionBehavior as On};
        w.setLevel(NSPopUpMenuWindowLevel);
        w.setCollectionBehavior(On::CanJoinAllSpaces | On::FullScreenAuxiliary | On::Transient | On::IgnoresCycle);
    }
}

/// Whether nothing of a window can be seen: others cover it, the app is
/// hidden, or it's on another desktop. Only Macs say so.
#[allow(unused_variables)]
pub fn covered(window: &dyn iced::window::Window) -> bool {
    #[cfg(target_os = "macos")]
    return native(window).is_some_and(|w| !w.occlusionState().contains(objc2_app_kit::NSWindowOcclusionState::Visible));
    #[cfg(not(target_os = "macos"))]
    false
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn refresh_rate(_: Option<usize>) -> Option<f32> {
    None
}

/// What Windows calls 59 is 59.94, and so on for its multiples; 0 and 1 mean
/// that it doesn't know.
#[cfg_attr(not(windows), allow(dead_code))]
fn told(hz: u32) -> Option<f32> {
    match hz {
        0 | 1 => None,
        23 | 29 | 47 | 59 | 71 | 119 | 143 | 239 => Some((hz + 1) as f32 / 1.001),
        _ => Some(hz as f32),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_rate_is_what_the_screen_really_does() {
        assert_eq!((super::told(0), super::told(1), super::told(60)), (None, None, Some(60.0)));
        assert!((super::told(59).unwrap() - 59.94).abs() < 0.001);
        assert!((super::told(143).unwrap() - 143.856).abs() < 0.001);
    }
}
