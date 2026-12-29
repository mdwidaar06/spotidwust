//! `Drop`: a drop-down menu that slides out from under its button and back.
//! iced's own `pick_list` is there from one moment to the next, and is gone
//! before anything could move it. This one keeps the menu until it has slid
//! back. It asks for frames only while it slides; with motion off the menu
//! just comes and goes.
use crate::app::Message as App;
use crate::ui::icons::Icon;
use crate::ui::theme;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::{tree, Tree, Widget};
use iced::advanced::{mouse, overlay, Clipboard, Shell};
use iced::overlay::menu::{self, Menu};
use iced::widget::{container, pick_list, row, text};
use iced::{touch, window, Alignment, Element, Event, Length, Padding, Point, Rectangle, Size, Transformation, Vector};
use std::time::Instant;

const PADDING: Padding = Padding { top: 6.0, right: theme::S3, bottom: 6.0, left: theme::S3 };
/// A critically damped slide, all but done after `OPENS` seconds.
const OMEGA: f32 = 30.0;
const OPENS: f32 = 0.26;
const CLOSES: f32 = 0.13;

/// How much of the menu is out, `t` seconds after it was opened or closed.
fn out(t: f32, opening: bool) -> f32 {
    match opening {
        true if t >= OPENS => 1.0,
        true => 1.0 - (1.0 + OMEGA * t) * (-OMEGA * t).exp(),
        false => 1.0 - (t / CLOSES).min(1.0).powi(2),
    }
}

type StyleFn = Box<dyn Fn(&iced::Theme) -> menu::Style>;

pub struct Drop<'a, T, Message> {
    options: Vec<T>,
    chosen: Option<usize>,
    button: Element<'a, Message>,
    on_select: Box<dyn Fn(T) -> Message + 'a>,
    on_open: Option<Message>,
    height: Length,
    enabled: bool,
    style: StyleFn,
}

/// A button `width` wide that says what's chosen and opens a menu of `options`.
/// `enabled` is the motion setting.
pub fn drop<'a, T: ToString + PartialEq>(options: Vec<T>, chosen: Option<T>, on_select: impl Fn(T) -> App + 'a, width: f32, enabled: bool) -> Drop<'a, T, App> {
    let label = text(chosen.as_ref().map(T::to_string).unwrap_or_default()).size(theme::T_BODY).wrapping(text::Wrapping::None).width(Length::Fill);
    let arrow = crate::view::icon(Icon::ChevronDown, 14.0, theme::dim());
    let button = row![container(label).clip(true), arrow].spacing(theme::S1).align_y(Alignment::Center).padding(PADDING).width(width);
    // As high as it needs to be; a long list scrolls.
    let height = if options.len() > 12 { Length::Fixed(320.0) } else { Length::Shrink };
    let chosen = chosen.and_then(|c| options.iter().position(|o| *o == c));
    Drop { options, chosen, button: button.into(), on_select: Box::new(on_select), on_open: None, height, enabled, style: Box::new(theme::pick_menu) }
}

impl<T, Message> Drop<'_, T, Message> {
    pub fn on_open(mut self, message: Message) -> Self {
        self.on_open = Some(message);
        self
    }
}

#[derive(Default)]
struct State {
    menu: menu::State,
    hovered_option: Option<usize>,
    hovered: bool,
    /// Open, or closing since then.
    slide: Option<Slide>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Slide {
    opening: bool,
    since: Instant,
}

impl Slide {
    fn out(&self) -> f32 {
        out(self.since.elapsed().as_secs_f32(), self.opening)
    }
}

/// The menu goes away, sliding if there is motion.
fn close(slide: &mut Option<Slide>, enabled: bool) {
    *slide = enabled.then(|| Slide { opening: false, since: Instant::now() });
}

impl<T: ToString + Clone, Message: Clone> Widget<Message, iced::Theme, iced::Renderer> for Drop<'_, T, Message> {
    fn size(&self) -> Size<Length> {
        self.button.as_widget().size()
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.button)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.button));
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        self.button.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let over = cursor.is_over(layout.bounds());
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) | Event::Touch(touch::Event::FingerPressed { .. }) => {
                if state.slide.is_some_and(|s| s.opening) {
                    // The menu didn't take it: beside it, or on the button again.
                    close(&mut state.slide, self.enabled);
                } else if over {
                    state.slide = Some(Slide { opening: true, since: Instant::now() });
                    state.hovered_option = self.chosen;
                    if let Some(message) = &self.on_open {
                        shell.publish(message.clone());
                    }
                } else {
                    return;
                }
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Window(window::Event::RedrawRequested(_)) if self.enabled => {
                if let Some(slide) = state.slide {
                    let out = slide.out();
                    if out <= 0.0 && !slide.opening {
                        state.slide = None;
                        shell.request_redraw();
                    } else if out < 1.0 || !slide.opening {
                        shell.request_redraw();
                    }
                }
            }
            _ => {}
        }
        if state.hovered != over {
            state.hovered = over;
            shell.request_redraw();
        }
    }

    fn mouse_interaction(&self, _tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, _viewport: &Rectangle, _renderer: &iced::Renderer) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) { mouse::Interaction::Pointer } else { mouse::Interaction::default() }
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
        let state = tree.state.downcast_ref::<State>();
        let status = match state.slide {
            Some(slide) if slide.opening => pick_list::Status::Opened { is_hovered: state.hovered },
            _ if state.hovered => pick_list::Status::Hovered,
            _ => pick_list::Status::Active,
        };
        let look = theme::pick(theme, status);
        renderer.fill_quad(renderer::Quad { bounds: layout.bounds(), border: look.border, ..renderer::Quad::default() }, look.background);
        self.button.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        _renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        let State { menu, hovered_option, slide, .. } = tree.state.downcast_mut::<State>();
        let now = (*slide)?;
        let bounds = layout.bounds();
        let (on_select, enabled) = (&self.on_select, self.enabled);
        let pick = move |option: T| {
            close(slide, enabled);
            on_select(option)
        };
        let menu = Menu::new(menu, &self.options, hovered_option, pick, None, &self.style).width(bounds.width).padding(PADDING).text_size(theme::T_BODY);
        let position = layout.position() + translation;
        let content = menu.overlay(position, *viewport, bounds.height, self.height);
        Some(overlay::Element::new(Box::new(Sliding { content, slide: now, enabled, button: position.y })))
    }
}

/// The menu, partly behind the button.
struct Sliding<'a, Message> {
    content: overlay::Element<'a, Message, iced::Theme, iced::Renderer>,
    slide: Slide,
    enabled: bool,
    /// Where the button is: the menu comes out below it, or above.
    button: f32,
}

impl<Message> overlay::Overlay<Message, iced::Theme, iced::Renderer> for Sliding<'_, Message> {
    fn layout(&mut self, renderer: &iced::Renderer, bounds: Size) -> layout::Node {
        self.content.as_overlay_mut().layout(renderer, bounds)
    }

    fn update(&mut self, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &iced::Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>) {
        // On its way out it takes no more clicks.
        if self.slide.opening {
            self.content.as_overlay_mut().update(event, layout, cursor, renderer, clipboard, shell);
        }
    }

    fn mouse_interaction(&self, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &iced::Renderer) -> mouse::Interaction {
        if self.slide.opening { self.content.as_overlay().mouse_interaction(layout, cursor, renderer) } else { mouse::Interaction::None }
    }

    fn draw(&self, renderer: &mut iced::Renderer, theme: &iced::Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor) {
        let out = if self.enabled { self.slide.out() } else { 1.0 };
        let content = self.content.as_overlay();
        if out >= 1.0 {
            content.draw(renderer, theme, style, layout, cursor);
            return;
        }
        let menu = layout.bounds();
        let up = menu.y < self.button;
        let behind = (menu.height * (1.0 - out)).round() * if up { 1.0 } else { -1.0 };
        // Its shadow has room, but nothing shows over the button.
        const ROOM: f32 = 36.0;
        let clip = Rectangle { x: menu.x - ROOM, y: if up { menu.y - ROOM } else { menu.y }, width: menu.width + ROOM * 2.0, height: menu.height + ROOM };
        let cursor = match cursor.position() {
            Some(p) => mouse::Cursor::Available(Point::new(p.x, p.y - behind)),
            None => cursor,
        };
        renderer.with_layer(clip, |renderer| {
            renderer.with_transformation(Transformation::translate(0.0, behind), |renderer| content.draw(renderer, theme, style, layout, cursor));
        });
    }
}

impl<'a, T: ToString + Clone + 'a, Message: Clone + 'a> From<Drop<'a, T, Message>> for Element<'a, Message> {
    fn from(d: Drop<'a, T, Message>) -> Self {
        Element::new(d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_menu_slides_out_and_back() {
        assert_eq!((out(0.0, true), out(OPENS, true), out(0.0, false), out(CLOSES, false)), (0.0, 1.0, 1.0, 0.0));
        assert!(out(OPENS - 0.001, true) > 0.99, "there before it stops");
        for ms in 1..260 {
            let (before, now) = ((ms - 1) as f32 / 1000.0, ms as f32 / 1000.0);
            assert!(out(now, true) >= out(before, true) && out(now, false) <= out(before, false));
        }
        let mut slide = Some(Slide { opening: true, since: Instant::now() });
        close(&mut slide, true);
        assert!(slide.is_some_and(|s| !s.opening));
        close(&mut slide, false);
        assert_eq!(slide, None);
    }
}
