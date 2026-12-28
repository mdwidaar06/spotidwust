//! The play queue, owned by Spotidwid so every part of it can be edited:
//! drag to reorder, remove, play next, move between "Next in queue" and the
//! rest of the playlist or album. Mirrors how Spotify's own queue behaves.
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_UID: AtomicU64 = AtomicU64::new(1);

/// How many songs played before this one are kept, for Previous.
const HISTORY: usize = 200;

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
        crate::web::id_of(&self.uri)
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
    /// From this one of `upcoming` on, they are similar songs after the list's end.
    pub similar: Option<usize>,
    pub shuffle: bool,
    pub repeat: Repeat,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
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
    /// The order of the next round, once it had to be known: with shuffle and
    /// repeat, every round has another one.
    #[serde(skip)]
    round: Option<Vec<Item>>,
    pub shuffle: bool,
    pub repeat: Repeat,
    context_name: Option<String>,
    context_uri: Option<String>,
    /// The songs (their uids) that came by themselves after the list's end.
    similar: HashSet<u64>,
    /// Somebody else says what comes next.
    led: bool,
}

/// What the list is called once similar songs play.
const SIMILAR: &str = "Similar songs";

/// What is asked for when a list is about to end.
pub struct Wanted {
    pub uid: u64,
    pub context: Option<String>,
    /// What played last, newest first.
    pub recent: Vec<String>,
    pub had: HashSet<String>,
}

/// How much of the list and of the history is kept for the next start.
const KEPT: usize = 500;
const KEPT_BEFORE: usize = 50;

impl Queue {
    /// This one, but of a long list only the part around the song that plays.
    pub fn kept(&self) -> Queue {
        let start = self.position.unwrap_or(0).saturating_sub(KEPT_BEFORE).min(self.context.len());
        let end = (start + KEPT).min(self.context.len());
        let context = self.context[start..end].to_vec();
        let uids: HashSet<u64> = context.iter().map(|i| i.uid).collect();
        Queue {
            original: self.original.iter().filter(|i| uids.contains(&i.uid)).cloned().collect(),
            context,
            position: self.position.map(|p| p - start),
            user: self.user.iter().take(KEPT).cloned().collect(),
            current: self.current.clone(),
            history: self.history[self.history.len().saturating_sub(KEPT_BEFORE)..].to_vec(),
            round: None,
            shuffle: self.shuffle,
            repeat: self.repeat,
            context_name: self.context_name.clone(),
            context_uri: self.context_uri.clone(),
            similar: self.similar.intersection(&uids).copied().collect(),
            led: self.led,
        }
    }

    /// One made of what is shown of another player's.
    pub fn shown(current: Item, next: &Snapshot) -> Queue {
        let named = |items: &[Item]| items.iter().filter(|i| !i.name.is_empty()).cloned().collect::<Vec<_>>();
        let context: Vec<Item> = std::iter::once(current.clone()).chain(named(&next.upcoming)).map(Item::fresh).collect();
        let whole = Queue {
            current: context.first().cloned(),
            original: context.clone(),
            context,
            position: Some(0),
            user: named(&next.queue).into_iter().map(Item::fresh).collect(),
            history: Vec::new(),
            round: None,
            shuffle: next.shuffle,
            repeat: next.repeat,
            context_name: next.context_name.clone(),
            context_uri: next.context_uri.clone(),
            similar: HashSet::new(),
            led: false,
        };
        whole.kept()
    }

    /// New entries get other uids than the ones in here, which come from an earlier run.
    pub fn claim_uids(&self) {
        let lists = [&self.context, &self.original, &self.user, &self.history];
        let last = lists.into_iter().flatten().chain(&self.current).map(|i| i.uid).max().unwrap_or(0);
        NEXT_UID.fetch_max(last.saturating_add(1), Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            current: self.current.clone(),
            queue: self.user.clone(),
            upcoming: self.upcoming().to_vec(),
            history: self.history.iter().rev().take(50).cloned().collect(),
            context_name: if self.on_similar() { Some(SIMILAR.into()) } else { self.context_name.clone() },
            context_uri: self.context_uri().map(Into::into),
            similar: self.upcoming().iter().position(|i| self.similar.contains(&i.uid)),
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

    /// The list that plays, if Spotify knows it.
    pub fn context_uri(&self) -> Option<&str> {
        self.context_uri.as_deref().filter(|_| !self.on_similar())
    }

    /// The song that plays came by itself after the list's end.
    fn on_similar(&self) -> bool {
        self.current.as_ref().is_some_and(|i| self.similar.contains(&i.uid))
    }

    /// The song that plays, if it's the last one and similar ones could follow
    /// it: what to go by for them, and every song they shouldn't be.
    pub fn wants_similar(&self) -> Option<Wanted> {
        let last = self.current.as_ref().filter(|i| !i.uri.starts_with("spotify:episode:"))?;
        if self.led || self.repeat != Repeat::Off || !self.user.is_empty() || !self.upcoming().is_empty() {
            return None;
        }
        let recent = std::iter::once(last).chain(self.history.iter().rev()).map(|i| i.uri.clone()).filter(|uri| uri.starts_with("spotify:track:"));
        Some(Wanted {
            uid: last.uid,
            context: self.context_uri.clone(),
            recent: recent.take(crate::similar::RECENT).collect(),
            had: self.context.iter().chain(&self.history).chain([last]).map(|i| i.uri.clone()).collect(),
        })
    }

    /// Similar songs to come after the song `uid`, if that's still the last one.
    pub fn go_on_with(&mut self, uid: u64, items: Vec<Item>) -> bool {
        if items.is_empty() || self.wants_similar().is_none_or(|wanted| wanted.uid != uid) {
            return false;
        }
        for item in items.into_iter().map(Item::fresh) {
            self.similar.insert(item.uid);
            self.original.push(item.clone());
            self.context.push(item);
        }
        true
    }

    /// None of the similar songs come any more, and those that did aren't part
    /// of the list. The one that plays stays.
    pub fn drop_similar(&mut self) {
        let playing = self.position.and_then(|p| self.context.get(p)).map(|i| i.uid);
        let stays = |i: &Item| Some(i.uid) == playing || !self.similar.contains(&i.uid);
        self.context.retain(stays);
        self.original.retain(stays);
        self.round = None;
        self.position = playing.and_then(|uid| self.context.iter().position(|i| i.uid == uid));
        self.similar.retain(|uid| Some(*uid) == playing);
    }

    /// Start playing a list at `start`. Returns the song to load.
    pub fn play_context(&mut self, items: Vec<Item>, start: usize, name: Option<String>, uri: Option<String>) -> Option<Item> {
        let items: Vec<Item> = items.into_iter().map(Item::fresh).collect();
        if items.is_empty() {
            return None;
        }
        let start = start.min(items.len() - 1);
        (self.similar, self.led) = (HashSet::new(), false);
        self.round = None;
        self.leave_current();
        self.original = items.clone();
        self.context = items;
        self.context_name = name;
        self.context_uri = uri;
        self.position = Some(start);
        if self.shuffle {
            // This moves the chosen song to the front, and `position` with it.
            self.shuffle_upcoming(true);
        }
        self.play_position()
    }

    /// The song playing now becomes the past.
    fn leave_current(&mut self) {
        if let Some(current) = self.current.take() {
            self.history.push(current);
            if self.history.len() > HISTORY {
                self.history.remove(0);
            }
        }
    }

    /// Makes the song at `position` the current one.
    fn play_position(&mut self) -> Option<Item> {
        self.current = self.position.and_then(|p| self.context.get(p)).cloned();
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
        self.round = None;
        if on {
            self.shuffle_upcoming(true);
        } else {
            // Back to the original order, continuing after the last song played
            // from it (one you queued may be playing now).
            let last = self.position.and_then(|p| self.context.get(p)).map(|i| i.uid);
            self.context = self.original.clone();
            self.position = last.map(|uid| self.original.iter().position(|i| i.uid == uid).unwrap_or(0));
        }
    }

    /// These come after the song that plays, and nothing else does.
    pub fn follow(&mut self, items: Vec<Item>) {
        self.user.clear();
        self.round = None;
        self.led = true;
        self.context = self.current.iter().cloned().chain(items.into_iter().map(Item::fresh)).collect();
        self.original = self.context.clone();
        self.position = self.current.is_some().then_some(0);
    }

    /// Somebody else, who was told of the first `told` songs to come, has put
    /// them in this order. `rest`: those of the list; `None` leaves them.
    pub fn arrange(&mut self, queue: Vec<Item>, rest: Option<Vec<Item>>, told: usize) {
        let told = told.saturating_sub(self.user.len()).min(self.upcoming().len());
        self.user = queue.into_iter().map(Item::fresh).collect();
        let Some(rest) = rest else { return };
        let uris = |items: &[Item]| items.iter().map(|i| i.uri.clone()).collect::<Vec<_>>();
        if uris(&self.upcoming()[..told]) == uris(&rest) {
            return;
        }
        let start = self.upcoming_start();
        self.context.splice(start..start + told, rest.into_iter().map(Item::fresh));
        self.original = self.context.clone();
        self.round = None;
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
        self.round = None;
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
                    self.round = None;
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
                self.leave_current();
                self.position = Some(at);
                self.play_position()
            }
        }
    }

    fn advance_to(&mut self, item: Item) -> Option<Item> {
        self.leave_current();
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
            self.leave_current();
            self.position = Some(next);
            return self.play_position();
        }
        if self.repeat != Repeat::Off && !self.context.is_empty() {
            if self.shuffle {
                self.context = self.next_round();
            }
            self.leave_current();
            self.position = Some(0);
            return self.play_position();
        }
        None
    }

    /// The order of the next round.
    fn next_round(&mut self) -> Vec<Item> {
        self.round.take().unwrap_or_else(|| {
            let mut round = self.context.clone();
            round.shuffle(&mut rand::thread_rng());
            round
        })
    }

    /// The song `next` will return when this one has ended on its own, as
    /// long as nothing changes.
    pub fn peek_next(&mut self) -> Option<Item> {
        if self.repeat == Repeat::Track {
            return self.current.clone();
        }
        if let Some(item) = self.user.first().or_else(|| self.context.get(self.upcoming_start())) {
            return Some(item.clone());
        }
        if self.repeat == Repeat::Off {
            return None;
        }
        if self.shuffle {
            self.round = Some(self.next_round());
        }
        self.round.as_ref().unwrap_or(&self.context).first().cloned()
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
                return self.play_position();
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

    #[test]
    fn similar_songs_come_after_the_last_one() {
        let mut q = Queue::default();
        q.play_context(vec![item("a"), item("b")], 0, Some("Mine".into()), Some("spotify:playlist:p".into()));
        assert!(q.wants_similar().is_none(), "another one comes");
        q.next(true);
        let wanted = q.wants_similar().unwrap();
        assert_eq!((wanted.context.as_deref(), &wanted.recent[..]), (Some("spotify:playlist:p"), &["spotify:track:b".to_string(), "spotify:track:a".into()][..]));
        assert!(!q.go_on_with(wanted.uid + 1000, vec![item("x")]), "another song plays by now");
        assert!(q.go_on_with(wanted.uid, vec![item("x"), item("y")]));
        let s = q.snapshot();
        assert_eq!((s.similar, s.context_name.as_deref(), s.upcoming.len()), (Some(0), Some("Mine"), 2));
        q.next(true);
        let s = q.snapshot();
        assert_eq!((s.similar, s.context_name.as_deref(), s.context_uri), (Some(0), Some(SIMILAR), None));
        // After a restart they are still told apart.
        assert_eq!(q.kept().snapshot().context_name.as_deref(), Some(SIMILAR));
        // Repeating is about the list alone.
        q.drop_similar();
        q.repeat = Repeat::Context;
        assert_eq!((q.next(true).unwrap().name, q.next(true).unwrap().name), ("a".into(), "b".into()));
        assert!(q.wants_similar().is_none());
    }

    #[test]
    fn nothing_is_added_to_what_somebody_else_leads() {
        let mut q = Queue::default();
        q.play_context(vec![item("a")], 0, None, None);
        assert!(q.wants_similar().is_some());
        q.follow(Vec::new());
        assert!(q.wants_similar().is_none());
        q.play_context(vec![item("b")], 0, None, None);
        assert!(q.wants_similar().is_some());
        q.play_context(vec![Item { uri: "spotify:episode:e".into(), ..item("e") }], 0, None, None);
        assert!(q.wants_similar().is_none(), "podcasts end");
    }

    fn item(n: &str) -> Item {
        Item { uid: 0, uri: format!("spotify:track:{n}"), name: n.into(), artists: vec![], album: None, show: None, image: None, duration_ms: 1000, explicit: false }
    }

    #[test]
    fn others_put_the_songs_to_come_in_another_order() {
        let names = |items: &[Item]| items.iter().map(|i| i.uri.clone()).collect::<Vec<_>>().join(" ");
        let song = |uri: &str| Item { uri: uri.into(), ..Item::default() };
        let songs = |uris: &str| uris.split_whitespace().map(song).collect::<Vec<_>>();
        let mut q = Queue::default();
        q.play_context(songs("a b c d e"), 0, None, Some("list".into()));
        q.add(songs("q"));
        // They were told of three: q, b and c. What follows after them stays.
        q.arrange(songs("r q"), Some(songs("c b")), 3);
        assert_eq!((names(&q.user), names(q.upcoming()), q.context_uri()), ("r q".into(), "c b d e".into(), Some("list")));
        q.arrange(Vec::new(), None, 3);
        assert_eq!((names(&q.user), names(q.upcoming())), (String::new(), "c b d e".into()));
        q.arrange(Vec::new(), Some(Vec::new()), 9);
        assert_eq!((q.current().unwrap().uri.as_str(), names(q.upcoming())), ("a", String::new()));
    }

    #[test]
    fn what_follows_can_be_replaced_while_a_song_plays() {
        let song = |name: &str| Item { uri: name.into(), ..Item::default() };
        let mut q = Queue::default();
        q.play_context(vec![song("a"), song("b")], 0, None, None);
        q.add(vec![song("mine")]);
        q.follow(vec![song("c"), song("d")]);
        assert_eq!(q.current().unwrap().uri, "a");
        assert_eq!(q.peek_next().unwrap().uri, "c");
        assert_eq!((q.next(true).unwrap().uri, q.next(true).unwrap().uri), ("c".into(), "d".into()));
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

    #[test]
    fn a_song_you_choose_plays_first_with_shuffle_on() {
        for _ in 0..8 {
            let mut q = Queue { shuffle: true, ..Queue::default() };
            let items: Vec<Item> = (0..20).map(|i| item(&i.to_string())).collect();
            assert_eq!(q.play_context(items, 5, None, None).unwrap().name, "5");
            assert_eq!(q.current().unwrap().name, "5");
            let upcoming = q.snapshot().upcoming;
            assert_eq!(upcoming.len(), 19);
            assert!(upcoming.iter().all(|i| i.name != "5"));
        }
    }

    #[test]
    fn turning_shuffle_off_during_a_queued_song_keeps_your_place() {
        let mut q = Queue::default();
        q.play_context(vec![item("a"), item("b"), item("c"), item("d")], 1, None, None);
        q.add(vec![item("x")]);
        assert_eq!(q.next(true).unwrap().name, "x");
        q.set_shuffle(true);
        q.set_shuffle(false);
        assert_eq!(q.current().unwrap().name, "x");
        let upcoming: Vec<String> = q.snapshot().upcoming.into_iter().map(|i| i.name).collect();
        assert_eq!(upcoming, ["c", "d"]);
    }

    #[test]
    fn what_comes_next_is_known_ahead_of_time() {
        for (shuffle, repeat) in [(false, Repeat::Off), (true, Repeat::Off), (false, Repeat::Context), (true, Repeat::Context), (true, Repeat::Track)] {
            let mut q = Queue { shuffle, repeat, ..Queue::default() };
            q.play_context((0..5).map(|i| item(&i.to_string())).collect(), 2, None, None);
            q.add(vec![item("x")]);
            for i in 0..40 {
                let peeked = q.peek_next();
                assert_eq!(peeked, q.peek_next());
                assert_eq!(peeked.map(|i| i.uid), q.next(true).map(|i| i.uid), "{shuffle} {repeat:?} {i}");
            }
        }
        // The next round has everything that's in the list by then.
        let mut q = Queue { shuffle: true, repeat: Repeat::Context, ..Queue::default() };
        q.play_context(vec![item("a"), item("b")], 0, None, None);
        q.next(true);
        q.peek_next();
        q.add(vec![item("c")]);
        q.move_item(List::Queue, 0, List::Context, 0);
        let names: std::collections::HashSet<String> = (0..4).map(|_| q.next(true).unwrap().name).collect();
        assert_eq!(names.len(), 3);
    }

    #[test]
    fn the_past_is_bounded() {
        let mut q = Queue::default();
        for i in 0..HISTORY + 30 {
            q.play_context(vec![item(&i.to_string())], 0, None, None);
        }
        assert_eq!(q.history.len(), HISTORY);
        assert_eq!(q.previous().unwrap().name, (HISTORY + 28).to_string());
    }

    #[test]
    fn a_long_queue_is_kept_around_the_song_and_comes_back() {
        let items: Vec<Item> = (0..2000).map(|n| Item { uri: format!("spotify:track:{n}"), name: n.to_string(), ..Item::default() }).collect();
        let mut q = Queue::default();
        q.play_context(items, 1000, Some("Long".into()), None);
        q.add(vec![Item { name: "added".into(), ..Item::default() }]);
        let kept: Queue = serde_json::from_slice(&serde_json::to_vec(&q.kept()).unwrap()).unwrap();
        assert_eq!(kept.context.len(), KEPT);
        let (was, is) = (q.snapshot(), kept.snapshot());
        assert_eq!((was.current, &was.queue, &was.upcoming[..100]), (is.current, &is.queue, &is.upcoming[..100]));
        kept.claim_uids();
        assert!(Item::default().fresh().uid > kept.context.iter().map(|i| i.uid).max().unwrap());
        // Shuffled, it still knows the list's own order.
        q.set_shuffle(true);
        let mut kept = q.kept();
        kept.set_shuffle(false);
        assert_eq!(kept.current().unwrap().name, "1000");
        assert!(kept.context.windows(2).all(|w| w[0].uid < w[1].uid));
    }
}
