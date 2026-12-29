//! How Your Library is shown, in the sidebar and on its page: as rows with
//! covers, as plain text or as a grid, how large, and in what order; what's
//! pinned, and the folders the playlists are in.
use super::library::{Entry, LibSort, Rows};
use serde::{Deserialize, Serialize};
use spotidwid_core::folders::Mark;
use std::collections::HashSet;
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LibView {
    /// Nothing but the names.
    Compact,
    #[default]
    List,
    Grid,
}

impl LibView {
    pub const ALL: [LibView; 3] = [LibView::Compact, LibView::List, LibView::Grid];
    pub fn label(self) -> &'static str {
        match self {
            LibView::Compact => "Text",
            LibView::List => "List",
            LibView::Grid => "Grid",
        }
    }
}

/// How the sidebar, or the page, shows the library.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LibLook {
    #[serde(deserialize_with = "crate::prefs::known_or_default")]
    pub view: LibView,
    #[serde(deserialize_with = "crate::prefs::known_or_default")]
    pub sort: LibSort,
    /// How large each view is, 0 to 1, in the order of `LibView::ALL`.
    pub sizes: [f32; 3],
}

impl Default for LibLook {
    fn default() -> Self {
        Self { view: LibView::List, sort: LibSort::Recent, sizes: [0.3, 0.3, 0.3] }
    }
}

impl LibLook {
    pub fn size(&self) -> f32 {
        self.sizes[self.view as usize].clamp(0.0, 1.0)
    }
    pub fn set_size(&mut self, size: f32) {
        self.sizes[self.view as usize] = size.clamp(0.0, 1.0);
    }
}

/// What a grid's picture has round it: at its sides, and below for the name.
pub const TILE_PAD: f32 = 8.0;
const TILE_TEXT: f32 = 46.0;

/// The measures of a list of these: how many are side by side, how tall a
/// row of them is, and how large the covers are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cells {
    pub view: LibView,
    pub across: usize,
    pub row: f32,
    pub cover: f32,
    /// The covers alone, in the folded sidebar.
    pub bare: bool,
}

impl Cells {
    /// The folded sidebar: a column of covers.
    pub const BARE: Cells = Cells { view: LibView::List, across: 1, row: super::library::SIDEBAR_ROW_NARROW, cover: 48.0, bare: true };

    /// In a list this `width`. The page has a little more air than the sidebar.
    pub fn of(look: &LibLook, width: f32, page: bool) -> Cells {
        let size = look.size();
        let part = |least: f32, usual: f32, most: f32| {
            // The usual size is at 0.3, where it starts.
            if size < 0.3 { least + (usual - least) * size / 0.3 } else { usual + (most - usual) * (size - 0.3) / 0.7 }.round()
        };
        let of = |across, row, cover| Cells { view: look.view, across, row, cover, bare: false };
        match (look.view, page) {
            (LibView::Compact, _) => of(1, part(22.0, 30.0, 44.0), 0.0),
            (LibView::List, true) => {
                let cover = part(28.0, 40.0, 88.0);
                of(1, cover + 16.0, cover)
            }
            (LibView::List, false) => {
                let cover = part(24.0, 32.0, 64.0);
                of(1, cover + 12.0, cover)
            }
            (LibView::Grid, _) => {
                let wanted = if page { part(96.0, 148.0, 280.0) } else { part(60.0, 96.0, 220.0) };
                let across = ((width / wanted).floor() as usize).max(1);
                let cover = (width / across as f32 - TILE_PAD * 2.0).max(24.0).floor();
                of(across, cover + TILE_PAD + TILE_TEXT, cover)
            }
        }
    }

    /// The rows that `len` of these take.
    pub fn rows(&self, len: usize) -> usize {
        len.div_ceil(self.across)
    }

    /// Which of `len` are on screen, or nearly.
    pub fn window(&self, rows: &Rows, len: usize) -> Range<usize> {
        let w = rows.window(self.rows(len), self.row);
        w.start * self.across..(w.end * self.across).min(len)
    }

    /// Which one is at `x`, `y` of a list `width` wide.
    pub fn at(&self, x: f32, y: f32, width: f32) -> usize {
        let column = (x / width.max(1.0) * self.across as f32).max(0.0) as usize;
        (y / self.row).max(0.0) as usize * self.across + column.min(self.across - 1)
    }
}

/// One of the things listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    /// Liked Songs, always the first of the playlists.
    Liked,
    /// The `at`th of the list, this deep in folders.
    Entry { at: usize, depth: u8, pinned: bool },
    /// The `at`th mark, which starts a folder with so many playlists in it.
    Folder { at: usize, depth: u8, open: bool, holds: usize },
}

enum Node {
    Entry(usize),
    Folder { at: usize, inside: Vec<Node> },
}

/// The playlists as they're shown: Liked Songs, those pinned, and then the
/// others in their folders. A folder's are only listed while it's open.
pub fn lines(list: &[Entry], marks: &[Mark], pins: &[String], open: &HashSet<String>, sort: LibSort) -> Vec<Line> {
    let at_of: std::collections::HashMap<&str, usize> = list.iter().enumerate().map(|(i, e)| (e.id.as_str(), i)).collect();
    let mut placed = HashSet::new();
    let mut tree = nest(marks, &mut 0, &at_of, &mut placed);
    // New ones that Spotify's list of folders doesn't know yet.
    let mut top: Vec<Node> = (0..list.len()).filter(|i| !placed.contains(i)).map(Node::Entry).collect();
    top.append(&mut tree);
    let pinned: Vec<usize> = pins.iter().filter_map(|id| at_of.get(id.as_str()).copied()).collect();
    top.retain(|n| !matches!(n, Node::Entry(i) if pinned.contains(i)));
    let mut out = vec![Line::Liked];
    out.extend(pinned.iter().map(|&at| Line::Entry { at, depth: 0, pinned: true }));
    write(top, 0, list, marks, open, sort, &pinned, &mut out);
    out
}

fn nest(marks: &[Mark], next: &mut usize, at_of: &std::collections::HashMap<&str, usize>, placed: &mut HashSet<usize>) -> Vec<Node> {
    let mut nodes = Vec::new();
    while let Some(mark) = marks.get(*next) {
        let at = *next;
        *next += 1;
        match mark {
            Mark::Playlist(id) => {
                if let Some(&i) = at_of.get(id.as_str()).filter(|i| placed.insert(**i)) {
                    nodes.push(Node::Entry(i));
                }
            }
            Mark::Folder { .. } => nodes.push(Node::Folder { at, inside: nest(marks, next, at_of, placed) }),
            Mark::End => break,
        }
    }
    nodes
}

fn count(nodes: &[Node]) -> usize {
    nodes.iter().map(|n| if let Node::Folder { inside, .. } = n { count(inside) } else { 1 }).sum()
}

#[allow(clippy::too_many_arguments)]
fn write(mut nodes: Vec<Node>, depth: u8, list: &[Entry], marks: &[Mark], open: &HashSet<String>, sort: LibSort, pinned: &[usize], out: &mut Vec<Line>) {
    let name = |n: &Node| match n {
        Node::Entry(i) => list[*i].name.to_lowercase(),
        Node::Folder { at, .. } => folder(marks, *at).1.to_lowercase(),
    };
    match sort {
        LibSort::Recent => {}
        LibSort::Alpha => nodes.sort_by_cached_key(name),
        // Folders are nobody's: they come first.
        LibSort::Creator => nodes.sort_by_cached_key(|n| (if let Node::Entry(i) = n { list[*i].creator.to_lowercase() } else { String::new() }, name(n))),
    }
    for node in nodes {
        match node {
            Node::Entry(at) => out.push(Line::Entry { at, depth, pinned: pinned.contains(&at) }),
            Node::Folder { at, inside } => {
                let is_open = open.contains(folder(marks, at).0);
                out.push(Line::Folder { at, depth, open: is_open, holds: count(&inside) });
                if is_open {
                    write(inside, depth.saturating_add(1), list, marks, open, sort, pinned, out);
                }
            }
        }
    }
}

/// The id and the name of the folder that starts at this mark.
pub fn folder(marks: &[Mark], at: usize) -> (&str, &str) {
    match marks.get(at) {
        Some(Mark::Folder { id, name }) => (id, name),
        _ => ("", ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::library::EntryKind;

    fn entry(id: &str, creator: &str) -> Entry {
        Entry { kind: EntryKind::Playlist, id: id.into(), name: id.into(), sub: String::new(), creator: creator.into(), image: None, owner_id: None, collaborative: false, snapshot: None }
    }

    fn told(list: &[Entry], marks: &[Mark], lines: &[Line]) -> Vec<String> {
        let tell = |l: &Line| match *l {
            Line::Liked => "liked".into(),
            Line::Entry { at, depth, pinned } => format!("{}{}{}", "-".repeat(depth.into()), if pinned { "*" } else { "" }, list[at].id),
            Line::Folder { at, depth, open, holds } => format!("{}{}{}{holds}", "-".repeat(depth.into()), folder(marks, at).1, if open { "v" } else { ">" }),
        };
        lines.iter().map(tell).collect()
    }

    #[test]
    fn playlists_are_in_their_folders_and_pins_on_top() {
        let list = ["d", "b", "c", "a", "new"].map(|id| entry(id, "x"));
        let folder = |id: &str| Mark::Folder { id: id.into(), name: id.to_uppercase() };
        let p = |id: &str| Mark::Playlist(id.into());
        // "gone" isn't in the library any more.
        let marks = [p("d"), folder("f"), p("b"), folder("g"), p("c"), Mark::End, p("gone"), Mark::End, p("a")];
        let show = |pins: &[&str], open: &[&str], sort| {
            let pins: Vec<String> = pins.iter().map(|p| p.to_string()).collect();
            told(&list, &marks, &lines(&list, &marks, &pins, &open.iter().map(|o| o.to_string()).collect(), sort))
        };
        assert_eq!(show(&[], &[], LibSort::Recent), ["liked", "new", "d", "F>2", "a"]);
        assert_eq!(show(&[], &["f"], LibSort::Recent), ["liked", "new", "d", "Fv2", "-b", "-G>1", "a"]);
        // Pinned from a folder, it stays in there as well.
        assert_eq!(show(&["a", "c", "gone"], &["f", "g"], LibSort::Recent), ["liked", "*a", "*c", "new", "d", "Fv2", "-b", "-Gv1", "--*c"]);
        assert_eq!(show(&["d"], &[], LibSort::Alpha), ["liked", "*d", "a", "F>2", "new"]);
        assert_eq!(told(&list, &[], &lines(&list, &[], &[], &HashSet::new(), LibSort::Recent)), ["liked", "d", "b", "c", "a", "new"]);
        // A list cut short, or with an end too many, does no harm.
        assert_eq!(told(&list, &marks[..3], &lines(&list, &marks[..3], &[], &HashSet::new(), LibSort::Recent)).len(), 6);
    }

    #[test]
    fn the_views_start_as_large_as_they_always_were() {
        let look = LibLook::default();
        let (side, page) = (Cells::of(&look, 204.0, false), Cells::of(&look, 700.0, true));
        assert_eq!((side.row, side.cover), (44.0, 32.0));
        assert_eq!((page.row, page.cover), (super::super::library::ENTRY_HEIGHT, 40.0));
    }

    #[test]
    fn a_grid_fills_its_width() {
        let mut look = LibLook { view: LibView::Grid, ..LibLook::default() };
        let cells = Cells::of(&look, 204.0, false);
        assert_eq!((cells.across, cells.cover), (2, 86.0));
        assert_eq!((cells.rows(5), cells.window(&Rows { offset: 0.0, height: 600.0 }, 5)), (3, 0..5));
        assert_eq!([cells.at(10.0, 5.0, 204.0), cells.at(150.0, 5.0, 204.0), cells.at(300.0, cells.row + 1.0, 204.0)], [0, 1, 3]);
        look.set_size(1.0);
        assert_eq!(Cells::of(&look, 204.0, false).across, 1, "never none");
    }
}
