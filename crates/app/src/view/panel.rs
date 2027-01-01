//! The panel on the right (queue, lyrics, the song playing) and the
//! full-screen Now Playing view.
use crate::ui::drop::drop;
use super::{icon, icon_button, time, tip_for, BOLD, SEMIBOLD};
use crate::app::engine::quality_line;
use crate::app::mini::artists;
use crate::app::library::{Lib, Payload, Target};
use crate::app::menu::{Mnu, On};
use crate::app::panel::{self as p, FullViz, LyricsGeom, NowLay, Pnl, Surface, Tab};
use crate::app::{App, Message, Page, Sid, Wgt};
use crate::gfx::viz;
use crate::live::Playhead;
use crate::prefs::{LyricsAlign, LyricsMotion, NowShows, Panel, Performance};
use crate::ui::edge::{edge, Side};
use crate::ui::drawer::drawer;
use crate::ui::rise::rise;
use crate::ui::grab::grab;
use crate::ui::icons::Icon;
use crate::ui::lyric;
use crate::ui::line::one_line;
use crate::ui::theme;
use iced::widget::{button, column, container, image, mouse_area, row, scrollable, stack, text, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding};
use spotidwid_core::lyrics::Line;
use spotidwid_core::queue::{Item, List};

fn m(p: Pnl) -> Message {
    Message::Panel(p)
}

/// A drag moving over a queue row, in the panel or the drawer: `below` once past its middle.
fn drag_over(surface: Surface, list: List, index: usize, below: bool) -> Message {
    match surface {
        Surface::Panel => m(Pnl::DragOver(list, index, below)),
        Surface::Drawer => Message::Widget(Wgt::DragOver(list, index, below)),
    }
}

/// Whether a drop can go below queue row `index` of `list`: not below the
/// last of a list cut short (the rest isn't shown to drop beside).
fn can_drop_below(app: &App, list: List, index: usize) -> bool {
    let cut = app.queue.upcoming.len() > p::UPCOMING_MAX;
    !(list == List::Context && cut && index + 1 >= p::UPCOMING_MAX)
}

/// The pointer entering (or leaving) a queue row, in the panel or the drawer.
fn hover(surface: Surface, list: List, index: usize, enter: bool) -> Message {
    match (surface, enter) {
        (Surface::Panel, true) => m(Pnl::Hover(list, index)),
        (Surface::Panel, false) => m(Pnl::Leave(list, index)),
        (Surface::Drawer, true) => Message::Widget(Wgt::Hover(list, index)),
        (Surface::Drawer, false) => Message::Widget(Wgt::Leave(list, index)),
    }
}

/// The panel on the right, while one is open or sliding away. It slides in
/// from the window's edge, and a new one rises into place in the same box.
pub fn right(app: &App) -> Option<Element<'_, Message>> {
    let shown = app.motion.panel.value;
    let panel = app.prefs.panel.or(app.panel_last.filter(|_| shown > 0.001))?;
    let content = match panel {
        Panel::Queue => queue(app),
        Panel::Lyrics => lyrics_panel(app),
        Panel::NowPlaying => now_playing(app),
        Panel::Friends => super::friends::panel(app),
    };
    let width = app.panel_width();
    let content = rise(content, panel as u64, super::motion());
    let boxed = container(content).padding(p::PANEL_PAD).width(width).height(Length::Fill).style(theme::panel).clip(true);
    let boxed = super::rimmed("right-panel", boxed);
    // The gap before the panel slides with it, so the main panel meets the edge when it's gone.
    let slab = row![edge(super::GAP, Side::Right, width, |pull| Message::PullEdge(true, pull)), boxed];
    Some(drawer(slab, width + super::GAP, shown).into())
}

pub(super) fn header<'a>(title: impl text::IntoFragment<'a>, extra: Option<Element<'a, Message>>) -> Element<'a, Message> {
    let mut r = row![one_line(title).size(theme::T_HEADING).font(BOLD).width(Length::Fill)].spacing(theme::S2).align_y(Alignment::Center);
    if let Some(e) = extra {
        r = r.push(e);
    }
    r = r.push(icon_button(Icon::X, "Close", m(Pnl::Close), false));
    container(r).padding(Padding { left: theme::S2, ..Padding::ZERO }).height(p::PANEL_HEAD).center_y(p::PANEL_HEAD).into()
}

fn thumb<'a>(app: &'a App, item: &Item, size: f32) -> Element<'a, Message> {
    match app.covers.thumb(item.image.as_deref()) {
        Some(h) => image(h).width(size).height(size).border_radius(theme::round(5.0)).into(),
        None => container(icon(Icon::Music, 16.0, theme::faint())).center(size).style(theme::rounded(5.0, theme::well())).into(),
    }
}

fn message<'a>(i: Icon, body: impl text::IntoFragment<'a>) -> Element<'a, Message> {
    container(column![icon(i, 28.0, theme::faint()), text(body).size(theme::T_BODY).color(theme::dim()).align_x(Alignment::Center)].spacing(theme::S3).align_x(Alignment::Center))
        .padding(theme::S5)
        .center(Length::Fill)
        .into()
}

/// A few faint words where the lyrics would be. Full screen has none at all.
fn quiet<'a>(words: &'a str, full: bool) -> Element<'a, Message> {
    if full {
        return Space::new().width(Length::Fill).height(Length::Fill).into();
    }
    container(text(words).size(theme::T_CAPTION).color(theme::faint())).padding(theme::S5).center(Length::Fill).into()
}

// --- Queue ---------------------------------------------------------------------------

/// The pieces of the queue, top to bottom; each has a fixed height.
enum Part<'a> {
    Heading(String, bool),
    Current(&'a Item),
    Row(List, usize, &'a Item),
    /// "Drop here to play next", while dragging into an empty "Next in queue".
    Zone(List, usize),
    /// A thin place to drop after a list's last row, while dragging.
    End(List, usize),
    More(usize),
}

impl Part<'_> {
    fn height(&self) -> f32 {
        match self {
            Part::Heading(..) => p::QUEUE_HEAD,
            Part::Current(_) | Part::Row(..) | Part::Zone(..) => p::QUEUE_ROW,
            Part::End(..) => 16.0,
            Part::More(_) => 36.0,
        }
    }
}

fn queue(app: &App) -> Element<'_, Message> {
    let q = &app.queue;
    let save: Option<Element<'_, Message>> = (q.current.is_some() || !q.upcoming.is_empty() || !q.queue.is_empty())
        .then(|| tip_for(crate::ui::progress::progress_button(Icon::Plus, "Save as playlist", app.panel.save, Some(m(Pnl::SaveAsPlaylist))), "Save the whole queue as a new playlist"));
    column![header("Queue", save), queue_body(app, Surface::Panel)].into()
}

/// The queue's pieces, top to bottom, as the panel and the drawer show them.
fn queue_parts(app: &App) -> Vec<Part<'_>> {
    let q = &app.queue;
    let dragging = app.drag.is_some();
    let editable = app.queue_editable();
    let mut parts: Vec<Part<'_>> = Vec::new();
    if let Some(c) = &q.current {
        parts.push(Part::Heading("Now playing".into(), false));
        parts.push(Part::Current(c));
    }
    if !q.queue.is_empty() {
        parts.push(Part::Heading("Next in queue".into(), editable));
        parts.extend(q.queue.iter().enumerate().map(|(i, item)| Part::Row(List::Queue, i, item)));
        if dragging && editable {
            parts.push(Part::End(List::Queue, q.queue.len()));
        }
    } else if dragging && editable {
        parts.push(Part::Heading("Next in queue".into(), false));
        parts.push(Part::Zone(List::Queue, 0));
    }
    if !q.upcoming.is_empty() {
        if q.similar != Some(0) {
            parts.push(Part::Heading(format!("Next from: {}", q.context_name.as_deref().unwrap_or("your list")), false));
        }
        let shown = q.upcoming.len().min(p::UPCOMING_MAX);
        for (i, item) in q.upcoming[..shown].iter().enumerate() {
            if q.similar == Some(i) {
                parts.push(Part::Heading("Then similar songs".into(), false));
            }
            parts.push(Part::Row(List::Context, i, item));
        }
        if q.upcoming.len() > shown {
            parts.push(Part::More(q.upcoming.len() - shown));
        } else if dragging && editable {
            parts.push(Part::End(List::Context, shown));
        }
    }
    parts
}

/// Where songs dropped this far down the queue's content would go, as the
/// rows' own hover would say: the gap nearest the pointer, above the row
/// under it or below it once past its middle. Used for a drag that comes
/// from the other window, which no row here sees.
pub fn queue_drop_at(app: &App, y: f32) -> Option<Target> {
    let mut top = 0.0;
    for part in queue_parts(app) {
        let h = part.height();
        if y >= top && y < top + h {
            return match part {
                Part::Row(list, index, _) => {
                    let below = y - top > h / 2.0 && can_drop_below(app, list, index);
                    Some(Target::Queue(list, index + below as usize))
                }
                Part::Zone(list, index) | Part::End(list, index) => Some(Target::Queue(list, index)),
                _ => None,
            };
        }
        top += h;
    }
    None
}

/// The queue's songs (playing now, next in queue, next from the list), or
/// why there are none: in the panel, or in the pop-out player's drawer.
pub fn queue_body(app: &App, surface: Surface) -> Element<'_, Message> {
    let parts = queue_parts(app);
    if parts.is_empty() {
        return message(Icon::ListMusic, "Your queue is empty. Play something, or right-click a song and choose “Add to queue”.");
    }

    // Only the parts on screen (and a screen's worth around them) are built.
    let (offset, height) = match surface {
        Surface::Panel => (app.panel.queue_offset, app.panel.queue_height),
        Surface::Drawer => (app.widget.queue_offset, app.widget.queue_height),
    };
    let top = offset - 400.0;
    let bottom = offset + height.max(400.0) + 400.0;
    let mut y = 0.0;
    let mut above = 0.0;
    let mut below = 0.0;
    let mut items: Vec<Element<'_, Message>> = Vec::new();
    for part in &parts {
        let h = part.height();
        if y + h < top {
            above += h;
        } else if y > bottom {
            below += h;
        } else {
            items.push(queue_part(app, part, surface));
        }
        y += h;
    }
    let mut col = column![Space::new().height(above)];
    for e in items {
        col = col.push(e);
    }
    col = col.push(Space::new().height(below + if surface == Surface::Panel { super::foot() } else { theme::S3 }));
    let list = scrollable(col)
        .id(surface.queue_id())
        .on_scroll(move |v| match surface {
            Surface::Panel => m(Pnl::QueueScrolled(v)),
            Surface::Drawer => Message::Widget(Wgt::QueueScrolled(v)),
        })
        .style(theme::scroll).auto_scroll(true)
        .height(Length::Fill);
    crate::ui::bounce::bounce(list, app.motion_on()).into()
}

fn queue_part<'a>(app: &'a App, part: &Part<'a>, surface: Surface) -> Element<'a, Message> {
    match part {
        Part::Heading(t, clear) => {
            let mut r = row![one_line(t.clone()).size(theme::T_LABEL).font(BOLD).width(Length::Fill)].align_y(Alignment::Center);
            if *clear {
                r = r.push(button(text("Clear queue").size(theme::T_SMALL).color(theme::dim())).padding([5.0, theme::S2 + 2.0]).style(theme::ghost).on_press(m(Pnl::Clear)));
            }
            // Room on the right for the scrollbar, which floats over the list.
            container(r).padding(Padding { left: theme::S2, top: theme::S3, right: theme::S4, bottom: 0.0 }).height(p::QUEUE_HEAD).into()
        }
        Part::Current(item) => {
            let playing = app.player.playing;
            let mut title = row![one_line(item.name.as_str()).size(theme::T_LABEL).font(SEMIBOLD).color(theme::accent()).spare(if playing { 14.0 + theme::S2 } else { 0.0 })].spacing(theme::S2).align_y(Alignment::Center);
            if playing {
                title = title.push(icon(Icon::AudioLines, 14.0, theme::accent()));
            }
            let r = row![
                thumb(app, item, 40.0),
                column![title, one_line(artists(item)).size(theme::T_SMALL).color(theme::dim())].spacing(1).width(Length::Fill).clip(true),
                text(time(item.duration_ms)).size(theme::T_SMALL).color(theme::dim()),
                // Lines the time up with the rows below (they keep room for remove).
                Space::new().width(26),
            ]
            .spacing(theme::S2 + 2.0)
            .align_y(Alignment::Center);
            let r = container(r).padding(Padding { left: theme::S1 + 14.0 + theme::S2 + 2.0, right: theme::S1, top: 0.0, bottom: 0.0 }).height(p::QUEUE_ROW).center_y(p::QUEUE_ROW);
            match surface {
                Surface::Panel => grab(r).on_context(|at| Mnu::Open(On::Playing, at).into()).into(),
                Surface::Drawer => r.into(),
            }
        }
        Part::Row(list, index, item) => queue_row(app, *list, *index, item, surface),
        Part::Zone(list, index) => {
            let over = app.drag.as_ref().is_some_and(|d| d.target == Some(Target::Queue(*list, *index)));
            let zone = container(text("Drop here to play next").size(theme::T_BODY).color(if over { theme::text() } else { theme::dim() }))
                .center_x(Length::Fill)
                .center_y(p::QUEUE_ROW - 8.0)
                .style(move |_| container::Style {
                    background: over.then(|| Background::Color(theme::with_alpha(theme::accent(), 0.12))),
                    border: Border { color: if over { theme::accent() } else { theme::border() }, width: 1.0, radius: theme::radius_sm().into() },
                    ..Default::default()
                });
            let (l, i) = (*list, *index);
            mouse_area(container(zone).padding([4.0, theme::S2]).height(p::QUEUE_ROW)).on_enter(hover(surface, l, i, true)).on_exit(hover(surface, l, i, false)).into()
        }
        Part::End(list, index) => {
            let over = app.drag.as_ref().is_some_and(|d| d.target == Some(Target::Queue(*list, *index)));
            let body: Element<'a, Message> = if over { column![super::drop_line()].into() } else { Space::new().height(2).into() };
            let (l, i) = (*list, *index);
            mouse_area(container(body).padding([0.0, theme::S2]).height(16).width(Length::Fill)).on_enter(hover(surface, l, i, true)).on_exit(hover(surface, l, i, false)).into()
        }
        Part::More(n) => container(text(format!("and {n} more")).size(theme::T_SMALL).color(theme::dim())).padding([theme::S2, theme::S3]).height(36).into(),
    }
}

fn queue_row<'a>(app: &'a App, list: List, index: usize, item: &'a Item, surface: Surface) -> Element<'a, Message> {
    let hovered_row = match surface {
        Surface::Panel => app.panel.hovered,
        Surface::Drawer => app.widget.hovered,
    };
    let hovered = hovered_row == Some((list, index)) && app.drag.is_none();
    let lifted = matches!(&app.drag, Some(d) if matches!(&d.payload, Payload::Queue { list: l, index: i, .. } if *l == list && *i == index));
    let editable = app.queue_editable();
    let grip: Element<'a, Message> = if editable { container(icon(Icon::GripVertical, 14.0, if hovered { theme::dim() } else { theme::with_alpha(theme::dim(), 0.3) })).width(14).into() } else { Space::new().width(0).into() };
    let remove: Element<'a, Message> = if editable && hovered {
        tip_for(
            button(container(icon(Icon::X, 14.0, theme::dim())).center(Length::Fill)).width(28).height(28).padding(0).style(theme::row_button(false)).on_press(m(Pnl::Remove(list, index))),
            "Remove from queue",
        )
    } else {
        Space::new().width(26).into()
    };
    let fade = if lifted { 0.35 } else { 1.0 };
    // Hovered, the cover becomes a play button: one click jumps there.
    let cover: Element<'a, Message> = if app.queue_playable() && hovered {
        let play = button(container(super::icon_filled(Icon::Play, 14.0, Color::WHITE)).center(40))
            .padding(0)
            .style(|_, st| button::Style {
                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, if matches!(st, button::Status::Hovered | button::Status::Pressed) { 0.55 } else { 0.42 }))),
                border: Border { radius: theme::round(4.0).into(), ..Border::default() },
                ..button::Style::default()
            })
            .on_press(m(Pnl::Jump(list, index)));
        stack![thumb(app, item, 40.0), tip_for(play, "Play")].into()
    } else {
        thumb(app, item, 40.0)
    };
    let r = row![
        grip,
        cover,
        column![
            one_line(item.name.as_str()).size(theme::T_LABEL).color(theme::with_alpha(theme::text(), fade)),
            one_line(artists(item)).size(theme::T_SMALL).color(theme::with_alpha(theme::dim(), theme::dim().a * fade))
        ]
        .spacing(1)
        .width(Length::Fill)
        .clip(true),
        text(time(item.duration_ms)).size(theme::T_SMALL).color(theme::dim()),
        remove,
    ]
    .spacing(theme::S2 + 2.0)
    .align_y(Alignment::Center);
    let bg = hovered.then(theme::hover);
    let body = container(r).padding(Padding { left: theme::S1, right: theme::S1, top: 0.0, bottom: 0.0 }).height(p::QUEUE_ROW).center_y(p::QUEUE_ROW).width(Length::Fill).style(move |_| container::Style {
        background: bg.map(Background::Color),
        border: Border { radius: theme::radius_row().into(), ..Border::default() },
        ..Default::default()
    });
    // While dragging, a line shows where the song will land.
    let over = app.drag.as_ref().is_some_and(|d| d.target == Some(Target::Queue(list, index)));
    let body: Element<'a, Message> = if over { stack![body, column![super::drop_line()]].into() } else { body.into() };
    let mut area = mouse_area(body).on_enter(hover(surface, list, index, true)).on_exit(hover(surface, list, index, false));
    if editable {
        area = area.on_double_click(m(Pnl::Jump(list, index)));
    }
    // While dragging, the drop goes to the gap nearest the pointer: above
    // this row, or below it once past its middle.
    if app.drag.is_some() {
        let below_ok = can_drop_below(app, list, index);
        area = area.on_move(move |at| drag_over(surface, list, index, below_ok && at.y > p::QUEUE_ROW / 2.0));
    }
    // The menu opens in the main window only: the pop-out player has no room for it.
    let mut g = grab(area);
    if surface == Surface::Panel {
        g = g.on_context(move |at| Mnu::Open(On::Queue(list, index), at).into());
    }
    if !editable {
        return g.into();
    }
    g.on_drag(move |pt| {
        let payload = Payload::Queue { list, index, uri: item.uri.clone(), label: item.name.clone() };
        match surface {
            Surface::Panel => Message::Lib(Lib::DragBegin(payload, pt)),
            // The drag follows the pointer in the window it started in.
            Surface::Drawer => Message::Widget(Wgt::DragBegin(payload, pt)),
        }
    })
    .into()
}

// --- Lyrics ------------------------------------------------------------------------

fn lyrics_panel(app: &App) -> Element<'_, Message> {
    let geom = app.lyrics_geom_in(false);
    let foot = lyrics_source(app, theme::S3, p::LYRICS_FOOT);
    column![header("Lyrics", None), container(lyrics_body(app, geom, Surface::Panel)).height(Length::Fill), foot, Space::new().height((super::under_bar() - super::GAP).max(0.0))].into()
}
/// Who the lyrics are from, on a line `height` px high under them.
pub(super) fn lyrics_source(app: &App, left: f32, height: f32) -> Element<'_, Message> {
    let source = &app.panel.lyrics.lyrics.source;
    if source.is_empty() || app.panel.lyrics.uri.is_empty() {
        return Space::new().height(height).into();
    }
    container(text(format!("Lyrics from {source}")).size(theme::T_CAPTION).color(theme::dim())).padding(Padding { left, ..Padding::ZERO }).height(height).center_y(height).into()
}


/// The lyrics, or why there are none: in the panel or the full view, or in
/// the pop-out player's drawer.
pub fn lyrics_body<'a>(app: &'a App, geom: LyricsGeom, surface: Surface) -> Element<'a, Message> {
    let l = &app.panel.lyrics;
    let Some(item) = &app.player.item else { return message(Icon::MicVocal, "Play a song to see its lyrics.") };
    if l.off {
        return message(Icon::MicVocal, "Lyrics are turned off in Settings.");
    }
    if item.uri.starts_with("spotify:episode:") {
        return message(Icon::Podcast, "Episodes don't have lyrics.");
    }
    let full = surface == Surface::Panel && geom == app.lyrics_geom_in(true);
    if l.loading || l.uri != item.uri {
        return quiet("Looking for lyrics…", full);
    }
    if l.lyrics.lines.is_empty() {
        return quiet("No lyrics", full);
    }
    let prefs = &app.prefs;
    let motion = app.motion_on();
    let list = |lines: Element<'a, Message>| {
        let list = scrollable(lines).id(surface.lyrics_id()).on_scroll(move |v| m(Pnl::LyricsScrolled(surface, v))).style(theme::scroll).auto_scroll(true).height(Length::Fill);
        crate::ui::bounce::bounce(list, motion).into()
    };
    if !l.lyrics.synced() {
        let align = match prefs.lyrics_align {
            LyricsAlign::Left => Alignment::Start,
            LyricsAlign::Centre => Alignment::Center,
        };
        let line = |line: &'a Line| {
            let t = text(line.text.as_str()).size(geom.size).font(BOLD).line_height(p::LINE_HEIGHT).color(theme::text()).align_x(align).width(Length::Fill);
            container(t).padding([p::LINE_PAD_Y, p::LINE_PAD_X]).width(Length::Fill).into()
        };
        return list(column(l.lyrics.lines.iter().map(line)).padding([theme::S3, 0.0]).into());
    }
    let follow = l.follow(surface);
    let lines = lyric::Lines {
        lyrics: &l.lyrics,
        geom,
        scrolls: true,
        motion: prefs.lyrics_motion,
        align: prefs.lyrics_align,
        active: l.active,
        at: follow.at(),
        // The panel under the full-screen view while that rises, or that view while it sinks.
        leaving: surface == Surface::Panel && geom != app.lyrics_geom(),
        placed: follow.placed,
        clock: Playhead { playing: app.audible() && app.lyrics_on_screen(surface), ..app.playhead() },
        blur: prefs.lyrics_blur,
        rich: prefs.performance != Performance::Low,
        moving: motion,
        scale: app.lyrics_scale(surface),
        on_seek: |ms| m(Pnl::SeekLine(ms)),
        on_next: m(Pnl::LineDue),
    };
    match prefs.lyrics_motion {
        // One line at a time: nothing to scroll.
        LyricsMotion::Stage => lines.into(),
        _ => list(lines.into()),
    }
}

// --- Now Playing panel ----------------------------------------------------------------

/// The big cover, `size` wide: flat or tilted over its reflection, changing
/// with the song as Settings say (see `gfx::cover3d`). Tilted, its box grows
/// a little for the reflection, up to `max_height` (the cover shrinks to fit).
pub(super) fn big_cover<'a>(app: &'a App, size: f32, radius: f32, max_height: f32) -> Element<'a, Message> {
    use crate::gfx::cover3d::{self, Art};
    use crate::prefs::CoverStyle;
    let radius = theme::round(radius);
    let picture = |u: &str| app.covers.get(&p::big_art(u)).cloned().or_else(|| app.covers.thumb(Some(u)));
    let placeholder = container(icon(Icon::Music, size / 4.0, theme::faint())).center(size).style(theme::rounded(radius, theme::well()));
    let height = match app.prefs.cover_style {
        CoverStyle::Flat => size,
        CoverStyle::Tilted => (size * 1.12).min(max_height).max(size),
    };
    let q = &app.queue;
    let current = app.player.item.as_ref();
    // The queue and the player report separately; their neighbours count only when they agree.
    let around = cover3d::Around {
        before: q.history.iter().take(2).map(Art::of).collect(),
        after: q.queue.iter().chain(&q.upcoming).take(2).map(Art::of).collect(),
        resumes: q.upcoming.first().map(Art::of),
        consistent: current.is_some() && q.current.as_ref().map(|c| &c.uri) == current.map(|c| &c.uri),
    };
    let cover = cover3d::cover(size, height, radius, picture, placeholder)
        .style(app.prefs.cover_style, app.prefs.cover_change)
        .motion(app.motion_on())
        .quiet(theme::look() == crate::prefs::Look::Clean);
    // A finger swipes the cover to the next song (left) or back (right); it follows a little.
    crate::ui::touch::swipe(
        cover.song(current.map(Art::of), around),
        Some(Message::Transport(spotidwid_core::Transport::Next)),
        Some(Message::Transport(spotidwid_core::Transport::Previous)),
        app.motion_on(),
    )
    .into()
}

/// Lyrics, the visualiser or both, for the Now Playing panel.
fn now_choice(app: &App) -> Element<'_, Message> {
    let options = NowShows::ALL.iter().map(|s| (s.label(), m(Pnl::Shows(*s)))).collect();
    let choice = super::choice::segmented(options, NowShows::ALL.iter().position(|s| *s == app.prefs.now_shows).unwrap_or(0));
    container(choice).center_x(Length::Fill).center_y(NowLay::CHOICE).into()
}

/// The Now Playing panel with lyrics: all of it fits, and only they scroll.
fn now_with_lyrics<'a>(app: &'a App, title: String, name: Element<'a, Message>, by: Element<'a, Message>, heart: Element<'a, Message>) -> Element<'a, Message> {
    let lay = app.now_lay();
    let words = column![name, by].spacing(theme::S1).width(Length::Fill);
    let meta = row![words, heart].spacing(theme::S2).align_y(Alignment::Center);
    let top: Element<'_, Message> = match lay.cover {
        Some(size) => column![container(big_cover(app, size, 12.0, f32::INFINITY)).center_x(Length::Fill), container(meta).center_y(NowLay::TITLE)].spacing(NowLay::GAP).into(),
        None => {
            let small = app.player.item.as_ref().map(|item| thumb(app, item, 52.0));
            container(row![].push(small).push(meta).spacing(theme::S3).align_y(Alignment::Center)).center_y(NowLay::SMALL).into()
        }
    };
    let mut fixed = column![top, now_choice(app)].spacing(NowLay::GAP).padding([0.0, theme::S2]);
    if app.now_visualiser() {
        fixed = fixed.push(container(viz::spectrum(viz::Place::Strip, app.prefs.viz_style, theme::accent())).height(NowLay::VISUALISER).width(Length::Fill));
    }
    let lyrics = container(lyrics_body(app, app.lyrics_geom_in(false), Surface::Panel)).width(Length::Fill).height(Length::Fill);
    let body = column![fixed, lyrics].spacing(NowLay::GAP).padding(Padding { top: NowLay::GAP, ..Padding::ZERO });
    column![header(title, None), body].into()
}

/// Stats for nerds: what plays, and what comes of it on the way.
fn stats(app: &App) -> Element<'_, Message> {
    let facts = app.stats();
    let copied = app.copied.as_ref().is_some_and(|c| *c == app.stats_text());
    let mut rows = column![].spacing(6.0);
    for f in &facts {
        let color = if f.less { theme::accent() } else { theme::text() };
        rows = rows.push(row![text(f.what).size(theme::T_CAPTION).color(theme::dim()).width(Length::FillPortion(2)), text(f.says.clone()).size(theme::T_CAPTION).color(color).width(Length::FillPortion(3))].spacing(theme::S2));
    }
    if facts.iter().any(|f| f.less) {
        let why = if app.on_soloist() { "This is what Soloist itself reports. It was asked for more, and Spotify sent less." } else { "Spotify doesn't have this song any better." };
        rows = rows.push(text(why).size(theme::T_CAPTION).color(theme::dim()));
    }
    let copy = button(text(if copied { "Copied" } else { "Copy" }).size(theme::T_CAPTION)).padding([3.0, theme::S2]).style(theme::ghost).on_press(m(Pnl::StatsCopy));
    container(rows.push(copy)).padding(theme::S3).width(Length::Fill).style(theme::well_box).into()
}

fn now_playing(app: &App) -> Element<'_, Message> {
    let q = &app.queue;
    let Some(item) = &app.player.item else {
        return column![header("Now playing", None), message(Icon::Music, "Nothing is playing. Pick a song and it shows here.")].into();
    };
    let title = q.context_name.clone().or_else(|| item.album.as_ref().map(|a| a.name.clone())).unwrap_or_else(|| "Now playing".into());
    let inner = app.panel_width() - p::PANEL_PAD * 2.0 - theme::S2 * 2.0;
    let album = item.album.as_ref().and_then(|a| Sid::new(&a.id));
    let with_lyrics = app.prefs.now_shows.lyrics();
    let name: Element<'_, Message> = if with_lyrics { one_line(item.name.as_str()).size(20.0).font(BOLD).into() } else { text(item.name.as_str()).size(22).font(BOLD).wrapping(text::Wrapping::WordOrGlyph).into() };
    let name: Element<'_, Message> = match album {
        Some(id) => tip_for(mouse_area(name).on_press(Message::Go(Page::Album(id))).interaction(iced::mouse::Interaction::Pointer), "Go to album"),
        None => name,
    };
    // The add button: saves to Liked Songs, then picks playlists.
    let heart = super::save_in::current_button(app, theme::ICON_PLAYER + 2.0, theme::accent());
    if with_lyrics {
        return now_with_lyrics(app, title, name, one_line(artists(item)).size(theme::T_LABEL).color(theme::dim()).into(), heart);
    }
    let meta = row![column![name, text(artists(item)).size(theme::T_LABEL).color(theme::dim())].spacing(theme::S1).width(Length::Fill), heart].spacing(theme::S2).align_y(Alignment::Start);

    // Room above the cover for its soft shadow, which the list would otherwise cut off flat.
    let mut body = column![big_cover(app, inner, 12.0, f32::INFINITY), meta, now_choice(app)].spacing(theme::S4).padding(Padding { top: theme::S4, ..Padding::from([0.0, theme::S2]) });
    let quality = match app.ctl.devices.elsewhere() {
        // Soloist counts as another device, but it plays here.
        Some(_) if app.on_soloist() => Some((quality_line(true, app.engine.quality, "", 0), theme::dim())),
        Some(d) => Some((format!("Plays on {}", d.name), theme::accent())),
        None if app.demo && !app.prefs.stats => None,
        None => Some((quality_line(false, None, app.player.codec, app.player.bitrate), theme::dim())),
    };
    let quality = quality.map(|(line, color)| {
        let more = button(text(if app.prefs.stats { "Hide stats" } else { "Stats" }).size(theme::T_CAPTION).color(theme::dim())).padding([2.0, theme::S2]).style(theme::ghost).on_press(m(Pnl::Stats(!app.prefs.stats)));
        let line = row![text(line).size(theme::T_CAPTION).color(color).width(Length::Fill), more].spacing(theme::S1).align_y(Alignment::Center);
        column![line].push(app.prefs.stats.then(|| stats(app))).spacing(theme::S2)
    });
    // Another device's audio never reaches the spectrum.
    if app.now_visualiser() {
        let spectrum = container(viz::spectrum(viz::Place::Strip, app.prefs.viz_style, theme::accent())).height(60).width(Length::Fill);
        let mut block = column![spectrum].spacing(theme::S1 + 2.0);
        if let Some(q) = quality {
            block = block.push(q);
        }
        body = body.push(block);
    } else if let Some(q) = quality {
        body = body.push(q);
    }
    // What plays next, with a way into the queue.
    if let Some(next) = q.queue.first().or(q.upcoming.first()) {
        let card = column![
            row![text("Next in queue").size(theme::T_LABEL).font(BOLD).width(Length::Fill), button(text("Open queue").size(theme::T_SMALL).color(theme::dim())).padding([5.0, theme::S2]).style(theme::ghost).on_press(m(Pnl::Toggle(Panel::Queue)))].align_y(Alignment::Center),
            row![
                thumb(app, next, 40.0),
                column![one_line(next.name.as_str()).size(theme::T_LABEL), one_line(artists(next)).size(theme::T_SMALL).color(theme::dim())].spacing(1).width(Length::Fill).clip(true)
            ]
            .spacing(theme::S3 - 2.0)
            .align_y(Alignment::Center),
        ]
        .spacing(theme::S2);
        body = body.push(container(card).padding(theme::S3).width(Length::Fill).style(|_| container::Style {
            background: Some(Background::Color(theme::well())),
            border: Border { radius: theme::radius_sm().into(), ..Border::default() },
            ..Default::default()
        }));
    }
    let list = scrollable(body.push(Space::new().height(super::foot()))).style(theme::scroll).auto_scroll(true).height(Length::Fill);
    column![header(title, None), crate::ui::bounce::bounce(list, app.motion_on())].into()
}

// --- Full-screen Now Playing ----------------------------------------------------------

/// How far the full-screen view's visualisers are drawn past the column
/// they're laid out in: left, top, right, bottom.
const FULL_PAST: [f32; 4] = [p::FULL_GAP * 0.5, 0.0, p::FULL_PAD, p::FULL_PAD];

/// The full-screen lyrics with what is chosen for them: soft behind the words, and light on them.
fn lit<'a>(app: &'a App, lyrics: Element<'a, Message>) -> Element<'a, Message> {
    use crate::gfx::glass::{glass, Mode};
    let mut lyrics = lyrics;
    if app.panel.lyrics.lyrics.lines.is_empty() {
        return lyrics;
    }
    if app.prefs.lyrics_shine {
        lyrics = glass(super::key_of("lyrics-shine"), Mode::Shine { fade: 24.0 }, super::scene(), lyrics).into();
    }
    if app.prefs.lyrics_haze {
        lyrics = glass(super::key_of("lyrics-haze"), Mode::Haze { fade: 70.0 }, super::scene(), lyrics).into();
    }
    lyrics
}

pub fn full(app: &App) -> Element<'_, Message> {
    let geom = app.lyrics_geom_in(true);
    let inner = (app.window_size.width - super::GAP * 2.0 - p::FULL_PAD * 2.0).max(320.0);
    let art = p::full_art_width(inner).min(geom.viewport - 110.0).max(160.0);
    let item = app.player.item.as_ref();
    let title = item.map(|i| i.name.as_str()).unwrap_or("Nothing playing");
    let sub = item.map(artists).unwrap_or_default();
    let left = column![
        // Room for a tilted cover's reflection only as far as the window allows.
        big_cover(app, art, 14.0, geom.viewport - 50.0),
        column![text(title).size(26).font(BOLD).wrapping(text::Wrapping::WordOrGlyph), text(sub).size(17).color(theme::dim())].spacing(theme::S1),
    ]
    .spacing(theme::S5)
    .width(p::full_art_width(inner));
    let left = container(left).center_y(Length::Fill);
    let tabs = super::choice::segmented(Tab::ALL.iter().map(|t| (t.label(), m(Pnl::Tab(*t)))).collect(), Tab::ALL.iter().position(|t| *t == app.panel.tab).unwrap_or(0));
    // Which visualiser, in a list beside them.
    let which = (app.panel.tab == Tab::Visualiser).then(|| {
        drop(FullViz::all(), Some(FullViz::of(&app.prefs)), |v| m(Pnl::FullViz(v)), 150.0, app.motion_on())
    });
    // Over the right column, but not in it: in a small window that is too narrow for some typefaces.
    let place = Padding { left: p::FULL_PAD + p::full_art_width(inner) + p::FULL_GAP, top: p::FULL_PAD, ..Padding::ZERO };
    let close = icon_button(Icon::ChevronDown, "Close (Esc)", m(Pnl::Full(false)), false);
    if app.panel.tab == Tab::MilkDrop && app.panel.milk.is_some() {
        return super::milk::page(app, tabs, place, close);
    }
    let content = match app.panel.tab {
        Tab::Lyrics => lit(app, lyrics_body(app, geom, Surface::Panel)),
        // It has the space to itself, out to the window's edge and down to the bar.
        Tab::Visualiser if app.prefs.full_scope => viz::scope(viz::Place::Full, theme::accent()).past(FULL_PAST).into(),
        Tab::Visualiser => viz::spectrum(viz::Place::Full, app.prefs.viz_style, theme::accent()).past(FULL_PAST).into(),
        Tab::MilkDrop => message(Icon::Sparkles, "MilkDrop needs a graphics card, and Spotidwid is drawing without one here"),
    };
    let right = container(content).padding(Padding { top: p::FULL_TABS, ..Padding::ZERO }).width(Length::Fill).height(Length::Fill);
    let body = container(row![left, right].spacing(p::FULL_GAP)).padding(p::FULL_PAD).width(Length::Fill).height(Length::Fill);
    let shade = container(stack![body, container(row![tabs].push(which).spacing(theme::S3).align_y(Alignment::Center)).padding(place), container(close).padding(theme::S3)]).width(Length::Fill).height(Length::Fill).style(|_| container::Style {
        // A light shade keeps the lyrics readable on bright gradients.
        background: Some(Background::Color(if theme::light() { Color::from_rgba(1.0, 1.0, 1.0, 0.3) } else { Color::from_rgba(0.0, 0.0, 0.0, 0.16) })),
        border: Border { radius: theme::radius().into(), ..Border::default() },
        ..Default::default()
    });
    shade.into()
}
