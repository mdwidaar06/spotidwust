//! The operating system's media controls: the Windows media overlay and lock
//! screen (SMTC), MPRIS on Linux, Now Playing on macOS, via souvlaki. Button
//! presses arrive on the bus like media keys.
//!
//! On Windows souvlaki needs the window's HWND, and the controls are not
//! `Send`, so they live in a thread-local on the UI thread.
use super::{send, Ext};
use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig, SeekDirection};
use std::cell::RefCell;
use std::time::{Duration, Instant};

/// The system counts the time by itself, more or less: it's told where the
/// song is again this often.
const AGAIN: Duration = Duration::from_secs(5);

/// The controls, what they show, and since when.
struct Shown {
    controls: MediaControls,
    now: NowPlaying,
    at: Option<Instant>,
}

thread_local! {
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NowPlaying {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub cover: Option<String>,
    pub duration_ms: Option<u64>,
    pub position_ms: Option<u64>,
    pub playing: bool,
}

impl NowPlaying {
    fn same_song(&self, other: &NowPlaying) -> bool {
        let song = |n: &NowPlaying| NowPlaying { position_ms: None, playing: false, ..n.clone() };
        song(self) == song(other)
    }

    /// The same song goes on from `shown`, which was `since` ago.
    fn goes_on(&self, shown: &NowPlaying, since: Duration) -> bool {
        let passed = if shown.playing { since.as_millis() as u64 } else { 0 };
        let expected = shown.position_ms.map(|ms| ms + passed);
        let near = match (self.position_ms, expected) {
            (Some(a), Some(b)) => a.abs_diff(b) < 1000,
            (a, b) => a == b,
        };
        self.playing == shown.playing && near && (!self.playing || since < AGAIN)
    }
}

fn handle(event: MediaControlEvent) {
    send(match event {
        MediaControlEvent::Play => Ext::Play,
        MediaControlEvent::Pause | MediaControlEvent::Stop => Ext::Pause,
        MediaControlEvent::Toggle => Ext::Toggle,
        MediaControlEvent::Next => Ext::Next,
        MediaControlEvent::Previous => Ext::Previous,
        MediaControlEvent::Seek(SeekDirection::Forward) => Ext::SeekBy(10_000),
        MediaControlEvent::Seek(SeekDirection::Backward) => Ext::SeekBy(-10_000),
        MediaControlEvent::SeekBy(direction, by) => {
            let ms = by.as_millis() as i64;
            Ext::SeekBy(if matches!(direction, SeekDirection::Forward) { ms } else { -ms })
        }
        MediaControlEvent::SetPosition(MediaPosition(at)) => Ext::SeekTo(at.as_millis() as u64),
        MediaControlEvent::SetVolume(v) => Ext::Volume(v),
        MediaControlEvent::Raise => Ext::Show,
        MediaControlEvent::Quit => Ext::Quit,
        _ => return,
    });
}

/// Creates the controls. `hwnd` is required on Windows. Returns false when
/// the platform refuses (then the global media keys are used instead).
pub fn init(hwnd: Option<*mut std::ffi::c_void>) -> bool {
    if cfg!(windows) && hwnd.is_none() {
        return false;
    }
    let config = PlatformConfig { display_name: "Spotidwid", dbus_name: "spotidwid", hwnd };
    let mut controls = match MediaControls::new(config) {
        Ok(c) => c,
        Err(e) => {
            log::warn!("media controls unavailable: {e:?}");
            return false;
        }
    };
    if let Err(e) = controls.attach(handle) {
        log::warn!("media controls unavailable: {e:?}");
        return false;
    }
    SHOWN.set(Some(Shown { controls, now: NowPlaying::default(), at: None }));
    true
}

/// Shows what plays now, as far as the system doesn't know it yet. Call it
/// on the thread that called `init` (the UI thread).
pub fn update(now: NowPlaying) {
    SHOWN.with_borrow_mut(|shown| {
        let Some(Shown { controls, now: before, at }) = shown.as_mut() else { return };
        let same = at.is_some() && now.same_song(before);
        if same && at.is_some_and(|at| now.goes_on(before, at.elapsed())) {
            return;
        }
        if now.title.is_none() {
            let _ = controls.set_playback(MediaPlayback::Stopped);
        } else {
            if !same {
                let _ = controls.set_metadata(MediaMetadata {
                    title: now.title.as_deref(),
                    artist: now.artist.as_deref(),
                    album: now.album.as_deref(),
                    cover_url: now.cover.as_deref(),
                    duration: now.duration_ms.map(Duration::from_millis),
                });
            }
            let progress = now.position_ms.map(|ms| MediaPosition(Duration::from_millis(ms)));
            let _ = controls.set_playback(if now.playing { MediaPlayback::Playing { progress } } else { MediaPlayback::Paused { progress } });
        }
        (*before, *at) = (now, Some(Instant::now()));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_hears_only_what_it_does_not_know() {
        let at = |ms: u64, playing: bool| NowPlaying { title: Some("Song".into()), duration_ms: Some(200_000), position_ms: Some(ms), playing, ..NowPlaying::default() };
        let second = Duration::from_secs(1);
        assert!(at(21_000, true).goes_on(&at(20_000, true), second), "it goes on by itself");
        assert!(!at(25_000, true).goes_on(&at(20_000, true), 5 * second), "after a while it's told again");
        assert!(!at(80_000, true).goes_on(&at(20_000, true), second), "a seek");
        assert!(!at(21_000, false).goes_on(&at(20_000, true), second), "a pause");
        assert!(at(21_000, false).goes_on(&at(21_000, false), 60 * second), "paused, it stays");
        assert!(at(5_000, true).same_song(&at(90_000, false)));
        assert!(!at(0, true).same_song(&NowPlaying { title: Some("Other".into()), ..at(0, true) }));
    }
}
