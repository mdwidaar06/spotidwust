//! What only a Mac has: ⌘Q, a word from the system when nobody can see the
//! window any more, and its way of saying that things should move less.
use super::{send, Ext};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{define_class, msg_send, sel, AnyThread, MainThreadMarker};
use objc2_app_kit::{NSApplication, NSApplicationWillTerminateNotification, NSWindowDidChangeOcclusionStateNotification, NSWorkspace};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSNotificationName};
use std::ptr::NonNull;
use std::sync::Arc;

define_class!(
    // SAFETY: nothing is expected of a plain object's subclass.
    #[unsafe(super(NSObject))]
    #[name = "SpotidwidQuit"]
    struct Quit;

    impl Quit {
        #[unsafe(method(quitSpotidwid:))]
        fn quit(&self, _: Option<&AnyObject>) {
            send(Ext::Quit);
        }
    }
);

/// Call once the app runs, on its main thread. Everything lasts as long as the app.
pub fn attach(core: Arc<spotidwid_core::Core>) {
    let Some(main) = MainThreadMarker::new() else { return };
    watch(unsafe { NSWindowDidChangeOcclusionStateNotification }, || send(Ext::Covered));
    // Logging out and the Dock's Quit end the app at once, and nothing after
    // its loop runs: the least there is to do is done here.
    watch(unsafe { NSApplicationWillTerminateNotification }, move || {
        core.shutdown();
        crate::start::done();
    });
    // The menu's Quit would do that too. It takes the app's own way out.
    let Some(menu) = NSApplication::sharedApplication(main).mainMenu() else { return };
    for item in menu.itemArray().iter().filter_map(|top| top.submenu()).flat_map(|menu| menu.itemArray()) {
        if item.action() == Some(sel!(terminate:)) {
            // SAFETY: a plain object without anything in it.
            let quit: Retained<Quit> = unsafe { msg_send![Quit::alloc(), init] };
            // SAFETY: it has that method. The item doesn't keep it, so it's never let go.
            unsafe {
                item.setTarget(Some(&*std::mem::ManuallyDrop::new(quit)));
                item.setAction(Some(sel!(quitSpotidwid:)));
            }
        }
    }
}

fn watch(name: &NSNotificationName, tell: impl Fn() + 'static) {
    let told = RcBlock::new(move |_: NonNull<NSNotification>| tell());
    // SAFETY: the app's windows and the app itself tell on the main thread, where this was made.
    let watching = unsafe { NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(Some(name), None, None, &told) };
    std::mem::forget(watching);
}

pub fn reduces_motion() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}
