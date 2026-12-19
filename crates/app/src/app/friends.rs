//! Friend activity: what the people you follow are listening to, in the
//! right panel (the button by your account, or the account menu).
//!
//! It comes from Spotify's own friend feed (see `spotidwid_core::friends`),
//! read with the playback session, so it needs playback set up here. It's
//! fetched when the panel opens and then every minute, but only while the
//! panel is open and the window is on screen: the timer is a subscription
//! that exists only then, so nothing runs otherwise.
use super::{err, App, Message, Page, Sid};
use crate::prefs::Panel;
use iced::{time, Subscription, Task};
use spotidwid_core::friends::{Friend, Link};
use spotidwid_core::queue::{Item, Named};
use std::time::{Duration, Instant};

/// How often the list is fetched again while it's on screen.
pub const REFRESH: Duration = Duration::from_secs(60);
/// The timer fires at once whenever it starts (the panel opens, the window
/// comes back): not again if the list is this fresh.
const FRESH: Duration = Duration::from_secs(15);

#[derive(Debug, Default)]
pub struct Friends {
    /// Newest first.
    pub list: Vec<Friend>,
    pub loading: bool,
    pub error: Option<String>,
    /// When the last answer arrived (a list or an error).
    pub fetched: Option<Instant>,
    /// Answers to an older request (before a sign-out) are ignored.
    seq: u64,
}

#[derive(Debug, Clone)]
pub enum Fr {
    /// The panel's timer: fetch, unless the list is fresh.
    Tick,
    /// The refresh button, or Try again: fetch now.
    Refresh,
    Loaded(u64, Result<Vec<Friend>, String>),
    /// Play the song a friend played.
    Play(usize),
    /// The song, with its length, from the Web API.
    Fetched(Item),
}

impl From<Fr> for Message {
    fn from(f: Fr) -> Self {
        Message::Friends(f)
    }
}

/// The app's page for a Spotify URI, when it has that kind of page.
pub fn page_of(link: &Link) -> Option<Page> {
    let (kind, id) = link.kind_and_id()?;
    let id = Sid::new(id)?;
    match kind {
        "artist" => Some(Page::Artist(id)),
        "album" => Some(Page::Album(id)),
        "playlist" => Some(Page::Playlist(id)),
        "show" => Some(Page::Show(id)),
        _ => None,
    }
}

/// The id at the end of a `spotify:<kind>:<id>` URI.
fn id_of<'a>(link: &'a Link, kind: &str) -> Option<&'a str> {
    link.kind_and_id().filter(|(k, _)| *k == kind).map(|(_, id)| id)
}

/// What a friend played, as a queue item: enough to start it, though
/// without its length (the Web API fills that in when it answers).
pub fn item_of(f: &Friend) -> Option<Item> {
    id_of(&f.track, "track")?;
    let named = |l: &Link, kind: &str| (!l.name.is_empty()).then(|| Named { id: id_of(l, kind).unwrap_or_default().to_string(), name: l.name.clone() });
    Some(Item {
        uri: f.track.uri.clone(),
        name: if f.track.name.is_empty() { "Unknown song".into() } else { f.track.name.clone() },
        artists: named(&f.artist, "artist").into_iter().collect(),
        album: named(&f.album, "album"),
        image: f.track_image.clone(),
        ..Item::default()
    })
}

impl App {
    /// The friend activity panel is on screen in the main window.
    pub fn friends_on_screen(&self) -> bool {
        self.prefs.panel == Some(Panel::Friends) && !self.panel.full && !self.mini.open && self.visible && !self.in_tray
    }

    /// Refreshed every minute, only while the panel is on screen and there's a
    /// playback session to ask with.
    pub(super) fn friends_subscription(&self) -> Option<Subscription<Message>> {
        let can = self.demo || self.auth.engine_ready;
        (can && self.friends_on_screen()).then(|| time::every(REFRESH).map(|_| Message::Friends(Fr::Tick)))
    }

    /// The first load, as soon as the panel is on screen (however it got
    /// there); the subscription refreshes it after that. A failed first load
    /// counts as fetched, so it isn't retried on every message.
    pub(super) fn friends_first_load(&mut self) -> Task<Message> {
        let can = self.demo || self.auth.engine_ready;
        if can && self.friends_on_screen() && self.friends.fetched.is_none() && !self.friends.loading {
            return self.fetch_friends();
        }
        Task::none()
    }

    pub(super) fn friends_update(&mut self, msg: Fr) -> Task<Message> {
        match msg {
            Fr::Tick => {
                let fresh = self.friends.fetched.is_some_and(|t| t.elapsed() < FRESH);
                if !fresh {
                    return self.fetch_friends();
                }
            }
            Fr::Refresh => return self.fetch_friends(),
            Fr::Loaded(seq, _) if seq != self.friends.seq => {}
            Fr::Loaded(_, result) => {
                let f = &mut self.friends;
                f.loading = false;
                f.fetched = Some(Instant::now());
                match result {
                    Ok(list) => {
                        f.list = list;
                        f.error = None;
                    }
                    // What was there stays, under a note that it couldn't refresh.
                    Err(e) => f.error = Some(e),
                }
                return self.friend_avatars();
            }
            Fr::Play(index) => {
                let Some(friend) = self.friends.list.get(index) else { return Task::none() };
                let Some(item) = item_of(friend) else { return Task::none() };
                if self.demo {
                    let item = crate::demo::friend_item(&item.uri).unwrap_or(item);
                    return self.update(Message::Friends(Fr::Fetched(item)));
                }
                if let Some(task) = self.remote_play(vec![item.uri.clone()], 0, None, 0) {
                    return task;
                }
                // The Web API knows the song's length; without it, play it anyway.
                let core = self.core.clone();
                let id = item.track_id().to_string();
                return Task::perform(
                    async move {
                        match core.web.track(&id).await {
                            Ok(v) => spotidwid_core::web::to_item(&v, None).unwrap_or(item),
                            Err(_) => item,
                        }
                    },
                    |item| Message::Friends(Fr::Fetched(item)),
                );
            }
            Fr::Fetched(item) => {
                if self.demo {
                    self.set_cover_colors(crate::demo::palette_for(&item).to_vec());
                    crate::demo::play(self, item, 0);
                    return self.panel_follow_song();
                }
                let core = self.core.clone();
                return Task::perform(async move { core.play_context(vec![item], 0, None, None, 0).await.map_err(err) }, Message::Done);
            }
        }
        Task::none()
    }

    fn fetch_friends(&mut self) -> Task<Message> {
        let f = &mut self.friends;
        if f.loading {
            return Task::none();
        }
        f.loading = true;
        f.seq += 1;
        let seq = f.seq;
        if self.demo {
            let list = crate::demo::friends(spotidwid_core::friends::now_ms());
            return Task::done(Message::Friends(Fr::Loaded(seq, Ok(list))));
        }
        let core = self.core.clone();
        Task::perform(async move { core.friend_activity().await.map_err(err) }, move |r| Message::Friends(Fr::Loaded(seq, r)))
    }

    /// Profile pictures for the list (demo pictures are already there).
    fn friend_avatars(&mut self) -> Task<Message> {
        let urls: Vec<String> = self.friends.list.iter().filter_map(|f| f.image.clone()).filter(|u| !u.starts_with("demo://")).collect();
        Task::batch(urls.iter().map(|u| self.cover(u, crate::covers::THUMB_PX)).collect::<Vec<_>>())
    }

    /// Signed out: forget the list, and ignore answers still on their way.
    pub(super) fn friends_forget(&mut self) {
        let seq = self.friends.seq + 1;
        self.friends = Friends { seq, ..Friends::default() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(name: &str, uri: &str) -> Link {
        Link { name: name.into(), uri: uri.into() }
    }

    #[test]
    fn links_open_the_pages_the_app_has() {
        assert_eq!(page_of(&link("A", "spotify:artist:0000000000000000000003")), Some(Page::Artist(Sid::new("0000000000000000000003").unwrap())));
        assert_eq!(page_of(&link("B", "spotify:album:album3")), Some(Page::Album(Sid::new("album3").unwrap())));
        assert!(matches!(page_of(&link("C", "spotify:playlist:abc123")), Some(Page::Playlist(_))));
        assert!(matches!(page_of(&link("D", "spotify:show:abc123")), Some(Page::Show(_))));
        // No page for people, a friend's Liked Songs, odd ids or missing links.
        assert_eq!(page_of(&link("E", "spotify:user:someone")), None);
        assert_eq!(page_of(&link("Liked Songs", "spotify:user:someone:collection")), None);
        assert_eq!(page_of(&link("F", "spotify:album:not-an-id!")), None);
        assert_eq!(page_of(&link("G", "")), None);
    }

    #[test]
    fn a_friends_song_becomes_something_to_play() {
        let f = Friend {
            name: "Ada".into(),
            track: link("Made-up Song", "spotify:track:0000000000000000000001"),
            artist: link("Made-up Band", "spotify:artist:0000000000000000000003"),
            album: link("Made-up Album", ""),
            track_image: Some("https://example.com/cover.jpg".into()),
            ..Friend::default()
        };
        let item = item_of(&f).expect("an item");
        assert_eq!(item.uri, "spotify:track:0000000000000000000001");
        assert_eq!(item.track_id(), "0000000000000000000001");
        assert_eq!(item.artists, vec![Named { id: "0000000000000000000003".into(), name: "Made-up Band".into() }]);
        assert_eq!(item.album, Some(Named { id: String::new(), name: "Made-up Album".into() }));
        assert_eq!(item.image.as_deref(), Some("https://example.com/cover.jpg"));
        // Only songs play: an episode or nothing at all doesn't.
        assert!(item_of(&Friend { track: link("Ep", "spotify:episode:abc"), ..f }).is_none());
        assert!(item_of(&Friend::default()).is_none());
    }
}
