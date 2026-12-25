//! A skin's own playlist window (pledit.bmp), as Winamp draws it at its
//! classic size: the frame, the scroll bar and the buttons come from the
//! skin, the songs are rows of 13 px in the colours of pledit.txt, and all of
//! the text is in text.bmp's letters. Only whole rows show, and the list
//! scrolls by rows. Window shade makes it a 14 px strip with the song playing.
//!
//! It's composed at 1× like the main window (again only when it changed); what
//! the skin has no letters for goes over it, in the font pledit.txt names.
use super::text::{self, Face, Line, Placed};
use super::{mini_time, show, text_base, text_strip, time_digits, Sheet};
use crate::app::mini::{fmt, row_text, Control, Mini, Part, PL_H, SHADE_H, SKIN_ROW, SKIN_ROWS, SKIN_ROWS_TOP, W};
use crate::app::{App, Message};
use crate::skin::{Pixmap, Rect, Rgb, Skin};
use crate::ui::touch::{claim, Zone};
use iced::advanced::mouse::{click, Click};
use iced::widget::canvas::{self, Frame, Geometry};
use iced::widget::{image, stack};
use iced::{mouse, Element, Font, Point, Rectangle, Renderer, Theme};
use std::cell::RefCell;
use std::hash::{Hash, Hasher};

/// The list, between the frame's sides and above its bottom bar.
const LIST: Rect = Rect::new(12, 20, 243, 58);
/// Where the songs start, and where their lengths end.
const LEFT: i32 = LIST.x + 2;
const RIGHT: i32 = LIST.x + LIST.w - 3;
/// The scroll bar's 8×18 handle and how far it travels.
const HANDLE_X: f32 = 260.0;
const HANDLE_H: f32 = 18.0;
const TRAVEL: f32 = 58.0 - HANDLE_H;
/// Window shade's title: its left edge and top, and the room it has.
const SHADE_TITLE: (i32, i32) = (5, 4);
const SHADE_TITLE_W: i32 = 205;
/// The bottom bar's little transport, 10 px apart, as in Winamp.
const ACTIONS: [Control; 6] = [Control::Prev, Control::Play, Control::Pause, Control::Stop, Control::Next, Control::Eject];

pub(super) fn view(app: &App, s: f32) -> Element<'_, Message> {
    let height = if app.mini.pl_shaded { SHADE_H } else { PL_H };
    let skin = app.mini.skin.as_deref();
    let font = super::skin_font(skin.and_then(|k| k.pledit.font.as_deref()));
    let (names, lengths) = skin.map(|k| songs(app, k, font)).unwrap_or_default();
    let over = text::over(&names, s, font);
    let list = canvas::Canvas::new(Playlist { app, s, names, lengths }).width(W * s).height(height * s);
    stack![list].extend(over).into()
}

struct Playlist<'a> {
    app: &'a App,
    s: f32,
    names: Vec<Placed>,
    lengths: Vec<Placed>,
}

/// The parts of the window, in skin pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Spot {
    Close,
    Shade,
    /// The scroll buttons by the resize corner.
    Up,
    Down,
    Action(Control),
    Time,
    /// A row on screen (0 is the top one).
    Row(usize),
    Handle,
    /// The scroll bar above or below the handle.
    Track,
    Title,
    /// The rest of the frame: drags the window.
    Frame,
}

/// What's under a point. `shown` rows are on screen; `scrolls` is false when
/// they all fit.
fn spot(p: Point, shaded: bool, shown: usize, scrolls: bool, handle_top: f32) -> Spot {
    let inside = |x: f32, y: f32, w: f32, h: f32| p.x >= x && p.x < x + w && p.y >= y && p.y < y + h;
    if inside(264.0, 3.0, 9.0, 9.0) {
        return Spot::Close;
    }
    if inside(254.0, 3.0, 9.0, 9.0) {
        return Spot::Shade;
    }
    if shaded || p.y < 20.0 {
        return Spot::Title;
    }
    if p.y < 78.0 {
        if inside(12.0, SKIN_ROWS_TOP, 243.0, SKIN_ROWS as f32 * SKIN_ROW) {
            let row = ((p.y - SKIN_ROWS_TOP) / SKIN_ROW) as usize;
            return if row < shown { Spot::Row(row) } else { Spot::Frame };
        }
        if scrolls && inside(HANDLE_X, 20.0, 8.0, 58.0) {
            return if p.y >= handle_top && p.y < handle_top + HANDLE_H { Spot::Handle } else { Spot::Track };
        }
        return Spot::Frame;
    }
    for (i, c) in ACTIONS.into_iter().enumerate() {
        if inside(128.0 + i as f32 * 10.0, 100.0, 10.0, 10.0) {
            return Spot::Action(c);
        }
    }
    if inside(191.0, 101.0, 31.0, 6.0) {
        return Spot::Time;
    }
    if inside(260.0, 80.0, 8.0, 5.0) {
        return Spot::Up;
    }
    if inside(260.0, 86.0, 8.0, 5.0) {
        return Spot::Down;
    }
    Spot::Frame
}

/// The handle's offset for a scroll position.
fn handle_offset(top: usize, max_top: usize) -> i32 {
    if max_top == 0 {
        0
    } else {
        (TRAVEL * top.min(max_top) as f32 / max_top as f32).floor() as i32
    }
}

/// Where the handle, grabbed `grab` px from its top, puts the list (0..1).
fn fraction(y: f32, grab: f32) -> f32 {
    ((y - grab - 20.0) / TRAVEL).clamp(0.0, 1.0)
}

#[derive(Default)]
struct State {
    pressed: Option<Spot>,
    /// Dragging the scroll bar's handle, grabbed this far from its top.
    grab: Option<f32>,
    last_click: Option<Click>,
    /// Wheel movement not yet a whole row.
    wheel: f32,
    /// The last picture, and what it was composed for.
    picture: RefCell<Option<(u64, image::Handle)>>,
}

/// Everything the window shows, worked out once per draw.
struct Model<'a> {
    shaded: bool,
    focused: bool,
    top: usize,
    /// The selected row, counted from the top of the list.
    selected: Option<usize>,
    names: &'a [Placed],
    lengths: &'a [Placed],
    /// "selected/total", as Winamp has it.
    running: String,
    time: Option<(bool, [u32; 4])>,
    pressed: Option<Spot>,
    grabbed: bool,
    handle: i32,
}

impl<'a> Model<'a> {
    fn new(Playlist { app, names, lengths, .. }: &'a Playlist, state: &State) -> Self {
        let rows = app.mini_rows();
        let current = app.mini_current();
        let max_top = app.mini_max_top();
        let top = app.mini.pl_top.min(max_top);
        let total = current.map_or(0, |c| c.duration_ms as u64) + rows.iter().map(|r| r.item.duration_ms as u64).sum::<u64>();
        let selected_ms = app.mini.selected.and_then(|i| rows.get(i)).map_or(0, |r| r.item.duration_ms as u64);
        let playing = app.player.item.is_some() && !app.mini_stopped();
        Model {
            shaded: app.mini.pl_shaded,
            focused: app.focused && app.mini.focus == Part::Playlist,
            top,
            selected: app.mini.selected.map(|i| i + usize::from(current.is_some())),
            names,
            lengths,
            running: format!("{}/{}", fmt(selected_ms), fmt(total)),
            time: playing.then(|| (app.mini.remaining, time_digits(app, app.position_ms() as f32))),
            pressed: state.pressed,
            grabbed: state.grab.is_some(),
            handle: handle_offset(top, max_top),
        }
    }

    /// What the picture shows: when it's the same, so is the picture.
    fn key(&self, skin: &Skin) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (skin as *const Skin as usize, self.shaded, self.focused, self.top, self.selected, self.names, self.lengths, &self.running).hash(&mut h);
        (self.time, self.pressed, self.grabbed, self.handle).hash(&mut h);
        h.finish()
    }
}

/// The songs on screen in the skin's letters: their names, and their lengths,
/// which line up on the right 3 px from the edge, as in Winamp. The names are
/// cut off before them. In window shade it's the song playing.
fn songs(app: &App, skin: &Skin, font: Font) -> (Vec<Placed>, Vec<Placed>) {
    let face = Face::of(Some(skin));
    let line = |text: &str| Line::new(text, face, font);
    if app.mini.pl_shaded {
        let playing = app.player.item.as_ref();
        let name = playing.map_or_else(|| "Spotidwid".into(), row_text);
        // Winamp cuts the song off with "…" at 41 letters.
        let name = if name.chars().count() > 41 { name.chars().take(40).chain(['…']).collect() } else { name };
        let length = line(&playing.map(|i| fmt(i.duration_ms as u64)).unwrap_or_default());
        let (x, y) = SHADE_TITLE;
        let place = |line, x, room| Placed { line, at: (x, text_base(skin, y)), clip: text_strip(room, y), color: opaque(skin.ink) };
        let start = W as i32 - 30 - length.w;
        return (vec![place(line(&name), x, (x, SHADE_TITLE_W))], vec![place(length, start, (210, 65))]);
    }
    let rows = app.mini_rows();
    let current = app.mini_current();
    let lead = usize::from(current.is_some());
    let top = app.mini.pl_top.min(app.mini_max_top());
    let shown = (top..(top + SKIN_ROWS).min(lead + rows.len())).map(|d| match current {
        Some(item) if d == 0 => (format!("▶ {}", row_text(item)), item, skin.pledit.current),
        _ => {
            let item = rows[d - lead].item;
            (format!("{}. {}", d - lead + 1, row_text(item)), item, skin.pledit.normal)
        }
    });
    let (mut names, mut lengths) = (Vec::new(), Vec::new());
    for (i, (name, item, color)) in shown.enumerate() {
        let base = (SKIN_ROWS_TOP + i as f32 * SKIN_ROW) as i32 + face.middle(SKIN_ROW as i32);
        let place = |line, x| Placed { line, at: (x, base), clip: LIST, color: opaque(color) };
        let length = line(&fmt(item.duration_ms as u64));
        let start = RIGHT - length.w;
        names.push(place(line(&name), LEFT));
        lengths.push(place(length, start));
    }
    let widest = lengths.iter().map(|l| l.line.w).max().unwrap_or(0);
    for name in &mut names {
        name.clip = Rect::new(LEFT, LIST.y, RIGHT - LEFT - widest - 4, LIST.h);
    }
    (names, lengths)
}

fn opaque([r, g, b]: Rgb) -> [u8; 4] {
    [r, g, b, 255]
}

/// The window at 1×: pledit.bmp's pieces where Winamp puts them, the songs
/// and the selection, the scroll bar's handle and the bottom bar's text.
fn compose(skin: &Skin, m: &Model) -> Pixmap {
    let background = opaque(skin.pledit.normal_bg);
    let pressed = |spot: Spot| m.pressed == Some(spot);
    let songs = m.names.iter().chain(m.lengths);
    if m.shaded {
        let mut c = Sheet::new(skin, W, SHADE_H, background);
        c.put("pledit", (72, 42, 25, 14), (0, 0));
        for x in (25..225).step_by(25) {
            c.put("pledit", (72, 57, 25, 14), (x, 0));
        }
        c.put("pledit", (99, if m.focused { 42 } else { 57 }, 50, 14), (225, 0));
        if pressed(Spot::Shade) {
            c.put("pledit", (150, 42, 9, 9), (254, 3));
        }
        if pressed(Spot::Close) {
            c.put("pledit", (52, 42, 9, 9), (264, 3));
        }
        for text in songs {
            c.line(&text.line, (text.at.0, SHADE_TITLE.1), (text.clip.x, text.clip.w));
        }
        return c.done();
    }

    let mut c = Sheet::new(skin, W, PL_H, background);
    if let Some(row) = m.selected.and_then(|d| d.checked_sub(m.top)).filter(|row| *row < SKIN_ROWS) {
        c.fill(Rect::new(LIST.x, SKIN_ROWS_TOP as i32 + row as i32 * SKIN_ROW as i32, LIST.w, SKIN_ROW as i32), skin.pledit.selected_bg);
    }
    songs.for_each(|text| text.paint(&mut c.pm, Face::of(Some(skin))));
    // The top: corners, the title in the middle, tiles between (a 12 and a
    // 13 px piece next to the title, then whole ones), lit while focused.
    let ty = if m.focused { 0 } else { 21 };
    let tile = (127, ty, 25, 20);
    c.put("pledit", (0, ty, 25, 20), (0, 0));
    c.put_clip("pledit", tile, (25, 0), Rect::new(25, 0, 12, 20));
    c.put("pledit", tile, (37, 0));
    c.put("pledit", tile, (62, 0));
    c.put("pledit", (26, ty, 100, 20), (87, 0));
    c.put_clip("pledit", tile, (187, 0), Rect::new(187, 0, 13, 20));
    c.put("pledit", tile, (200, 0));
    c.put("pledit", tile, (225, 0));
    c.put("pledit", (153, ty, 25, 20), (250, 0));
    // The sides, then the bottom bar.
    for y in [20, 49] {
        c.put("pledit", (0, 42, 12, 29), (0, y));
        c.put("pledit", (31, 42, 20, 29), (255, y));
    }
    c.put("pledit", (0, 72, 125, 38), (0, 78));
    c.put("pledit", (126, 72, 150, 38), (125, 78));
    c.put("pledit", (if m.grabbed { 61 } else { 52 }, 53, 8, 18), (HANDLE_X as i32, 20 + m.handle));
    if pressed(Spot::Shade) {
        c.put("pledit", (62, 42, 9, 9), (254, 3));
    }
    if pressed(Spot::Close) {
        c.put("pledit", (52, 42, 9, 9), (264, 3));
    }
    c.text(&format!("{:<18}", m.running), (132, 88), (132, 90));
    mini_time(&mut c, m.time, (191, 101));
    c.done()
}

impl canvas::Program<Message> for Playlist<'_> {
    type State = State;

    fn update(&self, state: &mut State, event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        use canvas::Action;
        let (app, s) = (self.app, self.s);
        let mini = &app.mini;
        // Skin pixels, also outside the window while the handle is dragged.
        let local = cursor.position().map(|p| Point::new((p.x - bounds.x) / s, (p.y - bounds.y) / s));
        let inside = cursor.is_over(bounds);
        let message = |m: Mini| Action::publish(Message::Mini(m)).and_capture();
        let lead = usize::from(app.mini_current().is_some());
        let max_top = app.mini_max_top();
        let top = mini.pl_top.min(max_top);
        let shown = app.mini_display_rows().saturating_sub(top).min(SKIN_ROWS);
        let handle_top = 20.0 + handle_offset(top, max_top) as f32;
        let at = |p: Point| spot(p, mini.pl_shaded, shown, max_top > 0, handle_top);
        if let Some(p) = local {
            let zone = match at(p) {
                Spot::Row(_) => Zone::Grab,
                Spot::Title | Spot::Frame => Zone::Handle { menu: true },
                _ => Zone::Direct,
            };
            claim(zone, cursor, bounds);
        }
        match event {
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if inside => {
                let p = local?;
                let focus = mini.focus != Part::Playlist;
                let redraw_or_focus = || if focus { message(Mini::Focus(Part::Playlist)) } else { Action::request_redraw().and_capture() };
                let spot = at(p);
                match spot {
                    Spot::Close | Spot::Shade | Spot::Up | Spot::Down | Spot::Action(_) | Spot::Time => {
                        state.pressed = Some(spot);
                        Some(redraw_or_focus())
                    }
                    Spot::Row(row) => {
                        let click = Click::new(p, mouse::Button::Left, state.last_click);
                        state.last_click = Some(click);
                        let d = top + row;
                        if d < lead {
                            // The song playing: nothing to pick.
                            Some(redraw_or_focus())
                        } else if click.kind() == click::Kind::Double {
                            Some(message(Mini::Jump(d - lead)))
                        } else {
                            Some(message(Mini::Select(d - lead)))
                        }
                    }
                    Spot::Handle => {
                        state.grab = Some(p.y - handle_top);
                        Some(redraw_or_focus())
                    }
                    Spot::Track => {
                        // The handle jumps to the pointer and follows it.
                        state.grab = Some(HANDLE_H / 2.0);
                        Some(message(Mini::ScrollTo(fraction(p.y, HANDLE_H / 2.0))))
                    }
                    Spot::Title => {
                        // Double-click the title bar for window shade, as in Winamp.
                        let click = Click::new(p, mouse::Button::Left, state.last_click);
                        state.last_click = Some(click);
                        Some(message(if click.kind() == click::Kind::Double { Mini::Click(Control::PlShade) } else { Mini::Drag(Part::Playlist) }))
                    }
                    Spot::Frame => Some(message(Mini::Drag(Part::Playlist))),
                }
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if state.grab.take().is_some() {
                    return Some(Action::request_redraw());
                }
                let pressed = state.pressed.take()?;
                // A click counts when it's let go over the same button.
                if !(inside && local.is_some_and(|p| at(p) == pressed)) {
                    return Some(Action::request_redraw());
                }
                Some(match pressed {
                    Spot::Close => message(Mini::Click(Control::PlClose)),
                    Spot::Shade => message(Mini::Click(Control::PlShade)),
                    Spot::Up => message(Mini::Scroll(-(SKIN_ROWS as i32))),
                    Spot::Down => message(Mini::Scroll(SKIN_ROWS as i32)),
                    Spot::Action(c) => message(Mini::Click(c)),
                    Spot::Time => message(Mini::Click(Control::Time)),
                    _ => Action::request_redraw(),
                })
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let (grab, p) = (state.grab?, local?);
                let f = fraction(p.y, grab);
                ((f * max_top as f32).round() as usize != top).then(|| message(Mini::ScrollTo(f)))
            }
            iced::Event::Mouse(mouse::Event::WheelScrolled { delta }) if inside && !mini.pl_shaded => {
                let rows = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => -y * 3.0,
                    mouse::ScrollDelta::Pixels { y, .. } => -y / (SKIN_ROW * s),
                };
                state.wheel += rows;
                let whole = state.wheel.trunc();
                state.wheel -= whole;
                Some(if whole == 0.0 { Action::capture() } else { message(Mini::Scroll(whole as i32)) })
            }
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) if inside => Some(message(Mini::Menu(cursor.position()))),
            _ => None,
        }
    }

    fn draw(&self, state: &State, renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let Some(skin) = self.app.mini.skin.as_deref() else { return Vec::new() };
        let m = Model::new(self, state);
        let key = m.key(skin);
        let handle = {
            let mut slot = state.picture.borrow_mut();
            match slot.as_ref() {
                Some((k, handle)) if *k == key => handle.clone(),
                _ => {
                    let pm = compose(skin, &m);
                    let handle = image::Handle::from_rgba(pm.w, pm.h, pm.px);
                    *slot = Some((key, handle.clone()));
                    handle
                }
            }
        };
        let mut frame = Frame::new(renderer, bounds.size());
        show(&mut frame, handle, (0.0, 0.0), (W as u32, if m.shaded { SHADE_H } else { PL_H } as u32), self.s);
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spots_follow_winamps_layout() {
        let at = |x: f32, y: f32| spot(Point::new(x, y), false, 4, true, 20.0);
        assert_eq!(at(268.0, 7.0), Spot::Close);
        assert_eq!(at(258.0, 7.0), Spot::Shade);
        assert_eq!(at(100.0, 10.0), Spot::Title);
        assert_eq!(at(50.0, 24.0), Spot::Row(0));
        assert_eq!(at(50.0, 74.0), Spot::Row(3));
        assert_eq!(at(263.0, 25.0), Spot::Handle);
        assert_eq!(at(263.0, 60.0), Spot::Track);
        assert_eq!(at(5.0, 50.0), Spot::Frame);
        assert_eq!(at(129.0, 105.0), Spot::Action(Control::Prev));
        assert_eq!(at(185.0, 105.0), Spot::Action(Control::Eject));
        assert_eq!(at(200.0, 103.0), Spot::Time);
        assert_eq!(at(262.0, 82.0), Spot::Up);
        assert_eq!(at(262.0, 88.0), Spot::Down);
        // Fewer rows than fit, and nothing to scroll.
        assert_eq!(spot(Point::new(50.0, 50.0), false, 1, false, 20.0), Spot::Frame);
        assert_eq!(spot(Point::new(263.0, 25.0), false, 1, false, 20.0), Spot::Frame);
        // Window shade: the buttons, and the rest is the title.
        assert_eq!(spot(Point::new(268.0, 7.0), true, 0, false, 20.0), Spot::Close);
        assert_eq!(spot(Point::new(50.0, 7.0), true, 0, false, 20.0), Spot::Title);
    }

    #[test]
    fn the_handle_travels_the_scroll_bar() {
        assert_eq!(handle_offset(0, 0), 0);
        assert_eq!(handle_offset(0, 10), 0);
        assert_eq!(handle_offset(10, 10), TRAVEL as i32);
        assert_eq!(handle_offset(5, 10), 20);
        assert_eq!(fraction(20.0, 0.0), 0.0);
        assert_eq!(fraction(20.0 + TRAVEL, 0.0), 1.0);
        assert_eq!(fraction(500.0, 9.0), 1.0);
    }
}
