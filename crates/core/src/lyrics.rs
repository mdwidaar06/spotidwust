//! Lyrics: Spotify's own (through the playback session), then LRCLIB.
use crate::queue::Item;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Start time in ms, when the lyrics are synced.
    pub t: Option<u32>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Lyrics {
    pub lines: Vec<Line>,
    /// "Spotify" or "LRCLIB"; empty when nothing was found.
    pub source: String,
}

impl Lyrics {
    pub fn synced(&self) -> bool {
        self.lines.iter().any(|l| l.t.is_some())
    }

    /// The line playing at `position_ms` (a quarter second early, so the
    /// highlight lands as the line is sung).
    pub fn active(&self, position_ms: u32) -> Option<usize> {
        let p = position_ms + 250;
        self.lines.iter().rposition(|l| l.t.is_some_and(|t| t <= p))
    }
}

/// Spotify's color-lyrics JSON.
pub fn parse_spotify(raw: &str) -> Vec<Line> {
    let Ok(data) = serde_json::from_str::<Value>(raw) else { return Vec::new() };
    let synced = data["lyrics"]["syncType"] == "LINE_SYNCED";
    data["lyrics"]["lines"]
        .as_array()
        .map(|lines| {
            lines
                .iter()
                .map(|l| Line {
                    t: if synced {
                        l["startTimeMs"].as_str().and_then(|s| s.parse().ok()).or_else(|| l["startTimeMs"].as_u64().map(|v| v as u32))
                    } else {
                        None
                    },
                    text: l["words"].as_str().unwrap_or_default().to_string(),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `[mm:ss.xx] text` lines.
pub fn parse_lrc(text: &str) -> Vec<Line> {
    text.lines()
        .filter_map(|raw| {
            let rest = raw.strip_prefix('[')?;
            let (stamp, words) = rest.split_once(']')?;
            let (m, s) = stamp.split_once(':')?;
            let m: u32 = m.parse().ok()?;
            let s: f64 = s.parse().ok()?;
            let words = words.trim();
            Some(Line { t: Some(((m as f64 * 60.0 + s) * 1000.0).round() as u32), text: if words.is_empty() { "♪".into() } else { words.into() } })
        })
        .collect()
}

/// LRCLIB's best match for a song (synced when it has them, else plain).
pub async fn lrclib(http: &reqwest::Client, item: &Item) -> anyhow::Result<Vec<Line>> {
    let q = [
        ("track_name", item.name.clone()),
        ("artist_name", item.artists.first().map(|a| a.name.clone()).unwrap_or_default()),
        ("album_name", item.album.as_ref().map(|a| a.name.clone()).unwrap_or_default()),
        ("duration", (item.duration_ms / 1000).to_string()),
    ];
    let response = http
        .get("https://lrclib.net/api/get")
        .query(&q)
        .header("User-Agent", "Spotidwid (https://github.com/mdwidaar06/Spotidwust)")
        .send()
        .await?;
    if !response.status().is_success() {
        return Ok(Vec::new());
    }
    let data: Value = response.json().await?;
    if let Some(synced) = data["syncedLyrics"].as_str().filter(|s| !s.is_empty()) {
        return Ok(parse_lrc(synced));
    }
    Ok(data["plainLyrics"]
        .as_str()
        .map(|p| p.lines().map(|text| Line { t: None, text: text.to_string() }).collect())
        .unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lrc() {
        let lines = parse_lrc("[00:01.50] Hello\n[01:02.00]\nnot a line");
        assert_eq!(lines, vec![Line { t: Some(1500), text: "Hello".into() }, Line { t: Some(62000), text: "♪".into() }]);
    }

    #[test]
    fn parses_spotify_json() {
        let raw = r#"{"lyrics":{"syncType":"LINE_SYNCED","lines":[{"startTimeMs":"1000","words":"One"},{"startTimeMs":"3000","words":"Two"}]}}"#;
        let lyrics = Lyrics { lines: parse_spotify(raw), source: "Spotify".into() };
        assert!(lyrics.synced());
        assert_eq!(lyrics.active(0), None);
        assert_eq!(lyrics.active(2900), Some(1));
    }
}
