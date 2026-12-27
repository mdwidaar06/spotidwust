//! Joining a Spotify Jam with its link, from the friends' panel. A link
//! pasted into the search field lands there too.
use super::controls::Output;
use super::{err, App, Message};
use crate::prefs::Panel;
use iced::Task;
use spotidwid_core::jam::About;

#[derive(Debug, Default)]
pub struct Jam {
    /// The one joined.
    pub on: Option<About>,
    /// What's pasted into its field.
    pub link: String,
    pub joining: bool,
    /// Why joining failed.
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Jm {
    Link(String),
    Join,
    Joined(Result<About, String>),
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
                if self.jam.joining || self.jam.link.trim().is_empty() {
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
                let (core, link) = (self.core.clone(), self.jam.link.clone());
                return Task::perform(async move { core.jam_join(&link).await.map_err(err) }, |r| Jm::Joined(r).into());
            }
            Jm::Joined(Ok(about)) => {
                (self.jam.joining, self.jam.on) = (false, Some(about));
                self.jam.link.clear();
                // It's heard here: another device of the account falls silent.
                if self.ctl.devices.remote.is_some() {
                    return self.use_device(Output::Here);
                }
            }
            Jm::Joined(Err(e)) => (self.jam.joining, self.jam.error) = (false, Some(e)),
            Jm::Leave => {
                self.jam.on = None;
                return self.leave_jam();
            }
        }
        Task::none()
    }

    /// Leaves it, if there's one.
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
}
