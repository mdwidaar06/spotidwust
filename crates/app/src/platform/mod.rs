//! Operating-system integration: single instance, tray, media overlay and
//! media keys, notifications, reduced motion, window materials. Everything
//! here reports back through one channel (`Bus`) that the app drains.
pub mod hotkeys;
pub mod media;
pub mod motion;
pub mod notify;
pub mod single;
pub mod tray;
pub mod vibrancy;

use futures::channel::mpsc::{unbounded, UnboundedReceiver, UnboundedSender};
use std::sync::OnceLock;

/// What the outside world asks of the app.
#[derive(Debug, Clone)]
pub enum Ext {
    Core(Box<spotidwid_core::Event>),
    /// Bring the window forward (second launch, tray click, media overlay).
    Show,
    Quit,
    Toggle,
    Play,
    Pause,
    Next,
    Previous,
    SeekBy(i64),
    SeekTo(u64),
    Volume(f64),
    MiniPlayer,
    /// Open or close the pop-out player.
    PopOut,
}

static BUS: OnceLock<UnboundedSender<Ext>> = OnceLock::new();

/// Creates the channel. Call once; the receiver goes to the app.
pub fn bus() -> UnboundedReceiver<Ext> {
    let (tx, rx) = unbounded();
    let _ = BUS.set(tx);
    rx
}

pub fn send(event: Ext) {
    if let Some(tx) = BUS.get() {
        let _ = tx.unbounded_send(event);
    }
}
