//! `Stagger`: a column whose rows rise into place one after another when it
//! first appears, as when a loading list's grey placeholder rows give way to
//! the songs. Each row slides up from below its own slot and is cut off at
//! the slot's edges, so it comes into sight without needing to fade (iced
//! can't fade a whole widget). It plays once: scrolling builds new rows, but
//! the column, and its clock, stay. Layout and clicks always use the rows'
//! final places. Frames are asked for only while it plays, and with motion
//! off it is a plain column.
use iced::advanced::layout::{self, flex, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{mouse, overlay, Clipboard, Shell};
use iced::{window, Alignment, Element, Event, Length, Padding, Rectangle, Size, Vector};
use std::time::Instant;

/// Each row starts this long after the one above it…
const STEP: f32 = 0.026;
/// …up to this many steps, so a long list doesn't keep the last rows waiting.
const MAX_STEPS: usize = 10;
/// A critically damped rise that is all but done after `SETTLE` seconds.
const OMEGA: f32 = 20.0;
const SETTLE: f32 = 0.36;
/// The whole cascade is over by then.
pub const DONE: f32 = SETTLE + STEP * MAX_STEPS as f32;

/// How much of its height row `index` is still below its slot, `t` seconds
/// after the column appeared: 1 hidden, 0 in place.
pub fn below(t: f32, index: usize) -> f32 {
    let (step, omega) = crate::ui::theme::if_fresh((0.012, 30.0), (STEP, OMEGA));
    let t = t - step * index.min(MAX_STEPS) as f32;
    if t <= 0.0 {
        1.0
    } else if t >= SETTLE {
        0.0
    } else {
        let x = omega * t;
        (1.0 + x) * (-x).exp()
    }
}

pub struct Stagger<'a, Message> {
    children: Vec<Element<'a, Message>>,
    padding: Padding,
    enabled: bool,
}

/// `children` one under another; `enabled` is the motion setting.
pub fn stagger<'a, Message>(children: Vec<Element<'a, Message>>, enabled: bool) -> Stagger<'a, Message> {
    Stagger { children, padding: Padding::ZERO, enabled }
}

impl<Message> Stagger<'_, Message> {
    pub fn padding(mut self, padding: impl Into<Padding>) -> Self {
        self.padding = padding.into();
        self
    }
}

/// When the column first drew, and whether the cascade is over.
#[derive(Debug, Default, Clone, Copy)]
struct State {
    born: Option<Instant>,
    done: bool,
}

impl State {
    fn elapsed(&self) -> f32 {
        self.born.map_or(0.0, |b| b.elapsed().as_secs_f32())
    }
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Stagger<'_, Message> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn children(&self) -> Vec<Tree> {
        self.children.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.children);
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        flex::resolve(
            flex::Axis::Vertical,
            renderer,
            limits,
            Length::Fill,
            Length::Shrink,
            self.padding,
            0.0,
            Alignment::Start,
            &mut self.children,
            &mut tree.children,
        )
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
        let state = *tree.state.downcast_ref::<State>();
        let playing = self.enabled && !state.done;
        let t = state.elapsed();
        for (index, ((child, tree), layout)) in self.children.iter().zip(&tree.children).zip(layout.children()).enumerate() {
            let bounds = layout.bounds();
            if !bounds.intersects(viewport) {
                continue;
            }
            let lift = if playing { (below(t, index) * bounds.height).round() } else { 0.0 };
            if lift == 0.0 {
                child.as_widget().draw(tree, renderer, theme, style, layout, cursor, viewport);
            } else if lift < bounds.height {
                let Some(slot) = bounds.intersection(viewport) else { continue };
                // The slot as the moved row sees it: layers inside the row (a
                // stack's upper children) clip to this, not to the whole list.
                let seen = slot - Vector::new(0.0, lift);
                renderer.with_layer(slot, |renderer| {
                    renderer.with_translation(Vector::new(0.0, lift), |renderer| {
                        child.as_widget().draw(tree, renderer, theme, style, layout, mouse::Cursor::Unavailable, &seen);
                    });
                });
            }
        }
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
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let state = tree.state.downcast_mut::<State>();
            if !state.done {
                let born = *state.born.get_or_insert(*now);
                if !self.enabled || now.saturating_duration_since(born).as_secs_f32() >= DONE {
                    state.done = true;
                }
                // One more frame after the end draws every row in place.
                shell.request_redraw();
            }
        }
        for ((child, tree), layout) in self.children.iter_mut().zip(&mut tree.children).zip(layout.children()) {
            child.as_widget_mut().update(tree, event, layout, cursor, renderer, clipboard, shell, viewport);
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.children
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .map(|((child, tree), layout)| child.as_widget().mouse_interaction(tree, layout, cursor, viewport, renderer))
            .max()
            .unwrap_or_default()
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        operation.container(None, layout.bounds());
        operation.traverse(&mut |operation| {
            for ((child, state), layout) in self.children.iter_mut().zip(&mut tree.children).zip(layout.children()) {
                child.as_widget_mut().operate(state, layout, renderer, operation);
            }
        });
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        overlay::from_children(&mut self.children, tree, layout, renderer, viewport, translation)
    }
}

impl<'a, Message: 'a> From<Stagger<'a, Message>> for Element<'a, Message> {
    fn from(s: Stagger<'a, Message>) -> Self {
        Element::new(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_rise_one_after_another() {
        assert_eq!(below(0.0, 0), 1.0);
        // The first row is well on its way before the third starts.
        assert!(below(0.06, 0) < 0.7);
        assert_eq!(below(0.05, 2), 1.0);
        assert!(below(0.06, 2) < 1.0);
    }

    #[test]
    fn the_rise_never_overshoots_and_ends_in_place() {
        let mut last = 1.0;
        let mut t = 0.0;
        while t < DONE + 0.05 {
            let b = below(t, 3);
            assert!((0.0..=last).contains(&b), "at {t}: {b} after {last}");
            last = b;
            t += 1.0 / 120.0;
        }
        assert_eq!(below(DONE, 50), 0.0);
        // Within a pixel of a tall row by the time it snaps into place.
        assert!(below(SETTLE - 0.001, 0) * 72.0 < 0.5);
    }

    #[test]
    fn later_rows_wait_no_longer_than_the_tenth() {
        assert_eq!(below(0.3, 12), below(0.3, MAX_STEPS));
    }
}
