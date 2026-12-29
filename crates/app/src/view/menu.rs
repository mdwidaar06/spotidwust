//! The right-click menu: what was clicked at the top, the things done most
//! as a row of tiles under it, and the rest as a list. `app/menu.rs` has what
//! the entries do.
use super::library::{cover, placeholder_icon};
use super::{icon, icon_filled, BOLD, SEMIBOLD};
use crate::app::library::{Entry, EntryKind};
use crate::app::menu::{leads_to, Act, Menu, Mnu, On};
use crate::app::{App, Message, Page};
use crate::ui::icons::Icon;
use crate::ui::line::one_line;
use crate::ui::theme;
use crate::ui::trail::trail;
use iced::widget::{button, column, container, mouse_area, opaque, row, stack, Space};
use iced::{Alignment, Element, Length, Padding};
use spotidwid_core::queue::Item;

const WIDTH: f32 = 272.0;
const COVER: f32 = 44.0;
const TILE: f32 = 54.0;
const ROW: f32 = 32.0;
/// A divider and the space round it.
const RULE: f32 = 13.0;

fn m(message: Mnu) -> Message {
    Message::Menu(message)
}

struct Tile {
    icon: Icon,
    label: &'static str,
    act: Act,
    /// Already so: liked, saved.
    lit: bool,
}

enum Line {
    Row { icon: Icon, label: String, act: Act, opens: bool },
    Rule,
}

fn line(icon: Icon, label: impl Into<String>, act: Act) -> Line {
    Line::Row { icon, label: label.into(), act, opens: false }
}

/// What the menu shows, before it is laid out.
struct Card<'a> {
    cover: Element<'a, Message>,
    name: &'a str,
    sub: String,
    tiles: Vec<Tile>,
    lines: Vec<Line>,
}

impl<'a> Card<'a> {
    fn of(app: &'a App, menu: &'a Menu) -> Option<Self> {
        match (&menu.on, &menu.item) {
            (On::Entry(entry), _) => Some(Self::entry(app, entry)),
            (on, Some(item)) => Some(Self::item(app, on, item)),
            _ => None,
        }
    }

    fn item(app: &'a App, on: &On, item: &'a Item) -> Self {
        let tile = |icon, label, act| Tile { icon, label, act, lit: false };
        let mut tiles = Vec::new();
        if !matches!(on, On::Playing) {
            tiles.push(tile(Icon::Play, "Play", Act::Play));
        }
        tiles.push(tile(Icon::ListStart, "Play next", Act::PlayNext));
        tiles.push(match on {
            On::Queue(..) if app.queue_editable() => tile(Icon::ListX, "Remove", Act::RemoveFromQueue),
            _ => tile(Icon::ListPlus, "Queue", Act::AddToQueue),
        });
        let episode = item.uri.starts_with("spotify:episode:");
        if item.uri.starts_with("spotify:track:") {
            let liked = app.is_liked(&item.uri) == Some(true) || matches!(on, On::Row(Page::Liked, _));
            tiles.push(Tile { icon: Icon::Heart, label: if liked { "Liked" } else { "Like" }, act: Act::Like(!liked), lit: liked });
        } else if episode {
            let saved = app.episode_saved(&item.uri).unwrap_or(false);
            tiles.push(Tile { icon: if saved { Icon::CircleCheck } else { Icon::CirclePlus }, label: if saved { "Saved" } else { "Save" }, act: Act::SaveEpisode(!saved), lit: saved });
        }

        let mut lines = vec![Line::Row { icon: Icon::CirclePlus, label: "Add to playlist".into(), act: Act::SaveIn, opens: true }];
        let editable = |page: &Page| app.collection(*page).is_some_and(|c| c.editable(app.me()) && !c.liked);
        if matches!(on, On::Row(page, _) if editable(page)) {
            lines.push(line(Icon::Trash2, "Remove from this playlist", Act::RemoveFromPlaylist));
        }
        lines.push(Line::Rule);
        for (kind, label, page) in leads_to(on, item) {
            lines.push(line(placeholder_icon(kind), label, Act::Go(page)));
        }
        lines.push(line(Icon::Link, if episode { "Copy episode link" } else { "Copy song link" }, Act::CopyLink));

        let by = crate::app::mini::artists(item);
        Self {
            cover: cover(app, item.image.as_deref().map(crate::covers::thumb_url), COVER, false, if episode { Icon::Podcast } else { Icon::Music }),
            name: &item.name,
            sub: format!("{} · {by}", super::time(item.duration_ms)),
            tiles,
            lines,
        }
    }

    fn entry(app: &'a App, e: &'a Entry) -> Self {
        let mut tiles = Vec::new();
        let (what, noun) = match e.kind {
            EntryKind::Playlist => ("Go to playlist", "playlist"),
            EntryKind::Album => ("Go to album", "album"),
            EntryKind::Artist => ("Go to artist", "artist"),
            EntryKind::Show => ("Go to podcast", "podcast"),
        };
        if e.payload().is_some() {
            for (icon, label, act) in [
                (Icon::Play, "Play", Act::Play),
                (Icon::Shuffle, "Shuffle", Act::Shuffle),
                (Icon::ListStart, "Play next", Act::PlayNext),
                (Icon::ListPlus, "Queue", Act::AddToQueue),
            ] {
                tiles.push(Tile { icon, label, act, lit: false });
            }
        }
        let mut lines = Vec::new();
        if let Some(page) = e.page() {
            lines.push(line(placeholder_icon(e.kind), what, Act::Go(page)));
        }
        let mine = e.owner_id.is_some() && e.owner_id.as_deref() == app.me();
        if mine {
            lines.push(line(Icon::Pencil, "Edit details", Act::Edit));
        } else if let Some(kept) = app.kept(e) {
            let label = match (e.kind, kept) {
                (EntryKind::Artist, true) => "Unfollow",
                (EntryKind::Artist, false) => "Follow",
                (_, true) => "Remove from Your Library",
                (_, false) => "Save to Your Library",
            };
            lines.push(line(if kept { Icon::CircleCheck } else { Icon::Plus }, label, Act::Keep(!kept)));
        }
        if e.kind == EntryKind::Playlist && app.kept(e) == Some(true) {
            let pinned = app.library.pins.contains(&e.id);
            lines.push(if pinned { line(Icon::PinOff, "Unpin", Act::Pin(false)) } else { line(Icon::Pin, "Pin to the top", Act::Pin(true)) });
        }
        lines.push(line(Icon::Link, format!("Copy {noun} link"), Act::CopyLink));
        Self { cover: cover(app, e.thumb(), COVER, e.kind == EntryKind::Artist, placeholder_icon(e.kind)), name: &e.name, sub: e.sub.clone(), tiles, lines }
    }

    /// How tall the card is: everything in it has a set height.
    fn height(&self) -> f32 {
        let tiles = if self.tiles.is_empty() { 0.0 } else { TILE + theme::S2 };
        let lines: f32 = self.lines.iter().map(|l| if matches!(l, Line::Rule) { RULE } else { ROW }).sum();
        theme::S2 * 3.0 + COVER + theme::S1 * 2.0 + tiles + lines
    }

    fn view(self, motion: bool) -> Element<'a, Message> {
        let names = column![
            one_line(self.name).size(theme::T_LABEL).font(BOLD),
            one_line(self.sub).size(theme::T_SMALL).color(theme::dim()),
        ]
        .spacing(2)
        .width(Length::Fill)
        .clip(true);
        let head = container(row![self.cover, names].spacing(theme::S3).align_y(Alignment::Center)).padding(theme::S1);
        let mut card = column![head].spacing(theme::S2);
        if !self.tiles.is_empty() {
            card = card.push(row(self.tiles.into_iter().map(tile)).spacing(theme::S1 + 2.0));
        }
        let lines = column(self.lines.into_iter().map(|l| match l {
            Line::Row { icon: i, label, act, opens } => {
                let mut content = row![icon(i, theme::ICON_ROW, theme::dim()), one_line(label).size(theme::T_BODY).width(Length::Fill)].spacing(theme::S3).align_y(Alignment::Center);
                if opens {
                    content = content.push(icon(Icon::ChevronRight, 14.0, theme::faint()));
                }
                button(container(content).height(Length::Fill).align_y(Alignment::Center).clip(true)).width(Length::Fill).height(ROW).padding([0.0, theme::S2 + 2.0]).style(theme::bare).on_press(m(Mnu::Act(act))).into()
            }
            // The line starts where the labels do.
            Line::Rule => container(super::controls::divider()).height(RULE).center_y(RULE).padding(Padding { left: theme::S2 + 2.0 + theme::ICON_ROW + theme::S3, right: theme::S2 + 2.0, ..Padding::ZERO }).into(),
        }));
        card.push(trail(lines, motion)).into()
    }
}

fn tile<'a>(t: Tile) -> Element<'a, Message> {
    // Play is the one thing most wanted here, so it alone carries colour.
    let main = t.icon == Icon::Play;
    let color = if t.lit { theme::accent() } else { theme::on_tile(main) };
    let filled = t.lit && t.icon == Icon::Heart || main;
    let glyph = if filled { icon_filled(t.icon, theme::ICON_PLAYER, color) } else { icon(t.icon, theme::ICON_PLAYER, color) };
    let label = one_line(t.label).size(theme::T_CAPTION).font(SEMIBOLD).color(if t.lit || main { color } else { theme::tile_label() });
    button(container(column![glyph, label].spacing(theme::S1 + 1.0).align_x(Alignment::Center)).center(Length::Fill))
        .width(Length::Fill)
        .height(TILE)
        .padding(0)
        .style(theme::tile(main))
        .on_press(m(Mnu::Act(t.act)))
        .into()
}

pub fn menu(app: &App) -> Option<Element<'_, Message>> {
    let menu = app.menu.as_ref()?;
    let card = Card::of(app, menu)?;
    let height = card.height();
    let place = |at: f32, room: f32, size: f32| at.min(room - size - theme::S3).max(theme::S2);
    let (left, top) = (place(menu.at.x, app.window_size.width, WIDTH), place(menu.at.y, app.window_size.height, height));
    let card = container(card.view(app.motion_on())).padding(theme::S2).width(WIDTH);
    let card = super::floating("menu", theme::radius(), card);
    // It opens out of the point that was right-clicked.
    let card = crate::ui::grow::grow(opaque(card), menu.at, app.motion_on());
    let placed = container(card).padding(Padding { left, top, right: 0.0, bottom: 0.0 });
    let backdrop = mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(m(Mnu::Close)).on_right_press(m(Mnu::Close));
    Some(stack![backdrop, placed].into())
}
