//! Media controls owned by the operating system: the Windows media overlay
//! and lock screen (System Media Transport Controls), MPRIS on Linux, Now
//! Playing on macOS. The interface tells the core what is playing (local or on
//! another Spotify Connect device), and button presses come back to the
//! interface as "media-key" events, the same as the keyboard media keys.
use serde::Deserialize;
use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
    SeekDirection,
};
use std::cell::RefCell;
use std::time::Duration;
#[cfg(windows)]
use tauri::Manager;
use tauri::{AppHandle, Emitter};

thread_local! {
    // MediaControls is not Send on every platform, so it lives on the main thread.
    static CONTROLS: RefCell<Option<MediaControls>> = const { RefCell::new(None) };
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct NowPlaying {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub cover: Option<String>,
    pub duration_ms: Option<u64>,
    pub position_ms: Option<u64>,
    pub playing: bool,
}

fn handle(app: &AppHandle, event: MediaControlEvent) {
    let action = match event {
        MediaControlEvent::Play => "play",
        MediaControlEvent::Pause => "pause",
        MediaControlEvent::Toggle => "toggle",
        MediaControlEvent::Next => "next",
        MediaControlEvent::Previous => "previous",
        MediaControlEvent::Stop => "pause",
        MediaControlEvent::Seek(SeekDirection::Forward) => "forward",
        MediaControlEvent::Seek(SeekDirection::Backward) => "back",
        MediaControlEvent::SeekBy(direction, by) => {
            let sign = if matches!(direction, SeekDirection::Forward) {
                1
            } else {
                -1
            };
            let _ = app.emit("media-seek-by", sign * by.as_millis() as i64);
            return;
        }
        MediaControlEvent::SetPosition(MediaPosition(at)) => {
            let _ = app.emit("media-seek", at.as_millis() as u64);
            return;
        }
        MediaControlEvent::SetVolume(v) => {
            let _ = app.emit("media-volume", v);
            return;
        }
        MediaControlEvent::Raise => {
            crate::show_main(app);
            return;
        }
        MediaControlEvent::Quit => {
            app.exit(0);
            return;
        }
        _ => return,
    };
    let _ = app.emit("media-key", action);
}

/// Creates the controls on the main thread. Returns false when the platform
/// refuses (then the global media-key shortcuts are used instead).
pub fn init(app: &AppHandle) -> bool {
    #[cfg(windows)]
    let hwnd = match app.get_webview_window("main").and_then(|w| w.hwnd().ok()) {
        Some(hwnd) => Some(hwnd.0 as *mut std::ffi::c_void),
        None => return false,
    };
    #[cfg(not(windows))]
    let hwnd = None;
    let config = PlatformConfig {
        display_name: "Spotidwid",
        dbus_name: "spotidwid",
        hwnd,
    };
    let mut controls = match MediaControls::new(config) {
        Ok(c) => c,
        Err(e) => {
            log::warn!("media controls unavailable: {e:?}");
            return false;
        }
    };
    let handle_app = app.clone();
    if let Err(e) = controls.attach(move |event| handle(&handle_app, event)) {
        log::warn!("media controls unavailable: {e:?}");
        return false;
    }
    CONTROLS.with(|slot| *slot.borrow_mut() = Some(controls));
    true
}

pub fn update(app: &AppHandle, now: NowPlaying) {
    let _ = app.run_on_main_thread(move || {
        CONTROLS.with(|slot| {
            let mut slot = slot.borrow_mut();
            let Some(controls) = slot.as_mut() else {
                return;
            };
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
            let progress = now
                .position_ms
                .map(|ms| MediaPosition(Duration::from_millis(ms)));
            let _ = controls.set_playback(if now.playing {
                MediaPlayback::Playing { progress }
            } else {
                MediaPlayback::Paused { progress }
            });
        });
    });
}
