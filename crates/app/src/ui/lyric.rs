//! A line of synced lyrics with depth. Lines away from the one being sung
//! are softly blurred, more the further they are. The line being sung comes
//! into focus, and a shine runs across it row by row in time with the song,
//! leaving the sung words bright with a soft glow; when the next line starts,
//! the light hands over to it.
//!
//! Everything comes from one text layout drawn a few times: offset copies
//! for the blur and the glow, and the sung part clipped row by row. Focus and
//! blur move on springs, so the hand-over is a cross-fade. The line asks for
//! frames only while it changes or its shine runs; paused, it costs nothing.
//!
//! `shift` moves a line's drawing (not its layout) by a few pixels, so the
//! lines below the one being sung can trail the scroll a little.
use crate::ui::spring::Spring;
use crate::ui::theme::mix;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::text::{self, Renderer as _};
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{mouse, Clipboard, Shell};
use iced::widget::text::LineHeight;
use iced::{window, Color, Element, Event, Font, Length, Pixels, Point, Rectangle, Size, Vector};
use std::time::{Duration, Instant};

type Paragraph = <iced::Renderer as text::Renderer>::Paragraph;

/// How bright the part of the line not yet sung is, against the sung part.
const UNSUNG: f32 = 0.42;
/// The soft leading edge of the shine, in px, drawn in this many steps.
const FEATHER: f32 = 28.0;
const FEATHER_STEPS: usize = 4;
/// The stretch just behind the shine's edge that glints in the accent.
const GLINT: f32 = 22.0;
/// The glow round the sung words: its reach (a share of the text size) and strength.
const HALO: f32 = 0.16;
const HALO_ALPHA: f32 = 0.085;
/// How often the shine moves on while it runs.
const SWEEP_FRAME: Duration = Duration::from_millis(25);

/// Eight directions, for the blur and the glow.
const D: f32 = std::f32::consts::FRAC_1_SQRT_2;
const RING: [(f32, f32); 8] = [(1.0, 0.0), (D, D), (0.0, 1.0), (-D, D), (-1.0, 0.0), (-D, -D), (0.0, -1.0), (D, -D)];
/// Eight more, turned 22.5° to fall between [`RING`]'s directions.
const C: f32 = 0.923_879_5;
const S: f32 = 0.382_683_43;
const INNER: [(f32, f32); 8] = [(C, S), (S, C), (-S, C), (-C, S), (-C, -S), (-S, -C), (S, -C), (C, -S)];

/// The song's position: `ms` at the instant `at`, moving on while `playing`.
#[derive(Debug, Clone, Copy)]
pub struct Clock {
    pub ms: u32,
    pub at: Instant,
    pub playing: bool,
}

impl Clock {
    fn now_ms(&self) -> f32 {
        let extra = if self.playing { self.at.elapsed().as_secs_f32() * 1000.0 } else { 0.0 };
        self.ms as f32 + extra
    }
}

/// The shine across the line being sung: from `start` (ms into the song) for `ms`.
#[derive(Debug, Clone, Copy)]
pub struct Sweep {
    pub start: u32,
    pub ms: u32,
    pub clock: Clock,
}

impl Sweep {
    /// The line starting at `start`, the next at `next` (or the song's end).
    /// Lyrics give only the line's start, so the shine takes the time until
    /// the next line, but never much longer than singing the line would
    /// (a long pause after it would drag it out).
    pub fn new(start: u32, next: u32, chars: usize, clock: Clock) -> Self {
        Sweep { start, ms: sweep_ms(next.saturating_sub(start), chars), clock }
    }

    /// How far across the line the shine is, 0 to 1.
    fn progress(&self) -> f32 {
        if self.ms == 0 {
            return 1.0;
        }
        ((self.clock.now_ms() - self.start as f32) / self.ms as f32).clamp(0.0, 1.0)
    }

    fn running(&self) -> bool {
        self.clock.playing && self.progress() < 1.0
    }
}

/// How long the shine takes over a line with `chars` characters and `gap`
/// ms until the next one.
pub fn sweep_ms(gap: u32, chars: usize) -> u32 {
    let sung = (chars as u32 * 90 + 600).max(1500);
    gap.min(sung)
}

/// A wrapped row of a line: where it starts (from the line's top) and how wide it is.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Row {
    top: f32,
    height: f32,
    width: f32,
}

fn rows(p: &Paragraph) -> Vec<Row> {
    p.buffer().layout_runs().map(|r| Row { top: r.line_top, height: r.line_height, width: r.line_w }).collect()
}

/// The pieces of the rows between `from` and `to`, counted along the rows
/// laid end to end: (left, right, row) for each row it touches.
fn spans(rows: &[Row], from: f32, to: f32) -> Vec<(f32, f32, Row)> {
    let mut out = Vec::new();
    let mut start = 0.0;
    for row in rows {
        let end = start + row.width;
        let (a, b) = (from.max(start), to.min(end));
        if b > a {
            out.push((a - start, b - start, *row));
        }
        start = end;
    }
    out
}

fn with_alpha(c: Color, a: f32) -> Color {
    Color { a: a.clamp(0.0, 1.0), ..c }
}

pub struct Line<'a> {
    content: &'a str,
    size: f32,
    font: Font,
    line_height: f32,
    rest: Color,
    lit: Color,
    glint: Color,
    active: bool,
    blur: f32,
    sweep: Option<Sweep>,
    motion: bool,
    rich: bool,
}

struct State {
    paragraph: text::paragraph::Plain<Paragraph>,
    focus: Spring,
    blur: Spring,
    last: Option<Instant>,
}

/// A lyric line in `rest` colour, `size` px, in `font`.
pub fn line(content: &str, size: f32, font: Font, line_height: f32, rest: Color) -> Line<'_> {
    Line { content, size, font, line_height, rest, lit: Color::WHITE, glint: Color::WHITE, active: false, blur: 0.0, sweep: None, motion: true, rich: true }
}

impl<'a> Line<'a> {
    /// The line being sung, lit in `lit`, its shine glinting in `glint`; the
    /// shine runs across it as `sweep` says (none: the whole line is lit).
    pub fn active(mut self, lit: Color, glint: Color, sweep: Option<Sweep>) -> Self {
        self.active = true;
        self.lit = lit;
        self.glint = glint;
        self.sweep = sweep;
        self
    }

    /// Blurred by about `px`.
    pub fn blur(mut self, px: f32) -> Self {
        self.blur = px.max(0.0);
        self
    }

    /// The motion setting: off, changes are instant and the shine doesn't run.
    pub fn motion(mut self, on: bool) -> Self {
        self.motion = on;
        self
    }

    /// Blur and glow (off on Low performance: the line is drawn once).
    pub fn rich(mut self, on: bool) -> Self {
        self.rich = on;
        self
    }

    fn focus_target(&self) -> f32 {
        if self.active {
            1.0
        } else {
            0.0
        }
    }

    fn blur_target(&self) -> f32 {
        if self.rich {
            self.blur
        } else {
            0.0
        }
    }

    fn sweeping(&self) -> bool {
        self.active && self.motion && self.sweep.is_some_and(|s| s.running())
    }

    fn format(&self) -> iced::advanced::widget::text::Format<Font> {
        iced::advanced::widget::text::Format {
            width: Length::Fill,
            height: Length::Shrink,
            size: Some(Pixels(self.size)),
            font: Some(self.font),
            line_height: LineHeight::Relative(self.line_height),
            align_x: text::Alignment::Left,
            align_y: iced::alignment::Vertical::Top,
            shaping: text::Shaping::default(),
            wrapping: text::Wrapping::Word,
        }
    }
}

/// `p` drawn at `at` in `color`, blurred by about `r` px.
fn soft(renderer: &mut iced::Renderer, p: &Paragraph, at: Point, color: Color, r: f32, clip: Rectangle) {
    if color.a < 0.005 {
        return;
    }
    if r < 0.4 {
        renderer.fill_paragraph(p, at, color, clip);
        return;
    }
    // A fainter copy in place, eight half way out between the main directions
    // and eight at the full distance: two rings spread the glyphs smoothly
    // where one leaves a ghosted outline. Whole pixels keep the glyph cache
    // from filling with fractional copies.
    let k = (r / 2.5).min(1.0);
    renderer.fill_paragraph(p, at, with_alpha(color, color.a * (1.0 - 0.6 * k)), clip);
    let rings = [(0.5, INNER, 0.13), (1.0, RING, 0.07)];
    for (reach, ring, weight) in rings {
        let d = (r * reach).max(1.0);
        let a = with_alpha(color, color.a * k * weight);
        for (dx, dy) in ring {
            renderer.fill_paragraph(p, at + Vector::new((dx * d).round(), (dy * d).round()), a, clip);
        }
    }
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Line<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            paragraph: text::paragraph::Plain::default(),
            focus: Spring::with(self.focus_target(), 90.0, 19.0),
            blur: Spring::with(self.blur_target(), 120.0, 22.0),
            last: None,
        })
    }

    fn diff(&self, tree: &mut Tree) {
        let state = tree.state.downcast_mut::<State>();
        let (focus, blur) = (self.focus_target(), self.blur_target());
        if self.motion {
            state.focus.set(focus);
            state.blur.set(blur);
        } else {
            state.focus.snap(focus);
            state.blur.snap(blur);
        }
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let state = tree.state.downcast_mut::<State>();
        iced::advanced::widget::text::layout(&mut state.paragraph, renderer, limits, self.content, self.format())
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let Event::Window(window::Event::RedrawRequested(now)) = event else { return };
        let state = tree.state.downcast_mut::<State>();
        if state.focus.settled() && state.blur.settled() {
            state.last = None;
        } else {
            let dt = state.last.map_or(1.0 / 60.0, |l| now.saturating_duration_since(l).as_secs_f32()).min(0.05);
            state.last = Some(*now);
            state.focus.step(dt);
            state.blur.step(dt);
            shell.request_redraw();
        }
        if self.sweeping() {
            shell.request_redraw_at(*now + SWEEP_FRAME);
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        _theme: &iced::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let blur = state.blur.value.max(0.0);
        let focus = state.focus.value.clamp(0.0, 1.0);
        let halo = if self.rich { (self.size * HALO).round().max(2.0) } else { 0.0 };
        // Off screen (the list is long): nothing to draw.
        let Some(clip) = bounds.expand(blur.max(halo) + 4.0).intersection(viewport) else { return };
        let p = state.paragraph.raw();
        let at = bounds.position();

        // How much has been sung, along the rows laid end to end. With no
        // shine running (motion off, or the line done) all of it.
        let rows = rows(p);
        let total: f32 = rows.iter().map(|r| r.width).sum();
        let head = match self.sweep {
            Some(s) if self.motion => s.progress() * (total + FEATHER),
            _ => f32::INFINITY,
        };
        let shining = head.is_finite() && head < total + FEATHER;
        let rect = |(a, b, row): (f32, f32, Row), grow: f32| {
            // Glyphs reach a little past their row's edges.
            let left = if a <= 0.0 { a - 4.0 } else { a };
            let right = if b >= row.width { b + 4.0 } else { b };
            Rectangle { x: at.x + left, y: at.y + row.top, width: right - left, height: row.height }.expand(grow).intersection(&clip)
        };
        let lit = spans(&rows, 0.0, head);

        // The glow round what's been sung, under the text.
        if halo > 0.0 && focus > 0.01 {
            let glow = with_alpha(self.glint, HALO_ALPHA * focus);
            for span in &lit {
                if let Some(r) = rect(*span, halo) {
                    for (dx, dy) in RING {
                        renderer.fill_paragraph(p, at + Vector::new((dx * halo).round(), (dy * halo).round()), glow, r);
                    }
                }
            }
        }

        // The line itself: at rest, or on its way into or out of the light.
        let unsung = if shining { UNSUNG } else { 1.0 };
        let base = mix(self.rest, with_alpha(self.lit, self.lit.a * unsung), focus);
        soft(renderer, p, at, base, blur, clip);
        if focus < 0.01 || !shining && unsung >= 1.0 {
            return;
        }

        // The sung part in full, row by row, then the shine's soft edge, and
        // a glint just behind it.
        let bright = with_alpha(self.lit, self.lit.a * focus);
        for span in &lit {
            if let Some(r) = rect(*span, 0.0) {
                renderer.fill_paragraph(p, at, bright, r);
            }
        }
        let step = FEATHER / FEATHER_STEPS as f32;
        for j in 0..FEATHER_STEPS {
            let from = head + j as f32 * step;
            let fade = 1.0 - (j + 1) as f32 / (FEATHER_STEPS + 1) as f32;
            for span in spans(&rows, from, from + step) {
                if let Some(r) = rect(span, 0.0) {
                    renderer.fill_paragraph(p, at, with_alpha(self.lit, bright.a * fade * (1.0 - UNSUNG)), r);
                }
            }
        }
        let glint = with_alpha(self.glint, 0.5 * focus);
        for span in spans(&rows, head - GLINT, head) {
            if let Some(r) = rect(span, 0.0) {
                renderer.fill_paragraph(p, at, glint, r);
            }
        }
    }
}

impl<'a, Message: 'a> From<Line<'a>> for Element<'a, Message> {
    fn from(line: Line<'a>) -> Self {
        Element::new(line)
    }
}

/// Draws `content` moved down by `dy` px; its layout and clicks stay put.
pub struct Shift<'a, Message> {
    content: Element<'a, Message>,
    dy: f32,
}

pub fn shift<'a, Message>(content: impl Into<Element<'a, Message>>, dy: f32) -> Shift<'a, Message> {
    Shift { content: content.into(), dy }
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Shift<'_, Message> {
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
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
        use iced::advanced::Renderer as _;
        let content = &tree.children[0];
        if self.dy.abs() < 0.25 {
            self.content.as_widget().draw(content, renderer, theme, style, layout, cursor, viewport);
            return;
        }
        let dy = self.dy.round();
        renderer.with_translation(Vector::new(0.0, dy), |renderer| {
            self.content.as_widget().draw(content, renderer, theme, style, layout, cursor, &(*viewport - Vector::new(0.0, dy)));
        });
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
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
        self.content
            .as_widget_mut()
            .update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }
}

impl<'a, Message: 'a> From<Shift<'a, Message>> for Element<'a, Message> {
    fn from(s: Shift<'a, Message>) -> Self {
        Element::new(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(width: f32, top: f32) -> Row {
        Row { top, height: 26.0, width }
    }

    #[test]
    fn the_shine_runs_along_the_rows_in_turn() {
        let rows = [row(200.0, 0.0), row(120.0, 26.0)];
        // Partway along the first row.
        assert_eq!(spans(&rows, 0.0, 50.0), vec![(0.0, 50.0, rows[0])]);
        // Past the first row: all of it, and the start of the second.
        assert_eq!(spans(&rows, 0.0, 230.0), vec![(0.0, 200.0, rows[0]), (0.0, 30.0, rows[1])]);
        // A stretch across the break between rows.
        assert_eq!(spans(&rows, 190.0, 210.0), vec![(190.0, 200.0, rows[0]), (0.0, 10.0, rows[1])]);
        // Done: everything, and nothing past the end.
        assert_eq!(spans(&rows, 0.0, f32::INFINITY).len(), 2);
        assert!(spans(&rows, 330.0, 360.0).is_empty());
    }

    #[test]
    fn the_shine_takes_the_line_and_not_the_pause_after_it() {
        // A line sung up to the next one.
        assert_eq!(sweep_ms(2400, 30), 2400);
        // A long pause after a short line: about as long as singing it.
        assert_eq!(sweep_ms(20_000, 20), 2400);
        // Very short lines still take a moment.
        assert_eq!(sweep_ms(20_000, 2), 1500);
        assert_eq!(sweep_ms(0, 10), 0);
    }

    #[test]
    fn the_shine_follows_the_clock_and_holds_when_paused() {
        let at = Instant::now();
        let paused = Sweep { start: 1000, ms: 2000, clock: Clock { ms: 2000, at, playing: false } };
        assert!((paused.progress() - 0.5).abs() < 1e-6);
        assert!(!paused.running());
        let before = Sweep { clock: Clock { ms: 500, at, playing: false }, ..paused };
        assert_eq!(before.progress(), 0.0);
        let after = Sweep { clock: Clock { ms: 9000, at, playing: true }, ..paused };
        assert_eq!(after.progress(), 1.0);
        assert!(!after.running());
    }
}
