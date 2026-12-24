//! What Spotify tells its own players about artists and songs, over the
//! built-in player's connection: an artist's popular songs, which the Web API
//! no longer gives to apps like this one, and the names of many songs at once.
//! How it's asked is Spotifast's.
use crate::queue::{Item, Named};
use anyhow::{Context, Result};
use librespot_core::{Session, SpotifyId, SpotifyUri};
use librespot_metadata::artist::{Artist, CountryTopTracks};
use librespot_metadata::image::Images;
use librespot_metadata::{Metadata, Track};
use librespot_protocol::extended_metadata::{BatchedEntityRequest, BatchedExtensionResponse, EntityRequest, ExtensionQuery};
use librespot_protocol::extension_kind::ExtensionKind;
use protobuf::{EnumOrUnknown, Message};
use std::collections::HashMap;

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
    let request = ask(uris);
    if request.entity_request.is_empty() {
        return Ok(Vec::new());
    }
    let found = read(session.spclient().get_extended_metadata(request).await?);
    Ok(uris.iter().filter_map(|uri| found.get(uri).cloned()).collect())
}

fn ask(uris: &[String]) -> BatchedEntityRequest {
    let mut request = BatchedEntityRequest::new();
    for uri in uris.iter().filter(|uri| uri.starts_with("spotify:track:")) {
        if request.entity_request.iter().any(|asked: &EntityRequest| &asked.entity_uri == uri) {
            continue;
        }
        let query = vec![ExtensionQuery { extension_kind: EnumOrUnknown::new(ExtensionKind::TRACK_V4), ..Default::default() }];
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
    use librespot_protocol::metadata as told;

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
        let asked = ask(&[A.into(), B.into(), A.into(), "spotify:episode:x".into()]);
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
}
