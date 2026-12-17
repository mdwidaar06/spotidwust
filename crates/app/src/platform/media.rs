//! The operating system's media controls: the Windows media overlay and lock
//! screen (SMTC), MPRIS on Linux, Now Playing on macOS, via souvlaki. Button
//! presses arrive on the bus like media keys.
//!
//! On Windows souvlaki needs the window's HWND, and the controls are not
//! `Send`, so they live in a thread-local on the UI thread.
use super::{send, Ext};
use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig, SeekDirection};
use std::cell::RefCell;
use std::time::Duration;

thread_local! {
    static CONTROLS: RefCell<Option<MediaControls>> = const { RefCell::new(None) };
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
    CONTROLS.with(|slot| *slot.borrow_mut() = Some(controls));
    true
}

/// Must be called on the thread that called `init` (the UI thread).
pub fn update(now: &NowPlaying) {
    CONTROLS.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(controls) = slot.as_mut() else { return };
        if now.title.is_none() {
            let _ = controls.set_playback(MediaPlayback::Stopped);
            return;
        }
        let _ = controls.set_metadata(MediaMetadata {
            title: now.title.as_deref(),
            artist: now.artist.as_deref(),
            album: now.album.as_deref(),
            cover_url: now.cover.as_deref(),
            duration: now.duration_ms.map(Duration::from_millis),
        });
        let progress = now.position_ms.map(|ms| MediaPosition(Duration::from_millis(ms)));
        let _ = controls.set_playback(if now.playing { MediaPlayback::Playing { progress } } else { MediaPlayback::Paused { progress } });
    });
}
