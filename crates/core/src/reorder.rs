//! Changes what comes next on Spotify Soloist, whose own line only takes
//! songs to add. Spotify's apps do it for any device they control: they send
//! it all of the songs to come, in their new order. The song that plays isn't
//! part of it, so it goes on undisturbed.
//!
//! For that this app joins the account's devices, out of sight and unable to
//! play, asks what the player has next, and leaves again.
use crate::queue::List;
use crate::web::kind_of;
use anyhow::{bail, ensure, Context as _, Result};
use futures_util::StreamExt;
use librespot_core::dealer::protocol::Message as Pushed;
use librespot_core::Session;
use librespot_protocol::connect::{Capabilities, Cluster, Device, DeviceInfo, MemberType, PutStateReason, PutStateRequest};
use librespot_protocol::devices::DeviceType;
use librespot_protocol::player::ProvidedTrack;
use protobuf::{EnumOrUnknown, Message, MessageField};
use reqwest::header::{HeaderMap, HeaderValue, CONTENT_TYPE};
use reqwest::Method;
use serde_json::{json, Value};
use std::time::Duration;

/// How often the line for news is looked at: whether its session still is.
const LOOK: Duration = Duration::from_secs(60);

/// A change to the songs to come. Places are counted among those of a list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Edit {
    Move { list: List, from: usize, to_list: List, to: usize },
    Remove { list: List, index: usize },
    /// Takes out what was added by hand.
    Clear,
}

/// Makes `edit` on the device `player`. `uri`: the song it is about, to be
/// sure that the queue hasn't moved on.
pub async fn edit(session: &Session, player: &str, edit: Edit, uri: Option<&str>) -> Result<()> {
    listen(session).await?;
    let me = session.device_id().to_string();
    let done = change(session, &me, player, edit, uri).await;
    if let Err(e) = session.spclient().delete_connect_state_request().await {
        log::debug!("couldn't leave the account's devices: {e}");
    }
    done
}

async fn change(session: &Session, me: &str, player: &str, edit: Edit, uri: Option<&str>) -> Result<()> {
    let answer = session.spclient().put_connect_state_request(&hello(me)).await?;
    let cluster = Cluster::parse_from_bytes(&answer)?;
    ensure!(cluster.active_device_id == player, "it isn't the device that plays");
    let state = cluster.player_state.as_ref().context("Spotify didn't say what comes next")?;
    let mut next = state.next_tracks.clone();
    apply(&mut next, edit, uri)?;
    let body = order(&next, &state.prev_tracks, &state.queue_revision).to_string();
    let to = format!("/connect-state/v1/player/command/from/{me}/to/{player}");
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    session.spclient().request_as_json(&Method::POST, &to, Some(headers), Some(&body)).await?;
    Ok(())
}

/// Opens the line Spotify sends news over, once for each session: only who
/// listens there may see the account's devices.
pub(crate) async fn listen(session: &Session) -> Result<()> {
    if !session.connection_id().is_empty() {
        return Ok(());
    }
    let named = |news: Pushed| Ok(news.headers.get("Spotify-Connection-Id").cloned().unwrap_or_default());
    let mut names = session.dealer().listen_for("hm://pusher/v1/connections/", named)?;
    session.dealer().start().await?;
    let first = names.next().await.context("Spotify closed the line")??;
    ensure!(!first.is_empty(), "Spotify didn't name the line");
    session.set_connection_id(&first);
    let session = session.clone();
    tokio::spawn(async move {
        // It gets another name each time it's opened again.
        while !session.is_invalid() {
            match tokio::time::timeout(LOOK, names.next()).await {
                Ok(Some(Ok(name))) if !name.is_empty() => session.set_connection_id(&name),
                Ok(None) => break,
                _ => {}
            }
        }
        session.dealer().close().await;
    });
    Ok(())
}

/// Says that this app is there, as a remote control that nobody sees.
pub(crate) fn hello(me: &str) -> PutStateRequest {
    let info = DeviceInfo {
        can_play: false,
        name: "Spotidwid".into(),
        device_id: me.into(),
        device_type: EnumOrUnknown::new(DeviceType::COMPUTER),
        capabilities: MessageField::some(Capabilities { can_be_player: false, hidden: true, needs_full_player_state: true, ..Default::default() }),
        ..Default::default()
    };
    PutStateRequest {
        device: MessageField::some(Device { device_info: MessageField::some(info), ..Default::default() }),
        member_type: EnumOrUnknown::new(MemberType::CONNECT_STATE),
        put_state_reason: EnumOrUnknown::new(PutStateReason::NEW_DEVICE),
        is_active: false,
        ..Default::default()
    }
}

fn added(track: &ProvidedTrack) -> bool {
    track.provider == "queue"
}

/// Where the songs of `list` are among all that comes next.
fn places(next: &[ProvidedTrack], list: List) -> Vec<usize> {
    // Markers that aren't songs are in it too.
    let song = |t: &ProvidedTrack| matches!(kind_of(&t.uri), "track" | "episode");
    next.iter().enumerate().filter(|(_, t)| song(t) && added(t) == (list == List::Queue)).map(|(i, _)| i).collect()
}

fn apply(next: &mut Vec<ProvidedTrack>, edit: Edit, uri: Option<&str>) -> Result<()> {
    let take = |next: &mut Vec<ProvidedTrack>, list, index: usize| {
        let place = places(next, list).get(index).copied().filter(|at| uri.is_none_or(|uri| next[*at].uri == uri));
        let Some(place) = place else { bail!("the queue has just changed, so try it again") };
        Ok(next.remove(place))
    };
    match edit {
        Edit::Clear => next.retain(|track| !added(track)),
        Edit::Remove { list, index } => {
            take(next, list, index)?;
        }
        Edit::Move { list, from, to_list, to } => {
            let mut track = take(next, list, from)?;
            if to_list == List::Queue && !added(&track) {
                // From now on it's one added by hand.
                track.provider = "queue".into();
                track.metadata.insert("is_queued".into(), "true".into());
                let taken = |n: &usize| next.iter().any(|t| t.uid == format!("q{n}"));
                track.uid = format!("q{}", (0..).find(|n| !taken(n)).unwrap_or_default());
            }
            let there = places(next, to_list);
            let after_queue = || places(next, List::Queue).last().map_or(0, |last| last + 1);
            let place = there.get(to).copied().or(there.last().map(|last| last + 1)).unwrap_or_else(after_queue);
            next.insert(place, track);
        }
    }
    Ok(())
}

/// What tells a player its songs to come.
fn order(next: &[ProvidedTrack], before: &[ProvidedTrack], revision: &str) -> Value {
    let tracks = |list: &[ProvidedTrack]| -> Vec<Value> { list.iter().map(|t| json!({ "uri": t.uri, "uid": t.uid, "provider": t.provider, "metadata": t.metadata })).collect() };
    let id = format!("{:032x}", rand::random::<u128>());
    json!({
        "command": {
            "endpoint": "set_queue",
            "next_tracks": tracks(next),
            "prev_tracks": tracks(before),
            "queue_revision": revision,
            "logging_params": { "command_id": id },
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use librespot_core::dealer::protocol::Command;

    fn track(uri: &str, provider: &str) -> ProvidedTrack {
        ProvidedTrack { uri: uri.into(), uid: format!("uid-{uri}"), provider: provider.into(), ..Default::default() }
    }

    fn next() -> Vec<ProvidedTrack> {
        let song = |name: &str, provider| track(&format!("spotify:track:{name}"), provider);
        vec![song("q1", "queue"), song("q2", "queue"), song("a", "context"), song("b", "context"), track("spotify:delimiter", "context"), song("c", "context")]
    }

    fn names(next: &[ProvidedTrack]) -> String {
        next.iter().map(|t| t.uri.rsplit(':').next().unwrap()).collect::<Vec<_>>().join(" ")
    }

    fn after(edit: Edit, uri: Option<&str>) -> Result<String> {
        let mut next = next();
        apply(&mut next, edit, uri)?;
        Ok(names(&next))
    }

    #[test]
    fn songs_move_within_and_between_the_two_lists() {
        let moved = |list, from, to_list, to| after(Edit::Move { list, from, to_list, to }, None).unwrap();
        assert_eq!(moved(List::Queue, 0, List::Queue, 1), "q2 q1 a b delimiter c");
        assert_eq!(moved(List::Context, 1, List::Context, 0), "q1 q2 b a delimiter c");
        assert_eq!(moved(List::Context, 0, List::Context, 9), "q1 q2 b delimiter c a");
        assert_eq!(moved(List::Context, 2, List::Queue, 1), "q1 c q2 a b delimiter");
        assert_eq!(after(Edit::Remove { list: List::Context, index: 2 }, Some("spotify:track:c")).unwrap(), "q1 q2 a b delimiter");
        assert_eq!(after(Edit::Clear, None).unwrap(), "a b delimiter c");
    }

    #[test]
    fn a_song_from_the_list_becomes_one_added_by_hand() {
        let mut next = next();
        apply(&mut next, Edit::Clear, None).unwrap();
        apply(&mut next, Edit::Move { list: List::Context, from: 1, to_list: List::Queue, to: 0 }, None).unwrap();
        assert_eq!(names(&next), "b a delimiter c");
        assert_eq!((next[0].provider.as_str(), next[0].uid.as_str(), next[0].metadata["is_queued"].as_str()), ("queue", "q0", "true"));
    }

    #[test]
    fn nothing_is_sent_when_the_queue_has_moved_on() {
        assert!(after(Edit::Remove { list: List::Queue, index: 0 }, Some("spotify:track:q2")).is_err());
        assert!(after(Edit::Remove { list: List::Queue, index: 5 }, None).is_err());
    }

    #[test]
    fn a_player_understands_the_order() {
        // As librespot reads what Spotify's own apps send to it.
        let command = order(&next(), &[track("spotify:track:z", "context")], "123")["command"].clone();
        let Ok(Command::SetQueue(read)) = serde_json::from_value::<Command>(command) else { panic!("not understood") };
        assert_eq!((names(&read.next_tracks), names(&read.prev_tracks), read.queue_revision.as_str()), ("q1 q2 a b delimiter c".into(), "z".into(), "123"));
        assert_eq!(read.next_tracks, next());
    }
}
