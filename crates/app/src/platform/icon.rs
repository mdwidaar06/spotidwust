//! The app's icon. Its small sizes have drawings of their own; without help
//! Windows would shrink one big picture for its taskbar, which looks blurred.
use iced::window;

/// For a window that is about to open, and for one that's open where `sharpen` does nothing.
pub fn picture() -> Option<window::Icon> {
    // On Windows only until `sharpen`, a moment later.
    let px = if cfg!(windows) { 48 } else { 256 };
    window::icon::from_rgba(crate::logo::chosen().picture(px)?, px, px).ok()
}

/// One of the program's own PNG files as RGBA, with its width and height.
#[cfg(target_os = "macos")]
pub fn decoded(png: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let picture = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?.into_rgba8();
    let (width, height) = picture.dimensions();
    Some((picture.into_raw(), width, height))
}

/// Gives a window the drawings that fit its screen's scaling. Call it once the
/// window is open, and again when the scaling or the logo changes.
pub fn sharpen(hwnd: Option<usize>) {
    #[cfg(windows)]
    if let Some(hwnd) = hwnd {
        win::sharpen(windows::Win32::Foundation::HWND(hwnd as *mut _));
    }
    #[cfg(not(windows))]
    let _ = hwnd;
}

/// How big the tray shows icons, in pixels.
#[cfg(windows)]
pub fn tray_size() -> u32 {
    use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
    use windows::Win32::UI::WindowsAndMessaging::SM_CXSMICON;
    // SAFETY: plain queries.
    unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()).max(16) as u32 }
}

#[cfg(windows)]
mod win {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use crate::logo::{chosen, Logo};
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
    use windows::Win32::UI::WindowsAndMessaging::{CreateIconFromResourceEx, SendMessageW, HICON, ICON_BIG, ICON_SMALL, LR_DEFAULTCOLOR, SM_CXICON, SM_CXSMICON, WM_SETICON};

    thread_local! {
        /// Those in use, by logo and size. There are only a few, and windows
        /// share them, so they stay until the app ends.
        static LOADED: RefCell<HashMap<(Logo, i32), HICON>> = RefCell::new(HashMap::new());
    }

    /// The chosen logo as an icon of this size.
    fn load(size: i32) -> Option<HICON> {
        let logo = chosen();
        LOADED.with_borrow_mut(|loaded| {
            if let Some(icon) = loaded.get(&(logo, size)) {
                return Some(*icon);
            }
            let bits = super::bits(&logo.picture(size as u32)?, size as u32);
            // SAFETY: the bits are an icon of that size, and are copied.
            let icon = unsafe { CreateIconFromResourceEx(&bits, true, 0x0003_0000, size, size, LR_DEFAULTCOLOR) };
            let icon = icon.map_err(|e| log::warn!("the {size} px icon: {e}")).ok()?;
            loaded.insert((logo, size), icon);
            Some(icon)
        })
    }

    pub fn sharpen(hwnd: HWND) {
        for (which, metric) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
            // SAFETY: plain calls on our own window, on its own thread; the icons stay loaded.
            unsafe {
                if let Some(icon) = load(GetSystemMetricsForDpi(metric, GetDpiForWindow(hwnd))) {
                    SendMessageW(hwnd, WM_SETICON, Some(WPARAM(which as usize)), Some(LPARAM(icon.0 as isize)));
                }
            }
        }
    }
}

/// A picture (RGBA) as Windows keeps an icon in a program: a bitmap's header,
/// twice as high as it is, the rows from the bottom up, and a mask that says nothing.
#[cfg(any(windows, test))]
fn bits(rgba: &[u8], size: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(40 + rgba.len() + rgba.len() / 8);
    for word in [40, size, size * 2, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
        out.extend(word.to_le_bytes());
    }
    for row in rgba.chunks(size as usize * 4).rev() {
        out.extend(row.as_chunks::<4>().0.iter().flat_map(|[r, g, b, a]| [b, g, r, a]));
    }
    out.resize(out.len() + (size.div_ceil(32) * 4 * size) as usize, 0);
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_icon_is_kept_as_windows_reads_it() {
        // Two by two: red and green over blue and white.
        let rgba = [255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 128];
        let bits = super::bits(&rgba, 2);
        assert_eq!(bits.len(), 40 + 16 + 8);
        assert_eq!((bits[0], bits[4], bits[8], bits[12], bits[14]), (40, 2, 4, 1, 32));
        // The bottom row first, blue before red.
        assert_eq!(bits[40..48], [255, 0, 0, 255, 255, 255, 255, 128]);
        assert_eq!(bits[48..56], [0, 0, 255, 255, 0, 255, 0, 255]);
    }
}
