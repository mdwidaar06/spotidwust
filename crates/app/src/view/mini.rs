//! The Winamp-style mini player: the classic 275×116 main window with the
//! playlist under it, at 1×, 2× or 3×, plus its right-click menu.
//!
//! With a skin, the main window is composed at 1× from the skin's sprite
//! sheets on the CPU (it's tiny) and shown with nearest-neighbour scaling, so
//! the pixel art stays crisp, at Winamp's (and Webamp's) positions, in the
//! skin's own letters (text.bmp) and digits (numbers.bmp or nums_ex.bmp).
//! The skin's playlist window (pledit.bmp) is in `playlist`. Without a skin
//! it wears Spotidwid's own built-in look, drawn as vectors, so it's crisp
//! at any scale too. All text is pixel letters, the skin's or the built-in
//! font's (see `text`). Clicks are mapped back to skin pixels (the cursor
//! divided by the scale).
mod menu;
mod playlist;
mod text;

use crate::app::mini::{self, Control, Mini, Part, VizMode, H, MARQUEE_GAP, MARQUEE_W, PL_H, PL_HEAD, PL_PAD, PL_ROW, SHADE_H, W};
use crate::app::{App, Message};
use crate::live;
use crate::skin::{Pixmap, Rect, Skin};
use crate::ui::theme;
use crate::ui::touch::{claim, Zone};
use iced::advanced::mouse::{click, Click};
use iced::widget::canvas::{self, gradient, Cache, Frame, Geometry, Path, Stroke};
use iced::widget::{button, column, container, image, mouse_area, row, scrollable, stack, Space};
use iced::{mouse, Background, Border, Color, Element, Font, Length, Padding, Point, Rectangle, Renderer, Shadow, Size, Theme};
use spotidwid_core::listen::{BANDS, SCOPE};
use spotidwid_core::queue::Repeat;
use std::cell::{Cell, RefCell};
use std::time::Instant;
use text::{Face, Ink, Line, Placed, Row};

/// For what the pixel letters don't have: Tahoma where the system has it
/// (Windows and macOS do), else the system's own sans-serif.
const SANS: Font = Font::with_name("Tahoma");
/// Where the marquee's text starts: its left edge, and the top of a skin's letters.
const MARQUEE: (i32, i32) = (111, 27);

fn hex(c: u32) -> Color {
    Color::from_rgb8((c >> 16) as u8, (c >> 8 & 0xff) as u8, (c & 0xff) as u8)
}

fn alpha(c: Color, a: f32) -> Color {
    Color { a: c.a * a, ..c }
}

fn rgb(c: [u8; 3]) -> Color {
    Color::from_rgb8(c[0], c[1], c[2])
}

pub fn view(app: &App) -> Element<'_, Message> {
    let s = app.mini_scale();
    let main_h = if app.mini.shaded { SHADE_H } else { H };
    let titles = titles(app);
    let over = text::over(&titles, s, SANS);
    let main = canvas::Canvas::new(Main { app, s, titles }).width(W * s).height(main_h * s);
    let mut col = column![stack![main].extend(over)];
    if app.mini.playlist {
        col = col.push(if app.mini_skinned_playlist() { playlist::view(app, s) } else { playlist(app, s) });
    }
    let base = container(col).width(Length::Fill).height(Length::Fill).style(|_| container::Style { background: Some(Background::Color(Color::BLACK)), ..container::Style::default() });
    let mut layers = stack![base];
    if let Some(toasts) = toasts(app, s) {
        layers = layers.push(toasts);
    }
    if let Some(menu) = menu::view(app, s) {
        layers = layers.push(menu);
    }
    layers.into()
}

/// Messages (a skin that couldn't be read, playback errors), small enough
/// for the mini player. A click dismisses them.
fn toasts(app: &App, s: f32) -> Option<Element<'_, Message>> {
    if app.toasts.is_empty() {
        return None;
    }
    let card = |_: &Theme| container::Style {
        background: Some(Background::Color(hex(0x1b1d21))),
        border: Border { color: alpha(Color::WHITE, 0.14), width: 1.0, radius: 3.0.into() },
        ..container::Style::default()
    };
    const ROOM: i32 = W as i32 - 2 * 14;
    const LINE: i32 = 12;
    let face = Face::of(app.mini.skin.as_deref());
    let toast = |t: &str| {
        let lines = text::wrap(t, ROOM, face, SANS);
        let height = lines.len() as i32 * LINE;
        let row = |(i, left)| Row { base: i as i32 * LINE + face.middle(LINE), left, right: String::new(), colors: [hex(0xe6e9ee).into_rgba8(); 2] };
        text::label(lines.into_iter().enumerate().map(row).collect(), (ROOM, height), s, face, SANS)
    };
    let list = column(app.toasts.iter().map(|t| container(toast(t)).padding([3.0 * s, 8.0 * s]).style(card).into())).spacing(3.0 * s);
    Some(container(mouse_area(list).on_press(Message::DismissToast)).padding(6.0 * s).width(Length::Fill).height(Length::Fill).align_bottom(Length::Fill).into())
}

// --- What the main window shows -----------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum PlayState {
    Play,
    Pause,
    Stop,
}

/// A slider being dragged, with its value (0..1).
#[derive(Debug, Clone, Copy)]
enum Slide {
    Position(f32),
    Volume(f32),
}

/// Everything the main window shows, worked out once per draw.
struct Model<'a> {
    shaded: bool,
    focused: bool,
    playing: bool,
    show_time: bool,
    remaining: bool,
    digits: [u32; 4],
    state: PlayState,
    titles: &'a [Placed],
    kbps: String,
    khz: &'static str,
    volume: f32,
    volume_drag: bool,
    position: f32,
    position_drag: bool,
    /// The position bar has a thumb (a song with a length is loaded).
    thumb: bool,
    playlist: bool,
    shuffle: bool,
    repeat: Repeat,
    pressed: Option<Control>,
    hover: Option<Control>,
    viz: VizMode,
    levels: [f32; BANDS],
    peaks: [f32; BANDS],
    scope: [f32; SCOPE],
    /// The built-in look's display colour: the accent.
    lcd: Color,
    /// A skin's clutter bar: double size and always on top are on.
    double: bool,
    on_top: bool,
}

impl<'a> Model<'a> {
    fn new(app: &'a App, state: &State, titles: &'a [Placed]) -> Self {
        let item = app.player.item.as_ref();
        let duration = item.map_or(0, |i| i.duration_ms) as f32;
        let (position_drag, volume_drag) = match state.drag {
            Some(Slide::Position(f)) => (Some(f), None),
            Some(Slide::Volume(v)) => (None, Some(v)),
            None => (None, None),
        };
        let playhead = app.playhead().ms(Instant::now());
        let at = position_drag.map(|f| f * duration).unwrap_or(playhead);
        let (levels, peaks, scope) = live::meters(|m| (m.levels, m.peaks, m.scope));
        let stopped = app.mini_stopped();
        let state_now = if app.player.playing {
            PlayState::Play
        } else if item.is_none() || stopped {
            PlayState::Stop
        } else {
            PlayState::Pause
        };
        // Demo mode plays nothing, so it has no bitrate: show the usual one.
        let bitrate = if app.player.bitrate > 0 { app.player.bitrate } else if app.demo { 320 } else { 0 };
        let kbps = match item {
            Some(_) if bitrate > 0 => {
                let b = bitrate.to_string();
                format!("{:>3}", &b[b.len().saturating_sub(3)..])
            }
            _ => String::new(),
        };
        Model {
            shaded: app.mini.shaded,
            focused: main_focused(app),
            playing: app.player.playing,
            show_time: item.is_some() && !stopped,
            remaining: app.mini.remaining,
            digits: time_digits(app, at),
            state: state_now,
            titles,
            kbps,
            khz: if item.is_some() { "44" } else { "" },
            volume: volume_drag.unwrap_or(app.player.volume as f32).clamp(0.0, 1.0),
            volume_drag: volume_drag.is_some(),
            position: position_drag.unwrap_or(if duration > 0.0 { (playhead / duration).clamp(0.0, 1.0) } else { 0.0 }),
            position_drag: position_drag.is_some(),
            thumb: duration > 0.0 && item.is_some() && state_now != PlayState::Stop,
            playlist: app.mini.playlist,
            shuffle: app.player.shuffle,
            repeat: app.player.repeat,
            pressed: state.pressed,
            hover: state.hover,
            viz: app.mini.viz,
            levels,
            peaks,
            scope,
            lcd: theme::accent(),
            double: app.prefs.mini_scale >= 2,
            on_top: app.mini.on_top,
        }
    }

    fn pressed(&self, c: Control) -> bool {
        self.pressed == Some(c)
    }
}

/// Whether the title bar is lit: the window has focus, and with a skin's
/// playlist, the main window was clicked last (as in Winamp).
fn main_focused(app: &App) -> bool {
    let skin_playlist = app.mini.playlist && app.mini_skinned_playlist();
    app.focused && (!skin_playlist || app.mini.focus == Part::Main)
}

/// The time displays' digits (mm:ss) at a place in the song, elapsed or
/// remaining.
fn time_digits(app: &App, at_ms: f32) -> [u32; 4] {
    let duration = app.player.item.as_ref().map_or(0, |i| i.duration_ms) as f32;
    let ms = if app.mini.remaining { (duration - at_ms).max(0.0) } else { at_ms };
    let sec = (ms / 1000.0).floor() as u32;
    let (m, ss) = (sec / 60 % 100, sec % 60);
    [m / 10, m % 10, ss / 10, ss % 10]
}

/// How wide a text is in the marquee, in skin pixels.
pub fn text_width(text: &str, skin: Option<&Skin>) -> i32 {
    Line::new(text, Face::of(skin), SANS).w
}

/// The song's title, where the main window has it: in the marquee, where one
/// that doesn't fit goes round, with a gap before it comes again, or in window
/// shade in the title bar of the built-in look.
fn titles(app: &App) -> Vec<Placed> {
    let skin = app.mini.skin.as_deref();
    let face = Face::of(skin);
    if app.mini.shaded {
        let song = app.player.item.as_ref().filter(|_| skin.is_none());
        return song.map(|song| in_title_bar(Line::new(&song.name, face, SANS).spaced(1), true)).into_iter().collect();
    }
    let title = app.mini_title();
    let (base, clip, color) = match skin {
        Some(k) => (text_base(k, MARQUEE.1), text_strip((MARQUEE.0, MARQUEE_W), MARQUEE.1), rgb(k.ink)),
        None => (32, Rect::new(MARQUEE.0, 23, MARQUEE_W, 12), theme::accent()),
    };
    let place = |line: Line, x: i32| Placed { line, at: (MARQUEE.0 + x, base), clip, color: color.into_rgba8() };
    if !app.mini_scrolls(&title) {
        return vec![place(Line::new(&title, face, SANS), 0)];
    }
    let (key, moved) = app.mini.marquee;
    let line = Line::new(&format!("{title}{MARQUEE_GAP}"), face, SANS);
    let round = line.advance;
    let x = if key == super::key_of(&title) { -(moved % round) } else { 0 };
    vec![place(line.clone(), x), place(line, x + round)]
}

/// A line in the middle of the built-in look's title bar.
fn in_title_bar(line: Line, lit: bool) -> Placed {
    let clip = Rect::new(28, 0, 214, 14);
    let color = alpha(hex(TITLE_TEXT), if lit { 1.0 } else { 0.75 }).into_rgba8();
    Placed { at: (clip.x + ((clip.w - line.w) / 2).max(0), 10), line, clip, color }
}

// --- Hit testing, in skin pixels -----------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
enum Hit {
    Control(Control),
    Position,
    Volume,
    Title,
    /// Shown but not clickable (equalizer, balance).
    Inert,
    /// Background: drags the window.
    Empty,
}

/// A skin's window shade: the tiny transport (x, width), as in Winamp.
const SHADE_TRANSPORT: [(Control, f32, f32); 6] =
    [(Control::Prev, 169.0, 7.0), (Control::Play, 176.0, 10.0), (Control::Pause, 186.0, 9.0), (Control::Stop, 195.0, 9.0), (Control::Next, 204.0, 10.0), (Control::Eject, 215.0, 10.0)];

/// A skin's clutter bar, left of the display: its buttons from the top (y, height).
const CLUTTER: [(Control, f32, f32); 5] = [(Control::Menu, 25.0, 8.0), (Control::OnTop, 33.0, 7.0), (Control::Info, 40.0, 7.0), (Control::Double, 47.0, 8.0), (Control::Visualiser, 55.0, 7.0)];

const TITLE_BUTTONS: [(f32, Control); 4] = [(6.0, Control::Options), (244.0, Control::Minimize), (254.0, Control::Shade), (264.0, Control::Close)];

/// The transport row: control, box (x, y, w, h).
const TRANSPORT: [(Control, f32, f32, f32, f32); 6] = [
    (Control::Prev, 16.0, 88.0, 23.0, 18.0),
    (Control::Play, 39.0, 88.0, 23.0, 18.0),
    (Control::Pause, 62.0, 88.0, 23.0, 18.0),
    (Control::Stop, 85.0, 88.0, 23.0, 18.0),
    (Control::Next, 108.0, 88.0, 22.0, 18.0),
    (Control::Eject, 136.0, 89.0, 22.0, 16.0),
];

const BUTTONS: [(Control, f32, f32, f32, f32); 5] = [
    (Control::Time, 36.0, 26.0, 63.0, 13.0),
    (Control::Visualiser, 24.0, 43.0, 76.0, 16.0),
    (Control::Playlist, 242.0, 58.0, 23.0, 12.0),
    (Control::Shuffle, 164.0, 89.0, 47.0, 15.0),
    (Control::Repeat, 210.0, 89.0, 28.0, 15.0),
];

/// What's under a point of the main window. A skin has more to click: the
/// clutter bar, and the transport, position bar and time of window shade.
fn hit(p: Point, shaded: bool, skinned: bool) -> Hit {
    let inside = |x: f32, y: f32, w: f32, h: f32| p.x >= x && p.x < x + w && p.y >= y && p.y < y + h;
    for (x, c) in TITLE_BUTTONS {
        if inside(x, 3.0, 9.0, 9.0) {
            return Hit::Control(c);
        }
    }
    if shaded && skinned {
        for (c, x, w) in SHADE_TRANSPORT {
            if inside(x, 2.0, w, 10.0) {
                return Hit::Control(c);
            }
        }
        if inside(226.0, 4.0, 17.0, 7.0) {
            return Hit::Position;
        }
        if inside(127.0, 4.0, 30.0, 6.0) {
            return Hit::Control(Control::Time);
        }
        if inside(79.0, 5.0, 38.0, 5.0) {
            return Hit::Control(Control::Visualiser);
        }
    }
    if p.y < SHADE_H {
        return Hit::Title;
    }
    if shaded {
        return Hit::Empty;
    }
    if skinned && inside(10.0, 22.0, 8.0, 43.0) {
        return CLUTTER.into_iter().find(|(_, y, h)| p.y >= *y && p.y < y + h).map_or(Hit::Inert, |(c, _, _)| Hit::Control(c));
    }
    for (c, x, y, w, h) in TRANSPORT.into_iter().chain(BUTTONS) {
        if inside(x, y, w, h) {
            return Hit::Control(c);
        }
    }
    if inside(107.0, 57.0, 68.0, 13.0) {
        return Hit::Volume;
    }
    if inside(16.0, 72.0, 248.0, 10.0) {
        return Hit::Position;
    }
    if inside(219.0, 58.0, 23.0, 12.0) || inside(177.0, 57.0, 38.0, 13.0) {
        return Hit::Inert;
    }
    Hit::Empty
}

/// The thumb's centre follows the pointer: 29 px on the 248 px bar, or 3 px
/// on window shade's 17 px one.
fn position_at(x: f32, shaded: bool) -> f32 {
    let f = if shaded { (x - 226.0 - 1.5) / 14.0 } else { (x - 16.0 - 14.5) / 219.0 };
    f.clamp(0.0, 1.0)
}

/// The 14 px thumb travels 51 px with a skin (Winamp's slider is 65 px
/// wide on the 68 px background), and over the whole well in the built-in look.
fn volume_at(x: f32, skinned: bool) -> f32 {
    ((x - 107.0 - 7.0) / volume_travel(skinned)).clamp(0.0, 1.0)
}

fn volume_travel(skinned: bool) -> f32 {
    if skinned {
        51.0
    } else {
        54.0
    }
}

// --- The main window's canvas ---------------------------------------------------------

struct Main<'a> {
    app: &'a App,
    s: f32,
    titles: Vec<Placed>,
}

#[derive(Default)]
struct State {
    pressed: Option<Control>,
    drag: Option<Slide>,
    hover: Option<Control>,
    last_click: Option<Click>,
    /// The last 1× skin frame and the visualiser, with their handles, and
    /// what the frame was composed for.
    frame: RefCell<Option<(Pixmap, image::Handle)>>,
    frame_key: Cell<u64>,
    vis: RefCell<Option<(Pixmap, image::Handle)>>,
    /// The built-in look's still parts, and what they were drawn for.
    statics: Cache,
    statics_key: Cell<u64>,
    /// Everything else but the visualiser, and what it was drawn for: while
    /// music plays it changes a few times a second, the visualiser every frame.
    live: Cache,
    live_key: Cell<u64>,
}

/// Draws into `cache`, again only when `key` changed.
fn cached(cache: &Cache, last: &Cell<u64>, key: u64, renderer: &Renderer, size: Size, draw: impl FnOnce(&mut Frame)) -> Geometry {
    if last.replace(key) != key {
        cache.clear();
    }
    cache.draw(renderer, size, draw)
}

/// A value in skin pixels, rounded to the screen's pixels.
fn snap(v: f32, s: f32) -> f32 {
    (v * s).round() / s
}

/// What the main window's moving parts show, but the visualiser: when it's
/// the same, so is the picture.
fn live_key(m: &Model, s: f32, skin: bool) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (skin, m.shaded, m.focused, m.playing, m.show_time, m.remaining, m.digits, m.thumb, m.playlist, m.shuffle).hash(&mut h);
    (m.state, m.repeat as u8, m.pressed, m.hover, m.titles, &m.kbps, m.khz).hash(&mut h);
    (snap(m.volume * volume_travel(skin), s).to_bits(), snap(m.position * 219.0, s).to_bits(), [m.lcd.r, m.lcd.g, m.lcd.b, m.lcd.a].map(f32::to_bits)).hash(&mut h);
    (m.double, m.on_top).hash(&mut h);
    h.finish()
}

/// Everything a skin's picture shows but the visualiser, exactly: it's
/// composed again only when this changed, about once a second while music
/// plays, so the visualiser's frames only redo its own little picture.
fn sheet_key(skin: &Skin, m: &Model) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    live_key(m, 1.0, true).hash(&mut h);
    (volume_look(m.volume), shade_thumb(m.position), m.volume_drag, m.position_drag, std::ptr::from_ref(skin)).hash(&mut h);
    h.finish()
}

/// Which of the skin's 28 volume bars shows.
fn volume_look(volume: f32) -> i32 {
    ((volume * 28.0).round() as i32 - 1).max(0)
}

/// Window shade's position: where on the sheet its thumb is, which changes
/// along the way, and how far along the bar.
fn shade_thumb(position: f32) -> (i32, i32) {
    let look = match position {
        p if p <= 0.33 => 17,
        p if p >= 0.66 => 23,
        _ => 20,
    };
    (look, (position * 14.0).round() as i32)
}

/// Shows a 1× picture from `(x, y)` on, both in skin pixels, with hard edges.
fn show(f: &mut Frame, picture: image::Handle, (x, y): (f32, f32), (w, h): (u32, u32), s: f32) {
    // A hair to the right and down: iced works the corner out by way of a full
    // turn, which can leave it just short of a whole pixel, and its software
    // renderer rounds down.
    let at = Point::new(x * s + 0.01, y * s + 0.01);
    let picture = canvas::Image::new(picture).filter_method(image::FilterMethod::Nearest).snap(true);
    f.draw_image(Rectangle::new(at, Size::new(w as f32 * s, h as f32 * s)), picture);
}

/// The picture's handle, reusing the last one while nothing changed.
fn handle_for(cell: &RefCell<Option<(Pixmap, image::Handle)>>, pm: Pixmap) -> image::Handle {
    let mut slot = cell.borrow_mut();
    if let Some((old, handle)) = slot.as_ref() {
        if *old == pm {
            return handle.clone();
        }
    }
    let handle = image::Handle::from_rgba(pm.w, pm.h, pm.px.clone());
    *slot = Some((pm, handle.clone()));
    handle
}

/// Controls the built-in look lights up under the pointer.
fn hovers(c: Control) -> bool {
    matches!(c, Control::Options | Control::Minimize | Control::Shade | Control::Close | Control::Prev | Control::Play | Control::Pause | Control::Stop | Control::Next | Control::Eject)
}

impl canvas::Program<Message> for Main<'_> {
    type State = State;

    fn update(&self, state: &mut State, event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        use canvas::Action;
        let s = self.s;
        let shaded = self.app.mini.shaded;
        let skinned = self.app.mini.skin.is_some();
        // Skin pixels, also outside the window while a slider is dragged.
        let local = cursor.position().map(|p| Point::new((p.x - bounds.x) / s, (p.y - bounds.y) / s));
        let inside = cursor.is_over(bounds);
        let mini = &self.app.mini;
        let message = |m: Mini| Action::publish(Message::Mini(m)).and_capture();
        if let Some(p) = local {
            let zone = match hit(p, shaded, skinned) {
                Hit::Control(_) | Hit::Position | Hit::Volume => Zone::Direct,
                Hit::Title | Hit::Empty | Hit::Inert => Zone::Handle { menu: true },
            };
            claim(zone, cursor, bounds);
        }
        match event {
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if inside => {
                let p = local?;
                let focus = mini.focus != Part::Main;
                let redraw_or_focus = || if focus { message(Mini::Focus(Part::Main)) } else { Action::request_redraw().and_capture() };
                match hit(p, shaded, skinned) {
                    Hit::Control(c) => {
                        state.pressed = Some(c);
                        Some(redraw_or_focus())
                    }
                    Hit::Position if self.app.player.item.as_ref().is_some_and(|i| i.duration_ms > 0) && !self.app.mini_stopped() => {
                        state.drag = Some(Slide::Position(position_at(p.x, shaded)));
                        Some(redraw_or_focus())
                    }
                    Hit::Volume => {
                        state.drag = Some(Slide::Volume(volume_at(p.x, skinned)));
                        Some(redraw_or_focus())
                    }
                    Hit::Title => {
                        // Double-click the title bar for window shade, as in Winamp.
                        let click = Click::new(p, mouse::Button::Left, state.last_click);
                        state.last_click = Some(click);
                        if click.kind() == click::Kind::Double {
                            Some(message(Mini::Click(Control::Shade)))
                        } else {
                            Some(message(Mini::Drag(Part::Main)))
                        }
                    }
                    Hit::Position | Hit::Inert => Some(redraw_or_focus()),
                    Hit::Empty => Some(message(Mini::Drag(Part::Main))),
                }
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some(c) = state.pressed.take() {
                    // A click counts when it's let go over the same control.
                    let over = inside && local.is_some_and(|p| hit(p, shaded, skinned) == Hit::Control(c));
                    return Some(if over { message(Mini::Click(c)) } else { Action::request_redraw() });
                }
                match state.drag.take() {
                    Some(Slide::Position(f)) => Some(message(Mini::Seek(f))),
                    Some(Slide::Volume(v)) => Some(message(Mini::Volume(v, true))),
                    None => None,
                }
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let p = local?;
                match &mut state.drag {
                    Some(Slide::Position(f)) => {
                        *f = position_at(p.x, shaded);
                        return Some(Action::request_redraw());
                    }
                    Some(Slide::Volume(v)) => {
                        *v = volume_at(p.x, skinned);
                        return Some(message(Mini::Volume(*v, false)));
                    }
                    None => {}
                }
                if skinned {
                    return None;
                }
                let hover = match hit(p, shaded, skinned) {
                    Hit::Control(c) if inside && hovers(c) => Some(c),
                    _ => None,
                };
                if hover != state.hover {
                    state.hover = hover;
                    return Some(Action::request_redraw());
                }
                None
            }
            iced::Event::Mouse(mouse::Event::CursorLeft) if state.hover.is_some() => {
                state.hover = None;
                Some(Action::request_redraw())
            }
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) if inside => {
                let at = cursor.position()?;
                Some(message(Mini::Menu(Some(at))))
            }
            iced::Event::Mouse(mouse::Event::WheelScrolled { delta }) if inside && !shaded => {
                let p = local?;
                if hit(p, shaded, skinned) != Hit::Volume {
                    return None;
                }
                let y = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => *y / 40.0,
                };
                if y == 0.0 {
                    return None;
                }
                Some(message(Mini::VolumeBy(if y > 0.0 { 0.05 } else { -0.05 })))
            }
            _ => None,
        }
    }

    fn draw(&self, state: &State, renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let m = Model::new(self.app, state, &self.titles);
        let s = self.s;
        let size = bounds.size();
        match self.app.mini.skin.as_deref() {
            Some(skin) => {
                let key = sheet_key(skin, &m);
                let kept = state.frame.borrow().as_ref().filter(|_| state.frame_key.get() == key).map(|(_, h)| h.clone());
                let handle = kept.unwrap_or_else(|| {
                    state.frame_key.set(key);
                    handle_for(&state.frame, compose(skin, &m))
                });
                let mut frame = Frame::new(renderer, size);
                show(&mut frame, handle, (0.0, 0.0), (W as u32, if m.shaded { SHADE_H } else { H } as u32), s);
                let (vis, at) = skin_vis(skin, &m);
                let vis_size = (vis.w, vis.h);
                show(&mut frame, handle_for(&state.vis, vis), at, vis_size, s);
                vec![frame.into_geometry()]
            }
            None => {
                let key = super::key_of(&format!("{}{}{:?}", m.focused, m.shaded, m.lcd));
                let still = cached(&state.statics, &state.statics_key, key, renderer, size, |f| builtin_still(&mut Painter { f, s }, &m));
                let live = cached(&state.live, &state.live_key, live_key(&m, s, false), renderer, size, |f| {
                    builtin_live(&mut Painter { f, s }, &m);
                    builtin_text(f, s, &m);
                });
                let mut layers = vec![still, live];
                if !m.shaded {
                    let mut pm = Pixmap::new(76, 16);
                    draw_vis(&mut pm, 0, 0, &builtin_palette(m.lcd), &m);
                    let mut frame = Frame::new(renderer, size);
                    show(&mut frame, handle_for(&state.vis, pm), (24.0, 43.0), (76, 16), s);
                    layers.push(frame.into_geometry());
                }
                layers
            }
        }
    }
}

// --- Skins: the 1× picture -------------------------------------------------------------

/// A 1× picture being composed from a skin's sprite sheets. A sheet the
/// skin doesn't have draws nothing, so main.bmp shows, as in Winamp; a sheet
/// that's too small draws what it has.
pub(super) struct Sheet<'a> {
    skin: &'a Skin,
    pm: Pixmap,
}

impl<'a> Sheet<'a> {
    fn new(skin: &'a Skin, w: f32, h: f32, background: [u8; 4]) -> Self {
        let mut pm = Pixmap::new(w as u32, h as u32);
        pm.fill(Rect::new(0, 0, w as i32, h as i32), background);
        Sheet { skin, pm }
    }

    /// Copies `(x, y, w, h)` of a sheet to `at`.
    fn put(&mut self, key: &str, src: (i32, i32, i32, i32), at: (i32, i32)) {
        self.put_clip(key, src, at, Rect::new(0, 0, self.pm.w as i32, self.pm.h as i32));
    }

    fn put_clip(&mut self, key: &str, (sx, sy, w, h): (i32, i32, i32, i32), (dx, dy): (i32, i32), clip: Rect) {
        if let Some(sheet) = self.skin.sprite(key) {
            self.pm.blit_clip(sheet, sx, sy, w, h, dx, dy, clip);
        }
    }

    /// Text in the skin's 5×6 letters (text.bmp), one every 5 px, cut off
    /// outside `w` px from `left`; without them, in the built-in font.
    fn text(&mut self, s: &str, (x, y): (i32, i32), (left, w): (i32, i32)) {
        self.line(&Line::new(s, Face::of(Some(self.skin)), SANS), (x, y), (left, w));
    }

    fn line(&mut self, line: &Line, (x, y): (i32, i32), (left, w): (i32, i32)) {
        let face = Face::of(Some(self.skin));
        let clip = text_strip((left, w), y);
        match self.skin.sprite("text").filter(|_| self.skin.letters.is_some()) {
            Some(sheet) => {
                // The sheet's background, under the letters it doesn't have too.
                for x in (x..x + line.advance).step_by(5) {
                    self.pm.blit_clip(sheet, 150, 0, 5, 6, x, y, clip);
                }
                line.paint(&mut self.pm, face, Ink::Sheet(sheet), (x, text_base(self.skin, y)), clip);
            }
            None => {
                let [r, g, b] = self.skin.ink;
                line.paint(&mut self.pm, face, Ink::Flat([r, g, b, 255]), (x, text_base(self.skin, y)), clip);
            }
        }
    }

    fn fill(&mut self, r: Rect, rgb: [u8; 3]) {
        self.pm.fill(r, [rgb[0], rgb[1], rgb[2], 255]);
    }

    fn done(self) -> Pixmap {
        self.pm
    }
}

/// The baseline of text whose 5×6 cells have their top at `y`. The built-in
/// font's letters are taller, around the same middle.
fn text_base(skin: &Skin, y: i32) -> i32 {
    y + skin.letters.as_ref().map_or(6, |l| l.base)
}

/// Where that text may draw: `w` px from `left`, and a bit above and below
/// for letters that aren't the skin's.
fn text_strip((left, w): (i32, i32), y: i32) -> Rect {
    Rect::new(left, y - 4, w, 12)
}

/// Winamp's little time display (window shade, a skin's playlist): a minus
/// or a space, then the digits, in text.bmp's letters; spaces when stopped.
fn mini_time(c: &mut Sheet, time: Option<(bool, [u32; 4])>, (x, y): (i32, i32)) {
    let chars: [char; 5] = match time {
        Some((remaining, d)) => {
            let digit = |d: u32| char::from_digit(d, 10).unwrap_or(' ');
            [if remaining { '-' } else { ' ' }, digit(d[0]), digit(d[1]), digit(d[2]), digit(d[3])]
        }
        None => [' '; 5],
    };
    for (ch, dx) in chars.into_iter().zip([1, 7, 12, 20, 25]) {
        c.text(&ch.to_string(), (x + dx, y), (x, 31));
    }
}

/// The main window from the skin's sprite sheets, at 1×, where Winamp (and
/// Webamp) put each part.
fn compose(skin: &Skin, m: &Model) -> Pixmap {
    let height = if m.shaded { SHADE_H } else { H };
    let mut c = Sheet::new(skin, W, height, [0, 0, 0, 255]);
    let pr = |ctl: Control, by: i32| if m.pressed(ctl) { by } else { 0 };
    let stopped = m.state == PlayState::Stop;

    if m.shaded {
        // Window shade has its own strip, lit while the window has focus.
        c.put("titlebar", (27, if m.focused { 29 } else { 42 }, 275, 14), (0, 0));
    } else {
        c.put("main", (0, 0, 275, 116), (0, 0));
        c.put("titlebar", (27, if m.focused { 0 } else { 15 }, 275, 14), (0, 0));
    }
    c.put("titlebar", (0, pr(Control::Options, 9), 9, 9), (6, 3));
    c.put("titlebar", (9, pr(Control::Minimize, 9), 9, 9), (244, 3));
    c.put("titlebar", (pr(Control::Shade, 9), if m.shaded { 27 } else { 18 }, 9, 9), (254, 3));
    c.put("titlebar", (18, pr(Control::Close, 9), 9, 9), (264, 3));

    if m.shaded {
        // The time, the tiny transport (part of the strip) and the position
        // bar, whose thumb changes along the way. The visualiser goes on top.
        mini_time(&mut c, m.show_time.then_some((m.remaining, m.digits)), (127, 4));
        c.put("titlebar", (0, 36, 17, 7), (226, 4));
        if m.thumb {
            let (sx, along) = shade_thumb(m.position);
            c.put("titlebar", (sx, 36, 3, 7), (226 + along, 4));
        }
        return c.done();
    }

    // The clutter bar: always on top and double size light up, the others while pressed.
    c.put("titlebar", (304, 0, 8, 43), (10, 22));
    for (i, (ctl, y, h)) in CLUTTER.into_iter().enumerate() {
        let lit = match ctl {
            Control::OnTop => m.on_top,
            Control::Double => m.double,
            _ => false,
        };
        if lit || m.pressed(ctl) {
            c.put("titlebar", (304 + i as i32 * 8, 22 + y as i32, 8, h as i32), (10, y as i32));
        }
    }

    // Play state, and the "working" light while it plays.
    if m.playing {
        c.put("playpaus", (36, 0, 3, 9), (24, 28));
    }
    let ps = match m.state {
        PlayState::Play => 0,
        PlayState::Pause => 9,
        PlayState::Stop => 18,
    };
    c.put("playpaus", (ps, 0, 9, 9), (26, 28));

    // Time, hidden while stopped: nums_ex.bmp when the skin has it, numbers.bmp otherwise.
    let nums = if skin.sprite("nums_ex").is_some() { "nums_ex" } else { "numbers" };
    if m.show_time {
        if m.remaining {
            if nums == "nums_ex" {
                c.put(nums, (99, 0, 9, 13), (38, 26));
            } else {
                c.put(nums, (20, 6, 5, 1), (38, 32));
            }
        }
        for (i, x) in [48, 60, 78, 90].into_iter().enumerate() {
            c.put(nums, (m.digits[i] as i32 * 9, 0, 9, 13), (x, 26));
        }
    }

    // Marquee, kbps and kHz in the skin's own letters. Winamp fills the rest
    // of the marquee with spaces: text.bmp's background, not main.bmp's.
    c.text(&" ".repeat(MARQUEE_W as usize / 5 + 1), MARQUEE, (MARQUEE.0, MARQUEE_W));
    for title in m.titles {
        c.line(&title.line, (title.at.0, MARQUEE.1), (MARQUEE.0, MARQUEE_W));
    }
    if !stopped {
        c.text(&m.kbps, (111, 43), (111, 15));
        c.text(m.khz, (156, 43), (156, 10));
    }

    // Stereo lights up while a song is loaded.
    c.put("monoster", (29, 12, 27, 12), (212, 41));
    c.put("monoster", (0, if stopped { 12 } else { 0 }, 29, 12), (239, 41));

    // Volume: 28 backgrounds, then the thumb, which travels 51 px.
    c.put("volume", (0, volume_look(m.volume) * 15, 68, 13), (107, 57));
    c.put("volume", (if m.volume_drag { 0 } else { 15 }, 422, 14, 11), (107 + (m.volume * 51.0).round() as i32, 58));
    // Balance, centred. Without balance.bmp Winamp uses volume.bmp.
    let balance = if skin.sprite("balance").is_some() { "balance" } else { "volume" };
    c.put(balance, (9, 0, 38, 13), (177, 57));
    c.put(balance, (15, 422, 14, 11), (189, 58));

    // The equalizer (not here) and playlist toggles.
    c.put("shufrep", (0, 61, 23, 12), (219, 58));
    c.put("shufrep", (23 + pr(Control::Playlist, 46), if m.playlist { 73 } else { 61 }, 23, 12), (242, 58));

    c.put("posbar", (0, 0, 248, 10), (16, 72));
    if m.thumb {
        c.put("posbar", (if m.position_drag { 278 } else { 248 }, 0, 29, 10), (16 + (m.position * 219.0).round() as i32, 72));
    }

    let cb = [(Control::Prev, 0), (Control::Play, 23), (Control::Pause, 46), (Control::Stop, 69)];
    for (i, (ctl, sx)) in cb.into_iter().enumerate() {
        c.put("cbuttons", (sx, pr(ctl, 18), 23, 18), (16 + i as i32 * 23, 88));
    }
    c.put("cbuttons", (92, pr(Control::Next, 18), 22, 18), (108, 88));
    c.put("cbuttons", (114, pr(Control::Eject, 16), 22, 16), (136, 89));

    let on = |b: bool| if b { 30 } else { 0 };
    c.put("shufrep", (28, on(m.shuffle) + pr(Control::Shuffle, 15), 47, 15), (164, 89));
    c.put("shufrep", (0, on(m.repeat != Repeat::Off) + pr(Control::Repeat, 15), 28, 15), (210, 89));
    if m.repeat == Repeat::Track {
        repeat_one(&mut c.pm, [255; 4], true);
    }
    c.done()
}

/// The "1" of repeat-one on the repeat button, which Winamp doesn't have,
/// edged in black to show on any skin's.
fn repeat_one(pm: &mut Pixmap, color: [u8; 4], edged: bool) {
    let (x, y) = (234, 88);
    let one = crate::pixelfont::glyph('¹').unwrap_or_default();
    let all = Rect::new(0, 0, W as i32, H as i32);
    let dots: Vec<(i32, i32)> = one.dots().map(|(dx, dy)| (x + dx, y + dy)).collect();
    if edged {
        for (ex, ey) in (x - 1..x + 4).flat_map(|ex| (y..y + 9).map(move |ey| (ex, ey))) {
            if dots.iter().any(|(dx, dy)| (dx - ex).abs() + (dy - ey).abs() == 1) {
                pm.dot(ex, ey, [0, 0, 0, 153], all);
            }
        }
    }
    for (dx, dy) in dots {
        pm.dot(dx, dy, color, all);
    }
}

/// A skin's visualiser in its colours, and where it goes on the 1× picture:
/// 76×16 in the main window, 38×5 in window shade.
fn skin_vis(skin: &Skin, m: &Model) -> (Pixmap, (f32, f32)) {
    let palette = skin.viscolor.map(|c| [c[0], c[1], c[2], 255]);
    if m.shaded {
        let mut pm = Pixmap::new(38, 5);
        draw_vis_small(&mut pm, 0, 0, &palette, m);
        (pm, (79.0, 5.0))
    } else {
        let mut pm = Pixmap::new(76, 16);
        draw_vis(&mut pm, 0, 0, &palette, m);
        (pm, (24.0, 43.0))
    }
}

// --- The visualiser --------------------------------------------------------------------

/// The built-in palette: shades of the accent on a see-through display.
fn builtin_palette(accent: Color) -> [[u8; 4]; 24] {
    let base = [accent.r * 255.0, accent.g * 255.0, accent.b * 255.0];
    let shade = |k: f32, a: f32| {
        let c = base.map(|v| (v * k).round().min(255.0) as u8);
        [c[0], c[1], c[2], (a * 255.0).round() as u8]
    };
    let mut out = [[0u8; 4]; 24];
    out[1] = shade(0.35, 0.35);
    for i in 0..16 {
        out[2 + i] = shade(1.25 - (i as f32 / 15.0) * 0.7, 1.0);
    }
    for i in 0..5 {
        out[18 + i] = shade(1.2 - i as f32 * 0.15, 1.0);
    }
    out[23] = [255, 255, 255, 230];
    out
}

/// Bands grouped into `n` bars, each the loudest of its group.
fn bands_to(src: &[f32], n: usize) -> Vec<f32> {
    let len = src.len();
    (0..n)
        .map(|i| {
            if len == 0 {
                return 0.0;
            }
            let a = i * len / n;
            let b = ((i + 1) * len / n).max(a + 1).min(len);
            src[a..b].iter().copied().fold(0.0, f32::max)
        })
        .collect()
}

/// The 76×16 visualiser: 19 bars of 3 px with peak dots, or the oscilloscope,
/// over the background and its dotted grid, in Winamp's 24 colours. Paused,
/// only the background shows.
fn draw_vis(pm: &mut Pixmap, ox: i32, oy: i32, pal: &[[u8; 4]; 24], m: &Model) {
    pm.fill(Rect::new(ox, oy, 76, 16), pal[0]);
    for y in (1..16).step_by(2) {
        for x in (0..76).step_by(2) {
            pm.fill(Rect::new(ox + x, oy + y, 1, 1), pal[1]);
        }
    }
    if !m.playing {
        return;
    }
    match m.viz {
        VizMode::Spectrum => {
            let levels = bands_to(&m.levels, 19);
            let peaks = bands_to(&m.peaks, 19);
            for i in 0..19 {
                let height = (levels[i].clamp(0.0, 1.0) * 16.0).round() as i32;
                let x = ox + i as i32 * 4;
                for row in 16 - height..16 {
                    pm.fill(Rect::new(x, oy + row, 3, 1), pal[2 + row as usize]);
                }
                if peaks[i] > 0.02 {
                    let y = (16 - (peaks[i].min(1.0) * 16.0).round() as i32 - 1).clamp(0, 15);
                    pm.fill(Rect::new(x, oy + y, 3, 1), pal[23]);
                }
            }
        }
        VizMode::Scope => {
            let mut prev = 8;
            for x in 0..76 {
                let v = m.scope[x * SCOPE / 76];
                let y = ((8.0 - v * 8.0).round() as i32).clamp(0, 15);
                let (top, bottom) = if x == 0 { (y, y) } else { (prev.min(y), prev.max(y)) };
                for yy in top..=bottom {
                    let c = pal[18 + ((yy - 8).unsigned_abs() as usize / 2).min(4)];
                    pm.fill(Rect::new(ox + x as i32, oy + yy, 1, 1), c);
                }
                prev = y;
            }
        }
        VizMode::Off => {}
    }
}

/// Window shade's visualiser, 38×5: a bar a pixel wide for each of 37
/// bands, in five of the skin's colours (as Winamp picks them), or the
/// oscilloscope. No peaks and no grid here.
fn draw_vis_small(pm: &mut Pixmap, ox: i32, oy: i32, pal: &[[u8; 4]; 24], m: &Model) {
    pm.fill(Rect::new(ox, oy, 38, 5), pal[0]);
    if !m.playing {
        return;
    }
    const ROWS: [usize; 5] = [4, 8, 11, 14, 17];
    match m.viz {
        VizMode::Spectrum => {
            for (x, level) in bands_to(&m.levels, 37).into_iter().enumerate() {
                let height = (level.clamp(0.0, 1.0) * 5.0).round() as i32;
                for row in 5 - height..5 {
                    pm.fill(Rect::new(ox + x as i32, oy + row, 1, 1), pal[ROWS[row as usize]]);
                }
            }
        }
        VizMode::Scope => {
            for x in 0..38 {
                let v = m.scope[x * SCOPE / 38];
                let y = ((2.0 - v * 2.5).round() as i32).clamp(0, 4);
                pm.fill(Rect::new(ox + x as i32, oy + y, 1, 1), pal[18 + (y - 2).unsigned_abs() as usize]);
            }
        }
        VizMode::Off => {}
    }
}

// --- Vector drawing in skin pixels ----------------------------------------------------

/// Draws in skin pixels on a canvas frame, scaled by `s`. Everything is
/// scaled here rather than with a frame transform, which the renderers apply
/// differently to strokes.
struct Painter<'a> {
    f: &'a mut Frame,
    s: f32,
}

impl Painter<'_> {
    fn pt(&self, x: f32, y: f32) -> Point {
        Point::new(x * self.s, y * self.s)
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, fill: impl Into<canvas::Fill>) {
        let (p, size) = (self.pt(x, y), Size::new(w * self.s, h * self.s));
        self.f.fill_rectangle(p, size, fill);
    }

    fn rrect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, fill: impl Into<canvas::Fill>) {
        let r = r.min(w / 2.0).min(h / 2.0).max(0.0) * self.s;
        let path = Path::rounded_rectangle(self.pt(x, y), Size::new(w * self.s, h * self.s), r.into());
        self.f.fill(&path, fill);
    }

    /// A top-to-bottom gradient over `y..y + h`.
    fn vgrad(&self, y: f32, h: f32, stops: &[(f32, Color)]) -> gradient::Linear {
        let mut g = gradient::Linear::new(self.pt(0.0, y), self.pt(0.0, y + h));
        for (at, c) in stops {
            g = g.add_stop(*at, *c);
        }
        g
    }

    /// An SVG path (M, L, H, V and Z, absolute or relative) placed at (`x`, `y`)
    /// and scaled by `k`, filled or stroked `width` wide (in path units).
    #[allow(clippy::too_many_arguments)]
    fn icon(&mut self, d: &str, x: f32, y: f32, k: f32, color: Color, stroke: Option<f32>) {
        let s = self.s;
        let path = svg_path(d, |px, py| Point::new((x + px * k) * s, (y + py * k) * s));
        match stroke {
            Some(width) => self.f.stroke(&path, Stroke::default().with_color(color).with_width(width * k * s)),
            None => self.f.fill(&path, color),
        }
    }
}

/// Parses the small SVG paths of the built-in icons.
fn svg_path(d: &str, at: impl Fn(f32, f32) -> Point) -> Path {
    let mut segments: Vec<(char, Vec<f32>)> = Vec::new();
    let mut number = String::new();
    let flush = |number: &mut String, segments: &mut Vec<(char, Vec<f32>)>| {
        if !number.is_empty() {
            if let Some(last) = segments.last_mut() {
                last.1.push(number.parse().unwrap_or(0.0));
            }
            number.clear();
        }
    };
    for c in d.chars() {
        if c.is_ascii_alphabetic() {
            flush(&mut number, &mut segments);
            segments.push((c, Vec::new()));
        } else if c == '-' || (c == '.' && number.contains('.')) {
            flush(&mut number, &mut segments);
            number.push(c);
        } else if c == ' ' || c == ',' {
            flush(&mut number, &mut segments);
        } else {
            number.push(c);
        }
    }
    flush(&mut number, &mut segments);
    Path::new(|b| {
        let (mut x, mut y, mut start) = (0.0f32, 0.0f32, (0.0f32, 0.0f32));
        for (cmd, args) in &segments {
            let rel = cmd.is_ascii_lowercase();
            match cmd.to_ascii_uppercase() {
                'M' | 'L' => {
                    for (i, pair) in args.as_chunks::<2>().0.iter().enumerate() {
                        let (nx, ny) = if rel { (x + pair[0], y + pair[1]) } else { (pair[0], pair[1]) };
                        (x, y) = (nx, ny);
                        if i == 0 && cmd.eq_ignore_ascii_case(&'M') {
                            b.move_to(at(x, y));
                            start = (x, y);
                        } else {
                            b.line_to(at(x, y));
                        }
                    }
                }
                'H' => {
                    for v in args {
                        x = if rel { x + v } else { *v };
                        b.line_to(at(x, y));
                    }
                }
                'V' => {
                    for v in args {
                        y = if rel { y + v } else { *v };
                        b.line_to(at(x, y));
                    }
                }
                'Z' => {
                    b.close();
                    (x, y) = start;
                }
                _ => {}
            }
        }
    })
}

// --- The built-in look --------------------------------------------------------------------

const ICON_PREV: &str = "M3 3h2v10H3zM14 3v10L6 8z";
const ICON_PLAY: &str = "M5 3v10l8-5z";
const ICON_PAUSE: &str = "M4 3h3v10H4zM9 3h3v10H9z";
const ICON_STOP: &str = "M4 4h8v8H4z";
const ICON_NEXT: &str = "M11 3h2v10h-2zM2 3v10l8-5z";
const ICON_EJECT: &str = "M8 3l5 6H3zM3 11h10v2H3z";
const ICON_SHUFFLE: &str = "M2 4.5h3l6 7h3M2 11.5h3l6-7h3";
const ICON_REPEAT: &str = "M3 8V5.5h9.5M10.5 3.5l2 2-2 2M13 8v2.5H3.5M5.5 12.5l-2-2 2-2";
const ICON_CLOSE: &str = "M2.2 2.2l4.6 4.6M6.8 2.2l-4.6 4.6";
const ICON_MIN: &str = "M2 6h5v1.2H2z";
const ICON_SHADE: &str = "M2 2h5v1.2H2zM2 5.8h5v1.2H2z";
const STATE_PLAY: &str = "M2 1.5v6l5-3z";
const STATE_PAUSE: &str = "M2 1.5h2v6H2zM5 1.5h2v6H5z";
const STATE_STOP: &str = "M2 2h5v5H2z";

const LABEL: u32 = 0x737a85;
const TITLE_TEXT: u32 = 0xaeb5bf;
const BUTTON_ICON: u32 = 0xd7dce3;
const TOGGLE_TEXT: u32 = 0x7c838e;

/// A display well: dark glass with a shadow along the top and a faint lip below.
fn lcd(p: &mut Painter, x: f32, y: f32, w: f32, h: f32) {
    p.rrect(x, y + 0.5, w, h, 2.0, alpha(Color::WHITE, 0.08));
    let fill = p.vgrad(y, h, &[(0.0, hex(0x070a09)), (1.0, hex(0x0d1311))]);
    p.rrect(x, y, w, h, 2.0, fill);
    let shadow = p.vgrad(y, 3.0, &[(0.0, alpha(Color::BLACK, 0.75)), (1.0, alpha(Color::BLACK, 0.0))]);
    p.rrect(x, y, w, 3.0, 2.0, shadow);
}

/// A slider's track.
fn well(p: &mut Painter, x: f32, y: f32, w: f32, h: f32) {
    let fill = p.vgrad(y, h, &[(0.0, hex(0x0b0c0e)), (1.0, hex(0x1a1c20))]);
    p.rrect(x, y, w, h, 6.0, fill);
    let shadow = p.vgrad(y, 2.0, &[(0.0, alpha(Color::BLACK, 0.6)), (1.0, alpha(Color::BLACK, 0.0))]);
    p.rrect(x, y, w, 2.5, 6.0, shadow);
}

fn thumb(p: &mut Painter, x: f32, y: f32, w: f32, h: f32) {
    p.rrect(x, y + 0.5, w, h, 6.0, alpha(Color::BLACK, 0.55));
    p.rrect(x, y, w, h, 6.0, alpha(Color::WHITE, 0.9));
    let fill = p.vgrad(y, h, &[(0.0, hex(0xe8ebef)), (1.0, hex(0x9aa1ab))]);
    p.rrect(x, y + 0.5, w, h - 0.5, 6.0, fill);
}

/// A raised button: drop shadow, a light top edge, then the face.
#[allow(clippy::too_many_arguments)]
fn raised(p: &mut Painter, x: f32, y: f32, w: f32, h: f32, r: f32, face: [u32; 2], edge: f32, opacity: f32) {
    p.rrect(x, y + 0.5, w, h, r, alpha(Color::BLACK, 0.6 * opacity));
    p.rrect(x, y, w, h, r, alpha(Color::WHITE, edge * opacity));
    let fill = p.vgrad(y, h, &[(0.0, alpha(hex(face[0]), opacity)), (1.0, alpha(hex(face[1]), opacity))]);
    p.rrect(x, y + 0.5, w, h - 0.5, r, fill);
}

const PRESSED: [u32; 2] = [0x24272c, 0x383c43];

/// The parts that only change with focus, window shade or the accent: cached.
fn builtin_still(p: &mut Painter, m: &Model) {
    let h = if m.shaded { SHADE_H } else { H };
    let bg = p.vgrad(0.0, h, &[(0.0, hex(0x34383f)), (0.55, hex(0x23262b)), (1.0, hex(0x1b1d21))]);
    p.rect(0.0, 0.0, W, h, bg);
    // Fine vertical brushing: a light and a dark line every 2 px.
    let s = p.s;
    for (first, color) in [(0, alpha(Color::WHITE, 0.025)), (1, alpha(Color::BLACK, 0.03))] {
        let lines = Path::new(|b| {
            for x in (first..W as i32).step_by(2) {
                b.rectangle(Point::new(x as f32 * s, 0.0), Size::new(s, h * s));
            }
        });
        p.f.fill(&lines, color);
    }
    p.rect(0.0, 0.0, W, 2.0, alpha(Color::WHITE, 0.08));
    let ring = hex(0x0b0c0e);
    p.rect(0.0, 0.0, W, 1.0, ring);
    p.rect(0.0, h - 1.0, W, 1.0, ring);
    p.rect(0.0, 0.0, 1.0, h, ring);
    p.rect(W - 1.0, 0.0, 1.0, h, ring);

    // The title bar, faded while the window isn't focused (not in window shade).
    let a = if m.focused || m.shaded { 1.0 } else { 0.75 };
    let bar = p.vgrad(0.0, 13.0, &[(0.0, alpha(hex(0x3e434b), a)), (1.0, alpha(hex(0x2a2d33), a))]);
    p.rect(0.0, 0.0, W, 13.0, bar);
    p.rect(0.0, 13.0, W, 1.0, alpha(hex(0x111316), a));
    if m.shaded {
        return;
    }

    lcd(p, 9.0, 22.0, 98.0, 40.0);
    lcd(p, 108.0, 23.0, 160.0, 12.0);

    well(p, 107.0, 57.0, 68.0, 13.0);
    well(p, 177.0, 57.0, 38.0, 13.0);
    well(p, 16.0, 72.0, 248.0, 10.0);
    thumb(p, 189.0, 58.0, 14.0, 11.0);

    // The equalizer isn't available here.
    raised(p, 219.0, 58.0, 23.0, 12.0, 7.0, [0x3c4048, 0x26292e], 0.18, 0.45);
}

/// The clock's digits, 8×13 like the ones of an alarm clock. The segments, a
/// to g, as boxes (x, y, width, height)...
const SEGMENTS: [&[(i32, i32, i32, i32)]; 7] = [
    &[(1, 0, 6, 1), (2, 1, 4, 1)],
    &[(7, 1, 1, 5), (6, 2, 1, 3)],
    &[(7, 7, 1, 5), (6, 8, 1, 3)],
    &[(2, 11, 4, 1), (1, 12, 6, 1)],
    &[(0, 7, 1, 5), (1, 8, 1, 3)],
    &[(0, 1, 1, 5), (1, 2, 1, 3)],
    &[(2, 5, 4, 1), (1, 6, 6, 1), (2, 7, 4, 1)],
];
/// ...and those each digit lights, a in the lowest bit.
const LIT: [u8; 10] = [0b0111111, 0b0000110, 0b1011011, 0b1001111, 0b1100110, 0b1101101, 0b1111101, 0b0000111, 0b1111111, 0b1101111];

/// The built-in look's text, in the built-in font: one 1× picture over the drawing.
fn builtin_text(f: &mut Frame, s: f32, m: &Model) {
    let face = Face::BuiltIn;
    let height = if m.shaded { SHADE_H } else { H } as i32;
    let all = Rect::new(0, 0, W as i32, height);
    let mut pm = Pixmap::new(W as u32, height as u32);
    let line = |t: &str| Line::new(t, face, SANS);

    // The title bar has the name, or the song in window shade.
    if !m.shaded || m.titles.is_empty() {
        in_title_bar(line("SPOTIDWID").spaced(3), m.focused || m.shaded).paint(&mut pm, face);
    }
    m.titles.iter().for_each(|title| title.paint(&mut pm, face));
    if m.shaded {
        return text::picture(f, pm, s);
    }

    let lcd = m.lcd;
    // The clock, its unlit segments just showing.
    let mut segments = |x: i32, lit: u8, color: Color| {
        for (_, boxes) in SEGMENTS.iter().enumerate().filter(|(i, _)| lit & 1 << i != 0) {
            for (bx, by, w, h) in *boxes {
                pm.fill(Rect::new(x + bx, 26 + by, *w, *h), color.into_rgba8());
            }
        }
    };
    for (i, x) in [48, 60, 78, 90].into_iter().enumerate() {
        segments(x, 0b1111111, alpha(lcd, 0.1));
        if m.show_time {
            segments(x, LIT[m.digits[i] as usize % 10], lcd);
        }
    }
    if m.show_time && m.remaining {
        segments(36, 0b1000000, lcd);
    }
    for y in [30, 35] {
        pm.fill(Rect::new(72, y, 2, 2), lcd.into_rgba8());
    }

    let mut label = |line: Line, x: i32, base: i32, color: Color| line.paint(&mut pm, face, Ink::Flat(color.into_rgba8()), (x, base), all);
    let grey = hex(LABEL);
    for (number, unit, x) in [(m.kbps.as_str(), "kbps", 125), (m.khz, "kHz", 165)] {
        let number = line(number);
        let left = x - number.w;
        label(number, left, 50, lcd);
        label(line(unit), x + 3, 50, grey);
    }
    label(line("mono"), 215, 50, grey);
    label(line("stereo"), 240, 50, if m.playing { lcd } else { grey });
    label(line("EQ"), 226, 67, alpha(hex(TOGGLE_TEXT), 0.45));
    label(line("PL"), 249, 67, if m.playlist { lcd } else { hex(TOGGLE_TEXT) });
    if m.repeat == Repeat::Track {
        repeat_one(&mut pm, lcd.into_rgba8(), false);
    }
    text::picture(f, pm, s);
}

/// Everything that moves, but the visualiser and the text.
fn builtin_live(p: &mut Painter, m: &Model) {
    for (x, c) in TITLE_BUTTONS {
        p.rrect(x, 3.0, 9.0, 9.0, 2.0, alpha(Color::WHITE, 0.15));
        p.rrect(x + 0.5, 3.5, 8.0, 8.0, 1.5, hex(0x23262b));
        let color = if m.hover == Some(c) { Color::WHITE } else { hex(TITLE_TEXT) };
        match c {
            Control::Options => {
                let dot = Path::circle(p.pt(x + 4.5, 7.5), 1.6 * p.s);
                p.f.fill(&dot, color);
            }
            Control::Minimize => p.icon(ICON_MIN, x, 3.0, 1.0, color, None),
            Control::Shade => p.icon(ICON_SHADE, x, 3.0, 1.0, color, None),
            _ => p.icon(ICON_CLOSE, x, 3.0, 1.0, color, Some(1.3)),
        }
    }
    if m.shaded {
        return;
    }
    let lcd = m.lcd;

    let state = match m.state {
        PlayState::Play => STATE_PLAY,
        PlayState::Pause => STATE_PAUSE,
        PlayState::Stop => STATE_STOP,
    };
    p.icon(state, 26.0, 28.0, 1.0, lcd, None);

    // Volume and position: a lit fill under the thumb.
    let (volume, position) = (snap(m.volume * 54.0, p.s), snap(m.position * 219.0, p.s));
    p.rrect(107.0, 60.0, 7.0 + volume, 7.0, 3.0, alpha(lcd, 0.55));
    thumb(p, 107.0 + volume, 58.0, 14.0, 11.0);
    p.rrect(16.0, 75.0, 14.5 + position, 4.0, 3.0, alpha(lcd, 0.55));
    if m.thumb {
        thumb(p, 16.0 + position, 72.0, 29.0, 10.0);
    }

    // The playlist toggle.
    let face = |pressed: bool| if pressed { PRESSED } else { [0x3c4048, 0x26292e] };
    raised(p, 242.0, 58.0, 23.0, 12.0, 7.0, face(m.pressed(Control::Playlist)), 0.18, 1.0);

    // Transport.
    let icons = [ICON_PREV, ICON_PLAY, ICON_PAUSE, ICON_STOP, ICON_NEXT, ICON_EJECT];
    for ((c, x, y, w, h), d) in TRANSPORT.into_iter().zip(icons) {
        raised(p, x, y, w, h, 9.0, if m.pressed(c) { PRESSED } else { [0x474c55, 0x2a2d33] }, 0.22, 1.0);
        let color = if m.hover == Some(c) { Color::WHITE } else { hex(BUTTON_ICON) };
        p.icon(d, x + (w - 9.0) / 2.0, y + (h - 9.0) / 2.0, 9.0 / 16.0, color, None);
    }

    // Shuffle and repeat.
    let toggles = [(Control::Shuffle, 164.0, 47.0, m.shuffle, ICON_SHUFFLE, 1.6), (Control::Repeat, 210.0, 28.0, m.repeat != Repeat::Off, ICON_REPEAT, 1.5)];
    for (c, x, w, on, d, width) in toggles {
        raised(p, x, 89.0, w, 15.0, 7.0, face(m.pressed(c)), 0.18, 1.0);
        p.icon(d, x + (w - 10.0) / 2.0, 91.5, 10.0 / 16.0, if on { lcd } else { hex(TOGGLE_TEXT) }, Some(width));
    }
}

// --- The playlist --------------------------------------------------------------------------

/// The playlist's colours: the skin's pledit.txt, or the built-in look.
struct PlColors {
    normal: Color,
    current: Color,
    selected: Color,
    font: Font,
}

/// A skin's playlist font, by the name in its pledit.txt: that font when
/// the system has it, else one made to match it (Liberation Sans for Arial,
/// Liberation Serif for Times New Roman...), else Arial or a look-alike, as
/// Winamp and Webamp fall back, else the default sans. Worked out once per
/// name (font names must live for the whole run, so each is kept once).
pub(super) fn skin_font(name: Option<&str>) -> Font {
    static FONTS: std::sync::Mutex<Vec<(String, Font)>> = std::sync::Mutex::new(Vec::new());
    let name = name.unwrap_or_default().trim();
    let mut fonts = FONTS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, font)) = fonts.iter().find(|(n, _)| n == name) {
        return *font;
    }
    let installed = installed_families();
    let font = font_for(name, &installed).map_or(Font::DEFAULT, |family| Font::with_name(Box::leak(family.into_boxed_str())));
    fonts.push((name.to_string(), font));
    font
}

/// The font families the system has.
fn installed_families() -> Vec<String> {
    let Ok(mut fonts) = iced::advanced::graphics::text::font_system().write() else { return Vec::new() };
    let mut names: Vec<String> = fonts.raw().db().faces().flat_map(|face| face.families.iter().map(|(name, _)| name.clone())).collect();
    names.sort_unstable();
    names.dedup();
    names
}

/// The installed family to use for a skin's font (see `skin_font`), as the
/// system spells it.
fn font_for(name: &str, installed: &[String]) -> Option<String> {
    let lower = name.to_lowercase();
    let alike: &[&str] = match lower.as_str() {
        "arial" | "helvetica" | "arial narrow" | "ms sans serif" | "microsoft sans serif" => &["Liberation Sans", "Arimo", "Helvetica", "Nimbus Sans", "FreeSans"],
        "times new roman" | "times" | "ms serif" => &["Liberation Serif", "Tinos", "Times", "Nimbus Roman", "FreeSerif", "DejaVu Serif"],
        "courier new" | "courier" => &["Liberation Mono", "Cousine", "Nimbus Mono PS", "FreeMono", "DejaVu Sans Mono"],
        "tahoma" | "verdana" | "segoe ui" | "lucida sans" | "lucida sans unicode" | "lucida grande" => &["Tahoma", "Verdana", "DejaVu Sans", "Segoe UI"],
        _ => &[],
    };
    let wanted = std::iter::once(name).chain(alike.iter().copied()).chain(["Arial", "Liberation Sans", "Arimo", "Helvetica", "FreeSans"]);
    wanted.filter(|w| !w.is_empty()).find_map(|w| installed.iter().find(|i| i.eq_ignore_ascii_case(w)).cloned())
}

/// A top-to-bottom gradient background.
fn down(top: Color, bottom: Color) -> Background {
    Background::Gradient(iced::gradient::Linear::new(iced::Radians(std::f32::consts::PI)).add_stop(0.0, top).add_stop(1.0, bottom).into())
}

/// Right-clicks on the playlist open the menu too (the main window's canvas
/// takes its own). Draws nothing and lets every other event through.
struct RightClick;

impl canvas::Program<Message> for RightClick {
    type State = ();

    fn update(&self, _: &mut (), event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        claim(Zone::Grab, cursor, bounds);
        match event {
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) if cursor.is_over(bounds) => {
                Some(canvas::Action::publish(Message::Mini(Mini::Menu(cursor.position()))).and_capture())
            }
            _ => None,
        }
    }

    fn draw(&self, _: &(), _: &Renderer, _: &Theme, _: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        Vec::new()
    }
}

fn playlist(app: &App, s: f32) -> Element<'_, Message> {
    let skin = app.mini.skin.as_deref();
    let face = Face::of(skin);
    let colors = match skin {
        Some(k) => PlColors {
            normal: rgb(k.pledit.normal),
            current: rgb(k.pledit.current),
            selected: rgb(k.pledit.selected_bg),
            font: skin_font(k.pledit.font.as_deref()),
        },
        None => PlColors { normal: theme::TEXT, current: theme::accent(), selected: alpha(Color::WHITE, 0.12), font: SANS },
    };
    let bg: Background = match skin {
        Some(k) => Background::Color(rgb(k.pledit.normal_bg)),
        None => down(hex(0x121416), hex(0x0c0e10)),
    };
    let rows = app.mini_rows();
    let current = app.mini_current();
    let total: u64 = rows.iter().map(|r| r.item.duration_ms as u64).sum();
    let font = colors.font;
    // A strip of text between the frame's sides, `left` and `right` px from them.
    let strip = |(left, right): (i32, i32), height: f32, [name, time]: [String; 2], colors: [Color; 2]| {
        let row = Row { base: face.middle(height as i32), left: name, right: time, colors: colors.map(Color::into_rgba8) };
        let label = text::label(vec![row], (W as i32 - 2 - left - right, height as i32), s, face, font);
        container(label).padding(Padding { left: left as f32 * s, right: right as f32 * s, ..Padding::ZERO })
    };

    // Heading.
    let head_color = if skin.is_some() { colors.normal } else { hex(TITLE_TEXT) };
    let summary = format!("{} tracks · {}", rows.len(), mini::fmt(total));
    let head = strip((4, 4), PL_HEAD, ["PLAYLIST".into(), summary], [head_color, alpha(head_color, 0.7)]).style(move |_| container::Style {
        background: skin.is_none().then(|| down(hex(0x2f3238), hex(0x222429))),
        ..container::Style::default()
    });
    let divider = container(Space::new()).width(Length::Fill).height(s).style(|_| container::Style { background: Some(Background::Color(Color::from_rgba8(127, 127, 127, 0.25))), ..container::Style::default() });

    // The rows on screen, between spacers for the rest.
    let row_h = PL_ROW * s;
    let lead = usize::from(current.is_some());
    let count = lead + rows.len();
    let first = ((app.mini.pl_offset - PL_PAD * s) / row_h).floor().max(0.0) as usize;
    let visible = (app.mini.pl_height.max(PL_H * s) / row_h).ceil() as usize + 2;
    let start = first.saturating_sub(1).min(count);
    let end = (start + visible).min(count);
    // The lengths keep clear of the scroll bar.
    let scrolls = count as f32 * PL_ROW + 2.0 * PL_PAD > PL_H - PL_HEAD - 2.0;
    let sides = (3, if scrolls { 8 } else { 3 });
    let mut list: Vec<Element<'_, Message>> = vec![Space::new().height(PL_PAD * s + start as f32 * row_h).into()];
    for index in start..end {
        let element: Element<'_, Message> = match (index, current) {
            (0, Some(item)) if lead == 1 => {
                let texts = [format!("▶ {}", mini::row_text(item)), mini::fmt(item.duration_ms as u64)];
                mouse_area(strip(sides, PL_ROW, texts, [colors.current; 2])).on_press(Message::Mini(Mini::Focus(Part::Playlist))).into()
            }
            _ => {
                let i = index - lead;
                let r = &rows[i];
                let selected = app.mini.selected == Some(i);
                let sel = colors.selected;
                let texts = [format!("{}. {}", i + 1, mini::row_text(r.item)), mini::fmt(r.item.duration_ms as u64)];
                let content = strip(sides, PL_ROW, texts, [colors.normal; 2])
                    .style(move |_| container::Style { background: selected.then_some(Background::Color(sel)), ..container::Style::default() });
                mouse_area(content).on_press(Message::Mini(Mini::Select(i))).on_double_click(Message::Mini(Mini::Jump(i))).into()
            }
        };
        list.push(element);
    }
    list.push(Space::new().height((count - end) as f32 * row_h + PL_PAD * s).into());
    let body: Element<'_, Message> = if count == 0 {
        let nothing = strip((6, 6), PL_ROW, ["Nothing queued".into(), String::new()], [alpha(colors.normal, 0.6); 2]);
        mouse_area(container(nothing).padding([5.0 * s, 0.0]).width(Length::Fill).height(Length::Fill)).on_press(Message::Mini(Mini::Focus(Part::Playlist))).into()
    } else {
        let thumb = alpha(colors.normal, 0.4);
        let bar = scrollable::Scrollbar::new().width(5.0 * s).scroller_width(5.0 * s).margin(0);
        scrollable(column(list))
            .id(mini::playlist_id())
            .direction(scrollable::Direction::Vertical(bar))
            .on_scroll(|v| Message::Mini(Mini::PlaylistScrolled(v)))
            .height(Length::Fill)
            .style(move |_, _| {
                let rail = scrollable::Rail {
                    background: None,
                    border: Border::default(),
                    scroller: scrollable::Scroller { background: Background::Color(thumb), border: Border { radius: (3.0 * s).into(), ..Border::default() } },
                };
                scrollable::Style {
                    container: container::Style::default(),
                    vertical_rail: rail,
                    horizontal_rail: rail,
                    gap: None,
                    auto_scroll: scrollable::AutoScroll { background: Background::Color(Color::BLACK), border: Border::default(), shadow: Shadow::default(), icon: Color::WHITE },
                }
            })
            .into()
    };
    let inner = container(column![head, divider, body]).width(Length::Fill).height(Length::Fill).style(move |_| container::Style { background: Some(bg), ..container::Style::default() });
    // A 1 px frame on three sides: its top meets the main window.
    let framed = container(inner)
        .padding(Padding { top: 0.0, right: s, bottom: s, left: s })
        .width(W * s)
        .height(PL_H * s)
        .style(|_| container::Style { background: Some(Background::Color(hex(0x0b0c0e))), ..container::Style::default() });
    stack![framed, canvas::Canvas::new(RightClick).width(Length::Fill).height(Length::Fill)].into()
}

// --- Settings ----------------------------------------------------------------------------------

/// Settings: the skin's file name, or the built-in look.
pub fn skin_note(app: &App) -> &str {
    app.mini_skin_name().unwrap_or("Built-in Spotidwid Classic")
}

/// Settings: choose a skin, or go back to the built-in look.
pub fn skin_controls(app: &App) -> Element<'_, Message> {
    let choose = button(iced::widget::text("Choose…").size(theme::T_BODY)).padding([6.0, theme::S3]).style(theme::ghost).on_press(Message::Mini(Mini::LoadSkin));
    let mut controls = row![choose].spacing(theme::S2);
    if app.prefs.mini_skin.is_some() {
        controls = controls.push(button(iced::widget::text("Reset").size(theme::T_BODY)).padding([6.0, theme::S3]).style(theme::ghost).on_press(Message::Mini(Mini::BuiltIn)));
    }
    controls.into()
}

/// Settings: open the mini player.
pub fn open_button<'a>() -> Element<'a, Message> {
    button(iced::widget::text("Open").size(theme::T_BODY)).padding([6.0, theme::S3]).style(theme::ghost).on_press(Message::Mini(Mini::Toggle)).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_testing_finds_the_controls() {
        for skinned in [false, true] {
            assert_eq!(hit(Point::new(7.0, 4.0), false, skinned), Hit::Control(Control::Options));
            assert_eq!(hit(Point::new(266.0, 8.0), true, skinned), Hit::Control(Control::Close));
            assert_eq!(hit(Point::new(100.0, 6.0), false, skinned), Hit::Title);
            assert_eq!(hit(Point::new(50.0, 95.0), false, skinned), Hit::Control(Control::Play));
            assert_eq!(hit(Point::new(140.0, 95.0), false, skinned), Hit::Control(Control::Eject));
            assert_eq!(hit(Point::new(120.0, 62.0), false, skinned), Hit::Volume);
            assert_eq!(hit(Point::new(200.0, 76.0), false, skinned), Hit::Position);
            assert_eq!(hit(Point::new(230.0, 62.0), false, skinned), Hit::Inert);
            assert_eq!(hit(Point::new(50.0, 95.0), true, skinned), Hit::Empty);
            assert_eq!(hit(Point::new(150.0, 112.0), false, skinned), Hit::Empty);
        }
        // A skin's clutter bar and window shade's own controls.
        assert_eq!(hit(Point::new(13.0, 26.0), false, true), Hit::Control(Control::Menu));
        assert_eq!(hit(Point::new(13.0, 50.0), false, true), Hit::Control(Control::Double));
        assert_eq!(hit(Point::new(13.0, 50.0), false, false), Hit::Empty);
        assert_eq!(hit(Point::new(180.0, 6.0), true, true), Hit::Control(Control::Play));
        assert_eq!(hit(Point::new(180.0, 6.0), true, false), Hit::Title);
        assert_eq!(hit(Point::new(230.0, 7.0), true, true), Hit::Position);
        assert_eq!(hit(Point::new(140.0, 7.0), true, true), Hit::Control(Control::Time));
    }

    #[test]
    fn sliders_follow_the_thumb_centre() {
        assert_eq!(position_at(16.0, false), 0.0);
        assert!((position_at(16.0 + 14.5 + 219.0 / 2.0, false) - 0.5).abs() < 1e-6);
        assert_eq!(position_at(400.0, false), 1.0);
        assert_eq!(position_at(227.5, true), 0.0);
        assert_eq!(position_at(241.5, true), 1.0);
        // Winamp's volume thumb travels 51 px; the built-in look's the whole well.
        assert_eq!(volume_at(114.0, true), 0.0);
        assert_eq!(volume_at(165.0, true), 1.0);
        assert_eq!(volume_at(168.0, false), 1.0);
        assert!(volume_at(165.0, false) < 1.0);
    }

    #[test]
    fn bars_take_the_loudest_band() {
        let src: Vec<f32> = (0..64).map(|i| i as f32 / 63.0).collect();
        let bars = bands_to(&src, 19);
        assert_eq!(bars.len(), 19);
        assert!(bars.windows(2).all(|w| w[1] >= w[0]));
        assert_eq!(bars[18], 1.0);
        assert!(bands_to(&[], 19).iter().all(|v| *v == 0.0));
    }

    #[test]
    fn svg_paths_parse() {
        // Relative and absolute commands, numbers run together with signs.
        let _ = svg_path("M2 1.5v6l5-3zM10 10h-2V8", Point::new);
        let points = Cell::new(0);
        for d in [ICON_PREV, ICON_PLAY, ICON_PAUSE, ICON_STOP, ICON_NEXT, ICON_EJECT, ICON_SHUFFLE, ICON_REPEAT, ICON_CLOSE] {
            let _ = svg_path(d, |x, y| {
                assert!((-1.0..=17.0).contains(&x) && (-1.0..=17.0).contains(&y), "{d}: {x},{y}");
                points.set(points.get() + 1);
                Point::new(x, y)
            });
        }
        assert!(points.get() > 30);
    }

    #[test]
    fn the_built_in_palette_shades_the_accent() {
        let pal = builtin_palette(Color::from_rgb8(200, 100, 50));
        assert_eq!(pal[0][3], 0, "see-through background");
        assert_eq!(pal[2], [250, 125, 63, 255]);
        assert_eq!(pal[23], [255, 255, 255, 230]);
    }
}
