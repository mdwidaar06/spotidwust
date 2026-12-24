//! Cover art: downloaded once, decoded off the UI thread into RGBA at the
//! size it is shown (64 px thumbnails in lists), cached in memory.
use iced::widget::image;
use spotidwid_core::color::{pick_color, pick_colors, Rgb};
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
    map: HashMap<String, Entry>,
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
        match self.map.get(url) {
            Some(Entry::Ready(h)) => Some(h),
            _ => None,
        }
    }

    /// True when the caller should start a download for `url`.
    pub fn want(&mut self, url: &str) -> bool {
        match self.map.get(url) {
            Some(Entry::Failed(at)) if at.elapsed() >= RETRY => {}
            Some(_) => return false,
            None => {}
        }
        if self.map.len() >= MAX {
            // Simple and bounded: start over rather than track recency.
            self.map.retain(|_, e| matches!(e, Entry::Loading));
        }
        self.map.insert(url.to_string(), Entry::Loading);
        true
    }

    /// A picture made here (a new playlist cover before Spotify has it).
    pub fn put_handle(&mut self, key: String, handle: image::Handle) {
        self.map.insert(key, Entry::Ready(handle));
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
        if loaded.is_none() && matches!(self.map.get(&url), Some(Entry::Ready(_))) {
            return;
        }
        self.map.insert(url, loaded.map(|l| Entry::Ready(l.handle)).unwrap_or_else(|| Entry::Failed(Instant::now())));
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
