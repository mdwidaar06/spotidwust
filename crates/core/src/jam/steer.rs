//! Somebody else's Jam, heard through Spotify Soloist.
//!
//! Joining, the app names Soloist as the device that plays for this account.
//! Spotify can then have it play the Jam by itself, as it does any Connect
//! device. If Soloist isn't where the Jam is after a moment, the app takes it
//! there: the right song, at the right place. What Spotify does on its own
//! comes first, so the two don't pull at it at once.
use super::{step, Playing, Step, NEAR};
use crate::engine::PlayerState;
use crate::queue::Repeat;
use crate::service::Transport;
use crate::soloist::Soloist;
use crate::web::WebApi;
use serde_json::json;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Spotify gets this long to bring Soloist to the right place by itself.
const PATIENCE: Duration = Duration::from_secs(4);
/// The same once it turned out that it doesn't.
const LESS: Duration = Duration::from_secs(1);
/// So long it may take until something asked for is heard.
const REACTION: Duration = Duration::from_secs(5);
/// How often one song is tried.
const TRIES: u8 = 2;

pub struct Remote {
    /// What the account's devices list calls it.
    pub id: String,
    pub soloist: Arc<Soloist>,
    pub web: Arc<WebApi>,
}

impl Remote {
    /// What it plays now. `None`: another device is the account's active one.
    pub fn state(&self) -> Option<PlayerState> {
        self.soloist.heard().filter(|heard| heard.active).map(|heard| heard.player)
    }

    pub async fn act(&self, act: Act) {
        let done = match act {
            Act::Do(action) => self.soloist.transport(action, true).await,
            Act::Start(uris, at) => self.web.remote_play(&self.id, Some(json!({ "uris": uris, "position_ms": at }))).await.map_err(Into::into),
        };
        if let Err(e) = done {
            log::info!("Soloist in the Jam: {e:#}");
        }
    }
}

/// What Soloist is asked for.
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    Do(Transport),
    /// These songs, the first one from here on.
    Start(Vec<String>, u32),
}

/// Takes Soloist to where the Jam is.
#[derive(Default)]
pub struct Steer {
    /// Off since the last look, and left alone until then.
    until: Option<Instant>,
    /// Nothing new is asked for before this.
    busy: Option<Instant>,
    /// Spotify doesn't do it: it had to be done here.
    needed: bool,
    /// The song started here last, and how often.
    tried: (String, u8),
    /// It has been where the Jam is.
    followed: bool,
    /// It's paused for this app alone.
    away: bool,
    /// What played here when it was paused for this app alone, and when that
    /// would have begun.
    left: Option<(String, i64)>,
    /// How shuffle and repeat were before.
    before: Option<(bool, Repeat)>,
    /// It takes this long from asking for a place until it plays there.
    slow: i64,
    settling: bool,
}

/// What came of a look.
#[derive(Debug, Default, PartialEq)]
pub struct Look {
    pub acts: Vec<Act>,
    /// It can't play what the Jam plays.
    pub stuck: bool,
    /// The music went to another of the account's devices: it isn't taken back.
    pub gone: bool,
}

impl Steer {
    /// It isn't where it should be yet, so look again soon.
    pub fn restless(&self) -> bool {
        self.until.is_some() || self.settling
    }

    /// `theirs`: what the Jam plays, unless only Soloist itself is known to
    /// play. Then Spotify leads it. `own`: what Soloist plays.
    pub fn look(&mut self, theirs: Option<&Playing>, own: Option<&PlayerState>, here: bool, at: Instant, now: i64) -> Look {
        let nothing = PlayerState::default();
        let state = own.unwrap_or(&nothing);
        let uri = state.item.as_ref().map(|i| i.uri.clone()).unwrap_or_default();
        let mut look = Look::default();
        if !here {
            (self.until, self.settling, self.away) = (None, false, true);
            if state.playing {
                // Spotify may start it again with the Jam's next song: that's
                // where it goes on from.
                self.left = Some((uri, now - i64::from(state.position_ms)));
                look.acts.push(Act::Do(Transport::Pause));
            }
            return look;
        }
        if std::mem::take(&mut self.away) {
            // In again: at once, and from whichever device has the music.
            (self.until, self.busy, self.followed) = (Some(at), None, false);
        }
        if let Some((left, began)) = self.left.take() {
            if theirs.is_none() && !state.playing && left == uri {
                let place = now - began;
                let long = state.item.as_ref().map_or(0, |i| i64::from(i.duration_ms));
                if (0..long).contains(&place) {
                    look.acts.push(Act::Do(Transport::Seek(place as u32)));
                }
                look.acts.push(Act::Do(Transport::Play));
            }
        }
        let Some(theirs) = theirs else {
            self.until = None;
            self.followed |= state.playing;
            return look;
        };
        if self.settling && uri == theirs.uri && state.playing && !state.buffering {
            self.slow = (self.slow + theirs.at(now) - i64::from(state.position_ms)).clamp(0, 4000);
            self.settling = false;
        }
        let todo = step(theirs, state, true, now);
        if uri == theirs.uri && !uri.is_empty() {
            (self.followed, self.tried) = (true, Default::default());
        }
        if todo == Step::Stay {
            self.until = None;
            return look;
        }
        let wait = if self.needed { LESS } else { PATIENCE };
        let until = *self.until.get_or_insert(at + wait);
        if at < until || self.busy.is_some_and(|busy| at < busy) {
            return look;
        }
        if own.is_none() && self.followed {
            self.until = None;
            look.gone = true;
            return look;
        }
        match todo {
            Step::Stay => {}
            Step::Pause => look.acts.push(Act::Do(Transport::Pause)),
            Step::Seek(place) => {
                if (i64::from(state.position_ms) - place).abs() > NEAR {
                    look.acts.push(Act::Do(Transport::Seek((place + self.slow).max(0) as u32)));
                }
                if !state.playing {
                    look.acts.push(Act::Do(Transport::Play));
                }
                self.settling = true;
            }
            // It can be started once the Jam goes on.
            Step::Start(_) if !theirs.playing => {
                if state.playing {
                    look.acts.push(Act::Do(Transport::Pause));
                }
            }
            Step::Start(place) => {
                if self.tried.0 != theirs.uri {
                    self.tried = (theirs.uri.clone(), 0);
                }
                if self.tried.1 >= TRIES {
                    look.stuck = true;
                    return look;
                }
                self.tried.1 += 1;
                if own.is_some() && self.before.is_none() {
                    self.before = Some((state.shuffle, state.repeat));
                }
                // The songs after it come in the Jam's order.
                if state.shuffle {
                    look.acts.push(Act::Do(Transport::Shuffle(false)));
                }
                if state.repeat != Repeat::Off {
                    look.acts.push(Act::Do(Transport::Repeat(Repeat::Off)));
                }
                let songs = std::iter::once(&theirs.uri).chain(&theirs.next).cloned().collect();
                look.acts.push(Act::Start(songs, (place + self.slow).max(0) as u32));
                self.settling = true;
            }
        }
        self.needed = true;
        (self.until, self.busy) = (Some(at), Some(at + REACTION));
        look
    }

    /// Shuffle and repeat as they were before, if that was changed.
    pub fn back(&mut self) -> Vec<Act> {
        let Some((shuffle, repeat)) = self.before.take() else { return Vec::new() };
        let mut acts = Vec::new();
        if shuffle {
            acts.push(Act::Do(Transport::Shuffle(true)));
        }
        if repeat != Repeat::Off {
            acts.push(Act::Do(Transport::Repeat(repeat)));
        }
        acts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::queue::Item;

    fn jam(uri: &str) -> Playing {
        Playing { uri: uri.into(), playing: true, began: 0, duration: 200_000, next: vec!["n".into()], device: "host".into(), ..Playing::default() }
    }

    fn plays(uri: &str, at: u32) -> PlayerState {
        PlayerState { playing: true, position_ms: at, item: Some(Item { uri: uri.into(), duration_ms: 200_000, ..Item::default() }), ..PlayerState::default() }
    }

    fn after(start: Instant, s: u64) -> (Instant, i64) {
        (start + Duration::from_secs(s), s as i64 * 1000)
    }

    #[test]
    fn spotify_is_let_do_it_by_itself() {
        let (mut steer, t) = (Steer::default(), Instant::now());
        let (at, now) = after(t, 20);
        assert_eq!(steer.look(Some(&jam("a")), Some(&plays("mine", 0)), true, at, now), Look::default());
        assert!(steer.restless());
        // Spotify brought it there.
        let (at, now) = after(t, 23);
        assert_eq!(steer.look(Some(&jam("a")), Some(&plays("a", 23_000)), true, at, now), Look::default());
        assert!(!steer.restless() && !steer.needed);
        // Only Soloist itself is known to play now: that's Spotify leading it.
        assert_eq!(steer.look(None, Some(&plays("b", 0)), true, at, now), Look::default());
    }

    #[test]
    fn else_it_is_taken_there_and_kept_there() {
        let (mut steer, t) = (Steer::default(), Instant::now());
        let own = PlayerState { shuffle: true, ..plays("mine", 0) };
        let mut look = |s: u64, own: &PlayerState| {
            let (at, now) = after(t, s);
            steer.look(Some(&jam("a")), Some(own), true, at, now).acts
        };
        assert!(look(20, &own).is_empty());
        assert_eq!(look(24, &own), [Act::Do(Transport::Shuffle(false)), Act::Start(vec!["a".into(), "n".into()], 24_000)]);
        assert!(look(25, &own).is_empty(), "it takes a moment");
        // It plays, two seconds late: that's made up for, now and later.
        assert!(look(27, &plays("a", 25_000)).is_empty());
        assert_eq!(look(30, &plays("a", 28_000)), [Act::Do(Transport::Seek(32_000))]);
        assert!(look(36, &plays("a", 36_000)).is_empty());
        assert_eq!(steer.back(), [Act::Do(Transport::Shuffle(true))]);
        assert!(steer.back().is_empty());
    }

    #[test]
    fn a_song_it_cannot_play_is_not_tried_for_ever() {
        let (mut steer, t) = (Steer::default(), Instant::now());
        let looks: Vec<_> = (0..40)
            .map(|s| {
                let (at, now) = after(t, 20 + s);
                steer.look(Some(&jam("a")), Some(&plays("mine", 0)), true, at, now)
            })
            .collect();
        assert_eq!(looks.iter().filter(|l| !l.acts.is_empty()).count(), usize::from(TRIES));
        assert!(looks.last().unwrap().stuck);
    }

    #[test]
    fn a_pause_here_goes_on_where_the_jam_is_by_then() {
        let (mut steer, t) = (Steer::default(), Instant::now());
        let (at, now) = after(t, 20);
        assert_eq!(steer.look(None, Some(&plays("a", 20_000)), false, at, now).acts, [Act::Do(Transport::Pause)]);
        let paused = PlayerState { playing: false, ..plays("a", 20_000) };
        let (at, now) = after(t, 50);
        assert!(steer.look(None, Some(&paused), false, at, now).acts.is_empty());
        assert_eq!(steer.look(None, Some(&paused), true, at, now).acts, [Act::Do(Transport::Seek(50_000)), Act::Do(Transport::Play)]);
        assert!(steer.look(None, Some(&plays("a", 50_000)), true, at, now).acts.is_empty());
        // The same when the host's own device tells where it is.
        steer.look(Some(&jam("a")), Some(&plays("a", 50_000)), false, at, now);
        let (at, now) = after(t, 90);
        assert_eq!(steer.look(Some(&jam("a")), Some(&paused), true, at, now).acts, [Act::Do(Transport::Seek(90_000)), Act::Do(Transport::Play)]);
    }

    #[test]
    fn music_moved_to_another_device_is_not_taken_back() {
        let (mut steer, t) = (Steer::default(), Instant::now());
        let look = |steer: &mut Steer, own: Option<&PlayerState>, s: u64| {
            let (at, now) = after(t, s);
            steer.look(Some(&jam("a")), own, true, at, now)
        };
        assert_eq!(look(&mut steer, Some(&plays("a", 20_000)), 20), Look::default());
        assert_eq!(look(&mut steer, None, 21), Look::default());
        assert_eq!(look(&mut steer, None, 26), Look { gone: true, ..Look::default() });
        // Asked to, it is.
        let (at, now) = after(t, 30);
        assert_eq!(steer.look(Some(&jam("a")), None, false, at, now), Look::default());
        assert!(matches!(look(&mut steer, None, 40).acts[..], [Act::Start(..)]));
        // At first it may well be another device that was in use.
        let mut fresh = Steer::default();
        assert_eq!(look(&mut fresh, None, 21), Look::default());
        assert!(matches!(look(&mut fresh, None, 26).acts[..], [Act::Start(..)]));
    }
}
