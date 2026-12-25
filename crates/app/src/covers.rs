//! Cover art: downloaded once, decoded off the UI thread into RGBA at the
//! size it is shown (64 px thumbnails in lists, sharp ones on cards and at the
//! top of pages), cached in memory. The ones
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
    /// How many of the screen's pixels one of the interface's takes (0: not known, so 1).
    scale: f32,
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

/// The widest a cover is shown on a card or at the top of a page, in the interface's pixels.
const CARD: f32 = 176.0;

/// The address of a cover's list thumbnail.
pub fn thumb_url(url: &str) -> String {
    spotidwid_core::web::thumb(url, THUMB_PX)
}

impl Covers {
    /// A cover's list thumbnail, once it has loaded.
    pub fn thumb(&self, url: Option<&str>) -> Option<image::Handle> {
        self.get(&thumb_url(url?)).cloned()
    }

    /// How big the screen shows the interface. True when it changed: covers
    /// already here for cards aren't sharp any more.
    pub fn set_scale(&mut self, scale: f32) -> bool {
        let before = self.card_px();
        self.scale = scale;
        self.card_px() != before
    }

    /// How many pixels a cover on a card needs to be sharp.
    pub fn card_px(&self) -> u32 {
        let scale = if self.scale > 0.0 { self.scale } else { 1.0 };
        (CARD * scale.clamp(1.0, 3.5)).ceil() as u32
    }

    /// What a card's cover is kept under. Pictures that have one address for
    /// every size (playlists, mixes, artists) keep their thumbnail apart by
    /// the part after the #, which is never sent.
    pub fn card_key(&self, url: &str) -> String {
        if url.starts_with("demo://") {
            return format!("{url}/big");
        }
        let px = self.card_px();
        format!("{}#{px}", spotidwid_core::web::thumb(url, px))
    }

    /// A cover for a card or the top of a page; its thumbnail until it's here.
    pub fn card(&self, url: &str) -> Option<&image::Handle> {
        self.get(&self.card_key(url)).or_else(|| self.get(&thumb_url(url)))
    }

    /// The colour of a card's cover, or of its thumbnail.
    pub fn card_color(&self, url: &str) -> Option<Rgb> {
        self.color(&self.card_key(url)).or_else(|| self.color(&thumb_url(url)))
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
    let bytes = http.get(url.split('#').next()?).send().await.ok()?.error_for_status().ok()?.bytes().await.ok()?;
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
    fn a_card_has_a_sharp_cover_next_to_the_rows_thumbnail() {
        let mut covers = Covers::default();
        // A mix has one address for every size: Home's rows fetched its thumbnail first.
        let mix = "https://dailymix-images.scdn.co/v2/img/x/1/en/default";
        covers.put(thumb_url(mix), picture(64));
        let wide = |h: Option<&image::Handle>| h.map(|h| if let image::Handle::Rgba { width, .. } = h { *width } else { 0 });
        assert_eq!(wide(covers.card(mix)), Some(64), "until the sharp one is here");
        let key = covers.card_key(mix);
        assert!(covers.want(&key), "the thumbnail doesn't stand in its way");
        covers.put(key, picture(covers.card_px()));
        assert_eq!((wide(covers.card(mix)), wide(covers.thumb(Some(mix)).as_ref())), (Some(176), Some(64)));
        // Albums have files of 64, 300 and 640 pixels: the one that's enough is asked for.
        let album = "https://i.scdn.co/image/ab67616d00004851abcdef";
        assert_eq!(covers.card_key(album), "https://i.scdn.co/image/ab67616d00001e02abcdef#176");
        assert!(covers.set_scale(2.0) && !covers.set_scale(2.0));
        assert_eq!(covers.card_key(album), "https://i.scdn.co/image/ab67616d0000b273abcdef#352");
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
