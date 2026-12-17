//! The equalizer in Settings: a switch, the presets, a response curve with
//! a point to drag for each band, and the preamp.
use super::{icon, pages::toggler_style, SEMIBOLD};
use crate::app::controls::{snap_db, Ctl};
use crate::app::{App, Message};
use crate::ui::icons::Icon;
use crate::ui::slider::slider;
use crate::ui::theme;
use iced::advanced::layout::{self, Layout};
use iced::advanced::text::Alignment as TextAlign;
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Shell};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::canvas::{self, gradient, Canvas, Frame, Geometry, LineCap, LineDash, LineJoin, Path, Stroke};
use iced::widget::{button, column, container, pick_list, row, stack, text, toggler, Space};
use iced::{Alignment, Background, Border, Color, Element, Event, Font, Length, Pixels, Point, Rectangle, Renderer, Size, Theme, Vector};
use spotidwid_core::eq::{EqSettings, Preset, Response, FREQUENCIES, PRESETS};
use std::cell::Cell;
use std::hash::{Hash, Hasher};

const HEIGHT: f32 = 212.0;
/// Room above the plot for the gains, and below it for the frequencies.
const LABELS: f32 = 22.0;
/// The plot spans ±15 dB, so the curve has room past a band's ±12 dB.
const RANGE: f64 = 15.0;
/// How close to a point a press picks it up, rather than moving it there.
const GRAB: f32 = 12.0;
/// The preamp slider's height.
const SLIDER_HEIGHT: f32 = 18.0;

/// The rows of the "Audio & EQ" section.
pub fn rows(app: &App) -> Vec<Element<'_, Message>> {
    let eq = &app.ctl.eq.settings;
    // Spotify Soloist plays its own audio, out of the equalizer's reach.
    let live = app.core.settings().engine != "soloist";
    let note = if live { "Ten bands, from deep bass at 32 Hz to air at 16 kHz." } else { "The equalizer only applies to the built-in player. Spotify Soloist plays its own audio." };
    let switch = toggler(eq.enabled && live).on_toggle_maybe(live.then_some(|on| Message::Ctl(Ctl::EqEnabled(on)))).size(18).style(toggler_style);

    let current = Preset::find(&eq.preset).map(Choice::Preset).unwrap_or(Choice::Custom);
    let presets: Element<'_, Message> = if live {
        let mut options: Vec<Choice> = PRESETS.iter().map(Choice::Preset).collect();
        if current == Choice::Custom {
            options.insert(0, Choice::Custom);
        }
        row![
            pick_list(options, Some(current), |c: Choice| Message::Ctl(Ctl::EqPreset(c.id())))
                .text_size(theme::T_BODY)
                .padding([6.0, theme::S3])
                .width(168)
                .menu_height(280.0)
                .style(theme::pick)
                .menu_style(theme::pick_menu),
            button(text("Reset to flat").size(theme::T_BODY)).padding([6.0, theme::S3]).style(theme::ghost).on_press(Message::Ctl(Ctl::EqPreset("flat"))),
        ]
        .spacing(theme::S2)
        .align_y(Alignment::Center)
        .into()
    } else {
        text(current.to_string()).size(theme::T_BODY).color(theme::FAINT).into()
    };

    let graph = gated(
        Canvas::new(Graph { bands: bands(eq), preamp: eq.preamp, enabled: eq.enabled && live, live, accent: theme::accent(), clean: theme::clean() })
            .width(Length::Fill)
            .height(HEIGHT),
    );
    let mut stage = column![graph].spacing(theme::S2);
    if live {
        stage = stage.push(hint(app));
    }

    let value = text(format!("{} dB", fmt_db(eq.preamp))).size(theme::T_SMALL).color(if live { theme::DIM } else { theme::FAINT }).width(56).align_x(Horizontal::Right);
    let control: Element<'_, Message> = if live {
        let preamp = slider(((eq.preamp + 12.0) / 24.0) as f32, |v| Message::Ctl(Ctl::EqPreamp { db: v as f64 * 24.0 - 12.0, done: false }))
            .on_release(|v| Message::Ctl(Ctl::EqPreamp { db: v as f64 * 24.0 - 12.0, done: true }))
            .step(0.5 / 24.0)
            .height(SLIDER_HEIGHT)
            .centered()
            .color(theme::accent());
        // A mark at 0 dB, under the track, so the middle reads at a glance.
        let mark = container(Space::new().width(2).height(10)).style(|_| container::Style {
            background: Some(Background::Color(theme::FAINT)),
            border: Border { radius: 1.0.into(), ..Border::default() },
            ..container::Style::default()
        });
        gated(stack![container(mark).center_x(Length::Fill).center_y(SLIDER_HEIGHT), preamp])
    } else {
        Space::new().width(Length::Fill).into()
    };
    let preamp = row![text("Preamp").size(theme::T_LABEL).width(72), control, value].spacing(theme::S4).padding([theme::S2 + 2.0, theme::S3]).align_y(Alignment::Center);

    vec![
        setting("Equalizer", note, switch.into()),
        setting("Preset", "Start from a preset, then shape any band.", presets),
        container(stage).padding([theme::S1, theme::S3]).into(),
        preamp.into(),
    ]
}

/// Like the other settings rows.
fn setting<'a>(label: &'a str, note: &'a str, control: Element<'a, Message>) -> Element<'a, Message> {
    row![column![text(label).size(theme::T_LABEL), text(note).size(theme::T_SMALL).color(theme::DIM)].spacing(2).width(Length::Fill), control]
        .spacing(theme::S4)
        .padding([theme::S2 + 2.0, theme::S3])
        .align_y(Alignment::Center)
        .into()
}

/// Under the graph: how to use it, or a warning when loud songs would clip.
fn hint<'a>(app: &App) -> Element<'a, Message> {
    let (line, warn) = if let Some(d) = app.ctl.devices.elsewhere(app.player.playing) {
        (format!("The equalizer only applies to the built-in player, not to {}.", d.name), false)
    } else if let Some(peak) = peak(&app.ctl.eq.settings).filter(|p| *p > 1.0) {
        (format!("Peaks reach +{peak:.1} dB: lower the preamp to keep loud songs clean."), true)
    } else {
        ("Drag a point, or scroll over it. Double-click a point to reset it.".to_string(), false)
    };
    let mut r = row![].spacing(theme::S2).align_y(Alignment::Center);
    if warn {
        r = r.push(icon(Icon::CircleAlert, 14.0, theme::accent()));
    }
    r.push(text(line).size(theme::T_SMALL).color(theme::DIM)).into()
}

/// The loudest the curve gets, while the equalizer is on.
fn peak(eq: &EqSettings) -> Option<f64> {
    if !eq.enabled {
        return None;
    }
    let r = Response::new(&eq.bands, eq.preamp);
    Some((0..=120).map(|i| r.db_at(20.0 * 1000f64.powf(i as f64 / 120.0))).fold(f64::MIN, f64::max))
}

fn bands(eq: &EqSettings) -> [f64; 10] {
    std::array::from_fn(|i| eq.bands.get(i).copied().unwrap_or(0.0))
}

/// A preset in the pick list, or the curve you made.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Choice {
    Custom,
    Preset(&'static Preset),
}

impl Choice {
    fn id(self) -> &'static str {
        match self {
            Choice::Custom => "custom",
            Choice::Preset(p) => p.id,
        }
    }
}

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Choice::Custom => "Custom",
            Choice::Preset(p) => p.name,
        })
    }
}

/// "+6", "0", "−2.5": a sign unless it's zero, a decimal only when needed.
fn fmt_db(db: f64) -> String {
    let db = (db * 2.0).round() / 2.0;
    let digits = if db.fract() == 0.0 { format!("{:.0}", db.abs()) } else { format!("{:.1}", db.abs()) };
    if db > 0.0 {
        format!("+{digits}")
    } else if db < 0.0 {
        format!("−{digits}")
    } else {
        "0".to_string()
    }
}

/// "32", "1k", "16k".
fn freq_label(hz: f64) -> String {
    if hz >= 1000.0 {
        format!("{}k", (hz / 1000.0).round())
    } else {
        format!("{}", hz.round())
    }
}

/// The frequency `t` bands along from the first (fractional, and past
/// either end): log-linear between the bands' centres, an octave a band
/// beyond them.
fn freq_at(t: f64) -> f64 {
    let last = FREQUENCIES.len() - 1;
    if t <= 0.0 {
        return FREQUENCIES[0] * 2f64.powf(t);
    }
    if t >= last as f64 {
        return FREQUENCIES[last] * 2f64.powf(t - last as f64);
    }
    let i = t.floor() as usize;
    FREQUENCIES[i] * (FREQUENCIES[i + 1] / FREQUENCIES[i]).powf(t - i as f64)
}

/// Where things go in the graph: ten equal columns with a point in the
/// middle of each, gains up and down.
#[derive(Debug, Clone, Copy)]
struct Plot {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
}

impl Plot {
    fn new(size: Size) -> Self {
        Plot { left: 0.0, top: LABELS, width: size.width.max(10.0), height: (size.height - LABELS * 2.0).max(10.0) }
    }
    fn column(&self) -> f32 {
        self.width / 10.0
    }
    fn x(&self, band: usize) -> f32 {
        self.left + (band as f32 + 0.5) * self.column()
    }
    fn band_at(&self, x: f32) -> usize {
        ((x - self.left) / self.column()).floor().clamp(0.0, 9.0) as usize
    }
    fn y(&self, db: f64) -> f32 {
        self.top + self.height / 2.0 * (1.0 - (db.clamp(-RANGE, RANGE) / RANGE) as f32)
    }
    fn db(&self, y: f32) -> f64 {
        (1.0 - (y - self.top) / (self.height / 2.0)) as f64 * RANGE
    }
    /// The frequency at `x`, with each band's at the middle of its column.
    fn freq(&self, x: f32) -> f64 {
        freq_at(((x - self.left) / self.column() - 0.5) as f64)
    }
}

/// The response curve, with a point to drag for each band.
struct Graph {
    bands: [f64; 10],
    preamp: f64,
    /// The equalizer is on: the curve shows what it does.
    enabled: bool,
    /// It can be changed (not with Spotify Soloist).
    live: bool,
    accent: Color,
    clean: bool,
}

#[derive(Default)]
struct GraphState {
    cache: canvas::Cache,
    /// What the cached drawing shows.
    drawn: Cell<u64>,
    hover: Option<usize>,
    drag: Option<Drag>,
    last_click: Option<mouse::Click>,
    /// Scrolling short of a whole notch (touchpads).
    wheel: f32,
}

#[derive(Debug, Clone, Copy)]
struct Drag {
    band: usize,
    /// From the point's centre to where it was picked up.
    offset: f32,
    db: f64,
}

impl Graph {
    fn key(&self, active: Option<usize>) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.bands.map(f64::to_bits).hash(&mut h);
        self.preamp.to_bits().hash(&mut h);
        (self.enabled, self.live, self.clean, active).hash(&mut h);
        [self.accent.r, self.accent.g, self.accent.b].map(f32::to_bits).hash(&mut h);
        h.finish()
    }

    fn paint(&self, frame: &mut Frame, active: Option<usize>) {
        let plot = Plot::new(frame.size());
        let accent = self.accent;
        let right = plot.left + plot.width;
        let rule = if self.clean { theme::CLEAN_DIVIDER } else { theme::with_alpha(theme::TEXT, 0.07) };
        // Each band's track, where its point moves.
        for i in 0..10 {
            let x = plot.x(i);
            let color = if active == Some(i) { theme::with_alpha(theme::TEXT, 0.16) } else { rule };
            frame.stroke(&Path::line(Point::new(x, plot.y(12.0)), Point::new(x, plot.y(-12.0))), Stroke::default().with_color(color).with_width(2.0).with_line_cap(LineCap::Round));
        }
        // ±6 and ±12 dB, and 0 dB dashed.
        for db in [-12.0, -6.0, 6.0, 12.0] {
            let y = crisp(plot.y(db));
            frame.stroke(&Path::line(Point::new(plot.left, y), Point::new(right, y)), Stroke::default().with_color(rule).with_width(1.0));
        }
        let zero = crisp(plot.y(0.0));
        let dashed = Stroke { line_dash: LineDash { segments: &[4.0, 4.0], offset: 0 }, ..Stroke::default().with_color(theme::FAINT).with_width(1.0) };
        frame.stroke(&Path::line(Point::new(plot.left, zero), Point::new(right, zero)), dashed);

        // The curve, flat while the equalizer is off.
        let fade = if self.enabled { 1.0 } else { 0.45 };
        let response = if self.enabled { Response::new(&self.bands, self.preamp) } else { Response::new(&[0.0; 10], 0.0) };
        let steps = (plot.width / 3.0).ceil().max(2.0) as usize;
        let points: Vec<Point> = (0..=steps)
            .map(|k| {
                let x = plot.left + plot.width * k as f32 / steps as f32;
                Point::new(x, plot.y(response.db_at(plot.freq(x).min(20_000.0))))
            })
            .collect();
        let base = plot.y(0.0);
        let area = Path::new(|p| {
            p.move_to(Point::new(plot.left, base));
            for pt in &points {
                p.line_to(*pt);
            }
            p.line_to(Point::new(right, base));
            p.close();
        });
        let fill = gradient::Linear::new(Point::new(0.0, plot.top), Point::new(0.0, plot.top + plot.height))
            .add_stop(0.0, theme::with_alpha(accent, 0.36 * fade))
            .add_stop(0.5, theme::with_alpha(accent, 0.14 * fade))
            .add_stop(1.0, theme::with_alpha(accent, 0.03 * fade));
        frame.fill(&area, fill);
        let curve = Path::new(|p| {
            p.move_to(points[0]);
            for pt in &points[1..] {
                p.line_to(*pt);
            }
        });
        frame.stroke(&curve, Stroke::default().with_color(theme::with_alpha(accent, fade)).with_width(2.0).with_line_join(LineJoin::Round));

        // The points, each band's gain above and frequency below.
        let alpha = if !self.live {
            0.35
        } else if self.enabled {
            1.0
        } else {
            0.55
        };
        for (i, (&gain, &hz)) in self.bands.iter().zip(FREQUENCIES.iter()).enumerate() {
            let hot = active == Some(i);
            let centre = Point::new(plot.x(i), plot.y(gain));
            if hot {
                frame.fill(&Path::circle(centre, 13.0), theme::with_alpha(accent, 0.22));
            }
            let dot = Path::circle(centre, if hot { 7.0 } else { 5.5 });
            frame.fill(&dot, theme::with_alpha(accent, alpha));
            frame.stroke(&dot, Stroke::default().with_color(theme::with_alpha(Color::WHITE, 0.92 * alpha)).with_width(2.0));
            frame.fill_text(canvas::Text {
                content: fmt_db(gain),
                position: Point::new(centre.x, plot.top - 8.0),
                color: if hot { theme::TEXT } else { theme::DIM },
                size: Pixels(theme::T_CAPTION),
                font: if hot { SEMIBOLD } else { Font::DEFAULT },
                align_x: TextAlign::Center,
                align_y: Vertical::Bottom,
                ..canvas::Text::default()
            });
            frame.fill_text(canvas::Text {
                content: freq_label(hz),
                position: Point::new(centre.x, plot.top + plot.height + 8.0),
                color: theme::FAINT,
                size: Pixels(theme::T_CAPTION),
                align_x: TextAlign::Center,
                align_y: Vertical::Top,
                ..canvas::Text::default()
            });
        }
    }
}

/// A 1 px line on the pixel grid.
fn crisp(y: f32) -> f32 {
    y.round() + 0.5
}

impl canvas::Program<Message> for Graph {
    type State = GraphState;

    fn update(&self, state: &mut GraphState, event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        if !self.live {
            return None;
        }
        let plot = Plot::new(bounds.size());
        let publish = |band: usize, db: f64, done: bool| canvas::Action::publish(Message::Ctl(Ctl::EqBand { band, db, done })).and_capture();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let p = cursor.position_in(bounds)?;
                let band = plot.band_at(p.x);
                let click = mouse::Click::new(p, mouse::Button::Left, state.last_click);
                state.last_click = Some(click);
                if click.kind() == mouse::click::Kind::Double {
                    state.drag = None;
                    return Some(publish(band, 0.0, true));
                }
                // On the point: pick it up where it is. Elsewhere in the
                // column: the point comes to the pointer.
                let point = plot.y(self.bands[band]);
                let offset = if (p.y - point).abs() <= GRAB { p.y - point } else { 0.0 };
                let db = snap_db(plot.db(p.y - offset));
                state.drag = Some(Drag { band, offset, db });
                state.hover = Some(band);
                Some(if db == self.bands[band] { canvas::Action::request_redraw().and_capture() } else { publish(band, db, false) })
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if let Some(drag) = state.drag.as_mut() {
                    // Keeps following when the pointer leaves the graph.
                    let p = cursor.land().position()?;
                    let db = snap_db(plot.db(p.y - bounds.y - drag.offset));
                    if db == drag.db {
                        return Some(canvas::Action::capture());
                    }
                    drag.db = db;
                    return Some(publish(drag.band, db, false));
                }
                let hover = cursor.position_in(bounds).map(|p| plot.band_at(p.x));
                (hover != state.hover).then(|| {
                    state.hover = hover;
                    canvas::Action::request_redraw()
                })
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let drag = state.drag.take()?;
                state.hover = cursor.position_in(bounds).map(|p| plot.band_at(p.x));
                Some(publish(drag.band, drag.db, true))
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let p = cursor.position_in(bounds)?;
                let band = plot.band_at(p.x);
                state.wheel += match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => *y / 60.0,
                };
                let notches = state.wheel.trunc();
                state.wheel -= notches;
                // Half a decibel a notch.
                let db = snap_db(self.bands[band] + 0.5 * notches as f64);
                Some(if db == self.bands[band] { canvas::Action::capture() } else { publish(band, db, true) })
            }
            Event::Mouse(mouse::Event::CursorLeft) if state.drag.is_none() => state.hover.take().map(|_| canvas::Action::request_redraw()),
            _ => None,
        }
    }

    fn draw(&self, state: &GraphState, renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<Geometry> {
        let active = state.drag.map(|d| d.band).or(state.hover).filter(|_| self.live);
        let key = self.key(active);
        // Redrawn only when something it shows changed, not every frame.
        if state.drawn.replace(key) != key {
            state.cache.clear();
        }
        vec![state.cache.draw(renderer, bounds.size(), |frame| self.paint(frame, active))]
    }

    fn mouse_interaction(&self, state: &GraphState, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if !self.live {
            mouse::Interaction::default()
        } else if state.drag.is_some() {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(bounds) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

/// Lets the wheel through to `content` only once the pointer has moved onto
/// it: scrolling the page past the equalizer doesn't change it.
fn gated<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    Element::new(WheelGate { content: content.into() })
}

struct WheelGate<'a> {
    content: Element<'a, Message>,
}

/// The pointer moved onto the widget, and hasn't left.
#[derive(Default)]
struct Engaged(bool);

impl Widget<Message, Theme, Renderer> for WheelGate<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Engaged>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Engaged::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let engaged = &mut tree.state.downcast_mut::<Engaged>().0;
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. }) => *engaged = cursor.is_over(layout.bounds()),
            Event::Mouse(mouse::Event::CursorLeft) => *engaged = false,
            // The page scrolled this under a pointer that stayed put: keep scrolling.
            Event::Mouse(mouse::Event::WheelScrolled { .. }) if !*engaged => return,
            _ => {}
        }
        self.content.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bands_sit_at_their_frequencies() {
        for (i, f) in FREQUENCIES.iter().enumerate() {
            assert!((freq_at(i as f64) - f).abs() < 1e-9);
        }
        assert!((freq_at(-1.0) - 16.0).abs() < 1e-9, "an octave below the first band");
        assert!((freq_at(10.0) - 32_000.0).abs() < 1e-6, "an octave above the last");
        assert!((freq_at(5.5) - 1000.0 * 2f64.sqrt()).abs() < 1e-6, "log-linear between bands");
        let plot = Plot::new(Size::new(500.0, HEIGHT));
        for (i, f) in FREQUENCIES.iter().enumerate() {
            assert_eq!(plot.band_at(plot.x(i)), i);
            assert!((plot.freq(plot.x(i)) - f).abs() < 1e-6);
        }
        assert_eq!(plot.band_at(-5.0), 0);
        assert_eq!(plot.band_at(900.0), 9);
        for db in [-12.0, -2.5, 0.0, 7.5] {
            assert!((plot.db(plot.y(db)) - db).abs() < 1e-3);
        }
        assert!(plot.y(12.0) > plot.top && plot.y(-12.0) < plot.top + plot.height, "points stay inside the plot");
    }

    #[test]
    fn gains_and_frequencies_read_naturally() {
        assert_eq!(fmt_db(6.0), "+6");
        assert_eq!(fmt_db(0.0), "0");
        assert_eq!(fmt_db(-0.0), "0");
        assert_eq!(fmt_db(-2.5), "−2.5");
        assert_eq!(fmt_db(0.26), "+0.5");
        assert_eq!(freq_label(32.0), "32");
        assert_eq!(freq_label(500.0), "500");
        assert_eq!(freq_label(1000.0), "1k");
        assert_eq!(freq_label(16_000.0), "16k");
    }

    #[test]
    fn the_peak_warning_follows_the_curve() {
        let flat = EqSettings { enabled: true, ..EqSettings::default() };
        assert!(peak(&flat).unwrap().abs() < 1e-9);
        let p = Preset::find("bass-boost").unwrap();
        let boost = EqSettings { enabled: true, bands: p.bands.to_vec(), preamp: 0.0, preset: p.id.into() };
        assert!(peak(&boost).unwrap() > 5.0);
        // The preset's own preamp keeps it in check.
        let tamed = EqSettings { preamp: p.preamp, ..boost.clone() };
        assert!(peak(&tamed).unwrap() < peak(&boost).unwrap() - 3.9);
        assert_eq!(peak(&EqSettings { enabled: false, ..boost }), None);
    }
}
