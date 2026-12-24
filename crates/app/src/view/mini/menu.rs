//! The right-click menu: a small square one in the style of Winamp's (the
//! system's) own, but in the player's pixel letters and as big as it is.
use super::text::{picture, Face, Ink, Line};
use super::{cached, hex, SANS};
use crate::app::mini::{Mini, MENU_H, MENU_ROW, MENU_SEP, MENU_W};
use crate::app::{App, Message};
use crate::skin::{Pixmap, Rect};
use iced::widget::canvas::{self, Cache, Geometry};
use iced::widget::{container, mouse_area, stack, Space};
use iced::{mouse, Color, Element, Length, Padding, Point, Rectangle, Renderer, Theme};
use std::cell::Cell;

/// The border and the space inside it.
const EDGE: f32 = 2.0;
/// Where labels start, right of the check marks.
const LABELS: i32 = 16;
/// The shadow to the right and below. It's in the picture, as the software
/// renderer paints a widget's shadow over again with every other change.
const SHADOW: f32 = 2.0;

/// A row of the menu.
struct Item {
    checked: bool,
    label: &'static str,
    keys: &'static str,
    does: Mini,
    /// A line above it, between two groups.
    apart: bool,
}

pub(super) fn view(app: &App, s: f32) -> Option<Element<'_, Message>> {
    let at = app.mini.menu?;
    let scale = app.prefs.mini_scale.clamp(1, 3);
    let item = |checked, label, keys, does| Item { checked, label, keys, does, apart: false };
    let items = vec![
        item(scale == 1, "Normal size", "", Mini::Scale(1)),
        item(scale == 2, "Double size", "Ctrl+D", Mini::Scale(2)),
        item(scale == 3, "Triple size", "", Mini::Scale(3)),
        Item { apart: true, ..item(false, "Add skins…", "", Mini::LoadSkin) },
        item(false, "Next skin", "K", Mini::NextSkin),
        item(app.mini.skin.is_none(), "Built-in look", "", Mini::BuiltIn),
        Item { apart: true, ..item(false, "Back to Spotidwid", "Ctrl+M", Mini::Toggle) },
    ];
    let (w, h) = (MENU_W * s, MENU_H * s);
    let size = app.mini_size();
    // At the pointer, on whole skin pixels, and inside the window.
    let whole = |v: f32| (v.max(0.0) / s + 0.01).floor() * s;
    let place = Padding { left: whole(at.x.min(size.width - w)), top: whole(at.y.min(size.height - h)), ..Padding::ZERO };
    let menu = canvas::Canvas::new(Menu { items, s, face: Face::of(app.mini.skin.as_deref()) }).width(w + SHADOW * s).height(h + SHADOW * s);
    let close = Message::Mini(Mini::Menu(None));
    let scrim = mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(close.clone()).on_right_press(close);
    Some(stack![scrim, container(menu).padding(place)].into())
}

struct Menu<'a> {
    items: Vec<Item>,
    s: f32,
    face: Face<'a>,
}

#[derive(Default)]
struct State {
    hover: Option<usize>,
    pressed: bool,
    cache: Cache,
    drawn: Cell<u64>,
}

impl Menu<'_> {
    /// The rows with their tops, in skin pixels.
    fn rows(&self) -> impl Iterator<Item = (f32, &Item)> {
        self.items.iter().scan(EDGE, |y, item| {
            let top = *y + if item.apart { MENU_SEP } else { 0.0 };
            *y = top + MENU_ROW;
            Some((top, item))
        })
    }

    /// Where the pointer is on the menu, in skin pixels.
    fn pointer(&self, bounds: Rectangle, cursor: mouse::Cursor) -> Option<Point> {
        let p = cursor.position_in(bounds)?;
        Some(Point::new(p.x / self.s, p.y / self.s)).filter(|p| p.x < MENU_W && p.y < MENU_H)
    }

    /// The row at a point.
    fn row_at(&self, p: Point) -> Option<usize> {
        self.rows().position(|(top, _)| p.y >= top && p.y < top + MENU_ROW)
    }

    fn picture(&self, hover: Option<usize>) -> Pixmap {
        let (w, h) = (MENU_W as i32, MENU_H as i32);
        let (edge, shadow) = (EDGE as i32, SHADOW as i32);
        let all = Rect::new(0, 0, w, h);
        let mut pm = Pixmap::new((w + shadow) as u32, (h + shadow) as u32);
        pm.fill(Rect::new(shadow, shadow, w, h), [0, 0, 0, 100]);
        pm.fill(all, hex(0x999999).into_rgba8());
        pm.fill(Rect::new(1, 1, w - 2, h - 2), hex(0xf0f0f0).into_rgba8());
        for (i, (top, item)) in self.rows().enumerate() {
            let (top, row) = (top as i32, MENU_ROW as i32);
            if item.apart {
                pm.fill(Rect::new(edge, top - MENU_SEP as i32 / 2 - 1, w - 2 * edge, 1), hex(0xcccccc).into_rgba8());
            }
            let hot = hover == Some(i);
            if hot {
                pm.fill(Rect::new(edge, top, w - 2 * edge, row), hex(0x0078d7).into_rgba8());
            }
            let ink = Ink::Flat(if hot { Color::WHITE } else { Color::BLACK }.into_rgba8());
            let mut text = |line: Line, face: Face, x: i32| line.paint(&mut pm, face, ink, (x, top + face.middle(row)), all);
            if item.checked {
                text(Line::new("✓", Face::BuiltIn, SANS), Face::BuiltIn, 6);
            }
            text(Line::new(item.label, self.face, SANS), self.face, LABELS);
            let keys = Line::new(item.keys, self.face, SANS);
            let x = w - 8 - keys.w;
            text(keys, self.face, x);
        }
        pm
    }
}

impl canvas::Program<Message> for Menu<'_> {
    type State = State;

    fn update(&self, state: &mut State, event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        use canvas::Action;
        let pointer = self.pointer(bounds, cursor);
        let row = pointer.and_then(|p| self.row_at(p));
        match event {
            iced::Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) if row != state.hover => {
                state.hover = row;
                Some(Action::request_redraw())
            }
            iced::Event::Mouse(mouse::Event::ButtonPressed(_)) if pointer.is_some() => {
                state.pressed = true;
                Some(Action::capture())
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if std::mem::take(&mut state.pressed) => {
                row.map(|i| Action::publish(Message::Mini(self.items[i].does.clone())).and_capture())
            }
            _ => None,
        }
    }

    fn draw(&self, state: &State, renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (state.hover, self.s.to_bits(), self.face.id(), self.items.iter().map(|i| i.checked).collect::<Vec<_>>()).hash(&mut h);
        vec![cached(&state.cache, &state.drawn, h.finish(), renderer, bounds.size(), |f| picture(f, self.picture(state.hover), self.s))]
    }

    fn mouse_interaction(&self, _: &State, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if self.pointer(bounds, cursor).is_some() {
            mouse::Interaction::Idle
        } else {
            mouse::Interaction::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rows_fill_the_menu() {
        let item = |apart| Item { checked: false, label: "", keys: "", does: Mini::Toggle, apart };
        let menu = Menu { items: vec![item(false), item(false), item(false), item(true), item(false), item(false), item(true)], s: 2.0, face: Face::BuiltIn };
        let last = menu.rows().last().map(|(top, _)| top + MENU_ROW + EDGE);
        assert_eq!(last, Some(MENU_H));
        assert_eq!(menu.row_at(Point::new(5.0, EDGE)), Some(0));
        assert_eq!(menu.row_at(Point::new(5.0, EDGE + 3.0 * MENU_ROW + 1.0)), None, "on the line between two groups");
        assert_eq!(menu.row_at(Point::new(5.0, MENU_H - EDGE - 1.0)), Some(6));
        assert_eq!(menu.row_at(Point::new(5.0, MENU_H - 1.0)), None);
    }
}
