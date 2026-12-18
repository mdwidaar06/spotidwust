//! Friend activity: what the people you follow are listening to.
//!
//! Spotify's public Web API has no endpoint for this. Spotify's own clients
//! read `GET /presence-view/v1/buddylist` on their internal spclient service,
//! and librespot can call it with the playback session's own token (its
//! spclient lists the endpoint as seen in the wild). So it works only once
//! playback is set up, and it can stop working whenever Spotify changes it.
//! It hasn't been tried against a real account yet.
//!
//! The answer usually looks like this (every field may be missing):
//!
//! ```json
//! {"friends": [{"timestamp": 1700000000000,
//!   "user": {"uri": "spotify:user:…", "name": "…", "imageUrl": "https://…"},
//!   "track": {"uri": "spotify:track:…", "name": "…", "imageUrl": "https://…",
//!     "album": {"uri": "spotify:album:…", "name": "…"},
//!     "artist": {"uri": "spotify:artist:…", "name": "…"},
//!     "context": {"uri": "spotify:playlist:…", "name": "…", "index": 0}}}]}
//! ```
use anyhow::{anyhow, Result};
use librespot_core::Session;
use serde_json::Value;

/// The endpoint on Spotify's spclient service.
pub const BUDDYLIST: &str = "/presence-view/v1/buddylist";

/// A name with the Spotify URI it links to. Either can be empty.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Link {
    pub name: String,
    pub uri: String,
}

impl Link {
    fn from(v: &Value) -> Link {
        Link { name: text(&v["name"]), uri: text(&v["uri"]) }
    }

    pub fn is_empty(&self) -> bool {
        self.name.is_empty() && self.uri.is_empty()
    }

    /// What the URI points at, and its id: `("playlist", "37i9…")` for
    /// `spotify:playlist:37i9…`. User URIs keep everything after `user:`.
    pub fn kind_and_id(&self) -> Option<(&str, &str)> {
        let rest = self.uri.strip_prefix("spotify:")?;
        let (kind, id) = rest.split_once(':')?;
        (!kind.is_empty() && !id.is_empty()).then_some((kind, id))
    }
}

/// One friend and the last thing they played.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Friend {
    pub name: String,
    /// `spotify:user:…`
    pub uri: String,
    /// Their profile picture, if they have one.
    pub image: Option<String>,
    pub track: Link,
    /// The track's cover.
    pub track_image: Option<String>,
    pub artist: Link,
    pub album: Link,
    /// Where they played it from: a playlist, an album, an artist…
    pub context: Link,
    /// When they played it, in milliseconds since 1970 (0: unknown).
    pub timestamp: u64,
}

impl Friend {
    /// Their open.spotify.com profile, when the URI says who they are.
    pub fn profile_url(&self) -> Option<String> {
        let id = self.uri.strip_prefix("spotify:user:").filter(|id| !id.is_empty())?;
        Some(format!("https://open.spotify.com/user/{}", urlencoding::encode(id)))
    }
}

fn text(v: &Value) -> String {
    v.as_str().map(str::trim).unwrap_or_default().to_string()
}

fn url(v: &Value) -> Option<String> {
    v.as_str().map(str::trim).filter(|s| s.starts_with("https://") || s.starts_with("http://")).map(str::to_string)
}

/// A millisecond timestamp, as a number or a string of digits.
fn millis(v: &Value) -> u64 {
    match v {
        Value::Number(n) => n.as_u64().or_else(|| n.as_f64().filter(|f| *f >= 0.0).map(|f| f as u64)).unwrap_or(0),
        Value::String(s) => s.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

/// The buddy list as plain structs, newest first. Entries without anyone
/// to show (no name and no URI) are left out; anything else missing stays empty.
pub fn parse(json: &Value) -> Vec<Friend> {
    let Some(list) = json["friends"].as_array() else { return Vec::new() };
    let mut friends: Vec<Friend> = list
        .iter()
        .filter_map(|f| {
            let user = &f["user"];
            let uri = text(&user["uri"]);
            let mut name = text(&user["name"]);
            if name.is_empty() {
                // No display name: the account id from the URI.
                name = uri.rsplit(':').next().unwrap_or_default().to_string();
            }
            if name.is_empty() {
                return None;
            }
            let track = &f["track"];
            // Some answers have a list of artists instead of one.
            let artist = if track["artist"].is_object() { &track["artist"] } else { &track["artists"][0] };
            Some(Friend {
                name,
                uri,
                image: url(&user["imageUrl"]),
                track: Link::from(track),
                track_image: url(&track["imageUrl"]),
                artist: Link::from(artist),
                album: Link::from(&track["album"]),
                context: Link::from(&track["context"]),
                timestamp: millis(&f["timestamp"]),
            })
        })
        .collect();
    friends.sort_by_key(|f| std::cmp::Reverse(f.timestamp));
    friends
}

/// Parses the raw answer.
pub fn parse_bytes(bytes: &[u8]) -> Result<Vec<Friend>> {
    let json: Value = serde_json::from_slice(bytes).map_err(|e| anyhow!("Spotify's answer wasn't readable ({e})"))?;
    if !json.is_object() {
        return Err(anyhow!("Spotify's answer wasn't a friend list"));
    }
    Ok(parse(&json))
}

/// Asks Spotify's spclient for the buddy list with the playback session.
pub async fn fetch(session: &Session) -> Result<Vec<Friend>> {
    let bytes = session
        .spclient()
        .request_as_json(&reqwest::Method::GET, BUDDYLIST, None, None)
        .await
        .map_err(|e| anyhow!("Spotify didn't send the friend list ({e})"))?;
    parse_bytes(&bytes)
}

/// How long ago, for the friend list: "now" within the last `NOW_MS`, then
/// "12 min", "3 h", "2 d", "5 w". Nothing when the time is unknown.
pub fn ago(timestamp_ms: u64, now_ms: u64) -> String {
    if timestamp_ms == 0 {
        return String::new();
    }
    let ms = now_ms.saturating_sub(timestamp_ms);
    let min = ms / 60_000;
    if ms < NOW_MS {
        "now".into()
    } else if min < 60 {
        format!("{min} min")
    } else if min < 60 * 24 {
        format!("{} h", min / 60)
    } else if min < 60 * 24 * 7 {
        format!("{} d", min / (60 * 24))
    } else {
        format!("{} w", min / (60 * 24 * 7))
    }
}

/// Listening now: played within the last few minutes.
pub const NOW_MS: u64 = 5 * 60_000;

/// Played within the last few minutes (and not in the future by much).
pub fn is_now(timestamp_ms: u64, now_ms: u64) -> bool {
    timestamp_ms != 0 && now_ms.saturating_sub(timestamp_ms) < NOW_MS
}

/// Milliseconds since 1970 by this computer's clock.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Made-up people and music in the shape Spotify's clients receive.
    fn sample() -> Value {
        json!({
            "friends": [
                {
                    "timestamp": 1_700_000_000_000u64,
                    "user": { "uri": "spotify:user:example-one", "name": "Ada Example", "imageUrl": "https://example.com/ada.jpg" },
                    "track": {
                        "uri": "spotify:track:0000000000000000000001",
                        "name": "Made-up Song",
                        "imageUrl": "https://example.com/cover.jpg",
                        "album": { "uri": "spotify:album:0000000000000000000002", "name": "Made-up Album" },
                        "artist": { "uri": "spotify:artist:0000000000000000000003", "name": "Made-up Band" },
                        "context": { "uri": "spotify:playlist:0000000000000000000004", "name": "Road Trip", "index": 3 }
                    }
                },
                {
                    "timestamp": "1700000600000",
                    "user": { "uri": "spotify:user:example-two", "name": "Bo Example" },
                    "track": { "name": "Another Song", "artists": [{ "name": "Somebody", "uri": "spotify:artist:0000000000000000000005" }] }
                },
                { "timestamp": 1_699_000_000_000u64, "user": { "uri": "spotify:user:noname" } },
                { "timestamp": 1_698_000_000_000u64, "user": {}, "track": { "name": "Nobody's" } },
                "not an object"
            ]
        })
    }

    #[test]
    fn parses_the_buddy_list_newest_first() {
        let friends = parse(&sample());
        assert_eq!(friends.len(), 3, "the entry with no one to show is left out");
        // The string timestamp is the newest.
        assert_eq!(friends[0].name, "Bo Example");
        assert_eq!(friends[0].timestamp, 1_700_000_600_000);
        assert_eq!(friends[0].artist, Link { name: "Somebody".into(), uri: "spotify:artist:0000000000000000000005".into() });
        assert!(friends[0].album.is_empty() && friends[0].context.is_empty() && friends[0].image.is_none());

        let ada = &friends[1];
        assert_eq!(ada.name, "Ada Example");
        assert_eq!(ada.uri, "spotify:user:example-one");
        assert_eq!(ada.image.as_deref(), Some("https://example.com/ada.jpg"));
        assert_eq!(ada.track, Link { name: "Made-up Song".into(), uri: "spotify:track:0000000000000000000001".into() });
        assert_eq!(ada.track_image.as_deref(), Some("https://example.com/cover.jpg"));
        assert_eq!(ada.album.name, "Made-up Album");
        assert_eq!(ada.artist.kind_and_id(), Some(("artist", "0000000000000000000003")));
        assert_eq!(ada.context.kind_and_id(), Some(("playlist", "0000000000000000000004")));
        assert_eq!(ada.context.name, "Road Trip");
        assert_eq!(ada.timestamp, 1_700_000_000_000);
        assert_eq!(ada.profile_url().as_deref(), Some("https://open.spotify.com/user/example-one"));

        // No display name: the account id stands in; no track at all is fine.
        assert_eq!(friends[2].name, "noname");
        assert!(friends[2].track.is_empty());
    }

    #[test]
    fn odd_answers_give_an_empty_list_or_an_error() {
        assert!(parse(&json!({})).is_empty());
        assert!(parse(&json!({ "friends": null })).is_empty());
        assert!(parse(&json!({ "friends": [] })).is_empty());
        assert!(parse_bytes(br#"{"friends":[]}"#).unwrap().is_empty());
        assert!(parse_bytes(b"<html>nope</html>").is_err());
        assert!(parse_bytes(b"[1,2]").is_err());
        assert_eq!(Link::default().kind_and_id(), None);
        assert_eq!(Link { name: String::new(), uri: "spotify:album:".into() }.kind_and_id(), None);
        assert_eq!(Friend { uri: "spotify:user:".into(), ..Friend::default() }.profile_url(), None);
        // A picture that isn't a web address is ignored.
        let odd = parse(&json!({ "friends": [{ "user": { "name": "X", "imageUrl": "file:///etc/passwd" } }] }));
        assert_eq!(odd[0].image, None);
    }

    #[test]
    fn time_ago_reads_like_spotify() {
        let now = 1_700_000_000_000u64;
        let min = 60_000u64;
        assert_eq!(ago(0, now), "", "unknown");
        assert_eq!(ago(now, now), "now");
        assert_eq!(ago(now - 4 * min, now), "now");
        assert_eq!(ago(now + 30_000, now), "now", "a clock a little ahead");
        assert_eq!(ago(now - 5 * min, now), "5 min");
        assert_eq!(ago(now - 12 * min, now), "12 min");
        assert_eq!(ago(now - 59 * min, now), "59 min");
        assert_eq!(ago(now - 60 * min, now), "1 h");
        assert_eq!(ago(now - 3 * 60 * min - 20 * min, now), "3 h");
        assert_eq!(ago(now - 24 * 60 * min, now), "1 d");
        assert_eq!(ago(now - 2 * 24 * 60 * min - min, now), "2 d");
        assert_eq!(ago(now - 7 * 24 * 60 * min, now), "1 w");
        assert_eq!(ago(now - 30 * 24 * 60 * min, now), "4 w");
        assert!(is_now(now - 2 * min, now));
        assert!(!is_now(now - 6 * min, now));
        assert!(!is_now(0, now));
    }
}
