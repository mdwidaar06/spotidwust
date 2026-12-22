//! Text on one line that ends in "…" where there is no room for all of it.
//! Names of songs, albums and playlists are set with it.
use crate::app::Message;
use iced::advanced::graphics::text::Paragraph;
use iced::advanced::layout::{self, Layout};
use iced::advanced::text::paragraph::Plain;
use iced::advanced::text::{Fragment, IntoFragment, LineHeight, Renderer as _, Shaping, Text, Wrapping};
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{mouse, renderer};
use iced::{alignment, Color, Element, Font, Length, Pixels, Rectangle, Renderer, Size, Theme};

/// `content` on one line.
pub fn one_line<'a>(content: impl IntoFragment<'a>) -> Line<'a> {
    Line { content: content.into_fragment(), size: crate::ui::theme::T_LABEL, font: Font::DEFAULT, color: None, width: Length::Shrink, spare: 0.0, shorter: None }
}

pub struct Line<'a> {
    content: Fragment<'a>,
    size: f32,
    font: Font,
    color: Option<Color>,
    width: Length,
    spare: f32,
    shorter: Option<Fragment<'a>>,
}

impl<'a> Line<'a> {
    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    pub fn font(mut self, font: Font) -> Self {
        self.font = font;
        self
    }

    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// Leaves this much room free after it, for what follows it in a row.
    pub fn spare(mut self, spare: f32) -> Self {
        self.spare = spare;
        self
    }

    /// What to say instead where there is no room for all of it, if there is for this.
    pub fn or(mut self, shorter: impl IntoFragment<'a>) -> Self {
        self.shorter = Some(shorter.into_fragment());
        self
    }

    /// Cuts it to the room there is, if it has to be, and says how large it is then.
    fn fit(&self, State { whole, cut }: &mut State, limits: &layout::Limits) -> Size {
        let blank = Text {
            content: (),
            bounds: Size::INFINITE,
            size: Pixels(self.size),
            line_height: LineHeight::default(),
            font: self.font,
            align_x: Default::default(),
            align_y: alignment::Vertical::Top,
            shaping: Shaping::default(),
            wrapping: Wrapping::None,
        };
        let _ = whole.update(blank.with_content(&*self.content));
        let limits = limits.width(self.width);
        let room = limits.max().width - self.spare;
        let shown = if whole.min_width() <= room + 0.5 {
            *cut = None;
            whole.min_bounds()
        } else {
            let (dots, part) = cut.get_or_insert_with(Default::default);
            let _ = dots.update(blank.with_content("…"));
            if let Some(shorter) = &self.shorter {
                let _ = part.update(blank.with_content(&**shorter));
            }
            if self.shorter.is_none() || part.min_width() > room + 0.5 {
                // Not even room for the dots: nothing, rather than dots cut in half.
                let shown = match room - dots.min_width() {
                    left if left < 0.0 => String::new(),
                    left => format!("{}…", self.content.get(..end(whole.raw(), left)).unwrap_or(&self.content).trim_end()),
                };
                let _ = part.update(blank.with_content(&shown));
            }
            part.min_bounds()
        };
        limits.resolve(self.width, Length::Shrink, shown)
    }
}

#[derive(Default)]
struct State {
    whole: Plain<Paragraph>,
    /// Where it is too long for its place: the dots, and what shows of it with them.
    cut: Option<(Plain<Paragraph>, Plain<Paragraph>)>,
}

/// Where in the text the first letter is that `room` has no place for.
fn end(whole: &Paragraph, room: f32) -> usize {
    let mut letters: Vec<(usize, f32)> = whole.buffer().layout_runs().take(1).flat_map(|run| run.glyphs.iter().map(|g| (g.start, g.w))).collect();
    // In the order they are read, whichever way they run on the screen.
    letters.sort_by_key(|l| l.0);
    let mut used = 0.0;
    letters.into_iter().find(|l| {
        used += l.1;
        used > room
    })
    .map_or(usize::MAX, |l| l.0)
}

impl Widget<Message, Theme, Renderer> for Line<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(self.width, Length::Shrink)
    }

    fn layout(&mut self, tree: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(self.fit(tree.state.downcast_mut::<State>(), limits))
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, _: &Theme, style: &renderer::Style, layout: Layout<'_>, _: mouse::Cursor, viewport: &Rectangle) {
        let State { whole, cut } = tree.state.downcast_ref::<State>();
        let shown = cut.as_ref().map_or(whole, |(_, part)| part);
        renderer.fill_paragraph(shown.raw(), layout.position(), self.color.unwrap_or(style.text_color), *viewport);
    }

    fn operate(&mut self, _: &mut Tree, layout: Layout<'_>, _: &Renderer, operation: &mut dyn Operation) {
        operation.text(None, layout.bounds(), &self.content);
    }
}

impl<'a> From<Line<'a>> for Element<'a, Message> {
    fn from(line: Line<'a>) -> Self {
        Element::new(line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What shows of `content` in `room` px, and how wide it is.
    fn shown(state: &mut State, content: &'static str, room: f32, spare: f32) -> (String, f32) {
        let size = one_line(content).size(14.0).spare(spare).fit(state, &layout::Limits::new(Size::ZERO, Size::new(room, 100.0)));
        (state.cut.as_ref().map_or(&state.whole, |(_, part)| part).content().to_string(), size.width)
    }

    #[test]
    fn a_long_name_ends_in_dots_and_a_short_one_is_whole() {
        let state = &mut State::default();
        let name = "Your top music of the year";
        let (all, wide) = shown(state, name, 1000.0, 0.0);
        assert_eq!(all, name);
        // Exactly as wide as it is: it stays whole.
        assert_eq!(shown(state, name, wide, 0.0).0, name);
        let mut before = usize::MAX;
        for room in [0.9, 0.6, 0.35, 0.2] {
            let (part, width) = shown(state, name, wide * room, 0.0);
            assert!(part.ends_with('…') && !part.ends_with(" …") && name.starts_with(part.trim_end_matches('…')), "{part}");
            assert!(width <= wide * room + 1.0 && part.len() < before, "{part}: {width} in {}", wide * room);
            before = part.len();
        }
        // Room again: the whole name again. And room for what follows it is left.
        assert_eq!(shown(state, name, wide + 1.0, 0.0).0, name);
        assert!(shown(state, name, wide + 10.0, 30.0).1 <= wide - 20.0 + 1.0);
        // No room at all, and letters that are several bytes long.
        assert_eq!(shown(state, name, 2.0, 0.0), (String::new(), 0.0));
        for name in ["Žluťoučký kůň úpěl ďábelské ódy", "夜に駆ける夜に駆ける夜に駆ける", "أغنية طويلة جدا عن البحر والليل", "🎵🎶🎵🎶🎵🎶 mix"] {
            for room in [20.0, 45.0, 70.0] {
                let (part, _) = shown(state, name, room, 0.0);
                assert!(part == name || part.ends_with('…') && name.starts_with(part.trim_end_matches('…')), "{part}");
            }
        }
    }
}
