//! The play queue, owned by Spotidwid so every part of it can be edited:
//! drag to reorder, remove, play next, move between "Next in queue" and the
//! rest of the playlist or album. Mirrors how Spotify's own queue behaves.
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_UID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    /// Unique per queue entry, so the same song can appear twice.
    #[serde(default)]
    pub uid: u64,
    pub uri: String,
    pub name: String,
    #[serde(default)]
    pub artists: Vec<Named>,
    #[serde(default)]
    pub album: Option<Named>,
    /// Podcast episodes carry their show here instead of artists and album.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show: Option<Named>,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub duration_ms: u32,
    #[serde(default)]
    pub explicit: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Named {
    pub id: String,
    pub name: String,
}

impl Item {
    pub fn fresh(mut self) -> Self {
        self.uid = NEXT_UID.fetch_add(1, Ordering::Relaxed);
        self
    }
    pub fn track_id(&self) -> &str {
        self.uri.rsplit(':').next().unwrap_or("")
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    #[default]
    Off,
    Context,
    Track,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum List {
    /// "Next in queue": songs you added, played before the rest.
    Queue,
    /// "Next from": the rest of the playlist, album or list you started.
    Context,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub current: Option<Item>,
    pub queue: Vec<Item>,
    pub upcoming: Vec<Item>,
    pub history: Vec<Item>,
    pub context_name: Option<String>,
    pub context_uri: Option<String>,
    pub shuffle: bool,
    pub repeat: Repeat,
}

#[derive(Default)]
pub struct Queue {
    /// The list you started from, in play order (shuffled when shuffle is on).
    context: Vec<Item>,
    /// The original order, to return to when shuffle is turned off.
    original: Vec<Item>,
    /// Position of the current song in `context`, when it came from there.
    position: Option<usize>,
    /// Songs added with "Add to queue", played before the rest of the context.
    user: Vec<Item>,
    current: Option<Item>,
    history: Vec<Item>,
    pub shuffle: bool,
    pub repeat: Repeat,
    context_name: Option<String>,
    context_uri: Option<String>,
}

impl Queue {
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            current: self.current.clone(),
            queue: self.user.clone(),
            upcoming: self.upcoming().to_vec(),
            history: self.history.iter().rev().take(50).cloned().collect(),
            context_name: self.context_name.clone(),
            context_uri: self.context_uri.clone(),
            shuffle: self.shuffle,
            repeat: self.repeat,
        }
    }

    fn upcoming(&self) -> &[Item] {
        match self.position {
            Some(p) if p < self.context.len() => &self.context[p + 1..],
            Some(_) => &[],
            None => &self.context[..],
        }
    }

    fn upcoming_start(&self) -> usize {
        self.position.map(|p| p + 1).unwrap_or(0)
    }

    pub fn current(&self) -> Option<&Item> {
        self.current.as_ref()
    }

    /// Start playing a list at `start`. Returns the song to load.
    pub fn play_context(&mut self, items: Vec<Item>, start: usize, name: Option<String>, uri: Option<String>) -> Option<Item> {
        let items: Vec<Item> = items.into_iter().map(Item::fresh).collect();
        if items.is_empty() {
            return None;
        }
        let start = start.min(items.len() - 1);
        if let Some(current) = self.current.take() {
            self.history.push(current);
        }
        self.original = items.clone();
        self.context = items;
        self.context_name = name;
        self.context_uri = uri;
        self.position = Some(start);
        if self.shuffle {
            self.shuffle_upcoming(true);
        }
        self.current = self.context.get(start).cloned();
        self.current.clone()
    }

    fn shuffle_upcoming(&mut self, keep_current_first: bool) {
        let Some(p) = self.position else { return };
        if keep_current_first && p != 0 {
            // Move the chosen song to the front so the shuffle covers everything else.
            let chosen = self.context.remove(p);
            self.context.insert(0, chosen);
            self.position = Some(0);
        }
        let start = self.upcoming_start();
        self.context[start..].shuffle(&mut rand::thread_rng());
    }

    pub fn set_shuffle(&mut self, on: bool) {
        if on == self.shuffle {
            return;
        }
        self.shuffle = on;
        if on {
            self.shuffle_upcoming(true);
        } else if let Some(current) = &self.current {
            // Back to the original order, continuing after the current song.
            let index = self.original.iter().position(|i| i.uid == current.uid);
            self.context = self.original.clone();
            self.position = index.or(self.position.map(|_| 0));
        }
    }

    pub fn add(&mut self, items: Vec<Item>) {
        self.user.extend(items.into_iter().map(Item::fresh));
    }

    pub fn play_next(&mut self, items: Vec<Item>) {
        let fresh: Vec<Item> = items.into_iter().map(Item::fresh).collect();
        self.user.splice(0..0, fresh);
    }

    pub fn clear_queue(&mut self) {
        self.user.clear();
    }

    /// Move an entry. `from` and `to` index into the visible list
    /// (`queue` or `upcoming`). Moving between lists is allowed.
    pub fn move_item(&mut self, from_list: List, from: usize, to_list: List, to: usize) -> bool {
        let start = self.upcoming_start();
        let item = match from_list {
            List::Queue if from < self.user.len() => self.user.remove(from),
            List::Context if start + from < self.context.len() => {
                let item = self.context.remove(start + from);
                self.original.retain(|i| i.uid != item.uid);
                item
            }
            _ => return false,
        };
        match to_list {
            List::Queue => {
                let to = to.min(self.user.len());
                self.user.insert(to, item);
            }
            List::Context => {
                let at = (start + to).min(self.context.len());
                // Keep the original order roughly in step for un-shuffling.
                let anchor = self.context.get(at).map(|i| i.uid);
                let orig_at = anchor
                    .and_then(|uid| self.original.iter().position(|i| i.uid == uid))
                    .unwrap_or(self.original.len());
                self.original.insert(orig_at, item.clone());
                self.context.insert(at, item);
            }
        }
        true
    }

    pub fn remove(&mut self, list: List, index: usize) -> bool {
        match list {
            List::Queue if index < self.user.len() => {
                self.user.remove(index);
                true
            }
            List::Context => {
                let at = self.upcoming_start() + index;
                if at < self.context.len() {
                    let item = self.context.remove(at);
                    self.original.retain(|i| i.uid != item.uid);
                    true
                } else {
                    false
                }
            }
            _ => false,
        }
    }

    /// Jump to an entry in one of the lists.
    pub fn jump(&mut self, list: List, index: usize) -> Option<Item> {
        match list {
            List::Queue => {
                if index >= self.user.len() {
                    return None;
                }
                let item = self.user.remove(index);
                self.user.drain(..index);
                self.advance_to(item)
            }
            List::Context => {
                let at = self.upcoming_start() + index;
                if at >= self.context.len() {
                    return None;
                }
                if let Some(current) = self.current.take() {
                    self.history.push(current);
                }
                self.position = Some(at);
                self.current = self.context.get(at).cloned();
                self.current.clone()
            }
        }
    }

    fn advance_to(&mut self, item: Item) -> Option<Item> {
        if let Some(current) = self.current.take() {
            self.history.push(current);
        }
        self.current = Some(item);
        self.current.clone()
    }

    /// The song after this one, or None at the end. `auto` is true when the
    /// previous song finished on its own (repeat-one then replays it).
    pub fn next(&mut self, auto: bool) -> Option<Item> {
        if auto && self.repeat == Repeat::Track {
            return self.current.clone();
        }
        if !self.user.is_empty() {
            let item = self.user.remove(0);
            return self.advance_to(item);
        }
        let next = self.upcoming_start();
        if next < self.context.len() {
            if let Some(current) = self.current.take() {
                self.history.push(current);
            }
            self.position = Some(next);
            self.current = self.context.get(next).cloned();
            return self.current.clone();
        }
        if self.repeat != Repeat::Off && !self.context.is_empty() {
            if self.shuffle {
                self.context.shuffle(&mut rand::thread_rng());
            }
            if let Some(current) = self.current.take() {
                self.history.push(current);
            }
            self.position = Some(0);
            self.current = self.context.first().cloned();
            return self.current.clone();
        }
        None
    }

    pub fn peek_next(&self) -> Option<&Item> {
        if self.repeat == Repeat::Track {
            return self.current.as_ref();
        }
        self.user
            .first()
            .or_else(|| self.context.get(self.upcoming_start()))
            .or_else(|| if self.repeat == Repeat::Context { self.context.first() } else { None })
    }

    pub fn previous(&mut self) -> Option<Item> {
        if let Some(p) = self.position {
            if p > 0 {
                let current_from_context = self
                    .current
                    .as_ref()
                    .map(|c| self.context.get(p).map(|i| i.uid) == Some(c.uid))
                    .unwrap_or(false);
                let target = if current_from_context { p - 1 } else { p };
                self.position = Some(target);
                if let Some(current) = self.current.take() {
                    if !current_from_context {
                        self.user.insert(0, current);
                    }
                }
                self.current = self.context.get(target).cloned();
                return self.current.clone();
            }
        }
        let previous = self.history.pop()?;
        if let Some(current) = self.current.take() {
            self.user.insert(0, current);
        }
        self.current = Some(previous);
        self.current.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(n: &str) -> Item {
        Item { uid: 0, uri: format!("spotify:track:{n}"), name: n.into(), artists: vec![], album: None, show: None, image: None, duration_ms: 1000, explicit: false }
    }

    #[test]
    fn queue_plays_before_context_and_reorders() {
        let mut q = Queue::default();
        q.play_context(vec![item("a"), item("b"), item("c")], 0, None, None);
        q.add(vec![item("x"), item("y")]);
        assert!(q.move_item(List::Queue, 1, List::Queue, 0));
        assert_eq!(q.next(true).unwrap().name, "y");
        assert_eq!(q.next(true).unwrap().name, "x");
        assert_eq!(q.next(true).unwrap().name, "b");
        assert!(q.move_item(List::Context, 0, List::Queue, 0));
        assert_eq!(q.next(true).unwrap().name, "c");
        assert!(q.next(true).is_none());
    }

    #[test]
    fn previous_and_repeat() {
        let mut q = Queue::default();
        q.play_context(vec![item("a"), item("b")], 0, None, None);
        q.next(true);
        assert_eq!(q.previous().unwrap().name, "a");
        q.repeat = Repeat::Context;
        q.next(true);
        assert_eq!(q.next(true).unwrap().name, "a");
        q.repeat = Repeat::Track;
        assert_eq!(q.next(true).unwrap().name, "a");
    }

    #[test]
    fn shuffle_keeps_everything() {
        let mut q = Queue::default();
        let items: Vec<Item> = (0..20).map(|i| item(&i.to_string())).collect();
        q.play_context(items, 5, None, None);
        q.set_shuffle(true);
        assert_eq!(q.current().unwrap().name, "5");
        assert_eq!(q.snapshot().upcoming.len(), 19);
        q.set_shuffle(false);
        assert_eq!(q.snapshot().upcoming.first().unwrap().name, "6");
    }
}
