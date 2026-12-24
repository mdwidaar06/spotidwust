//! What Spotify tells its own players about artists and songs, over the
//! built-in player's connection: an artist's popular songs, which the Web API
//! no longer gives to apps like this one, everything they released, and the
//! names of many songs at once.
//! How it's asked is Spotifast's.
use crate::queue::{Item, Named};
use anyhow::{Context, Result};
use librespot_core::{Session, SpotifyId, SpotifyUri};
use librespot_metadata::artist::{Artist, CountryTopTracks};
use librespot_metadata::image::Images;
use librespot_metadata::{Metadata, Track};
use librespot_protocol::extended_metadata::{BatchedEntityRequest, BatchedExtensionResponse, EntityRequest, ExtensionQuery};
use librespot_protocol::extension_kind::ExtensionKind;
use librespot_protocol::metadata as told;
use protobuf::{EnumOrUnknown, Message};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

/// An artist's most played songs where the account is, most played first.
pub async fn popular(session: &Session, artist: &str) -> Result<Vec<Item>> {
    let id = SpotifyId::from_base62(artist)?;
    let artist = Artist::get(session, &SpotifyUri::Artist { id }).await?;
    let uris = most_played(&artist.top_tracks, &session.country()).context("Spotify has no popular songs of this artist here")?;
    songs(session, &uris).await
}

/// The list for `country`, else the one for the whole world, else the only one there is.
fn most_played(lists: &CountryTopTracks, country: &str) -> Option<Vec<String>> {
    let of = |code: &str| lists.iter().find(|list| list.country == code);
    let list = of(country).or_else(|| of("ZZ")).or_else(|| lists.first().filter(|_| lists.len() == 1))?;
    Some(list.tracks.iter().take(10).map(SpotifyUri::to_uri).collect())
}

/// These songs with their names, artists, albums and covers, asked for in one
/// go. What isn't a song, or can't be read, is left out.
pub async fn songs(session: &Session, uris: &[String]) -> Result<Vec<Item>> {
    let request = ask(uris, SONGS);
    if request.entity_request.is_empty() {
        return Ok(Vec::new());
    }
    let found = read(session.spclient().get_extended_metadata(request).await?);
    Ok(uris.iter().filter_map(|uri| found.get(uri).cloned()).collect())
}

/// What to ask about, and how Spotify calls the answer.
type About = (&'static str, ExtensionKind);
const SONGS: About = ("spotify:track:", ExtensionKind::TRACK_V4);
const ALBUMS: About = ("spotify:album:", ExtensionKind::ALBUM_V4);

fn ask(uris: &[String], (prefix, kind): About) -> BatchedEntityRequest {
    let mut request = BatchedEntityRequest::new();
    for uri in uris.iter().filter(|uri| uri.starts_with(prefix)) {
        if request.entity_request.iter().any(|asked: &EntityRequest| &asked.entity_uri == uri) {
            continue;
        }
        let query = vec![ExtensionQuery { extension_kind: EnumOrUnknown::new(kind), ..Default::default() }];
        request.entity_request.push(EntityRequest { entity_uri: uri.clone(), query, ..Default::default() });
    }
    request
}

/// The songs in an answer, by the URI they were asked for with.
fn read(answer: BatchedExtensionResponse) -> HashMap<String, Item> {
    let wanted = answer.extended_metadata.into_iter().filter(|part| part.extension_kind.enum_value() == Ok(ExtensionKind::TRACK_V4));
    wanted
        .flat_map(|part| part.extension_data)
        .filter_map(|one| {
            let message = librespot_protocol::metadata::Track::parse_from_bytes(&one.extension_data.as_ref()?.value).ok()?;
            let song = item(&Track::try_from(&message).ok()?, one.entity_uri.clone());
            (!song.name.is_empty()).then_some((one.entity_uri, song))
        })
        .collect()
}

fn item(track: &Track, uri: String) -> Item {
    let named = |id: &SpotifyUri, name: &str| Named { id: id.to_id(), name: name.to_string() };
    Item {
        uid: 0,
        uri,
        name: track.name.clone(),
        artists: track.artists.iter().map(|a| named(&a.id, &a.name)).collect(),
        album: Some(named(&track.album.id, &track.album.name)),
        show: None,
        image: cover(&track.album.covers).or_else(|| cover(&track.album.cover_group)),
        duration_ms: track.duration.max(0) as u32,
        explicit: track.is_explicit,
    }
}

/// Releases on an artist's page at most, and how many of them may be those of
/// others the artist appears on.
const RELEASES: usize = 300;
const APPEARANCES: usize = 60;
/// Albums asked about at once. Each brings the list of its songs.
const AT_ONCE: usize = 60;

/// Everything an artist released, and what they appear on, as the Web API used
/// to tell it, with an `album_group`.
pub async fn releases(session: &Session, artist: &str) -> Result<Vec<Value>> {
    let id = SpotifyId::from_base62(artist)?;
    let answer = session.spclient().get_artist_metadata(&SpotifyUri::Artist { id }).await?;
    let known = groups(&told::Artist::parse_from_bytes(&answer)?);
    let uris: Vec<String> = known.iter().map(|(uri, _)| uri.clone()).collect();
    let mut albums = HashMap::new();
    // What an answer leaves out is asked for once more, fewer at a time.
    for at_once in [AT_ONCE, AT_ONCE / 4] {
        let missing: Vec<String> = uris.iter().filter(|uri| !albums.contains_key(*uri)).cloned().collect();
        let asked = missing.chunks(at_once).map(|some| async move { session.spclient().get_extended_metadata(ask(some, ALBUMS)).await });
        for answer in futures_util::future::join_all(asked).await {
            match answer {
                Ok(answer) => albums.extend(read_albums(answer)),
                Err(e) => log::warn!("some of the artist's releases: {e}"),
            }
        }
    }
    log::info!("{} of an artist's {} releases over the player's connection", albums.len(), known.len());
    let tagged = known.iter().filter_map(|(uri, group)| {
        let mut album = albums.remove(uri)?;
        album["album_group"] = (*group).into();
        Some(album)
    });
    Ok(tagged.collect())
}

/// Where Spotify's own artist page comes from, and what it asks.
pub(crate) const PARTNER: &str = "https://api-partner.spotify.com/pathfinder/v2/query";
const OVERVIEW: &str = "4bc52527bb77a5f8bbb9afe491e9aa725698d29ab73bff58d49169ee29800167";

/// The releases on Spotify's own artist page: the newest of each kind.
pub async fn overview(session: &Session, http: &reqwest::Client, artist: &str) -> Result<Vec<Value>> {
    let login = session.login5().auth_token().await?;
    let client_token = session.spclient().client_token().await?;
    let query = json!({
        "operationName": "queryArtistOverview",
        "variables": { "uri": format!("spotify:artist:{artist}"), "locale": "", "includePrerelease": true },
        "extensions": { "persistedQuery": { "version": 1, "sha256Hash": OVERVIEW } },
    });
    let answer = http.post(PARTNER).bearer_auth(&login.access_token).header("client-token", client_token).json(&query).send().await?;
    Ok(read_overview(&answer.error_for_status()?.json().await?))
}

fn read_overview(answer: &Value) -> Vec<Value> {
    let page = &answer["data"]["artistUnion"]["discography"];
    let parts = [("albums", "album"), ("singles", "single"), ("compilations", "compilation"), ("popularReleasesAlbums", "")];
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for (part, group) in parts {
        for item in page[part]["items"].as_array().into_iter().flatten() {
            // Of one that came out more than once, the first is the current one.
            let album = item["releases"]["items"].get(0).unwrap_or(item);
            let (Some(uri), Some(name)) = (album["uri"].as_str(), album["name"].as_str()) else { continue };
            let Some(id) = uri.strip_prefix("spotify:album:") else { continue };
            if !seen.insert(id.to_string()) {
                continue;
            }
            let kind = album["type"].as_str().unwrap_or("album").to_lowercase();
            let date = &album["date"];
            let date = match (date["year"].as_u64(), date["month"].as_u64(), date["day"].as_u64()) {
                (Some(year), Some(month), Some(day)) => format!("{year:04}-{month:02}-{day:02}"),
                (Some(year), ..) => format!("{year:04}"),
                _ => String::new(),
            };
            let images: Vec<Value> = album["coverArt"]["sources"].as_array().into_iter().flatten().filter(|i| i["url"].is_string()).cloned().collect();
            let group = if group.is_empty() { kind.as_str() } else { group };
            found.push(json!({
                "id": id, "uri": uri, "name": name, "album_group": group, "album_type": kind, "release_date": date,
                "images": images, "total_tracks": album["tracks"]["totalCount"].as_u64().unwrap_or(0),
            }));
        }
    }
    found
}

/// The albums of an artist with the part of the page each belongs in. Of one
/// that came out more than once, the first is the current one.
fn groups(artist: &told::Artist) -> Vec<(String, &'static str)> {
    let parts = [
        (&artist.album_group, "album", RELEASES),
        (&artist.single_group, "single", RELEASES),
        (&artist.compilation_group, "compilation", RELEASES),
        (&artist.appears_on_group, "appears_on", APPEARANCES),
    ];
    let mut seen = HashSet::new();
    let all = parts.into_iter().flat_map(|(groups, name, most)| {
        let uris = groups.iter().filter_map(|group| SpotifyId::from_raw(group.album.first()?.gid()).ok());
        uris.take(most).map(move |id| (SpotifyUri::Album { id }.to_uri(), name))
    });
    all.filter(|(uri, _)| seen.insert(uri.clone())).take(RELEASES).collect()
}

/// The albums in an answer, by the URI they were asked for with.
fn read_albums(answer: BatchedExtensionResponse) -> HashMap<String, Value> {
    let wanted = answer.extended_metadata.into_iter().filter(|part| part.extension_kind.enum_value() == Ok(ExtensionKind::ALBUM_V4));
    wanted
        .flat_map(|part| part.extension_data)
        .filter_map(|one| {
            let album = told::Album::parse_from_bytes(&one.extension_data.as_ref()?.value).ok()?;
            Some((one.entity_uri.clone(), album_json(&album, &one.entity_uri)?))
        })
        .collect()
}

fn album_json(album: &told::Album, uri: &str) -> Option<Value> {
    let kind = match album.type_() {
        told::album::Type::SINGLE => "single",
        told::album::Type::COMPILATION => "compilation",
        told::album::Type::EP => "ep",
        _ => "album",
    };
    // Some only have a year.
    let date = album.date.as_ref().map(|d| match (d.year(), d.month(), d.day()) {
        (0, ..) => String::new(),
        (year, 0, _) => format!("{year:04}"),
        (year, month, 0) => format!("{year:04}-{month:02}"),
        (year, month, day) => format!("{year:04}-{month:02}-{day:02}"),
    });
    let covers = Images::from(album.cover_group.get_or_default());
    let image = cover(&covers).or_else(|| cover(&album.cover.as_slice().into()));
    let songs: usize = album.disc.iter().map(|disc| disc.track.len()).sum();
    (!album.name().is_empty()).then(|| {
        json!({
            "id": uri.rsplit(':').next(), "uri": uri, "name": album.name(), "album_type": kind, "release_date": date.unwrap_or_default(),
            "images": image.map(|url| json!({ "url": url, "width": 300, "height": 300 })).into_iter().collect::<Vec<_>>(), "total_tracks": songs,
        })
    })
}

/// The cover of about 300 pixels, as the lists show it.
fn cover(images: &Images) -> Option<String> {
    let image = images.iter().min_by_key(|image| (image.width - 300).abs())?;
    Some(format!("https://i.scdn.co/image/{}", image.id.to_base16()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use librespot_metadata::artist::TopTracks;
    use librespot_protocol::extended_metadata::EntityExtensionDataArray;
    use librespot_protocol::entity_extension_data::EntityExtensionData;

    const A: &str = "spotify:track:4uLU6hMCjMI75M1A2tKUQC";
    const B: &str = "spotify:track:7ouMYWpwJ422jRcDASZB7P";

    fn list(country: &str, uri: &str) -> TopTracks {
        TopTracks { country: country.into(), tracks: librespot_metadata::track::Tracks(vec![SpotifyUri::from_uri(uri).unwrap()]) }
    }

    #[test]
    fn popular_songs_are_those_of_the_country_then_the_world() {
        let lists = CountryTopTracks(vec![list("ZZ", A), list("SE", B)]);
        assert_eq!(most_played(&lists, "SE"), Some(vec![B.to_string()]));
        assert_eq!(most_played(&lists, "FR"), Some(vec![A.to_string()]));
        // The account's country may not be known yet.
        assert_eq!(most_played(&CountryTopTracks(vec![list("SE", B)]), ""), Some(vec![B.to_string()]));
        assert_eq!(most_played(&CountryTopTracks::default(), "SE"), None);
    }

    #[test]
    fn songs_are_asked_for_once_and_read_with_their_cover() {
        let asked = ask(&[A.into(), B.into(), A.into(), "spotify:episode:x".into()], SONGS);
        assert_eq!(asked.entity_request.iter().map(|e| e.entity_uri.as_str()).collect::<Vec<_>>(), [A, B]);

        let gid = |n: u8| Some(vec![n; 16]);
        let artist = told::Artist { gid: gid(2), name: Some("Paper".into()), ..Default::default() };
        let picture = |byte: u8, width: i32| told::Image { file_id: Some(vec![byte; 20]), width: Some(width), height: Some(width), ..Default::default() };
        let mut album = told::Album { gid: gid(3), name: Some("Kites".into()), artist: vec![artist.clone()], ..Default::default() };
        album.cover_group = protobuf::MessageField::some(told::ImageGroup { image: vec![picture(1, 64), picture(2, 300), picture(3, 640)], ..Default::default() });
        let song = told::Track { gid: gid(1), name: Some("Lift".into()), artist: vec![artist], album: protobuf::MessageField::some(album), duration: Some(61_000), ..Default::default() };
        let any = protobuf::well_known_types::any::Any { value: song.write_to_bytes().unwrap(), ..Default::default() };
        let data = EntityExtensionData { entity_uri: A.into(), extension_data: protobuf::MessageField::some(any), ..Default::default() };
        let gone = EntityExtensionData { entity_uri: B.into(), ..Default::default() };
        let part = EntityExtensionDataArray { extension_kind: EnumOrUnknown::new(ExtensionKind::TRACK_V4), extension_data: vec![data, gone], ..Default::default() };
        let found = read(BatchedExtensionResponse { extended_metadata: vec![part], ..Default::default() });
        assert_eq!(found.len(), 1);
        let item = &found[A];
        assert_eq!((item.name.as_str(), item.artists[0].name.as_str(), item.album.as_ref().unwrap().name.as_str(), item.duration_ms), ("Lift", "Paper", "Kites", 61_000));
        assert_eq!(item.image.as_deref(), Some(format!("https://i.scdn.co/image/{}", "02".repeat(20)).as_str()));
    }

    #[test]
    fn spotifys_artist_page_has_releases_too() {
        let album = |id: &str, kind: &str| json!({ "uri": format!("spotify:album:{id}"), "name": id, "type": kind, "date": { "year": 2024, "month": 3, "day": 9 }, "coverArt": { "sources": [{ "url": "u", "width": 300, "height": 300 }] }, "tracks": { "totalCount": 5 } });
        let group = |id: &str, kind: &str| json!({ "releases": { "items": [album(id, kind)] } });
        let answer = json!({ "data": { "artistUnion": { "discography": {
            "albums": { "items": [group("a", "ALBUM"), { "releases": { "items": [] } }] }, "singles": { "items": [group("s", "EP")] },
            "popularReleasesAlbums": { "items": [album("a", "ALBUM"), album("p", "SINGLE")] },
        } } } });
        let found = read_overview(&answer);
        let seen: Vec<_> = found.iter().map(|a| (a["id"].as_str().unwrap(), a["album_group"].as_str().unwrap(), a["album_type"].as_str().unwrap())).collect();
        assert_eq!(seen, [("a", "album", "album"), ("s", "single", "ep"), ("p", "single", "single")]);
        assert_eq!((found[0]["release_date"].as_str(), found[0]["total_tracks"].as_u64()), (Some("2024-03-09"), Some(5)));
        assert!(read_overview(&json!({ "errors": [] })).is_empty());
    }

    #[test]
    fn an_artists_releases_know_their_part_of_the_page() {
        let gid = |n: u8| Some(vec![n; 16]);
        let uri = |n: u8| SpotifyUri::Album { id: SpotifyId::from_raw(&[n; 16]).unwrap() }.to_uri();
        let group = |all: &[u8]| told::AlbumGroup { album: all.iter().map(|n| told::Album { gid: gid(*n), ..Default::default() }).collect(), ..Default::default() };
        // The second album came out twice, and one single is also on the list of appearances.
        let artist = told::Artist { album_group: vec![group(&[1]), group(&[2, 9]), group(&[])], single_group: vec![group(&[3])], appears_on_group: vec![group(&[3]), group(&[4])], ..Default::default() };
        assert_eq!(groups(&artist), [(uri(1), "album"), (uri(2), "album"), (uri(3), "single"), (uri(4), "appears_on")]);

        let song = || told::Track { gid: gid(7), ..Default::default() };
        let picture = |byte: u8, width: i32| told::Image { file_id: Some(vec![byte; 20]), width: Some(width), height: Some(width), ..Default::default() };
        let mut album = told::Album { gid: gid(1), name: Some("Kites".into()), type_: Some(EnumOrUnknown::new(told::album::Type::EP)), ..Default::default() };
        album.date = protobuf::MessageField::some(told::Date { year: Some(2024), month: Some(3), day: Some(9), ..Default::default() });
        album.cover_group = protobuf::MessageField::some(told::ImageGroup { image: vec![picture(1, 64), picture(2, 300)], ..Default::default() });
        album.disc = vec![told::Disc { track: vec![song(), song()], ..Default::default() }, told::Disc { track: vec![song()], ..Default::default() }];
        let read = album_json(&album, &uri(1)).unwrap();
        assert_eq!((read["name"].as_str(), read["album_type"].as_str(), read["release_date"].as_str(), read["total_tracks"].as_u64()), (Some("Kites"), Some("ep"), Some("2024-03-09"), Some(3)));
        assert_eq!(read["images"][0]["url"], format!("https://i.scdn.co/image/{}", "02".repeat(20)));
        album.date = protobuf::MessageField::some(told::Date { year: Some(1998), ..Default::default() });
        assert_eq!(album_json(&album, &uri(1)).unwrap()["release_date"], "1998");
        assert_eq!(album_json(&told::Album::default(), &uri(1)), None, "one without a name is gone");
    }
}
