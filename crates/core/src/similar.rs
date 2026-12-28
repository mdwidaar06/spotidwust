//! Songs like the ones in a list: what plays on after its end, and what a
//! playlist's page suggests to add. Spotify picks them, over the built-in
//! player's connection, as it does for its own apps.
use crate::queue::Item;
use anyhow::{Context, Result};
use librespot_core::Session;
use librespot_protocol::autoplay_context_request::AutoplayContextRequest;
use reqwest::header::{HeaderMap, HeaderValue, CONTENT_TYPE};
use reqwest::Method;
use serde_json::{json, Value};
use std::collections::HashSet;

/// This many come at once.
pub const COUNT: usize = 25;
/// Spotify is told of this many songs that played last.
pub const RECENT: usize = 10;

/// Songs to go on with after the list `context`, or after a single song.
/// `recent`: what played last, newest first. None of `had` is among them.
pub async fn after(session: &Session, context: Option<&str>, recent: &[String], had: &HashSet<String>) -> Result<Vec<Item>> {
    let song = recent.first().map(String::as_str);
    let mut why = anyhow::anyhow!("there is nothing to go by");
    // Not every list is one Spotify has something for; for a song it always does.
    for seed in context.into_iter().chain(song) {
        match found(session, seed, recent).await {
            Ok(uris) => {
                let uris = fresh(uris, had);
                if !uris.is_empty() {
                    return crate::details::songs(session, &uris).await;
                }
                why = anyhow::anyhow!("nothing new came");
            }
            Err(e) => why = e,
        }
    }
    Err(why)
}

async fn found(session: &Session, seed: &str, recent: &[String]) -> Result<Vec<String>> {
    let request = AutoplayContextRequest { context_uri: Some(seed.into()), recent_track_uri: recent.to_vec(), ..Default::default() };
    let context = session.spclient().get_autoplay_context(&request).await?;
    let uris: Vec<String> = context.pages.iter().flat_map(|page| &page.tracks).map(|track| track.uri().to_string()).collect();
    if !uris.is_empty() {
        return Ok(uris);
    }
    // Only where they are.
    let page = context.pages.iter().flat_map(|page| [page.page_url(), page.next_page_url()]).find(|url| !url.is_empty()).context("Spotify sent no songs")?;
    let page: Value = serde_json::from_slice(&session.spclient().get_next_page(page).await?)?;
    Ok(page["tracks"].as_array().into_iter().flatten().filter_map(|track| Some(track["uri"].as_str()?.to_string())).collect())
}

/// Songs that would go well with a playlist that has `had`.
pub async fn suggested(session: &Session, playlist: &str, had: &HashSet<String>, newest: &[String]) -> Result<Vec<Item>> {
    match extend(session, playlist, had).await {
        Ok(uris) if !uris.is_empty() => return crate::details::songs(session, &uris).await,
        Ok(_) => log::info!("Spotify suggests nothing for this playlist"),
        Err(e) => log::info!("suggestions for a playlist: {e:#}"),
    }
    after(session, Some(playlist), newest, had).await
}

/// What Spotify's own apps ask for under a playlist.
async fn extend(session: &Session, playlist: &str, had: &HashSet<String>) -> Result<Vec<String>> {
    let skip: Vec<&str> = had.iter().map(|uri| crate::web::id_of(uri)).collect();
    let body = json!({ "playlistURI": playlist, "trackSkipIDs": skip, "numResults": COUNT }).to_string();
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    let answer = session.spclient().request_as_json(&Method::POST, "/playlistextender/extendp/", Some(headers), Some(&body)).await?;
    Ok(fresh(read_suggested(&serde_json::from_slice(&answer)?), had))
}

fn read_suggested(answer: &Value) -> Vec<String> {
    let songs = answer["recommendedTracks"].as_array().into_iter().flatten();
    songs.filter_map(|song| song["originalId"].as_str().or(song["id"].as_str())).map(|id| format!("spotify:track:{}", crate::web::id_of(id))).collect()
}

/// The songs among these that aren't in `had`, each once.
fn fresh(uris: Vec<String>, had: &HashSet<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    uris.into_iter().filter(|uri| uri.starts_with("spotify:track:") && !had.contains(uri) && seen.insert(uri.clone())).take(COUNT).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_new_songs_are_suggested_and_each_once() {
        let answer = json!({ "recommendedTracks": [{ "id": "a" }, { "id": "x", "originalId": "b" }, { "id": "a" }, { "id": "c" }, {}] });
        let had = HashSet::from(["spotify:track:c".to_string()]);
        assert_eq!(fresh(read_suggested(&answer), &had), ["spotify:track:a", "spotify:track:b"]);
        assert!(fresh(vec!["spotify:episode:e".into(), "spotify:delimiter".into()], &had).is_empty());
        assert!(read_suggested(&json!({})).is_empty());
    }
}
