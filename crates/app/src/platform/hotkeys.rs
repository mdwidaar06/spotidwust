//! Global media keys through `global-hotkey`, used when the OS media overlay
//! (souvlaki) isn't available. Works while the app is in the background.
use global_hotkey::hotkey::{Code, HotKey};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

pub struct Keys {
    _manager: GlobalHotKeyManager,
}

/// Registers the media keys. Must be called on the main thread (the event
/// loop's thread) on Windows and macOS.
pub fn register() -> Option<Keys> {
    let manager = GlobalHotKeyManager::new().map_err(|e| log::warn!("global hotkeys unavailable: {e}")).ok()?;
    let keys = [
        (Code::MediaPlayPause, super::Ext::Toggle),
        (Code::MediaTrackNext, super::Ext::Next),
        (Code::MediaTrackPrevious, super::Ext::Previous),
        (Code::MediaStop, super::Ext::Pause),
    ];
    let mut ids = Vec::new();
    for (code, action) in keys {
        let key = HotKey::new(None, code);
        match manager.register(key) {
            Ok(()) => ids.push((key.id(), action)),
            Err(e) => log::warn!("media key not registered: {e}"),
        }
    }
    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
        if event.state != HotKeyState::Pressed {
            return;
        }
        if let Some((_, action)) = ids.iter().find(|(id, _)| *id == event.id) {
            super::send(action.clone());
        }
    }));
    Some(Keys { _manager: manager })
}
