//! The app's icon. Its small sizes have drawings of their own; without help
//! Windows would shrink one big picture for its taskbar, which looks blurred.
use iced::window;

/// For a window that is about to open.
pub fn picture() -> Option<window::Icon> {
    // On Windows only until `sharpen`, a moment later.
    #[cfg(windows)]
    let file = include_bytes!("../../assets/icon-64.png").as_slice();
    #[cfg(not(windows))]
    let file = include_bytes!("../../assets/icon-256.png").as_slice();
    let (rgba, width, height) = decoded(file)?;
    window::icon::from_rgba(rgba, width, height).ok()
}

/// One of the program's own PNG files as RGBA, with its width and height.
pub fn decoded(png: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let picture = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?.into_rgba8();
    let (width, height) = picture.dimensions();
    Some((picture.into_raw(), width, height))
}

/// Gives a window the drawings that fit its screen's scaling. Call it once the
/// window is open, and again when the scaling changes.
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
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
    use windows::Win32::UI::WindowsAndMessaging::{LoadImageW, SendMessageW, HICON, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTCOLOR, SM_CXICON, SM_CXSMICON, WM_SETICON};

    thread_local! {
        /// Those in use, by size. There are only a few, and windows share them,
        /// so they stay until the app ends.
        static LOADED: RefCell<HashMap<i32, HICON>> = RefCell::new(HashMap::new());
    }

    /// The icon in the program itself (see build.rs) at this size.
    fn load(size: i32) -> Option<HICON> {
        LOADED.with_borrow_mut(|loaded| {
            if let Some(icon) = loaded.get(&size) {
                return Some(*icon);
            }
            // SAFETY: a resource of this program, by its number.
            let icon = unsafe {
                let program = GetModuleHandleW(PCWSTR::null()).ok()?;
                LoadImageW(Some(program.into()), PCWSTR(super::RESOURCE as usize as *const u16), IMAGE_ICON, size, size, LR_DEFAULTCOLOR)
            };
            let icon = HICON(icon.map_err(|e| log::warn!("the {size} px icon: {e}")).ok()?.0);
            loaded.insert(size, icon);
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

/// The icon's number among the program's resources, as build.rs puts it there.
#[cfg(windows)]
pub const RESOURCE: u16 = 1;
