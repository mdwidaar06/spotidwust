//! What Windows may do with the main window's frame.
//!
//! - The Winamp player has one size. Windows must not maximise it (the
//!   Windows key with Up, or dragging it to the top of the screen) or snap it.
//! - The big window draws its own title bar, so Windows doesn't know which part
//!   of it is the maximise button. Told where it is, Windows 11 opens its menu
//!   of window layouts when the pointer rests on it.
//! - winit keeps quiet about a pointer that left the window and comes back to
//!   the very same spot, as it does when a menu of Windows' own opened under
//!   it. The app then doesn't know where the pointer is, and the next click is
//!   lost. So it's told of a spot beside it first.
//!
//! Elsewhere the calls do nothing.

/// The maximise button in logical pixels: from the window's right edge to the
/// button's, its width and its height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Button {
    pub from_right: f32,
    pub width: f32,
    pub height: f32,
}

impl Button {
    /// Whether a point of the client area is on it. The top few pixels aren't:
    /// they resize the window.
    #[cfg_attr(not(windows), allow(dead_code))]
    fn holds(self, client_width: i32, scale: f32, x: i32, y: i32) -> bool {
        const EDGE: f32 = 6.0;
        let right = client_width as f32 - self.from_right * scale;
        let (x, y) = (x as f32, y as f32);
        x >= right - self.width * scale && x < right && y >= EDGE * scale && y < self.height * scale
    }
}

/// Looks after a main window that has just opened.
pub fn attach(hwnd: Option<usize>) {
    #[cfg(windows)]
    if let Some(hwnd) = hwnd {
        win::attach(hwnd as isize);
    }
    #[cfg(not(windows))]
    let _ = hwnd;
}

/// Keeps the window at the size it's given, out of Windows' hands. If Windows
/// has it maximised or snapped to a side of the screen, that ends first:
/// otherwise the first drag would bring back the size from before. Call it
/// from the UI thread.
pub fn set_fixed(fixed: bool) {
    #[cfg(windows)]
    win::set_fixed(fixed);
    #[cfg(not(windows))]
    let _ = fixed;
}

/// Where the maximise button is now, if there is one.
pub fn set_maximize_button(button: Option<Button>) {
    #[cfg(windows)]
    win::set_button(button);
    #[cfg(not(windows))]
    let _ = button;
}

#[cfg(windows)]
mod win {
    use super::Button;
    use std::cell::Cell;
    use std::ffi::c_void;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::ScreenToClient;
    use windows::Win32::UI::Controls::WM_MOUSELEAVE;
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetCapture, TrackMouseEvent, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TRACKMOUSEEVENT_FLAGS};
    use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClientRect, GetCursorPos, GetWindowLongW, IsIconic, IsWindowVisible, SetWindowLongW, ShowWindow, ShowWindowAsync, WindowFromPoint, GWL_STYLE, HTMAXBUTTON, SC_MAXIMIZE, SIZE_MAXIMIZED, STYLESTRUCT, SW_RESTORE,
        WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCDESTROY, WM_NCHITTEST, WM_NCLBUTTONDBLCLK, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_NCMOUSELEAVE, WM_NCMOUSEMOVE, WM_SIZE, WM_STYLECHANGING,
        WM_SYSCOMMAND, WS_MAXIMIZEBOX,
    };

    /// Tells our subclass apart from any other on the window.
    const SUBCLASS_ID: usize = 0x7A02;

    // Everything here runs on the UI thread, which owns the windows.
    thread_local! {
        static WINDOW: Cell<isize> = const { Cell::new(0) };
        static FIXED: Cell<bool> = const { Cell::new(false) };
        static BUTTON: Cell<Option<Button>> = const { Cell::new(None) };
        /// The pointer is on the maximise button, as far as winit was told.
        static OVER: Cell<bool> = const { Cell::new(false) };
        /// Windows has said that it left the button while it was still there.
        static MISSED: Cell<bool> = const { Cell::new(false) };
        /// winit was told that the pointer left, and of no move since.
        static GONE: Cell<bool> = const { Cell::new(false) };
    }

    pub fn attach(hwnd: isize) {
        let h = HWND(hwnd as *mut c_void);
        // SAFETY: `hwnd` is the app's main window, created on this thread,
        // which is the thread a subclass must be set from. The subclass
        // procedure is a plain function that lives as long as the program.
        if !unsafe { SetWindowSubclass(h, Some(subclass), SUBCLASS_ID, 0) }.as_bool() {
            log::warn!("couldn't subclass the window: no snap menu on its maximise button");
            return;
        }
        WINDOW.set(hwnd);
        if FIXED.get() {
            set_fixed(true);
        }
    }

    pub fn set_button(button: Option<Button>) {
        BUTTON.set(button);
    }

    pub fn set_fixed(fixed: bool) {
        FIXED.set(fixed);
        let hwnd = WINDOW.get();
        if hwnd == 0 {
            return;
        }
        let h = HWND(hwnd as *mut c_void);
        // SAFETY: plain calls on a window of this thread, which is forgotten
        // when it's destroyed.
        unsafe {
            if fixed && IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() {
                // Back from maximised or snapped; nothing happens to a window that is neither.
                let _ = ShowWindow(h, SW_RESTORE);
            }
            let style = GetWindowLongW(h, GWL_STYLE) as u32;
            let with = if fixed { style & !WS_MAXIMIZEBOX.0 } else { style | WS_MAXIMIZEBOX.0 };
            if with != style {
                SetWindowLongW(h, GWL_STYLE, with as i32);
            }
        }
    }

    /// The point in `lparam` (screen pixels), in the client area's.
    fn client_point(hwnd: HWND, lparam: LPARAM) -> POINT {
        let mut p = POINT { x: (lparam.0 & 0xFFFF) as i16 as i32, y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32 };
        // SAFETY: a plain conversion, on a point that outlives the call.
        let _ = unsafe { ScreenToClient(hwnd, &mut p) };
        p
    }

    fn on_button(hwnd: HWND, p: POINT) -> bool {
        let Some(button) = BUTTON.get().filter(|_| !FIXED.get()) else { return false };
        let mut client = RECT::default();
        // SAFETY: plain queries about our own window.
        let (known, dpi) = unsafe { (GetClientRect(hwnd, &mut client).is_ok(), GetDpiForWindow(hwnd)) };
        known && dpi > 0 && button.holds(client.right, dpi as f32 / 96.0, p.x, p.y)
    }

    /// Whether the pointer is on the button now, whatever the messages say.
    fn still_on_button(hwnd: HWND) -> bool {
        let mut p = POINT::default();
        // SAFETY: plain queries, into a point that outlives the calls.
        unsafe { GetCursorPos(&mut p).is_ok() && WindowFromPoint(p) == hwnd && ScreenToClient(hwnd, &mut p).as_bool() && on_button(hwnd, p) }
    }

    /// Hands winit a pointer message as if the button were an ordinary part of the window.
    fn as_client(hwnd: HWND, msg: u32, lparam: LPARAM) -> LRESULT {
        let p = client_point(hwnd, lparam);
        let point = LPARAM((((p.y as u16 as u32) << 16) | p.x as u16 as u32) as isize);
        back(hwnd, msg, point);
        // SAFETY: passing a message on, from within the subclass procedure.
        unsafe { DefSubclassProc(hwnd, msg, WPARAM(0), point) }
    }

    /// Before a move or a press at `point`: if the pointer had left, winit
    /// hears that it's back, even where it was before.
    fn back(hwnd: HWND, msg: u32, point: LPARAM) {
        if matches!(msg, WM_MOUSEMOVE | WM_LBUTTONDOWN) && GONE.replace(false) {
            // One pixel to the side, then the spot itself.
            for point in [LPARAM(point.0 ^ 1), point] {
                // SAFETY: passing a message on, from within the subclass procedure.
                unsafe { DefSubclassProc(hwnd, WM_MOUSEMOVE, WPARAM(0), point) };
            }
        }
    }

    /// Asks for one message when the pointer leaves that part of the window.
    fn track(hwnd: HWND, flags: TRACKMOUSEEVENT_FLAGS) {
        let mut ask = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: flags, hwndTrack: hwnd, dwHoverTime: 0 };
        // SAFETY: a correctly sized request that outlives the call.
        let _ = unsafe { TrackMouseEvent(&mut ask) };
    }

    unsafe extern "system" fn subclass(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, _id: usize, _data: usize) -> LRESULT {
        let max_button = wparam.0 == HTMAXBUTTON as usize;
        if matches!(msg, WM_NCMOUSEMOVE | WM_NCLBUTTONDOWN | WM_NCLBUTTONUP | WM_NCMOUSELEAVE | WM_MOUSELEAVE | WM_LBUTTONDOWN | WM_LBUTTONUP) {
            log::trace!("pointer message {msg:#06x} on part {} of the frame, on the maximise button: {}", wparam.0, OVER.get());
        }
        back(hwnd, msg, lparam);
        match msg {
            // winit sets the whole style again whenever something about the
            // window changes: the Winamp player stays without a maximise button.
            WM_STYLECHANGING if FIXED.get() && wparam.0 as i32 == GWL_STYLE.0 && lparam.0 != 0 => {
                // SAFETY: with this message Windows passes a STYLESTRUCT that may be changed.
                let change = unsafe { &mut *(lparam.0 as *mut STYLESTRUCT) };
                change.styleNew &= !WS_MAXIMIZEBOX.0;
            }
            WM_SYSCOMMAND if FIXED.get() && wparam.0 as u32 & 0xFFF0 == SC_MAXIMIZE => return LRESULT(0),
            // Another program did it all the same: straight back, once this is through.
            WM_SIZE if FIXED.get() && wparam.0 == SIZE_MAXIMIZED as usize => {
                // SAFETY: a plain call; it only posts a request to this thread.
                let _ = unsafe { ShowWindowAsync(hwnd, SW_RESTORE) };
            }
            WM_NCHITTEST if on_button(hwnd, client_point(hwnd, lparam)) => return LRESULT(HTMAXBUTTON as isize),
            // From here on the maximise button counts as part of the frame, so
            // the pointer's messages come in another form. winit, and with it
            // the button the app draws, gets them in the usual one.
            WM_NCMOUSEMOVE if max_button => {
                if !OVER.replace(true) {
                    track(hwnd, TME_LEAVE | TME_NONCLIENT);
                }
                MISSED.set(false);
                as_client(hwnd, WM_MOUSEMOVE, lparam);
            }
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if max_button => return as_client(hwnd, WM_LBUTTONDOWN, lparam),
            WM_NCLBUTTONUP if max_button => return as_client(hwnd, WM_LBUTTONUP, lparam),
            // Off the client area, but onto the button.
            WM_MOUSELEAVE if OVER.get() => return LRESULT(0),
            WM_MOUSELEAVE => GONE.set(true),
            // From the button back into the window. (While it's pressed the
            // moves come as ordinary ones wherever the pointer is.)
            // SAFETY: a plain query.
            WM_MOUSEMOVE if OVER.get() && unsafe { GetCapture() } != hwnd => {
                OVER.set(false);
                track(hwnd, TME_LEAVE);
            }
            // winit holds on to the mouse while a button is down, and Windows
            // says of that too that the pointer left the frame. Told so in the
            // middle of a click, the app would think it had left the button.
            WM_NCMOUSELEAVE if OVER.get() && still_on_button(hwnd) => {
                // Ask for the real one: once, or a wrong answer could go round and round.
                if !MISSED.replace(true) {
                    track(hwnd, TME_LEAVE | TME_NONCLIENT);
                }
                return LRESULT(0);
            }
            WM_NCMOUSELEAVE if OVER.replace(false) => {
                GONE.set(true);
                // SAFETY: passing a message on, from within the subclass procedure.
                unsafe { DefSubclassProc(hwnd, WM_MOUSELEAVE, WPARAM(0), LPARAM(0)) };
            }
            // Let go on the button: from here on its leaving can be told again.
            WM_LBUTTONUP if OVER.get() => {
                // SAFETY: passing the message on, from within the subclass procedure.
                let result = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
                if still_on_button(hwnd) {
                    track(hwnd, TME_LEAVE | TME_NONCLIENT);
                }
                return result;
            }
            WM_NCDESTROY => {
                WINDOW.set(0);
                OVER.set(false);
                // SAFETY: removing our own subclass from the window it's on, on its thread.
                let _ = unsafe { RemoveWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID) };
            }
            _ => {}
        }
        // SAFETY: passing the message on, as a subclass procedure must.
        unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_button_is_where_the_title_bar_draws_it() {
        let b = Button { from_right: 46.0, width: 44.0, height: 40.0 };
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let width = (1100.0 * scale) as i32;
            let at = |x: f32, y: f32| b.holds(width, scale, (x * scale) as i32, (y * scale) as i32);
            // Its middle, and just inside its corners.
            assert!(at(1100.0 - 68.0, 20.0));
            assert!(at(1100.0 - 89.0, 8.0));
            assert!(at(1100.0 - 47.0, 39.0));
            // Minimise, close, the page under it, and the edge that resizes the window.
            assert!(!at(1100.0 - 100.0, 20.0));
            assert!(!at(1100.0 - 30.0, 20.0));
            assert!(!at(1100.0 - 68.0, 42.0));
            assert!(!at(1100.0 - 68.0, 2.0));
        }
    }
}
