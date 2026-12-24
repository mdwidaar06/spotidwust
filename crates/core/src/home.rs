//! Spotify's own Home, as far as its players tell it: what it makes for you,
//! your top mixes and what the artists you follow released. The Web API has
//! none of this. And playlists that aren't yours, which it no longer shows
//! to apps like this one. How it's asked is Spotifast's, after Psst's.
use crate::details::PARTNER;
use anyhow::{ensure, Context, Result};
use librespot_core::{Session, SpotifyId};
use librespot_protocol::playlist4_external::SelectedListContent;
use protobuf::Message;
use serde_json::{json, Value};
use std::collections::HashSet;

const MADE_FOR_YOU: &str = "spotify:section:0JQ5DAUnp4wcj0bCb3wh3S";
const TOP_MIXES: &str = "spotify:section:0JQ5DAnM3wGh0gz1MXnu89";
const SECTION: &str = "eb3fba2d388cf4fc4d696b1757a58584e9538a3b515ea742e9cc9465807340be";
const WHATS_NEW: &str = "d889c8c936ab192af8ced595427f5ba2acdf63478fdc0a181c8d477f8322630e";
/// The DJ isn't a playlist anything but Spotify's own apps can play.
const DJ: &str = "spotify:playlist:37i9dQZF1EYkqdzj48dyYq";
/// Cards of a shelf at most.
const CARDS: usize = 20;
/// Songs of a playlist asked for in one go, and at most.
const SONGS_AT_ONCE: usize = 200;
const SONGS: usize = 5000;

/// The shelves, each as the Web API would list playlists and albums. One that
/// didn't come is empty.
#[derive(Debug, Clone, Default)]
pub struct Shelves {
    pub made_for_you: Vec<Value>,
    pub top_mixes: Vec<Value>,
    pub new_releases: Vec<Value>,
}

/// Everything at once. An error only when nothing came.
pub async fn shelves(session: &Session, http: &reqwest::Client, web_token: &str) -> Result<Shelves> {
    let login = session.login5().auth_token().await?;
    let client_token = session.spclient().client_token().await?;
    let country = session.country();
    let timezone = iana_time_zone::get_timezone().unwrap_or_else(|_| "UTC".into());
    let section = |uri: &str| {
        json!({
            "operationName": "homeSection",
            "variables": { "uri": uri, "country": country, "timeZone": timezone, "sp_t": web_token, "sectionItemsLimit": CARDS, "sectionItemsOffset": 0 },
            "extensions": { "persistedQuery": { "version": 1, "sha256Hash": SECTION } },
        })
    };
    let news = json!({
        "operationName": "queryWhatsNewFeed",
        "variables": { "offset": 0, "limit": CARDS, "onlyUnPlayedItems": false, "includedContentTypes": ["ALBUM"], "includeEpisodeContentRatingsV2": false },
        "extensions": { "persistedQuery": { "version": 1, "sha256Hash": WHATS_NEW } },
    });
    let ask = |query: Value| {
        let request = http.post(PARTNER).bearer_auth(&login.access_token).header("client-token", &client_token).json(&query);
        async move { anyhow::Ok(request.send().await?.error_for_status()?.json::<Value>().await?) }
    };
    let (made, mixes, news) = tokio::join!(ask(section(MADE_FOR_YOU)), ask(section(TOP_MIXES)), ask(news));
    let mut failed = None;
    let mut read = |what: &str, answer: Result<Value>, read: fn(&Value) -> Option<Vec<Value>>| {
        let found = answer.and_then(|a| read(&a).context("Spotify's answer had no such part"));
        found.unwrap_or_else(|e| {
            log::info!("Home's {what}: {e:#}");
            failed = Some(e);
            Vec::new()
        })
    };
    let found = Shelves {
        made_for_you: read("made for you", made, read_section),
        top_mixes: read("top mixes", mixes, read_section),
        new_releases: read("new releases", news, read_news),
    };
    match failed {
        Some(e) if found.made_for_you.is_empty() && found.top_mixes.is_empty() && found.new_releases.is_empty() => Err(e),
        _ => Ok(found),
    }
}

fn read_section(answer: &Value) -> Option<Vec<Value>> {
    let sections = answer["data"]["homeSections"]["sections"].as_array()?;
    let mut seen = HashSet::new();
    let items = sections.iter().filter_map(|s| s["sectionItems"]["items"].as_array()).flatten();
    let cards = items.filter_map(|item| {
        let data = &item["content"]["data"];
        let uri = data["uri"].as_str().filter(|uri| *uri != DJ && data["__typename"] == "Playlist")?;
        let id = uri.strip_prefix("spotify:playlist:")?;
        let name = data["name"].as_str()?;
        if !seen.insert(uri) {
            return None;
        }
        let owner = &data["ownerV2"]["data"];
        let images: Vec<&Value> = data["images"]["items"].as_array().into_iter().flatten().filter_map(|i| i["sources"].as_array()).flatten().collect();
        Some(json!({
            "id": id, "uri": uri, "name": name, "description": data["description"].as_str().unwrap_or_default(), "images": images,
            "owner": { "id": owner["uri"].as_str().and_then(|u| u.strip_prefix("spotify:user:")), "display_name": owner["name"].as_str().unwrap_or("Spotify") },
        }))
    });
    Some(cards.collect())
}

/// The albums in What's New, newest first as Spotify has them.
fn read_news(answer: &Value) -> Option<Vec<Value>> {
    let items = answer["data"]["whatsNewFeedItems"]["items"].as_array()?;
    let mut seen = HashSet::new();
    let albums = items.iter().filter_map(|item| {
        let data = &item["content"]["data"];
        let uri = data["uri"].as_str().filter(|uri| data["__typename"] == "Album" && seen.insert(uri.to_string()))?;
        let artists: Vec<Value> = data["artists"]["items"].as_array().into_iter().flatten()
            .map(|a| json!({ "id": a["uri"].as_str().map(crate::web::id_of), "name": a["profile"]["name"] }))
            .collect();
        Some(json!({
            "id": uri.strip_prefix("spotify:album:")?, "uri": uri, "name": data["name"].as_str()?, "artists": artists, "images": data["coverArt"]["sources"],
            "album_type": data["albumType"].as_str().unwrap_or("album").to_lowercase(),
        }))
    });
    Some(albums.collect())
}

/// Any playlist and its songs, as the Web API would tell them.
pub async fn playlist(session: &Session, id: &str) -> Result<(Value, Vec<Value>)> {
    let list_id = SpotifyId::from_base62(id)?;
    let mut uris: Vec<String> = Vec::new();
    let mut info = Value::Null;
    loop {
        let answer = session.spclient().get_playlist_range(&list_id, uris.len(), 1000).await?;
        let list = SelectedListContent::parse_from_bytes(&answer)?;
        if info.is_null() {
            info = about(id, &list);
        }
        let more = list.contents.items.len();
        uris.extend(list.contents.items.iter().map(|item| item.uri().to_string()));
        if more == 0 || uris.len() >= (list.length().max(0) as usize).min(SONGS) {
            break;
        }
    }
    let mut items = Vec::with_capacity(uris.len());
    for some in uris.chunks(SONGS_AT_ONCE) {
        items.extend(crate::details::songs(session, some).await?.iter().map(|song| json!({ "track": as_track(song) })));
    }
    ensure!(!items.is_empty() || uris.is_empty(), "none of the playlist's songs came");
    Ok((info, items))
}

fn about(id: &str, list: &SelectedListContent) -> Value {
    let a = &list.attributes;
    let size = |name: &str| a.picture_size.iter().find(|p| p.target_name() == name);
    let picture = size("large").or_else(|| size("default")).or_else(|| a.picture_size.last()).map(|p| p.url().to_string()).filter(|url| url.starts_with("https://"));
    let picture = picture.or_else(|| (a.picture().len() == 20).then(|| format!("https://i.scdn.co/image/{}", a.picture().iter().map(|b| format!("{b:02x}")).collect::<String>())));
    let owner = list.owner_username();
    json!({
        "id": id, "uri": format!("spotify:playlist:{id}"), "name": a.name(), "description": a.description(), "collaborative": a.collaborative(),
        "images": picture.map(|url| json!({ "url": url })).into_iter().collect::<Vec<_>>(),
        "owner": { "id": owner, "display_name": if owner == "spotify" { "Spotify" } else { owner } },
        "tracks": { "total": list.length() },
    })
}

/// A song as the Web API has it.
fn as_track(song: &crate::queue::Item) -> Value {
    let named = |n: &crate::queue::Named| json!({ "id": n.id, "name": n.name });
    let mut album = song.album.as_ref().map(named).unwrap_or_default();
    if let Some(url) = &song.image {
        album["images"] = json!([{ "url": url, "width": 300 }]);
    }
    json!({
        "id": song.track_id(), "uri": song.uri, "type": "track", "name": song.name, "artists": song.artists.iter().map(named).collect::<Vec<_>>(),
        "album": album, "duration_ms": song.duration_ms, "explicit": song.explicit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::queue::{Item, Named};

    #[test]
    fn a_shelf_keeps_spotifys_order_and_leaves_out_what_cant_play() {
        let list = |uri: &str, name: &str| json!({ "content": { "data": { "__typename": "Playlist", "uri": uri, "name": name, "description": "Ana and more",
            "images": { "items": [{ "sources": [{ "url": "https://i/a", "width": 300 }] }] }, "ownerV2": { "data": { "uri": "spotify:user:spotify", "name": "Spotify" } } } } });
        let items = json!([list("spotify:playlist:m1", "Daily Mix 1"), list(DJ, "DJ"), { "content": null }, { "content": { "data": { "__typename": "Artist", "uri": "spotify:artist:a", "name": "A" } } }, list("spotify:playlist:m1", "again"), list("spotify:playlist:m2", "Daily Mix 2")]);
        let found = read_section(&json!({ "data": { "homeSections": { "sections": [{ "sectionItems": { "items": items } }] } } })).unwrap();
        assert_eq!(found.iter().map(|p| p["name"].as_str().unwrap()).collect::<Vec<_>>(), ["Daily Mix 1", "Daily Mix 2"]);
        assert_eq!((found[0]["id"].as_str(), found[0]["owner"]["display_name"].as_str(), crate::web::img(&found[0]["images"], 300).as_deref()), (Some("m1"), Some("Spotify"), Some("https://i/a")));
        assert!(read_section(&json!({ "errors": [{ "message": "no" }], "data": null })).is_none(), "not the same as an empty shelf");
    }

    #[test]
    fn new_releases_are_albums_only() {
        let items = json!([
            { "content": { "data": { "__typename": "Album", "uri": "spotify:album:x", "name": "X", "albumType": "SINGLE", "artists": { "items": [{ "uri": "spotify:artist:a", "profile": { "name": "Ana" } }] }, "coverArt": { "sources": [] } } } },
            { "content": { "data": { "__typename": "Episode", "uri": "spotify:episode:e", "name": "E" } } },
        ]);
        let found = read_news(&json!({ "data": { "whatsNewFeedItems": { "items": items } } })).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!((found[0]["id"].as_str(), found[0]["album_type"].as_str(), found[0]["artists"][0]["name"].as_str()), (Some("x"), Some("single"), Some("Ana")));
    }

    #[test]
    fn a_song_told_as_the_web_api_does_reads_back_the_same() {
        let named = |id: &str, name: &str| Named { id: id.into(), name: name.into() };
        let song = Item { uri: "spotify:track:t".into(), name: "T".into(), artists: vec![named("a", "Ana")], album: Some(named("b", "B")), image: Some("https://i/b".into()), duration_ms: 1000, explicit: true, ..Item::default() };
        let back = crate::web::to_item(&as_track(&song), None).unwrap();
        assert_eq!((back.uri, back.name, back.artists, back.album, back.image, back.duration_ms, back.explicit), (song.uri, song.name, song.artists, song.album, song.image, song.duration_ms, song.explicit));
    }
}
