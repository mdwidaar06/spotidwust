//! The song that played last comes back, paused where it was, when the app
//! opens again. The built-in player takes it over with its queue. Soloist
//! can't be given one, so it's shown here until Play starts it there.
use super::controls::remote_play_body;
use super::engine::{Eng, Engine};
use super::{App, Message};
use iced::Task;
use serde_json::{json, Value};
use spotidwid_core::engine::PlayerState;
use spotidwid_core::kept::Kept;
use spotidwid_core::Transport;
use std::time::Instant;

/// In what a device is asked to play: what else to play if it can't.
pub const OTHERWISE: &str = "otherwise";

/// What to ask Soloist for: the playlist or album from this song on. A song
/// added by hand isn't in it, so then the songs one by one.
fn body(kept: &Kept) -> Option<Value> {
    let q = kept.queue.snapshot();
    let uris: Vec<String> = q.current.iter().chain(&q.queue).chain(&q.upcoming).map(|i| i.uri.clone()).collect();
    if uris.is_empty() {
        return None;
    }
    let mut songs = remote_play_body(&uris, 0, None);
    songs["position_ms"] = json!(kept.position_ms);
    // Songs added to the queue would be missing from the list itself.
    if q.context_uri.is_none() || !q.queue.is_empty() {
        return Some(songs);
    }
    let mut list = remote_play_body(&uris, 0, q.context_uri.as_deref());
    list["position_ms"] = json!(kept.position_ms);
    list[OTHERWISE] = songs;
    Some(list)
}

impl App {
    /// At the start: what played when the app was closed.
    pub(super) fn show_last_song(&mut self) -> Task<Message> {
        if self.demo {
            return Task::none();
        }
        let Some((state, queue)) = self.core.last_song() else { return Task::none() };
        if self.engine.engine == Engine::Soloist {
            self.last = self.core.kept();
        }
        self.queue = queue;
        let old = self.follow_player(state);
        Task::batch([self.after_player_change(&old), self.queue_covers()])
    }

    /// Soloist reports nothing at first: the song from last time stays until it plays one.
    pub(super) fn or_last_song(&mut self, state: PlayerState) -> PlayerState {
        if state.item.is_some() {
            self.last = None;
        }
        match &self.last {
            Some(last) => PlayerState { item: last.queue.current().cloned(), position_ms: last.position_ms, playing: false, buffering: false, ..state },
            None => state,
        }
    }

    /// Goes on with the song from last time in Soloist (None: there's none, or
    /// this isn't about it).
    pub(super) fn go_on_with_last(&mut self, action: Transport) -> Option<Task<Message>> {
        let here = self.ctl.devices.remote.is_none() || self.on_soloist();
        if self.engine.engine != Engine::Soloist || !here || self.player.playing {
            return None;
        }
        let last = self.last.as_mut()?;
        match action {
            Transport::Toggle | Transport::Play => {}
            Transport::Next => last.position_ms = last.queue.next(false).map_or(last.position_ms, |_| 0),
            Transport::Previous => {
                last.queue.previous();
                last.position_ms = 0;
            }
            Transport::Seek(ms) => {
                last.position_ms = ms;
                return Some(Task::none());
            }
            _ => return None,
        }
        let body = body(last)?;
        let item = last.queue.current().cloned();
        let at = last.position_ms;
        let Some(device) = self.engine.bound.clone() else {
            // As soon as Soloist is there.
            return Some(Task::done(Eng::Hold(body).into()));
        };
        let state = PlayerState { item, position_ms: at, playing: true, buffering: true, ..self.player.clone() };
        let old = std::mem::replace(&mut self.player, state);
        self.anchor = Instant::now();
        Some(Task::batch([self.after_player_change(&old), self.play_there(device.id, body)]))
    }

    /// Whose song to keep for the next start: Soloist's, with it, or the
    /// built-in player's. None: another device's, or nothing new.
    pub(super) fn song_to_keep(&self) -> Option<Option<Kept>> {
        let item = self.player.item.clone()?;
        if self.demo || self.last.is_some() {
            return None;
        }
        if self.on_soloist() {
            let queue = spotidwid_core::queue::Snapshot { shuffle: self.player.shuffle, repeat: self.player.repeat, ..self.queue.clone() };
            return Some(Some(Kept::shown(item, &queue, self.position_ms())));
        }
        (self.ctl.devices.remote.is_none() && self.engine.engine == Engine::BuiltIn).then_some(None)
    }

    /// Keeps the song for the next start, off the interface's thread.
    pub(super) fn keep_song(&self) -> Task<Message> {
        let Some(soloists) = self.song_to_keep() else { return Task::none() };
        let core = self.core.clone();
        Task::future(async move { tokio::task::spawn_blocking(move || core.keep_song(soloists)).await }).discard()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use spotidwid_core::queue::{Item, Snapshot};

    fn song(name: &str) -> Item {
        Item { uri: format!("spotify:track:{name}"), name: name.into(), ..Item::default() }
    }

    #[test]
    fn soloist_goes_on_in_the_list_and_else_with_the_songs() {
        let next = Snapshot { upcoming: vec![song("b"), song("")], context_uri: Some("spotify:album:x".into()), ..Snapshot::default() };
        let list = body(&Kept::shown(song("a"), &next, 5000)).unwrap();
        assert_eq!(list["context_uri"], "spotify:album:x");
        assert_eq!((&list["offset"]["uri"], &list["position_ms"]), (&json!("spotify:track:a"), &json!(5000)));
        assert_eq!(list[OTHERWISE], json!({ "uris": ["spotify:track:a", "spotify:track:b"], "position_ms": 5000 }));
        // One added by hand comes first.
        let added = Snapshot { queue: vec![song("c")], ..next };
        let songs = body(&Kept::shown(song("a"), &added, 0)).unwrap();
        assert_eq!(songs, json!({ "uris": ["spotify:track:a", "spotify:track:c", "spotify:track:b"], "position_ms": 0 }));
    }
}
