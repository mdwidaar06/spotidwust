//! Play controls in the taskbar's window preview (Windows): hovering
//! Spotidwid's taskbar button shows Previous, Play or Pause, and Next under
//! the thumbnail, as Spotify and Windows Media Player have.
//!
//! The buttons go on the main window (the mini player is that window too;
//! the pop-out player has no taskbar button). Windows asks for them to be
//! added each time it makes the window's taskbar button: once at start,
//! again when the window comes back from the tray, and after Explorer
//! restarts. It says so with the registered `TaskbarButtonCreated` message,
//! and a click arrives as `WM_COMMAND` with `THBN_CLICKED`. winit owns the
//! window procedure, so the window is subclassed (`SetWindowSubclass`) to
//! hear both; everything else goes on to winit untouched. Clicks go on the
//! bus as the tray's Previous, Play / pause and Next do.
//!
//! The icons are drawn here, white and antialiased, at the system's small
//! icon size. Drawing, button ids and the bookkeeping of what each window's
//! toolbar shows are plain functions, tested on every system; only the
//! calls into Windows are Windows-only. Elsewhere `attach` and
//! `set_playing` do nothing.
//!
//! Nothing here can stop the app: if a step fails, the window just has no
//! buttons.
#![cfg_attr(not(windows), allow(dead_code))]

/// Puts the buttons on the main window. Call it each time a main window
/// opens; `hwnd` is its handle (`None` off Windows).
#[allow(unused_variables)]
pub fn attach(hwnd: Option<usize>, playing: bool) {
    #[cfg(windows)]
    if let Some(hwnd) = hwnd {
        win::attach(hwnd as isize, playing);
    }
}

/// The middle button follows playback: Pause while playing, Play otherwise.
/// Cheap enough to call after every message: it does nothing unless the
/// buttons are up and show the other state.
#[allow(unused_variables)]
pub fn set_playing(playing: bool) {
    #[cfg(windows)]
    win::set_playing(playing);
}

// --- Buttons -----------------------------------------------------------------

/// The `WM_COMMAND` notification code for a thumbnail button click.
const THBN_CLICKED: u32 = 0x1800;
/// The first button's command id; the others follow.
const FIRST_ID: u32 = 0x7A01;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Button {
    Previous,
    PlayPause,
    Next,
}

impl Button {
    /// In the order they sit under the thumbnail.
    const ALL: [Button; 3] = [Button::Previous, Button::PlayPause, Button::Next];

    fn id(self) -> u32 {
        FIRST_ID + self as u32
    }

    fn from_id(id: u32) -> Option<Button> {
        Button::ALL.into_iter().find(|b| b.id() == id)
    }

    /// What a click asks of the app: the same as the tray's items.
    fn action(self) -> super::Ext {
        match self {
            Button::Previous => super::Ext::Previous,
            Button::PlayPause => super::Ext::Toggle,
            Button::Next => super::Ext::Next,
        }
    }

    fn tip(self, playing: bool) -> &'static str {
        match self {
            Button::Previous => "Previous",
            Button::PlayPause if playing => "Pause",
            Button::PlayPause => "Play",
            Button::Next => "Next",
        }
    }

    fn glyph(self, playing: bool) -> Glyph {
        match self {
            Button::Previous => Glyph::Previous,
            Button::PlayPause if playing => Glyph::Pause,
            Button::PlayPause => Glyph::Play,
            Button::Next => Glyph::Next,
        }
    }
}

/// The button a `WM_COMMAND`'s `wParam` reports clicked, if it's one of ours:
/// the notification code is in the high word, the button's id in the low one.
fn clicked(wparam: usize) -> Option<Button> {
    if (wparam >> 16) & 0xFFFF != THBN_CLICKED as usize {
        return None;
    }
    Button::from_id((wparam & 0xFFFF) as u32)
}

// --- What each window's toolbar shows ---------------------------------------

/// A call to make into the taskbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// Put all three buttons on (or, if they're on already, set them).
    Add { playing: bool },
    /// Set the middle button.
    Update { playing: bool },
}

/// One window's toolbar, as far as the app knows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Toolbar {
    /// The buttons are on the window's taskbar button.
    added: bool,
    /// What the middle button was last set to (true: it shows Pause).
    playing: bool,
}

impl Toolbar {
    /// Nothing to do unless the buttons are up and show the other state.
    fn follow(&self, playing: bool) -> Option<Step> {
        (self.added && self.playing != playing).then_some(Step::Update { playing })
    }

    fn done(&mut self, step: Step, ok: bool) {
        match step {
            Step::Add { playing } => {
                if ok {
                    *self = Toolbar { added: true, playing };
                }
            }
            // Counted as done even when refused, so a refusal isn't retried
            // after every message. The next change tries again, and a new
            // taskbar button gets everything afresh.
            Step::Update { playing } => self.playing = playing,
        }
    }
}

/// The toolbars of the main windows (usually one), by window handle.
#[derive(Debug, Default)]
struct State {
    playing: bool,
    windows: Vec<(isize, Toolbar)>,
}

impl State {
    fn track(&mut self, hwnd: isize) {
        if !self.windows.iter().any(|(h, _)| *h == hwnd) {
            self.windows.push((hwnd, Toolbar::default()));
        }
    }

    fn forget(&mut self, hwnd: isize) {
        self.windows.retain(|(h, _)| *h != hwnd);
    }

    /// The taskbar made the window's button: the buttons go on afresh,
    /// showing what plays now.
    fn button_created(&self, hwnd: isize) -> Option<Step> {
        self.windows.iter().any(|(h, _)| *h == hwnd).then_some(Step::Add { playing: self.playing })
    }

    /// The calls that bring every toolbar in line with `playing`. None,
    /// without allocating, when they all show it already.
    fn follow(&mut self, playing: bool) -> Vec<(isize, Step)> {
        self.playing = playing;
        self.windows.iter().filter_map(|(h, t)| Some((*h, t.follow(playing)?))).collect()
    }

    fn done(&mut self, hwnd: isize, step: Step, ok: bool) {
        if let Some((_, t)) = self.windows.iter_mut().find(|(h, _)| *h == hwnd) {
            t.done(step, ok);
        }
    }
}

// --- Icons -------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Glyph {
    Previous,
    Play,
    Pause,
    Next,
}

impl Glyph {
    const ALL: [Glyph; 4] = [Glyph::Previous, Glyph::Play, Glyph::Pause, Glyph::Next];
}

/// Shapes on a 24-unit grid (Lucide's), before the corners are rounded by
/// `ROUND`, which also grows each shape by that much all round.
type Shape = &'static [(f32, f32)];
const GRID: f32 = 24.0;
const ROUND: f32 = 1.0;
/// Its centroid sits on the middle, so it looks centred.
const PLAY: &[Shape] = &[&[(8.3, 5.5), (19.3, 12.0), (8.3, 18.5)]];
const PAUSE: &[Shape] = &[&[(7.5, 6.0), (9.0, 6.0), (9.0, 18.0), (7.5, 18.0)], &[(15.0, 6.0), (16.5, 6.0), (16.5, 18.0), (15.0, 18.0)]];
/// Previous is this, mirrored.
const NEXT: &[Shape] = &[&[(5.0, 6.0), (14.0, 12.0), (5.0, 18.0)], &[(18.0, 6.0), (19.0, 6.0), (19.0, 18.0), (18.0, 18.0)]];

/// Signed distance from `p` to a polygon: negative inside. (Inigo Quilez's
/// `sdPolygon`.)
fn distance(p: (f32, f32), v: &[(f32, f32)]) -> f32 {
    let Some(first) = v.first() else { return f32::INFINITY };
    let mut d = (p.0 - first.0).powi(2) + (p.1 - first.1).powi(2);
    let mut sign = 1.0;
    let mut j = v.len() - 1;
    for i in 0..v.len() {
        let (vi, vj) = (v[i], v[j]);
        let e = (vj.0 - vi.0, vj.1 - vi.1);
        let w = (p.0 - vi.0, p.1 - vi.1);
        let t = ((w.0 * e.0 + w.1 * e.1) / (e.0 * e.0 + e.1 * e.1)).clamp(0.0, 1.0);
        let b = (w.0 - e.0 * t, w.1 - e.1 * t);
        d = d.min(b.0 * b.0 + b.1 * b.1);
        let c = [p.1 >= vi.1, p.1 < vj.1, e.0 * w.1 > e.1 * w.0];
        if c.iter().all(|&x| x) || c.iter().all(|&x| !x) {
            sign = -sign;
        }
        j = i;
    }
    sign * d.sqrt()
}

/// Moves a shape's straight sides (the bars' edges, a triangle's back) onto
/// pixel edges, so they come out crisp rather than half covered. Rounding
/// is measured from the middle, so mirror-image shapes stay mirror images.
fn snap(shape: &mut [(f32, f32)], scale: f32) {
    let mid = GRID / 2.0;
    for axis in [0, 1] {
        let get = |p: &(f32, f32)| if axis == 0 { p.0 } else { p.1 };
        let lo = shape.iter().map(get).fold(f32::INFINITY, f32::min);
        let hi = shape.iter().map(get).fold(f32::NEG_INFINITY, f32::max);
        // Rounding grows the drawn shape by ROUND past its vertices.
        for (side, grow) in [(lo, -ROUND), (hi, ROUND)] {
            let on = |p: &(f32, f32)| (get(p) - side).abs() < 1e-4;
            // A side, not a lone corner such as a triangle's tip.
            if shape.iter().filter(|p| on(p)).count() < 2 {
                continue;
            }
            let to = mid + ((side + grow - mid) * scale).round() / scale - grow;
            for p in shape.iter_mut().filter(|p| on(p)) {
                *(if axis == 0 { &mut p.0 } else { &mut p.1 }) = to;
            }
        }
    }
}

/// Draws `glyph` in white on a transparent `size`×`size` square: BGRA bytes,
/// rows top to bottom, straight (not premultiplied) alpha, edges
/// antialiased. Fully transparent pixels are all zero.
fn draw(glyph: Glyph, size: u32) -> Vec<u8> {
    let (shapes, mirror) = match glyph {
        Glyph::Previous => (NEXT, true),
        Glyph::Play => (PLAY, false),
        Glyph::Pause => (PAUSE, false),
        Glyph::Next => (NEXT, false),
    };
    let scale = size as f32 / GRID;
    let shapes: Vec<Vec<(f32, f32)>> = shapes
        .iter()
        .map(|s| {
            let mut s: Vec<_> = s.iter().map(|&(x, y)| (if mirror { GRID - x } else { x }, y)).collect();
            snap(&mut s, scale);
            s
        })
        .collect();
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            // The pixel's centre, on the grid.
            let p = ((x as f32 + 0.5) / scale, (y as f32 + 0.5) / scale);
            let d = shapes.iter().map(|s| distance(p, s) - ROUND).fold(f32::INFINITY, f32::min);
            // Coverage from the distance in pixels: a one-pixel ramp across the edge.
            let a = (0.5 - d * scale).clamp(0.0, 1.0);
            let a = (a * 255.0).round() as u8;
            out.extend_from_slice(&if a == 0 { [0; 4] } else { [255, 255, 255, a] });
        }
    }
    out
}

/// The monochrome mask an icon also needs, for anything that draws it
/// without alpha: a bit per pixel, set where the pixel is (mostly)
/// transparent, rows padded to 16 bits as `CreateBitmap` wants.
fn mask(bgra: &[u8], size: u32) -> Vec<u8> {
    let size = size as usize;
    let row = size.div_ceil(16) * 2;
    let mut out = vec![0u8; row * size];
    for (i, px) in bgra.as_chunks::<4>().0.iter().enumerate().take(size * size) {
        if px[3] < 128 {
            let (y, x) = (i / size, i % size);
            out[y * row + x / 8] |= 0x80 >> (x % 8);
        }
    }
    out
}

// --- Windows -----------------------------------------------------------------

#[cfg(windows)]
mod win {
    use super::{clicked, draw, mask, Button, Glyph, State, Step};
    use std::cell::{Cell, OnceCell, RefCell};
    use std::ffi::c_void;
    use windows::core::w;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, TRUE, WPARAM};
    use windows::Win32::Graphics::Gdi::{CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPV5HEADER, BI_BITFIELDS, DIB_RGB_COLORS};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{
        DefSubclassProc, ITaskbarList3, RemoveWindowSubclass, SetWindowSubclass, TaskbarList, THBF_ENABLED, THB_FLAGS, THB_ICON, THB_TOOLTIP, THUMBBUTTON,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        ChangeWindowMessageFilterEx, CreateIconIndirect, GetSystemMetrics, RegisterWindowMessageW, HICON, ICONINFO, MSGFLT_ALLOW, SM_CXSMICON, WM_COMMAND, WM_NCDESTROY,
    };

    /// Tells our subclass apart from any other on the window.
    const SUBCLASS_ID: usize = 0x7A01;

    // Everything lives on the UI thread, which owns the windows. Borrows are
    // never held across a call into Windows: the window procedure can run
    // inside one.
    thread_local! {
        static STATE: RefCell<State> = RefCell::new(State::default());
        static ICONS: OnceCell<Option<[HICON; 4]>> = const { OnceCell::new() };
        static BUTTON_CREATED: Cell<u32> = const { Cell::new(0) };
        static COM: Cell<bool> = const { Cell::new(false) };
    }

    fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
        STATE.try_with(|s| s.try_borrow_mut().ok().map(|mut s| f(&mut s))).ok().flatten()
    }

    fn button_created_message() -> u32 {
        BUTTON_CREATED
            .try_with(|m| {
                if m.get() == 0 {
                    // SAFETY: a constant, NUL-terminated string.
                    m.set(unsafe { RegisterWindowMessageW(w!("TaskbarButtonCreated")) });
                }
                m.get()
            })
            .unwrap_or(0)
    }

    /// winit has normally initialised COM on this thread already (it does for
    /// drag and drop); then this only adds a reference. It's never undone:
    /// it lasts as long as the thread.
    fn com() {
        let _ = COM.try_with(|done| {
            if !done.replace(true) {
                // SAFETY: no reserved pointer; any outcome leaves COM usable or reports why the next call fails.
                let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            }
        });
    }

    pub fn attach(hwnd: isize, playing: bool) {
        let message = button_created_message();
        if message == 0 {
            log::warn!("taskbar buttons unavailable: couldn't register TaskbarButtonCreated");
            return;
        }
        com();
        let h = HWND(hwnd as *mut c_void);
        // SAFETY: `hwnd` is the app's main window, created on this thread,
        // which is the thread a subclass must be set from. The subclass
        // procedure is a plain function that lives as long as the program.
        unsafe {
            // Explorer isn't elevated: if Spotidwid is, its messages need letting through.
            let _ = ChangeWindowMessageFilterEx(h, message, MSGFLT_ALLOW, None);
            let _ = ChangeWindowMessageFilterEx(h, WM_COMMAND, MSGFLT_ALLOW, None);
            if !SetWindowSubclass(h, Some(subclass), SUBCLASS_ID, 0).as_bool() {
                log::warn!("taskbar buttons unavailable: couldn't subclass the window");
                return;
            }
        }
        with_state(|s| {
            s.playing = playing;
            s.track(hwnd);
        });
        // The taskbar has usually made the window's button already, before
        // anyone listened for it.
        button_created(hwnd, false);
    }

    pub fn set_playing(playing: bool) {
        let Some(work) = with_state(|s| s.follow(playing)) else { return };
        for (hwnd, step) in work {
            let ok = apply(hwnd, step);
            if !ok {
                log::debug!("taskbar: couldn't set the play button");
            }
            with_state(|s| s.done(hwnd, step, ok));
        }
    }

    /// The window's taskbar button exists (`told`: Windows said so just now).
    fn button_created(hwnd: isize, told: bool) {
        let Some(Some(step)) = with_state(|s| s.button_created(hwnd)) else { return };
        let ok = apply(hwnd, step);
        with_state(|s| s.done(hwnd, step, ok));
        if ok {
            log::info!("taskbar: thumbnail toolbar added (Previous, Play/Pause, Next)");
        } else if told {
            log::warn!("taskbar: couldn't add the thumbnail toolbar");
        } else {
            log::debug!("taskbar: no taskbar button yet; waiting for TaskbarButtonCreated");
        }
    }

    /// Makes the call. A fresh taskbar object each time (they're cheap, and
    /// rare): one kept from before Explorer restarted might not work.
    fn apply(hwnd: isize, step: Step) -> bool {
        let Some(icons) = icons() else { return false };
        let Some(list) = taskbar() else { return false };
        let h = HWND(hwnd as *mut c_void);
        // SAFETY: plain calls on a live interface with buttons that outlive them.
        unsafe {
            match step {
                Step::Add { playing } => {
                    let buttons = Button::ALL.map(|b| thumb(b, playing, &icons));
                    // Already there (the taskbar told us twice): set them instead.
                    list.ThumbBarAddButtons(h, &buttons).is_ok() || list.ThumbBarUpdateButtons(h, &buttons).is_ok()
                }
                Step::Update { playing } => list.ThumbBarUpdateButtons(h, &[thumb(Button::PlayPause, playing, &icons)]).is_ok(),
            }
        }
    }

    fn taskbar() -> Option<ITaskbarList3> {
        com();
        // SAFETY: creating and initialising a COM object, as documented.
        unsafe {
            let list: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER).map_err(|e| log::debug!("taskbar: {e}")).ok()?;
            list.HrInit().map_err(|e| log::debug!("taskbar: {e}")).ok()?;
            Some(list)
        }
    }

    fn thumb(button: Button, playing: bool, icons: &[HICON; 4]) -> THUMBBUTTON {
        let glyph = button.glyph(playing);
        let mut b = THUMBBUTTON {
            dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
            iId: button.id(),
            hIcon: icons[Glyph::ALL.iter().position(|g| *g == glyph).unwrap_or(0)],
            dwFlags: THBF_ENABLED,
            ..Default::default()
        };
        // The tooltip, NUL-terminated (the rest of the array is zero).
        for (to, from) in b.szTip.iter_mut().zip(button.tip(playing).encode_utf16().take(259)) {
            *to = from;
        }
        b
    }

    /// The four icons at the system's small-icon size (16 px at 100 %, more
    /// at higher scaling), made once and kept for the life of the app.
    fn icons() -> Option<[HICON; 4]> {
        ICONS
            .try_with(|c| {
                *c.get_or_init(|| {
                    // SAFETY: a plain query.
                    let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64) as u32;
                    let mut out = [HICON(std::ptr::null_mut()); 4];
                    for (slot, glyph) in out.iter_mut().zip(Glyph::ALL) {
                        *slot = icon(&draw(glyph, size), size)?;
                    }
                    Some(out)
                })
            })
            .ok()
            .flatten()
    }

    /// A 32-bit icon with alpha, the way Windows documents making one: a
    /// top-down ARGB DIB section for the colour and a monochrome mask.
    fn icon(bgra: &[u8], size: u32) -> Option<HICON> {
        let s = size as i32;
        if bgra.len() != (size * size * 4) as usize {
            return None;
        }
        let header = BITMAPV5HEADER {
            bV5Size: size_of::<BITMAPV5HEADER>() as u32,
            bV5Width: s,
            // Negative: rows top to bottom, as drawn.
            bV5Height: -s,
            bV5Planes: 1,
            bV5BitCount: 32,
            bV5Compression: BI_BITFIELDS,
            bV5RedMask: 0x00FF_0000,
            bV5GreenMask: 0x0000_FF00,
            bV5BlueMask: 0x0000_00FF,
            bV5AlphaMask: 0xFF00_0000,
            ..Default::default()
        };
        let mask_bits = mask(bgra, size);
        let mut bits: *mut c_void = std::ptr::null_mut();
        // SAFETY: the header describes a size×size 32-bit bitmap, so the DIB
        // section's memory holds exactly `bgra.len()` bytes (checked above);
        // the mask has 16-bit-padded rows of 1-bit pixels, as CreateBitmap
        // reads them. The icon copies both bitmaps, which are then deleted.
        unsafe {
            let color = CreateDIBSection(None, std::ptr::from_ref(&header).cast::<BITMAPINFO>(), DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            if bits.is_null() {
                let _ = DeleteObject(color.into());
                return None;
            }
            std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits.cast::<u8>(), bgra.len());
            let mono = CreateBitmap(s, s, 1, 1, Some(mask_bits.as_ptr().cast()));
            let info = ICONINFO { fIcon: TRUE, xHotspot: 0, yHotspot: 0, hbmMask: mono, hbmColor: color };
            let icon = if mono.is_invalid() { None } else { CreateIconIndirect(&info).ok() };
            let _ = DeleteObject(color.into());
            if !mono.is_invalid() {
                let _ = DeleteObject(mono.into());
            }
            icon
        }
    }

    /// Hears the taskbar for the window; everything else goes on to winit.
    unsafe extern "system" fn subclass(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, _id: usize, _data: usize) -> LRESULT {
        if msg == WM_COMMAND {
            if let Some(button) = clicked(wparam.0) {
                super::super::send(button.action());
                return LRESULT(0);
            }
        } else if msg == WM_NCDESTROY {
            with_state(|s| s.forget(hwnd.0 as isize));
            // SAFETY: removing our own subclass from the window it's on, on its thread.
            let _ = unsafe { RemoveWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID) };
        } else if msg == BUTTON_CREATED.try_with(Cell::get).unwrap_or(0) && msg != 0 {
            button_created(hwnd.0 as isize, true);
        }
        // SAFETY: passing the message on, as a subclass procedure must.
        unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::Ext;

    const SIZES: [u32; 5] = [16, 20, 24, 32, 48];

    fn pixels(px: &[u8]) -> &[[u8; 4]] {
        px.as_chunks::<4>().0
    }

    fn alpha(px: &[u8], size: u32, x: u32, y: u32) -> u8 {
        px[((y * size + x) * 4 + 3) as usize]
    }

    #[test]
    fn ids_round_trip_and_map_to_the_trays_actions() {
        let ids: Vec<u32> = Button::ALL.iter().map(|b| b.id()).collect();
        assert_eq!(ids, [FIRST_ID, FIRST_ID + 1, FIRST_ID + 2]);
        for b in Button::ALL {
            assert_eq!(Button::from_id(b.id()), Some(b));
            // Fits the low word of wParam.
            assert!(b.id() <= 0xFFFF);
        }
        assert_eq!(Button::from_id(FIRST_ID - 1), None);
        assert_eq!(Button::from_id(FIRST_ID + 3), None);
        assert!(matches!(Button::Previous.action(), Ext::Previous));
        assert!(matches!(Button::PlayPause.action(), Ext::Toggle));
        assert!(matches!(Button::Next.action(), Ext::Next));
    }

    #[test]
    fn tooltips_and_icons_follow_playback() {
        assert_eq!(Button::PlayPause.tip(false), "Play");
        assert_eq!(Button::PlayPause.tip(true), "Pause");
        assert_eq!(Button::PlayPause.glyph(false), Glyph::Play);
        assert_eq!(Button::PlayPause.glyph(true), Glyph::Pause);
        for playing in [false, true] {
            assert_eq!(Button::Previous.tip(playing), "Previous");
            assert_eq!(Button::Next.tip(playing), "Next");
            assert_eq!(Button::Previous.glyph(playing), Glyph::Previous);
            assert_eq!(Button::Next.glyph(playing), Glyph::Next);
        }
    }

    #[test]
    fn only_thumbnail_clicks_on_our_buttons_count() {
        let wparam = |code: u32, id: u32| ((code as usize) << 16) | id as usize;
        assert_eq!(clicked(wparam(THBN_CLICKED, FIRST_ID)), Some(Button::Previous));
        assert_eq!(clicked(wparam(THBN_CLICKED, FIRST_ID + 1)), Some(Button::PlayPause));
        assert_eq!(clicked(wparam(THBN_CLICKED, FIRST_ID + 2)), Some(Button::Next));
        // A menu or accelerator command with the same id, or another id.
        assert_eq!(clicked(wparam(0, FIRST_ID + 1)), None);
        assert_eq!(clicked(wparam(1, FIRST_ID + 1)), None);
        assert_eq!(clicked(wparam(THBN_CLICKED, 7)), None);
        // 64-bit wParam: bits above the two words don't matter.
        assert_eq!(clicked((1usize << 40) | wparam(THBN_CLICKED, FIRST_ID)), Some(Button::Previous));
    }

    #[cfg(windows)]
    #[test]
    fn notification_code_matches_windows() {
        assert_eq!(THBN_CLICKED, windows::Win32::UI::Shell::THBN_CLICKED);
    }

    #[test]
    fn buttons_wait_for_the_taskbar_button() {
        let mut s = State::default();
        s.track(1);
        // Not added yet: playback changes ask for nothing.
        assert!(s.follow(true).is_empty());
        // The taskbar's button exists: add, showing what plays.
        assert_eq!(s.button_created(1), Some(Step::Add { playing: true }));
        // Unknown windows (the pop-out player) are left alone.
        assert_eq!(s.button_created(2), None);
    }

    #[test]
    fn the_play_button_updates_only_on_a_change() {
        let mut s = State { playing: false, ..State::default() };
        s.track(1);
        s.done(1, Step::Add { playing: false }, true);
        assert!(s.follow(false).is_empty());
        assert_eq!(s.follow(true), [(1, Step::Update { playing: true })]);
        s.done(1, Step::Update { playing: true }, true);
        assert!(s.follow(true).is_empty());
        assert_eq!(s.follow(false), [(1, Step::Update { playing: false })]);
    }

    #[test]
    fn a_refused_update_is_not_retried_every_message() {
        let mut s = State::default();
        s.track(1);
        s.done(1, Step::Add { playing: false }, true);
        let work = s.follow(true);
        assert_eq!(work, [(1, Step::Update { playing: true })]);
        s.done(1, Step::Update { playing: true }, false);
        assert!(s.follow(true).is_empty());
        // The next change tries again.
        assert_eq!(s.follow(false), [(1, Step::Update { playing: false })]);
    }

    #[test]
    fn a_refused_add_waits_for_the_next_taskbar_button() {
        let mut s = State::default();
        s.track(1);
        s.done(1, Step::Add { playing: false }, false);
        assert!(s.follow(true).is_empty());
        // Explorer restarts or the window comes back from the tray.
        assert_eq!(s.button_created(1), Some(Step::Add { playing: true }));
        s.done(1, Step::Add { playing: true }, true);
        assert!(s.follow(true).is_empty());
        assert_eq!(s.follow(false), [(1, Step::Update { playing: false })]);
    }

    #[test]
    fn windows_are_tracked_once_and_forgotten() {
        let mut s = State::default();
        s.track(1);
        s.track(1);
        s.track(2);
        assert_eq!(s.windows.len(), 2);
        s.done(1, Step::Add { playing: false }, true);
        s.done(2, Step::Add { playing: false }, true);
        s.forget(1);
        assert_eq!(s.follow(true), [(2, Step::Update { playing: true })]);
        // A window that's gone: nothing happens.
        s.done(1, Step::Update { playing: true }, true);
        assert_eq!(s.button_created(1), None);
    }

    #[test]
    fn glyphs_are_white_with_straight_alpha() {
        for size in SIZES {
            for g in Glyph::ALL {
                let px = draw(g, size);
                assert_eq!(px.len(), (size * size * 4) as usize, "{g:?} at {size}");
                for p in pixels(&px) {
                    assert!(*p == [0, 0, 0, 0] || (p[..3] == [255, 255, 255] && p[3] > 0), "{g:?} at {size}: {p:?}");
                }
                // Transparent corners, a solid middle part, soft edges.
                for (x, y) in [(0, 0), (size - 1, 0), (0, size - 1), (size - 1, size - 1)] {
                    assert_eq!(alpha(&px, size, x, y), 0, "{g:?} at {size}");
                }
                assert!(pixels(&px).iter().any(|p| p[3] == 255), "{g:?} at {size}");
                assert!(pixels(&px).iter().any(|p| p[3] > 0 && p[3] < 255), "{g:?} at {size}: not antialiased");
            }
        }
    }

    #[test]
    fn glyphs_have_their_shapes() {
        for size in SIZES {
            let half = |px: &[u8], left: bool| -> u32 {
                (0..size).flat_map(|y| (0..size).map(move |x| (x, y))).filter(|&(x, _)| (x < size / 2) == left).map(|(x, y)| alpha(px, size, x, y) as u32).sum()
            };
            let mirrored = |a: &[u8], b: &[u8]| (0..size).all(|y| (0..size).all(|x| alpha(a, size, x, y).abs_diff(alpha(b, size, size - 1 - x, y)) <= 1));
            let play = draw(Glyph::Play, size);
            let pause = draw(Glyph::Pause, size);
            let next = draw(Glyph::Next, size);
            let previous = draw(Glyph::Previous, size);
            // Play: solid in the middle, heavier on the left (a triangle pointing right).
            assert_eq!(alpha(&play, size, size / 2, size / 2), 255);
            assert!(half(&play, true) > half(&play, false));
            // Pause: two bars, symmetric, with a gap down the middle.
            assert!(mirrored(&pause, &pause), "pause at {size}");
            assert_eq!(alpha(&pause, size, size / 2, size / 2), 0);
            assert_eq!(alpha(&pause, size, size / 2 - 1, size / 2), 0);
            assert_eq!(alpha(&pause, size, size * 8 / 24, size / 2), 255);
            // Next: the bar on the right; Previous is its mirror image.
            assert_ne!(next, previous);
            assert!(mirrored(&next, &previous), "previous at {size}");
            assert!(alpha(&next, size, size * 3 / 4 + size / 24, size / 2) > 200, "next's bar at {size}");
            assert!(play != pause && play != next);
        }
    }

    #[test]
    fn the_mask_marks_transparent_pixels() {
        for size in SIZES {
            let px = draw(Glyph::Play, size);
            let m = mask(&px, size);
            let row = size.div_ceil(16) as usize * 2;
            assert_eq!(m.len(), row * size as usize);
            for y in 0..size {
                for x in 0..size {
                    let bit = m[y as usize * row + x as usize / 8] & (0x80 >> (x % 8)) != 0;
                    assert_eq!(bit, alpha(&px, size, x, y) < 128, "({x}, {y}) at {size}");
                }
                // Padding bits stay clear.
                for x in size..(row as u32 * 8) {
                    assert_eq!(m[y as usize * row + x as usize / 8] & (0x80 >> (x % 8)), 0);
                }
            }
        }
    }
}
