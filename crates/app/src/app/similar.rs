//! Songs Spotify suggests: under a playlist of one's own, and after the last
//! song in Soloist (the built-in player goes on by itself).
use super::engine::Eng;
use super::library::Lib;
use super::{err, App, Message, Page, ROW_HEIGHT};
use iced::Task;
use spotidwid_core::queue::{Item, Repeat, Snapshot};
use std::time::Duration;

/// This many are shown at once.
pub const SHOWN: usize = 10;
/// They're asked for once the end of the list is this near, in px.
const NEAR: f32 = 500.0;
/// Soloist gets its songs this long before the last one ends: by then
/// Spotify would have sent some itself.
const AHEAD: Duration = Duration::from_secs(25);

/// What is suggested for a playlist.
#[derive(Debug, Clone, Default)]
pub struct More {
    /// The first few are shown.
    pub items: Vec<Item>,
    pub loading: bool,
    /// Suggested before, so they don't come again.
    seen: Vec<String>,
}

impl More {
    pub fn shown(&self) -> &[Item] {
        &self.items[..self.items.len().min(SHOWN)]
    }
}

/// Nothing follows, as far as the player says.
fn ends(next: Option<&Snapshot>) -> bool {
    next.is_some_and(|next| next.queue.is_empty() && next.upcoming.is_empty())
}

impl App {
    /// What to suggest under this playlist, if it can be added to and all of it is shown.
    pub fn suggestions(&self, page: Page) -> Option<&More> {
        let c = self.collection(page).filter(|c| !c.liked && c.filter.is_empty() && c.editable(self.me()))?;
        c.more.as_ref().filter(|more| more.loading || !more.items.is_empty())
    }

    /// Asks for suggestions once the end of a playlist is near.
    pub(super) fn near_the_end(&mut self, page: Page) -> Task<Message> {
        let Some(c) = self.collection(page) else { return Task::none() };
        let near = c.list.offset + c.list.height.max(600.0) + NEAR > c.list.items.len() as f32 * ROW_HEIGHT;
        let suits = matches!(page, Page::Playlist(_)) && !c.loading && c.error.is_none() && !c.all.is_empty() && c.filter.is_empty() && c.editable(self.me());
        if near && suits && c.more.is_none() { self.ask_suggestions(page) } else { Task::none() }
    }

    fn ask_suggestions(&mut self, page: Page) -> Task<Message> {
        let demo: Vec<Item> = if self.demo { self.home.items.clone() } else { Vec::new() };
        let Some(c) = self.collections.get_mut(&page) else { return Task::none() };
        let more = c.more.get_or_insert_default();
        if more.loading {
            return Task::none();
        }
        more.loading = true;
        let had: Vec<String> = c.all.iter().map(|i| i.uri.clone()).collect();
        let seen = more.seen.clone();
        if self.demo {
            let items = demo.into_iter().filter(|i| !had.contains(&i.uri) && !seen.contains(&i.uri)).collect();
            return Task::done(Lib::Suggested(page, Ok(items)).into());
        }
        let (core, uri) = (self.core.clone(), c.uri.clone());
        Task::perform(async move { core.suggested(&uri, &had, &seen).await.map_err(err) }, move |r| Lib::Suggested(page, r).into())
    }

    pub(super) fn suggested(&mut self, page: Page, found: Result<Vec<Item>, String>) -> Task<Message> {
        let Some(c) = self.collections.get_mut(&page) else { return Task::none() };
        let Some(more) = &mut c.more else { return Task::none() };
        more.loading = false;
        match found {
            Ok(items) => {
                // Some may have been added meanwhile.
                let new = items.into_iter().filter(|i| !c.all.iter().any(|have| have.uri == i.uri) && !more.seen.contains(&i.uri));
                let new: Vec<Item> = new.collect();
                more.seen.extend(new.iter().map(|i| i.uri.clone()));
                more.items.extend(new);
            }
            // There are none, then: the playlist is what the page is for.
            Err(e) => log::info!("no suggestions: {e}"),
        }
        self.suggested_covers(page)
    }

    fn suggested_covers(&mut self, page: Page) -> Task<Message> {
        let urls: Vec<String> = self.suggestions(page).into_iter().flat_map(More::shown).filter_map(|i| i.image.as_deref().map(crate::covers::thumb_url)).collect();
        Task::batch(urls.iter().map(|url| self.cover(url, crate::covers::THUMB_PX)).collect::<Vec<_>>())
    }

    /// Takes the first `n` away, for the others to be shown.
    pub(super) fn other_suggestions(&mut self, page: Page) -> Task<Message> {
        let Some(more) = self.collections.get_mut(&page).and_then(|c| c.more.as_mut()) else { return Task::none() };
        if more.loading {
            return Task::none();
        }
        more.items.drain(..more.items.len().min(SHOWN));
        self.fill_suggestions(page)
    }

    /// Asks for more when there aren't enough left to show.
    fn fill_suggestions(&mut self, page: Page) -> Task<Message> {
        let few = self.collections.get(&page).and_then(|c| c.more.as_ref()).is_some_and(|more| more.items.len() < SHOWN);
        let covers = self.suggested_covers(page);
        if few { Task::batch([covers, self.ask_suggestions(page)]) } else { covers }
    }

    pub(super) fn add_suggested(&mut self, page: Page, uri: &str) -> Task<Message> {
        let Some(more) = self.collections.get_mut(&page).and_then(|c| c.more.as_mut()) else { return Task::none() };
        let Some(at) = more.items.iter().position(|i| i.uri == uri) else { return Task::none() };
        let item = more.items.remove(at);
        let add = self.add_items(page, vec![item], None);
        Task::batch([add, self.fill_suggestions(page)])
    }

    pub(super) fn play_suggested(&mut self, page: Page, uri: &str) -> Task<Message> {
        let Some(items) = self.suggestions(page).map(|more| more.shown().to_vec()) else { return Task::none() };
        let Some(at) = items.iter().position(|i| i.uri == uri) else { return Task::none() };
        self.play_from(items, at, Some("Recommended songs".into()), None, 0)
    }

    // --- After the last song in Soloist ---

    /// The song Soloist plays, if nothing comes after it and something should.
    fn last_in_soloist(&self) -> Option<&Item> {
        let plays = self.engine.autoplay && !self.demo && self.soloist_plays() && self.player.playing && self.player.repeat == Repeat::Off && !self.jam.guest();
        self.player.item.as_ref().filter(|i| plays && i.duration_ms > 0 && i.uri.starts_with("spotify:track:") && ends(self.engine.next.as_ref()))
    }

    /// Soloist has said something: looks again shortly before its last song ends.
    pub(super) fn watch_soloists_end(&mut self) -> Task<Message> {
        self.engine.end_run += 1;
        let Some(last) = self.last_in_soloist().filter(|last| self.engine.gone_on.as_ref() != Some(&last.uri)) else { return Task::none() };
        let left = Duration::from_millis(last.duration_ms.saturating_sub(self.position_ms()).into());
        let run = self.engine.end_run;
        Task::perform(tokio::time::sleep(left.saturating_sub(AHEAD)), move |_| Eng::Ending(run).into())
    }

    pub(super) fn soloist_ends_soon(&mut self, run: u64) -> Task<Message> {
        if run != self.engine.end_run {
            return Task::none();
        }
        let Some(last) = self.last_in_soloist().map(|last| last.uri.clone()) else { return Task::none() };
        self.engine.gone_on = Some(last.clone());
        let context = self.queue.context_uri.clone();
        let had: Vec<String> = self.queue.history.iter().map(|i| i.uri.clone()).collect();
        let (core, song) = (self.core.clone(), last.clone());
        Task::perform(async move { core.similar(context.as_deref(), &song, &had).await.map_err(err) }, move |found| Eng::GoesOn(last.clone(), found).into())
    }

    pub(super) fn soloist_goes_on(&mut self, last: &str, found: Result<Vec<Item>, String>) -> Task<Message> {
        let uris: Vec<String> = match found {
            Ok(items) => items.into_iter().map(|i| i.uri).collect(),
            Err(e) => {
                log::info!("no similar songs for Soloist: {e}");
                return Task::none();
            }
        };
        if uris.is_empty() || self.last_in_soloist().is_none_or(|now| now.uri != last) {
            return Task::none();
        }
        let core = self.core.clone();
        Task::perform(async move { core.soloist_queue_add(&uris).await.map_err(err) }, Message::Done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_queue_that_is_known_to_be_empty_ends() {
        assert!(!ends(None));
        assert!(ends(Some(&Snapshot::default())));
        assert!(!ends(Some(&Snapshot { upcoming: vec![Item::default()], ..Snapshot::default() })));
    }

    #[test]
    fn ten_suggestions_show_at_most() {
        let more = |n| More { items: vec![Item::default(); n], ..More::default() };
        assert_eq!([0, 3, 25].map(|n| more(n).shown().len()), [0, 3, 10]);
    }
}
