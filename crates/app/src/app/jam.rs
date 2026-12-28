//! Starting a Spotify Jam, or joining one with its link, from the friends'
//! panel. A link pasted into the search field lands there too.
//!
//! What plays now plays for a Jam started here: the built-in player, Spotify
//! Soloist, or another device. In somebody else's it's the player chosen for
//! this computer: the built-in one, or Soloist.
use super::{err, App, Message};
use crate::prefs::Panel;
use spotidwid_core::Transport;
use iced::Task;
use spotidwid_core::jam::About;

#[derive(Debug, Default)]
pub struct Jam {
    /// The one joined.
    pub on: Option<About>,
    /// What's pasted into its field.
    pub link: String,
    pub joining: bool,
    pub starting: bool,
    /// Why starting or joining failed.
    pub error: Option<String>,
}

impl Jam {
    /// It's somebody else's: they say what plays.
    pub fn guest(&self) -> bool {
        self.on.as_ref().is_some_and(|on| !on.own)
    }

    /// Something is under way.
    pub fn busy(&self) -> bool {
        self.joining || self.starting
    }
}

#[derive(Debug, Clone)]
pub enum Jm {
    Link(String),
    Join,
    Joined(Result<About, String>),
    Start,
    Started(Result<About, String>),
    CopyLink,
    Leave,
}

impl From<Jm> for Message {
    fn from(j: Jm) -> Self {
        Message::Jam(j)
    }
}

impl App {
    pub(super) fn jam_update(&mut self, msg: Jm) -> Task<Message> {
        match msg {
            Jm::Link(link) => (self.jam.link, self.jam.error) = (link, None),
            Jm::Join => {
                if self.jam.busy() || self.jam.link.trim().is_empty() {
                    return Task::none();
                }
                if spotidwid_core::jam::invite(&self.jam.link).is_none() {
                    self.jam.error = Some("That isn't a link to a Jam. The host finds it under Invite, in their Spotify app.".into());
                    return Task::none();
                }
                (self.jam.joining, self.jam.error) = (true, None);
                if self.demo {
                    let members = ["Maya", "Jonas", "Priya"].map(Into::into).to_vec();
                    return Task::done(Jm::Joined(Ok(About { host: "Maya".into(), members, ..About::default() })).into());
                }
                // It's heard here, so what plays elsewhere falls silent. That comes
                // first: once in the Jam, a pause could be meant for everybody.
                let (core, link) = (self.core.clone(), self.jam.link.clone());
                let (soloist, playing) = (self.on_soloist(), self.ctl.devices.remote_playing);
                let device = self.ctl.devices.remote.as_ref().filter(|_| playing).map(|d| d.id.clone());
                let bound = self.engine.bound.as_ref().map(|d| d.id.clone());
                let join = async move {
                    match device {
                        Some(_) if soloist => core.soloist_transport(Transport::Pause, true).await.map_err(err)?,
                        Some(id) => core.web.remote(reqwest::Method::PUT, "pause", &[("device_id", id)]).await.map_err(err)?,
                        None => {}
                    }
                    core.jam_join(&link, bound).await.map_err(err)
                };
                return Task::perform(join, |r| Jm::Joined(r).into());
            }
            Jm::Joined(Ok(about)) => {
                self.jam.joining = false;
                self.jam.link.clear();
                return self.jam_is(Some(about));
            }
            Jm::Joined(Err(e)) => (self.jam.joining, self.jam.error) = (false, Some(e)),
            Jm::Start => {
                if self.jam.busy() || self.jam.on.is_some() {
                    return Task::none();
                }
                // Spotify opens it for the device that plays.
                let idle = self.on_soloist() && !self.soloist_plays() || self.ctl.devices.remote.is_none() && self.engine.waiting();
                if self.player.item.is_none() || self.last.is_some() || idle {
                    self.jam.error = Some("Play something first, then start the Jam.".into());
                    return Task::none();
                }
                (self.jam.starting, self.jam.error) = (true, None);
                if self.demo {
                    let link = "https://open.spotify.com/socialsession/demo0000000000000000".into();
                    return Task::done(Jm::Started(Ok(About { host: "Demo".into(), members: vec!["Demo".into(), "Maya".into()], own: true, link, ..About::default() })).into());
                }
                let (core, here) = (self.core.clone(), self.ctl.devices.remote.is_none());
                return Task::perform(async move { core.jam_start(here).await.map_err(err) }, |r| Jm::Started(r).into());
            }
            Jm::Started(Ok(about)) => {
                self.jam.starting = false;
                return self.jam_is(Some(about));
            }
            Jm::Started(Err(e)) => (self.jam.starting, self.jam.error) = (false, Some(e)),
            Jm::CopyLink => {
                if let Some(link) = self.jam.on.as_ref().map(|on| on.link.clone()).filter(|link| !link.is_empty()) {
                    return self.copy(link);
                }
            }
            Jm::Leave => {
                let shown = self.jam_is(None);
                return Task::batch([shown, self.leave_jam()]);
            }
        }
        Task::none()
    }

    /// What there is to know of the Jam now. Somebody else's is heard on this
    /// computer, so its player is the one shown from then on.
    pub(super) fn jam_is(&mut self, about: Option<About>) -> Task<Message> {
        let was = self.jam.guest();
        self.jam.on = about;
        if was || !self.jam.guest() {
            return Task::none();
        }
        let through_soloist = self.jam.on.as_ref().is_some_and(|on| on.soloist);
        match self.engine.bound.clone().filter(|_| through_soloist) {
            Some(_) if self.on_soloist() => Task::none(),
            None if self.ctl.devices.remote.is_none() => Task::none(),
            player => self.set_remote(player),
        }
    }

    /// Leaves or ends it, if there's one.
    pub(super) fn leave_jam(&self) -> Task<Message> {
        if self.demo {
            return Task::none();
        }
        let core = self.core.clone();
        Task::perform(async move { core.jam_leave().await }, |()| Message::Done(Ok(())))
    }

    /// Someone pasted a Jam's link into the search field: it moves to where
    /// it can be joined.
    pub(super) fn jam_from_search(&mut self, query: &str) -> bool {
        if spotidwid_core::jam::invite(query).is_none() {
            return false;
        }
        (self.jam.link, self.jam.error) = (query.trim().to_string(), None);
        self.search.query.clear();
        self.prefs.panel = Some(Panel::Friends);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::library::Lib;

    fn app(name: &str) -> App {
        let dir = std::env::temp_dir().join(format!("spotidwid-jam-{name}-{}", std::process::id()));
        let core = spotidwid_core::Core::new(dir.join("config"), dir.join("cache"), spotidwid_core::events::ignore()).unwrap();
        let (_, bus) = futures::channel::mpsc::unbounded();
        App::boot(core, bus, false).0
    }

    #[test]
    fn a_link_in_the_search_field_moves_to_the_jams() {
        let mut app = app("search");
        let link = "https://open.spotify.com/socialsession/6sGmYyqTAQzeyFVbdBDTyB?si=1";
        let _ = app.update(Message::Lib(Lib::Query(format!(" {link} "))));
        assert_eq!((app.jam.link.as_str(), app.search.query.as_str(), app.prefs.panel), (link, "", Some(Panel::Friends)));
        // Only a press joins it.
        assert!(!app.jam.joining);
        assert!(!app.jam_from_search("a song"), "that's searched for");
    }

    #[test]
    fn joining_says_how_it_went() {
        let mut app = app("join");
        let _ = app.update(Jm::Link("something else".into()).into());
        let _ = app.update(Jm::Join.into());
        assert!(!app.jam.joining && app.jam.error.is_some());
        let _ = app.update(Jm::Link("spotify:socialsession:6sGmYyqTAQzeyFVbdBDTyB".into()).into());
        assert!(app.jam.error.is_none());
        let _ = app.update(Jm::Join.into());
        assert!(app.jam.joining);
        let _ = app.update(Jm::Joined(Err("That Jam has ended".into())).into());
        assert!(!app.jam.joining && app.jam.on.is_none() && app.jam.error.is_some() && !app.jam.link.is_empty());
        app.auth.engine_ready = true;
        let _ = app.update(Jm::Joined(Ok(About::default())).into());
        assert!(app.jam.on.is_some() && app.jam.link.is_empty() && !app.queue_editable(), "the queue is the host's");
        let _ = app.update(Jm::Leave.into());
        assert!(app.jam.on.is_none() && app.queue_editable());
    }

    #[tokio::test]
    async fn a_jam_of_ones_own_leaves_the_queue_to_its_host() {
        let mut app = app("start");
        let _ = app.update(Jm::Start.into());
        assert!(!app.jam.starting && app.jam.error.is_some(), "nothing plays");
        app.player.item = Some(spotidwid_core::queue::Item::default());
        let _ = app.update(Jm::Start.into());
        assert!(app.jam.starting && app.jam.error.is_none());
        let _ = app.update(Jm::Join.into());
        assert!(!app.jam.joining, "one thing at a time");
        app.auth.engine_ready = true;
        let own = About { own: true, link: "https://open.spotify.com/socialsession/abcdefgh12".into(), ..About::default() };
        let _ = app.update(Jm::Started(Ok(own.clone())).into());
        assert!(!app.jam.starting && !app.jam.guest() && app.queue_editable());
        let _ = app.update(Jm::CopyLink.into());
        assert_eq!(app.copied.as_ref(), Some(&own.link));
    }

    #[test]
    fn soloist_plays_somebody_elses_jam() {
        use crate::app::controls::{Ctl, Device, Found};
        let mut app = app("soloist");
        let soloist = Device { id: "s".into(), name: "Spotidwid".into(), kind: "Computer".into(), volume: None, active: true };
        app.engine.engine = crate::app::engine::Engine::Soloist;
        app.engine.bound = Some(soloist.clone());
        app.ctl.devices.remote = Some(soloist.clone());
        app.ctl.devices.remote_playing = true;
        assert!(app.on_soloist());
        app.player.item = Some(spotidwid_core::queue::Item::default());
        let _ = app.update(Jm::Start.into());
        assert!(!app.jam.starting && app.jam.error.is_some(), "it has played nothing yet, so there's no Jam to open for it");
        // It's shown, whatever played before.
        app.ctl.devices.remote = Some(Device { id: "phone".into(), ..soloist.clone() });
        let _ = app.update(Jm::Joined(Ok(About { soloist: true, ..About::default() })).into());
        assert!(app.jam.guest() && app.on_soloist());
        assert!(app.remote_transport(Transport::Toggle).is_none(), "the buttons are the Jam's");
        assert!(app.remote_transport(Transport::Volume(0.5)).is_some(), "how loud it is here isn't");
        assert!(app.remote_queue_add(vec!["spotify:track:a".into()], false).is_none() && app.remote_jump(spotidwid_core::queue::List::Queue, 0).is_none());
        assert!(!app.queue_editable());
        // Spotify may name the host's device.
        let _ = app.update(Ctl::Devices(0, Ok(Found { list: vec![Device { id: "host".into(), ..soloist }], playing: true })).into());
        assert!(app.on_soloist());
        let _ = app.update(Jm::Leave.into());
        assert!(app.on_soloist() && app.jam.on.is_none());
    }
}
