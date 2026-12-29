//! The folders the account's playlists are in. Spotify's Web API leaves them
//! out, so they come over the built-in player's connection, as Spotify's own
//! apps get them. They're only read, never changed.
use anyhow::{ensure, Result};
use librespot_core::Session;
use librespot_protocol::playlist4_external::SelectedListContent;
use protobuf::Message;
use serde::{Deserialize, Serialize};

/// Spotify sends this many at a time.
const PAGE: usize = 500;
/// More than anybody has; a list that never ends has to end.
const MOST: usize = 20_000;

/// The list of playlists from its top: where a folder starts, what's in it,
/// and where it ends. Folders can be in folders.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mark {
    Playlist(String),
    Folder { id: String, name: String },
    End,
}

/// All of the account's.
pub async fn all(session: &Session) -> Result<Vec<Mark>> {
    let (mut marks, mut from) = (Vec::new(), 0);
    loop {
        let bytes = session.spclient().get_rootlist(from, Some(PAGE)).await?;
        let page = SelectedListContent::parse_from_bytes(&bytes)?;
        let items = &page.contents.items;
        marks.extend(items.iter().filter_map(|item| mark(item.uri())));
        from += items.len();
        if items.is_empty() || from >= page.length().max(0) as usize {
            return Ok(marks);
        }
        ensure!(from < MOST, "Spotify's list of playlists doesn't end");
    }
}

fn mark(uri: &str) -> Option<Mark> {
    let mut parts = uri.strip_prefix("spotify:")?.split(':');
    match parts.next()? {
        "start-group" => {
            let id = parts.next()?.to_string();
            let name = parts.next().unwrap_or_default().replace('+', " ");
            let name = urlencoding::decode(&name).map_or_else(|_| name.clone(), |n| n.into_owned()).trim().to_string();
            Some(Mark::Folder { id, name: if name.is_empty() { "Folder".into() } else { name } })
        }
        "end-group" => Some(Mark::End),
        "playlist" => Some(Mark::Playlist(parts.next()?.to_string())),
        // As they were written long ago.
        "user" => (parts.nth(1)? == "playlist").then(|| parts.next()).flatten().map(|id| Mark::Playlist(id.to_string())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_read() {
        let folder = |name: &str| Some(Mark::Folder { id: "f1".into(), name: name.into() });
        assert_eq!(mark("spotify:start-group:f1:Road+trips+%26+caf%C3%A9s"), folder("Road trips & cafés"));
        assert_eq!(mark("spotify:start-group:f1:"), folder("Folder"));
        assert_eq!(mark("spotify:end-group:f1"), Some(Mark::End));
        let playlist = Some(Mark::Playlist("p1".into()));
        assert_eq!((mark("spotify:playlist:p1"), mark("spotify:user:ana:playlist:p1")), (playlist.clone(), playlist));
        assert_eq!((mark("spotify:collection"), mark("nonsense")), (None, None));
    }
}
