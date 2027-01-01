//! Designs people keep: everything a theme sets, and the colours, under a name
//! of their own and in folders they make. The themes that come with Spotidwid
//! lie in folders too, so that a few are shown at a time.
use crate::prefs::{ColorSource, Prefs, Styles, PRESETS};
use serde::{Deserialize, Serialize};

/// The most that are kept, and the longest a name gets.
pub const MOST: usize = 100;
pub const FOLDERS_MOST: usize = 24;
pub const NAME: usize = 28;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Saved {
    /// Tells it from the others, whatever it is called.
    pub id: u32,
    pub name: String,
    /// The folder it's in; none: just among yours.
    pub folder: Option<u32>,
    pub styles: Styles,
    pub source: ColorSource,
    pub color: String,
    pub palette: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Folder {
    pub id: u32,
    pub name: String,
}

/// A folder of themes to look into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shelf {
    /// One of `BUILT_IN`.
    BuiltIn(usize),
    /// What's saved and in no folder, and the mix in use.
    Yours,
    /// A folder of one's own, by its id.
    Own(u32),
}

/// The folders of the themes that come with Spotidwid, by the themes' names.
pub const BUILT_IN: [(&str, &[&str]); 4] = [
    ("Everyday", &["Liquid Glass", "Acrylic", "Material", "Clean", "Frost"]),
    ("Calm", &["Calm Glass", "Calm Material", "Plain", "Still", "Midnight", "Space"]),
    ("Colourful", &["Aurora", "Neon", "Festival", "Bubbles"]),
    ("Retro", &["Arcade", "Squares", "Vinyl", "Terminal", "Stage"]),
];

/// The first of "My design", "My design 2" and so on that isn't taken.
fn free(name: &str, taken: impl Fn(&str) -> bool) -> String {
    (1..).map(|n| if n == 1 { name.to_string() } else { format!("{name} {n}") }).find(|name| !taken(name)).unwrap_or_default()
}

fn next_id(ids: impl Iterator<Item = u32>) -> u32 {
    ids.max().map_or(1, |id| id.wrapping_add(1))
}

pub fn named(text: &str) -> String {
    text.chars().take(NAME).collect()
}

impl Prefs {
    /// How it looks right now, as a design.
    fn as_design(&self) -> Saved {
        Saved { styles: self.styles(), source: self.color_source, color: self.custom_color.clone(), palette: self.palette.clone(), ..Saved::default() }
    }

    /// Whether it looks as `design` says. Only colours that show count.
    pub fn looks_like(&self, design: &Saved) -> bool {
        let same = match self.color_source {
            ColorSource::Custom => self.custom_color == design.color,
            ColorSource::Palette => self.palette == design.palette,
            _ => true,
        };
        self.styles() == design.styles && self.color_source == design.source && same
    }

    /// The saved design in use.
    pub fn design_in_use(&self) -> Option<&Saved> {
        self.designs.iter().find(|d| self.looks_like(d))
    }

    /// Where the theme or design in use is.
    pub fn shelf_in_use(&self) -> Shelf {
        if let Some(design) = self.design_in_use() {
            return design.folder.map_or(Shelf::Yours, Shelf::Own);
        }
        let name = self.styles().preset().map(|i| PRESETS[i].name);
        name.and_then(|name| BUILT_IN.iter().position(|(_, names)| names.contains(&name))).map_or(Shelf::Yours, Shelf::BuiltIn)
    }

    /// Saves how it looks now, in `folder`. None: there's no room for more.
    pub fn save_design(&mut self, folder: Option<u32>) -> Option<u32> {
        if self.designs.len() >= MOST {
            return None;
        }
        let id = next_id(self.designs.iter().map(|d| d.id));
        let name = free("My design", |name| self.designs.iter().any(|d| d.name == name));
        let folder = folder.filter(|id| self.design_folders.iter().any(|f| f.id == *id));
        self.designs.push(Saved { id, name, folder, ..self.as_design() });
        Some(id)
    }

    /// Makes it look as the design `id` does.
    pub fn use_design(&mut self, id: u32) {
        let Some(design) = self.designs.iter().find(|d| d.id == id).cloned() else { return };
        self.keep_mix();
        self.set_styles(design.styles);
        (self.color_source, self.custom_color, self.palette) = (design.source, design.color, design.palette);
    }

    /// The design `id` is how it looks now, from here on.
    pub fn update_design(&mut self, id: u32) {
        let now = self.as_design();
        if let Some(design) = self.designs.iter_mut().find(|d| d.id == id) {
            *design = Saved { id, name: std::mem::take(&mut design.name), folder: design.folder, ..now };
        }
    }

    pub fn add_folder(&mut self) -> Option<u32> {
        if self.design_folders.len() >= FOLDERS_MOST {
            return None;
        }
        let id = next_id(self.design_folders.iter().map(|f| f.id));
        let name = free("My folder", |name| self.design_folders.iter().any(|f| f.name == name));
        self.design_folders.push(Folder { id, name });
        Some(id)
    }

    /// Deletes a folder. What's in it stays, among yours.
    pub fn delete_folder(&mut self, id: u32) {
        self.design_folders.retain(|f| f.id != id);
        for design in self.designs.iter_mut().filter(|d| d.folder == Some(id)) {
            design.folder = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prefs::Corners;

    #[test]
    fn every_theme_is_in_one_folder() {
        for preset in &PRESETS {
            assert_eq!(BUILT_IN.iter().flat_map(|(_, names)| *names).filter(|name| **name == preset.name).count(), 1, "{}", preset.name);
        }
        assert_eq!(BUILT_IN.iter().map(|(_, names)| names.len()).sum::<usize>(), PRESETS.len());
    }

    #[test]
    fn a_design_is_saved_moved_changed_and_comes_back() {
        let mut p = Prefs { corners: Corners::Square, color_source: ColorSource::Custom, custom_color: "#123456".into(), ..Prefs::default() };
        let folder = p.add_folder().unwrap();
        let id = p.save_design(Some(folder)).unwrap();
        assert_eq!((p.shelf_in_use(), p.designs[0].name.as_str()), (Shelf::Own(folder), "My design"));
        // Another theme and colour, and back.
        p.set_styles(PRESETS[3].styles);
        p.color_source = ColorSource::Album;
        assert_eq!((p.design_in_use(), p.shelf_in_use()), (None, Shelf::BuiltIn(0)));
        p.use_design(id);
        assert!(p.corners == Corners::Square && p.custom_color == "#123456" && p.color_source == ColorSource::Custom);
        // Changed, it isn't that one any more until it's saved.
        p.corners = Corners::Standard;
        assert!(p.design_in_use().is_none());
        p.update_design(id);
        assert_eq!(p.design_in_use().map(|d| (d.id, d.folder)), Some((id, Some(folder))));
        // It's all there after a restart.
        let mut ui = serde_json::Value::Null;
        p.store(&mut ui);
        let mut p = Prefs::from_ui(&ui);
        assert_eq!((p.designs.len(), p.design_folders.len()), (1, 1));
        // Without its folder it's still there.
        p.delete_folder(folder);
        assert_eq!(p.shelf_in_use(), Shelf::Yours);
        assert_eq!(p.save_design(Some(folder)).map(|_| (p.designs[1].folder, p.designs[1].name.clone())), Some((None, "My design 2".into())));
        // Kept as a mix it would be there twice.
        p.mine = None;
        p.keep_mix();
        assert!(p.mine.is_none());
    }

    #[test]
    fn there_is_an_end_to_them() {
        let mut p = Prefs::default();
        while p.save_design(None).is_some() {}
        while p.add_folder().is_some() {}
        assert_eq!((p.designs.len(), p.design_folders.len()), (MOST, FOLDERS_MOST));
    }
}
