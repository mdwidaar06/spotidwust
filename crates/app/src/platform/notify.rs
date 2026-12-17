//! A system notification when the song changes while the window is hidden.
pub fn song(title: &str, artist: &str) {
    let title = title.to_string();
    let artist = artist.to_string();
    // Showing a notification can block on D-Bus; keep it off the UI thread.
    std::thread::spawn(move || {
        let _ = notify_rust::Notification::new().appname("Spotidwid").summary(&title).body(&artist).show();
    });
}
