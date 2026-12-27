//! `Sheet` draws the full-screen view rising out of the player bar and
//! sinking back into it. It is a window-sized layer: the part in sight grows
//! from the bar (`from`) to the whole body (`to`) as `progress` goes from 0
//! to 1, the content is drawn scaled up from 90 % about the middle of that
//! part, so it slides up as it opens, and a soft shadow marks the sheet's
//! edge over the window behind.
//!
//! The background (the album gradient) is a child of its own: it is cut off
//! with the content but never scaled, so it lines up with the window's own
//! gradient, and once the window under the sheet is no longer drawn
//! (`covering`) it is left out too: the window's gradient behind is the same
//! picture. Layout and clicks use the content's final place; the pointer is
//! mapped back while it moves.
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::{Operation, Tree, Widget};
use iced::advanced::{mouse, overlay, Clipboard, Shell};
use iced::{Border, Color, Element, Event, Length, Rectangle, Size, Transformation, Vector};

/// The content's scale when the sheet starts to open.
const START_SCALE: f32 = 0.9;

pub struct Sheet<'a, Message> {
    background: Element<'a, Message>,
    content: Element<'a, Message>,
    from: Rectangle,
    to: Rectangle,
    progress: f32,
    radius: f32,
    covering: bool,
}

/// `content` over `background`, both filling the window, shown in the part
/// between `from` (closed) and `to` (open) that `progress` says.
pub fn sheet<'a, Message>(
    background: impl Into<Element<'a, Message>>,
    content: impl Into<Element<'a, Message>>,
    from: Rectangle,
    to: Rectangle,
    progress: f32,
) -> Sheet<'a, Message> {
    Sheet { background: background.into(), content: content.into(), from, to, progress, radius: 0.0, covering: false }
}

impl<Message> Sheet<'_, Message> {
    /// The corner radius of the shadow under the sheet's edge.
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    /// The window under the sheet isn't drawn: the background need not be either.
    pub fn covering(mut self, covering: bool) -> Self {
        self.covering = covering;
        self
    }

    fn open(&self) -> bool {
        self.progress >= 0.999
    }

    /// The part of the window the sheet covers, offset to the layout's origin.
    fn shown(&self, origin: Vector) -> Rectangle {
        let p = self.progress.clamp(0.0, 1.0);
        let lerp = |a: f32, b: f32| a + (b - a) * p;
        let (a, b) = (self.from, self.to);
        Rectangle { x: lerp(a.x, b.x), y: lerp(a.y, b.y), width: lerp(a.width, b.width), height: lerp(a.height, b.height) } + origin
    }

    /// Maps the content's final place onto where it is drawn: scaled about
    /// the middle of the open sheet, then moved to the middle of the part shown.
    fn transformation(&self, origin: Vector) -> Option<Transformation> {
        if self.open() {
            return None;
        }
        let start = crate::ui::theme::if_fresh(0.97, START_SCALE);
        let s = start + (1.0 - start) * self.progress.clamp(0.0, 1.0);
        let (c, end) = (self.shown(origin).center(), (self.to + origin).center());
        Some(Transformation::translate(c.x, c.y) * Transformation::scale(s) * Transformation::translate(-end.x, -end.y))
    }

    fn cursor(&self, cursor: mouse::Cursor, origin: Vector) -> mouse::Cursor {
        let Some(position) = cursor.position() else { return cursor };
        if !self.shown(origin).contains(position) {
            return mouse::Cursor::Unavailable;
        }
        match self.transformation(origin) {
            None => cursor,
            Some(t) => mouse::Cursor::Available(position * t.inverse()),
        }
    }
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Sheet<'_, Message> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.background), Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[&self.background, &self.content]);
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let size = limits.resolve(Length::Fill, Length::Fill, Size::ZERO);
        let fixed = layout::Limits::new(size, size);
        let background = self.background.as_widget_mut().layout(&mut tree.children[0], renderer, &fixed);
        let content = self.content.as_widget_mut().layout(&mut tree.children[1], renderer, &fixed);
        layout::Node::with_children(size, vec![background, content])
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        if self.progress < 0.001 {
            return;
        }
        let origin = layout.bounds().position() - iced::Point::ORIGIN;
        let shown = self.shown(origin);
        let Some(clip) = shown.intersection(viewport) else { return };
        let mut children = layout.children();
        let (background, content) = (children.next().unwrap(), children.next().unwrap());
        // The sheet's edge while it moves: a shadow that deepens as it lifts
        // off the bar, and a hairline of light along its top.
        let depth = if self.open() { 0.0 } else { (self.progress * 3.0).min(1.0) };
        if depth > 0.0 {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: shown,
                    border: Border { radius: self.radius.into(), ..Border::default() },
                    shadow: super::theme::shadow(Color::from_rgba(0.0, 0.0, 0.0, 0.5 * depth), -6.0, 36.0),
                    ..Default::default()
                },
                Color::TRANSPARENT,
            );
        }
        let inner = self.cursor(cursor, origin);
        // In a layer of its own: the backdrop is a shader, which one layer
        // draws after the content's panels and so over them.
        if !self.covering {
            renderer.with_layer(clip, |renderer| {
                self.background.as_widget().draw(&tree.children[0], renderer, theme, style, background, mouse::Cursor::Unavailable, &clip);
            });
        }
        renderer.with_layer(clip, |renderer| {
            match self.transformation(origin) {
                None => self.content.as_widget().draw(&tree.children[1], renderer, theme, style, content, inner, &clip),
                Some(t) => {
                    let seen = clip * t.inverse();
                    renderer.with_transformation(t, |renderer| {
                        self.content.as_widget().draw(&tree.children[1], renderer, theme, style, content, inner, &seen);
                    });
                }
            }
        });
        if depth > 0.0 {
            renderer.with_layer(clip, |renderer| {
                let line = Rectangle { height: 1.0, ..shown };
                renderer.fill_quad(renderer::Quad { bounds: line, ..Default::default() }, super::theme::wash(0.14 * depth));
            });
        }
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        let content = layout.children().nth(1).unwrap();
        self.content.as_widget_mut().operate(&mut tree.children[1], content, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if self.progress < 0.001 {
            return;
        }
        let origin = layout.bounds().position() - iced::Point::ORIGIN;
        let content = layout.children().nth(1).unwrap();
        let cursor = self.cursor(cursor, origin);
        self.content.as_widget_mut().update(&mut tree.children[1], event, content, cursor, renderer, clipboard, shell, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        if self.progress < 0.001 {
            return mouse::Interaction::None;
        }
        let origin = layout.bounds().position() - iced::Point::ORIGIN;
        let content = layout.children().nth(1).unwrap();
        self.content.as_widget().mouse_interaction(&tree.children[1], content, self.cursor(cursor, origin), viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        if !self.open() {
            return None;
        }
        let content = layout.children().nth(1).unwrap();
        self.content.as_widget_mut().overlay(&mut tree.children[1], content, renderer, viewport, translation)
    }
}

impl<'a, Message: 'a> From<Sheet<'a, Message>> for Element<'a, Message> {
    fn from(s: Sheet<'a, Message>) -> Self {
        Element::new(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::Point;

    fn sheet_at(progress: f32) -> Sheet<'static, ()> {
        let from = Rectangle::new(Point::new(8.0, 800.0), Size::new(1264.0, 76.0));
        let to = Rectangle::new(Point::new(0.0, 38.0), Size::new(1280.0, 690.0));
        sheet(iced::widget::Space::new(), iced::widget::Space::new(), from, to, progress)
    }

    #[test]
    fn grows_from_the_bar_to_the_body() {
        assert_eq!(sheet_at(0.0).shown(Vector::ZERO), Rectangle::new(Point::new(8.0, 800.0), Size::new(1264.0, 76.0)));
        assert_eq!(sheet_at(1.0).shown(Vector::ZERO), Rectangle::new(Point::new(0.0, 38.0), Size::new(1280.0, 690.0)));
        let half = sheet_at(0.5).shown(Vector::ZERO);
        assert!(half.y > 38.0 && half.y < 800.0);
    }

    #[test]
    fn content_is_drawn_as_it_is_once_open() {
        assert!(sheet_at(1.0).transformation(Vector::ZERO).is_none());
        // On the way, the content's middle follows the middle of the part shown.
        let s = sheet_at(0.4);
        let t = s.transformation(Vector::ZERO).unwrap();
        let end = Rectangle::new(Point::new(0.0, 38.0), Size::new(1280.0, 690.0)).center();
        let c = s.shown(Vector::ZERO).center();
        let moved = end * t;
        assert!((moved.x - c.x).abs() < 0.01 && (moved.y - c.y).abs() < 0.01);
    }

    #[test]
    fn the_pointer_outside_the_part_shown_reaches_nothing() {
        let s = sheet_at(0.3);
        assert_eq!(s.cursor(mouse::Cursor::Available(Point::new(600.0, 60.0)), Vector::ZERO), mouse::Cursor::Unavailable);
        assert!(matches!(s.cursor(mouse::Cursor::Available(Point::new(600.0, 790.0)), Vector::ZERO), mouse::Cursor::Available(_)));
    }
}
