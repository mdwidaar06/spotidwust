//! Choosing one of a few things: a segmented control, or tiles that show
//! what each choice looks like.
use super::SEMIBOLD;
use crate::app::Message;
use crate::ui::glide::glide;
use crate::ui::line::one_line;
use crate::ui::theme;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Tree, Widget};
use iced::advanced::{mouse, renderer};
use iced::widget::{button, column, container, row, text, Space};
use iced::{Alignment, Background, Border, Element, Font, Length, Rectangle, Renderer, Size, Theme};

/// A segmented control; the chosen option sits on a pill in the look's own
/// material (`theme::segment_pill`).
pub fn segmented<'a>(options: Vec<(&'static str, Message)>, selected: usize) -> Element<'a, Message> {
    let options = options.into_iter().enumerate().map(|(i, (label, message))| (label, if i == selected { SEMIBOLD } else { Font::DEFAULT }, message)).collect();
    segmented_in(options, selected, theme::S3)
}

/// The same, each option in a font of its own with `sides` left and right of it.
pub fn segmented_in<'a>(options: Vec<(&'static str, Font, Message)>, selected: usize, sides: f32) -> Element<'a, Message> {
    let buttons = options.into_iter().enumerate().map(|(i, (label, font, message))| {
        let on = i == selected;
        button(text(label).size(theme::T_BODY).font(font))
            .padding([5.0, sides])
            .style(move |_, status| button::Style {
                background: (!on && matches!(status, button::Status::Hovered)).then_some(Background::Color(theme::hover())),
                text_color: theme::segment_text(on),
                border: Border { radius: theme::segment_pill(&theme::theme()).border.radius, ..Border::default() },
                ..button::Style::default()
            })
            .on_press(message)
            .into()
    });
    // One pill behind the chosen option, gliding to the next one chosen.
    // Windows' short accent bar sits under it.
    let mark: Element<'a, Message> = match theme::marker() {
        Some((length, thick, color)) => container(Space::new().width(length).height(thick - 1.0)).style(theme::rounded(1.0, color)).into(),
        None => Space::new().into(),
    };
    let pill = container(mark).center_x(Length::Fill).align_bottom(Length::Fill).style(theme::segment_pill);
    let options = glide(pill, row(buttons).spacing(2), selected, super::motion());
    container(options).padding(2).style(theme::segment_well).into()
}

/// One choice with a picture of it.
pub struct Tile<'a> {
    pub picture: Element<'a, Message>,
    pub label: &'a str,
    pub on: bool,
    pub message: Message,
}

/// The narrowest a tile gets, and how tall its picture is.
const TILE: f32 = 100.0;
const PICTURE: f32 = 40.0;

/// Tiles side by side in even rows that fill `width`.
pub fn tiles<'a>(width: f32, tiles: Vec<Tile<'a>>) -> Element<'a, Message> {
    let per_row = even_rows(tiles.len(), width, TILE, theme::S2);
    let tiles = tiles.into_iter().map(|t| {
        let label = one_line(t.label).size(theme::T_SMALL).font(if t.on { SEMIBOLD } else { Font::DEFAULT }).color(if t.on { theme::TEXT } else { theme::DIM });
        let picture = container(still(t.picture)).width(Length::Fill).height(PICTURE).center_y(PICTURE).clip(true);
        // A long name is cut off at the tile's edge rather than drawn over the next one.
        let label = container(label).max_width(f32::INFINITY).clip(true);
        button(column![picture, label].spacing(theme::S2).align_x(Alignment::Center).width(Length::Fill).clip(true))
            .padding([theme::S2 + 2.0, theme::S2 + 2.0])
            .width(Length::Fill)
            .style(theme::option(t.on))
            .on_press(t.message)
            .into()
    });
    grid(tiles, per_row, theme::S2)
}

/// `items` in rows of `per_row`, all of them equally wide.
pub fn grid<'a>(items: impl Iterator<Item = Element<'a, Message>>, per_row: usize, gap: f32) -> Element<'a, Message> {
    let mut rows = column![].spacing(gap);
    let mut items = items.peekable();
    while items.peek().is_some() {
        let mut line: Vec<Element<'a, Message>> = items.by_ref().take(per_row).map(|i| container(i).width(Length::Fill).into()).collect();
        while line.len() < per_row {
            line.push(Space::new().width(Length::Fill).into());
        }
        rows = rows.push(row(line).spacing(gap));
    }
    rows.into()
}

/// How many of `n` items to put in a row `width` wide, each at least `least`
/// wide, so the last row is about as full as the others.
pub fn even_rows(n: usize, width: f32, least: f32, gap: f32) -> usize {
    let most = (((width + gap) / (least + gap)).floor() as usize).max(1);
    n.div_ceil(n.div_ceil(most).max(1)).max(1)
}

/// Shows `content` without letting it take part: no events, no pointer.
pub fn still<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    Element::new(Still { content: content.into() })
}

struct Still<'a> {
    content: Element<'a, Message>,
}

impl Widget<Message, Theme, Renderer> for Still<'_> {
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let child = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        layout::Node::with_children(child.size(), vec![child])
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, _: mouse::Cursor, viewport: &Rectangle) {
        let child = layout.children().next().unwrap();
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, child, mouse::Cursor::Unavailable, viewport);
    }
}

#[cfg(test)]
mod tests {
    use super::even_rows;

    #[test]
    fn rows_come_out_even() {
        // Nine tiles where six fit: five and four, not six and three.
        assert_eq!(even_rows(9, 728.0, 100.0, 8.0), 5);
        assert_eq!(even_rows(6, 728.0, 100.0, 8.0), 6);
        // A narrower page: three and three, not four and two.
        assert_eq!(even_rows(6, 460.0, 100.0, 8.0), 3);
        // Never none, however narrow.
        assert_eq!(even_rows(4, 20.0, 100.0, 8.0), 1);
        assert_eq!(even_rows(0, 300.0, 100.0, 8.0), 1);
    }
}
