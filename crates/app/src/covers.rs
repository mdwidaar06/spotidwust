//! Cover art: downloaded once, decoded off the UI thread into RGBA at the
//! size it is shown (64 px thumbnails in lists), cached in memory. The ones
//! not looked at for longest go first when there are too many.
use iced::widget::image;
use spotidwid_core::color::{pick_color, pick_colors, Rgb};
use std::cell::Cell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub enum Entry {
    Loading,
    Ready(image::Handle),
    Failed(Instant),
}

/// How long to leave a cover alone after its download failed.
const RETRY: Duration = Duration::from_secs(20);

#[derive(Default)]
pub struct Covers {
    map: HashMap<String, (Entry, Cell<u64>)>,
    /// Counts the looks at them: each entry has the number of its last.
    looks: Cell<u64>,
    colors: HashMap<String, Rgb>,
}

#[derive(Debug, Clone)]
pub struct Loaded {
    pub handle: image::Handle,
    pub color: Option<Rgb>,
    /// The cover's own distinct colours (up to three, strongest first), for
    /// the moving gradient behind the window.
    pub colors: Vec<Rgb>,
}

const MAX: usize = 600;
/// The most memory they take together. A big one is 1.6 MB, a thumbnail 16 KB.
const MOST_BYTES: usize = 64 << 20;

/// The size covers are fetched at for lists, the player bar and the queue.
pub const THUMB_PX: u32 = 64;

/// The address of a cover's list thumbnail.
pub fn thumb_url(url: &str) -> String {
    spotidwid_core::web::thumb(url, THUMB_PX)
}

impl Covers {
    /// A cover's list thumbnail, once it has loaded.
    pub fn thumb(&self, url: Option<&str>) -> Option<image::Handle> {
        self.get(&thumb_url(url?)).cloned()
    }

    pub fn get(&self, url: &str) -> Option<&image::Handle> {
        let (entry, looked) = self.map.get(url)?;
        looked.set(self.look());
        match entry {
            Entry::Ready(h) => Some(h),
            _ => None,
        }
    }

    fn look(&self) -> u64 {
        self.looks.set(self.looks.get() + 1);
        self.looks.get()
    }

    fn insert(&mut self, url: String, entry: Entry) {
        let looked = Cell::new(self.look());
        self.map.insert(url, (entry, looked));
    }

    /// Makes room when there are too many: the quarter that nobody has looked
    /// at for longest goes, so what is on screen stays.
    fn make_room(&mut self) {
        let bytes = |entry: &Entry| match entry {
            Entry::Ready(image::Handle::Rgba { pixels, .. }) => pixels.len(),
            _ => 0,
        };
        let mut held: usize = self.map.values().map(|(entry, _)| bytes(entry)).sum();
        if self.map.len() < MAX && held < MOST_BYTES {
            return;
        }
        let mut old: Vec<(u64, String)> = self.map.iter().filter(|(_, (entry, _))| !matches!(entry, Entry::Loading)).map(|(url, (_, looked))| (looked.get(), url.clone())).collect();
        old.sort_unstable();
        for (_, url) in old {
            if self.map.len() <= MAX / 4 * 3 && held <= MOST_BYTES / 4 * 3 {
                break;
            }
            if let Some((entry, _)) = self.map.remove(&url) {
                held -= bytes(&entry);
            }
        }
    }

    /// True when the caller should start a download for `url`.
    pub fn want(&mut self, url: &str) -> bool {
        match self.map.get(url) {
            Some((Entry::Failed(at), _)) if at.elapsed() >= RETRY => {}
            Some((_, looked)) => {
                looked.set(self.look());
                return false;
            }
            None => {}
        }
        self.make_room();
        self.insert(url.to_string(), Entry::Loading);
        true
    }

    /// A picture made here (a new playlist cover before Spotify has it).
    pub fn put_handle(&mut self, key: String, handle: image::Handle) {
        self.insert(key, Entry::Ready(handle));
    }

    /// The strongest colour of a cover, once it has loaded.
    pub fn color(&self, url: &str) -> Option<Rgb> {
        self.colors.get(url).copied()
    }

    pub fn put(&mut self, url: String, loaded: Option<Loaded>) {
        if self.colors.len() >= MAX * 4 {
            self.colors.clear();
        }
        if let Some(color) = loaded.as_ref().and_then(|l| l.color) {
            self.colors.insert(url.clone(), color);
        }
        // One that is here stays when fetching it again fails.
        if loaded.is_none() && matches!(self.map.get(&url), Some((Entry::Ready(_), _))) {
            return;
        }
        self.insert(url, loaded.map(|l| Entry::Ready(l.handle)).unwrap_or_else(|| Entry::Failed(Instant::now())));
    }
}

/// Downloads and decodes a cover to `px` square, picking its colour on the way.
pub async fn fetch(http: reqwest::Client, url: String, px: u32) -> Option<Loaded> {
    let bytes = http.get(&url).send().await.ok()?.error_for_status().ok()?.bytes().await.ok()?;
    tokio::task::spawn_blocking(move || {
        let img = ::image::load_from_memory(&bytes).ok()?;
        let small = img.thumbnail_exact(32, 32).into_rgba8();
        let color = pick_color(small.as_raw());
        let colors = pick_colors(small.as_raw());
        let img = if img.width() > px { img.thumbnail(px, px) } else { img };
        let rgba = img.into_rgba8();
        let (w, h) = rgba.dimensions();
        Some(Loaded { handle: image::Handle::from_rgba(w, h, rgba.into_raw()), color, colors })
    })
    .await
    .ok()
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(px: u32) -> Option<Loaded> {
        Some(Loaded { handle: image::Handle::from_rgba(px, px, vec![0; (px * px * 4) as usize]), color: None, colors: vec![] })
    }

    #[test]
    fn with_too_many_covers_the_ones_on_screen_stay() {
        let mut covers = Covers::default();
        for i in 0..MAX * 2 {
            let url = i.to_string();
            assert!(covers.want(&url));
            covers.put(url, picture(1));
            // The first ones are on screen all the time.
            assert!((0..=i.min(20)).all(|i| covers.get(&i.to_string()).is_some()));
        }
        assert!(covers.map.len() <= MAX);
        assert!(covers.get(&(MAX * 2 - 1).to_string()).is_some());
        assert!(covers.want("30"), "it went, and is fetched again");
    }

    #[test]
    fn big_covers_take_only_so_much_memory() {
        let mut covers = Covers::default();
        for i in 0..200 {
            covers.want(&i.to_string());
            covers.put(i.to_string(), picture(640));
        }
        assert!(covers.map.len() * 640 * 640 * 4 <= MOST_BYTES + 640 * 640 * 4, "{}", covers.map.len());
    }
}
