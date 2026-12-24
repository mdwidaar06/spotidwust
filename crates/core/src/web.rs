//! The Spotify Web API.
//!
//! Responses stay as `serde_json::Value`: Spotify's objects are large, change
//! shape (the February 2026 changes renamed fields), and each screen reads a
//! handful of fields. Helpers below turn tracks and episodes into queue
//! `Item`s and pick image sizes.
//!
//! Spotify reshaped the Web API for new developer apps in February 2026: one
//! `/me/library` for saving and following, `/playlists/{id}/items` instead of
//! `/tracks`, `POST /me/playlists`. Older apps may still be on the previous
//! endpoints, so each such call tries the new shape first and remembers
//! whichever works (`either`).
use crate::auth::Grant;
use crate::queue::{Item, Named};
use parking_lot::Mutex;
use reqwest::header::CONTENT_LENGTH;
use reqwest::{Method, StatusCode};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::Instant;

const BASE: &str = "https://api.spotify.com/v1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiError {
    /// HTTP status, or 0 when the request never got an answer.
    pub status: u16,
    pub message: String,
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.status == 0 {
            write!(f, "{}", self.message)
        } else {
            write!(f, "{} ({})", self.message, self.status)
        }
    }
}

impl std::error::Error for ApiError {}

impl ApiError {
    fn net(e: impl std::fmt::Display) -> Self {
        Self { status: 0, message: e.to_string() }
    }
    /// The endpoint doesn't exist (any more) for this app.
    pub fn gone(&self) -> bool {
        matches!(self.status, 400 | 403 | 404 | 405 | 410 | 501)
    }
}

pub type ApiResult<T> = Result<T, ApiError>;

/// How many pages of a long list are asked for at the same time.
const AT_ONCE: usize = 6;
/// How long the rest of an artist's releases may take, after the first of each kind.
const REST: Duration = Duration::from_secs(6);
/// The most Spotify gives of an artist's albums or of what's found at once.
const TEN: u32 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Route {
    New,
    Old,
}

pub enum Body {
    Json(Value),
    /// A JPEG, base64 without the data: prefix (playlist covers).
    Jpeg(String),
}

/// Saveable kinds, as they appear in URIs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Track,
    Album,
    Artist,
    Playlist,
    Show,
    Episode,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Track => "track",
            Kind::Album => "album",
            Kind::Artist => "artist",
            Kind::Playlist => "playlist",
            Kind::Show => "show",
            Kind::Episode => "episode",
        }
    }
    pub fn parse(s: &str) -> Option<Kind> {
        Some(match s {
            "track" => Kind::Track,
            "album" => Kind::Album,
            "artist" => Kind::Artist,
            "playlist" => Kind::Playlist,
            "show" => Kind::Show,
            "episode" => Kind::Episode,
            _ => return None,
        })
    }
    fn old_library(self) -> &'static str {
        match self {
            Kind::Track => "/me/tracks",
            Kind::Album => "/me/albums",
            Kind::Show => "/me/shows",
            Kind::Episode => "/me/episodes",
            Kind::Artist => "/me/following",
            Kind::Playlist => "",
        }
    }
}

pub struct WebApi {
    http: reqwest::Client,
    grant: Arc<Grant>,
    routes: Mutex<HashMap<String, Route>>,
    /// Spotify's API, or a stand-in server in tests.
    base: String,
}

type Query<'a> = &'a [(&'a str, String)];

impl WebApi {
    pub fn new(http: reqwest::Client, grant: Arc<Grant>) -> Self {
        Self { http, grant, routes: Mutex::new(HashMap::new()), base: BASE.into() }
    }

    /// One request, with a token refresh on 401 and waiting out 429s.
    pub async fn call(&self, method: Method, path: &str, query: Query<'_>, body: Option<&Body>) -> ApiResult<Value> {
        let url = if path.starts_with("http") { path.to_string() } else { format!("{}{path}", self.base) };
        let mut renewed = false;
        for left in (0..3).rev() {
            let token = self.grant.token().await.map_err(ApiError::net)?;
            let mut request = self.http.request(method.clone(), &url).bearer_auth(&token);
            if !query.is_empty() {
                request = request.query(query);
            }
            request = match body {
                Some(Body::Json(v)) => request.json(v),
                Some(Body::Jpeg(b64)) => request.header("Content-Type", "image/jpeg").body(b64.clone()),
                // Spotify refuses a change that doesn't say that it's empty (411).
                None if method != Method::GET => request.header(CONTENT_LENGTH, "0"),
                None => request,
            };
            let response = request.send().await.map_err(ApiError::net)?;
            let status = response.status();
            if status == StatusCode::UNAUTHORIZED && !renewed && left > 0 {
                renewed = true;
                self.grant.refused(&token);
                continue;
            }
            if status == StatusCode::TOO_MANY_REQUESTS {
                if left == 0 {
                    break;
                }
                let wait = response
                    .headers()
                    .get("Retry-After")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse::<u64>().ok())
                    .unwrap_or(1);
                tokio::time::sleep(Duration::from_secs(wait.min(10))).await;
                continue;
            }
            if status == StatusCode::NO_CONTENT || status == StatusCode::ACCEPTED {
                return Ok(Value::Null);
            }
            let text = response.text().await.map_err(ApiError::net)?;
            if !status.is_success() {
                let message = serde_json::from_str::<Value>(&text)
                    .ok()
                    .and_then(|v| v["error"]["message"].as_str().map(str::to_string))
                    .unwrap_or_else(|| status.canonical_reason().unwrap_or("error").to_string());
                return Err(ApiError { status: status.as_u16(), message });
            }
            if text.trim().is_empty() {
                return Ok(Value::Null);
            }
            return serde_json::from_str(&text).map_err(ApiError::net);
        }
        Err(ApiError { status: 429, message: "Spotify is busy, try again in a moment".into() })
    }

    pub async fn get(&self, path: &str, query: Query<'_>) -> ApiResult<Value> {
        self.call(Method::GET, path, query, None).await
    }

    /// All of a list, up to `max` items. When the first answer says how many
    /// there are, the rest is asked for a few pages at a time: one after the
    /// other, a thousand songs would be twenty waits. Otherwise it follows the
    /// `next` links. `key` picks a nested page (`artists` for followed artists).
    pub async fn pages(&self, path: &str, query: Query<'_>, max: usize, key: Option<&str>) -> ApiResult<Vec<Value>> {
        let mut q: Vec<(&str, String)> = vec![("limit", "50".into())];
        q.extend(query.iter().filter(|(k, _)| *k != "limit").cloned());
        let mut page = self.get(path, &q).await?;
        let mut out = Vec::new();
        loop {
            let mut body = match key {
                Some(k) => page[k].take(),
                None => page,
            };
            if let Some(items) = body["items"].as_array_mut() {
                out.extend(items.drain(..).filter(|v| !v.is_null()));
            }
            let next = body["next"].as_str().map(str::to_string);
            let number = |name: &str| body[name].as_u64().unwrap_or(0) as usize;
            let (step, total) = (number("limit"), number("total").min(max));
            if key.is_none() && next.is_some() && step > 0 && total > step {
                q[0].1 = step.to_string();
                let ask = |at: usize| {
                    let mut q = q.clone();
                    q.push(("offset", at.to_string()));
                    async move { self.get(path, &q).await }
                };
                let starts: Vec<usize> = (step..total).step_by(step).collect();
                for some in starts.chunks(AT_ONCE) {
                    for page in futures_util::future::join_all(some.iter().map(|at| ask(*at))).await {
                        if let Some(items) = page?["items"].as_array_mut() {
                            out.extend(items.drain(..).filter(|v| !v.is_null()));
                        }
                    }
                }
                break;
            }
            match next {
                Some(next) if out.len() < max => page = self.get(&next, &[]).await?,
                _ => break,
            }
        }
        out.truncate(max);
        Ok(out)
    }

    /// Up to `max` items of a list Spotify hands out by at most ten: an
    /// artist's albums, and what's found (since February 2026). `list` finds the
    /// list in an answer; what comes back is the first answer with all of them.
    /// A few pages are asked for at a time. If a later one fails, there's at
    /// least what came before it.
    async fn tens(&self, path: &str, query: Query<'_>, from: u32, max: u32, list: impl Fn(&mut Value) -> &mut Value) -> ApiResult<Value> {
        self.tens_until(path, query, from, max, None, list).await
    }

    /// Like `tens`, but after `until` it makes do with what has come.
    async fn tens_until(&self, path: &str, query: Query<'_>, from: u32, max: u32, until: Option<Instant>, list: impl Fn(&mut Value) -> &mut Value) -> ApiResult<Value> {
        let ask = |at: u32| {
            let mut q = query.to_vec();
            q.extend([("limit", TEN.min(from + max - at).to_string()), ("offset", at.to_string())]);
            async move { self.get(path, &q).await }
        };
        let mut first = ask(from).await?;
        let total = list(&mut first)["total"].as_u64().unwrap_or(0).min((from + max).into()) as u32;
        let starts: Vec<u32> = (from + TEN..total).step_by(TEN as usize).collect();
        'all: for some in starts.chunks(4) {
            if until.is_some_and(|until| Instant::now() >= until) {
                break;
            }
            let asked = futures_util::future::join_all(some.iter().map(|at| ask(*at)));
            let pages = match until {
                Some(until) => match tokio::time::timeout_at(until, asked).await {
                    Ok(pages) => pages,
                    Err(_) => {
                        log::info!("the rest of {path} took too long");
                        break 'all;
                    }
                },
                None => asked.await,
            };
            for page in pages {
                let mut page = match page {
                    Ok(page) => page,
                    Err(e) => {
                        log::warn!("the rest of {path}: {e}");
                        break 'all;
                    }
                };
                if let (Some(all), Some(more)) = (list(&mut first)["items"].as_array_mut(), list(&mut page)["items"].as_array_mut()) {
                    all.append(more);
                }
            }
        }
        if let Some(all) = list(&mut first)["items"].as_array_mut() {
            all.retain(|v| !v.is_null());
        }
        Ok(first)
    }

    async fn either<T, F1, F2, Fut1, Fut2>(&self, key: &str, fresh: F1, old: F2) -> ApiResult<T>
    where
        F1: FnOnce() -> Fut1,
        F2: FnOnce() -> Fut2,
        Fut1: Future<Output = ApiResult<T>>,
        Fut2: Future<Output = ApiResult<T>>,
    {
        let known = self.routes.lock().get(key).copied();
        if known == Some(Route::Old) {
            return old().await;
        }
        match fresh().await {
            Ok(v) => {
                self.routes.lock().insert(key.to_string(), Route::New);
                Ok(v)
            }
            Err(e) if known == Some(Route::New) || !e.gone() => Err(e),
            Err(_) => {
                let v = old().await?;
                self.routes.lock().insert(key.to_string(), Route::Old);
                Ok(v)
            }
        }
    }

    // --- Saving and following ---------------------------------------------

    /// Saves (or follows) anything: songs, albums, artists, playlists, shows, episodes.
    pub async fn library_set(&self, kind: Kind, ids: &[String], save: bool) -> ApiResult<()> {
        if ids.is_empty() {
            return Ok(());
        }
        let method = if save { Method::PUT } else { Method::DELETE };
        let key = format!("library-{}", kind.as_str());
        self.either(
            &key,
            || async {
                for part in ids.chunks(40) {
                    let uris = part.iter().map(|id| format!("spotify:{}:{id}", kind.as_str())).collect::<Vec<_>>().join(",");
                    self.call(method.clone(), "/me/library", &[("uris", uris)], None).await?;
                }
                Ok(())
            },
            || async {
                match kind {
                    Kind::Playlist => {
                        for id in ids {
                            self.call(method.clone(), &format!("/playlists/{id}/followers"), &[], None).await?;
                        }
                    }
                    Kind::Artist => {
                        for part in ids.chunks(50) {
                            let body = Body::Json(json!({ "ids": part }));
                            self.call(method.clone(), "/me/following", &[("type", "artist".into())], Some(&body)).await?;
                        }
                    }
                    _ => {
                        for part in ids.chunks(50) {
                            self.call(method.clone(), kind.old_library(), &[("ids", part.join(","))], None).await?;
                        }
                    }
                }
                Ok(())
            },
        )
        .await
    }

    pub async fn library_has(&self, kind: Kind, ids: &[String]) -> ApiResult<Vec<bool>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let key = format!("library-has-{}", kind.as_str());
        let bools = |v: Value| v.as_array().map(|a| a.iter().map(|b| b.as_bool().unwrap_or(false)).collect::<Vec<_>>()).unwrap_or_default();
        self.either(
            &key,
            || async {
                let mut out = Vec::new();
                for part in ids.chunks(40) {
                    let uris = part.iter().map(|id| format!("spotify:{}:{id}", kind.as_str())).collect::<Vec<_>>().join(",");
                    out.extend(bools(self.get("/me/library/contains", &[("uris", uris)]).await?));
                }
                Ok(out)
            },
            || async {
                let mut out = Vec::new();
                match kind {
                    Kind::Playlist => {
                        for id in ids {
                            let v = self.get(&format!("/playlists/{id}/followers/contains"), &[]).await;
                            out.push(v.map(|v| bools(v).first().copied().unwrap_or(false)).unwrap_or(false));
                        }
                    }
                    Kind::Artist => {
                        for part in ids.chunks(50) {
                            let q = [("type", "artist".to_string()), ("ids", part.join(","))];
                            out.extend(bools(self.get("/me/following/contains", &q).await?));
                        }
                    }
                    _ => {
                        for part in ids.chunks(50) {
                            let path = format!("{}/contains", kind.old_library());
                            out.extend(bools(self.get(&path, &[("ids", part.join(","))]).await?));
                        }
                    }
                }
                Ok(out)
            },
        )
        .await
    }

    // --- Library and catalogue --------------------------------------------

    pub async fn me(&self) -> ApiResult<Value> {
        self.get("/me", &[]).await
    }
    pub async fn playlists(&self) -> ApiResult<Vec<Value>> {
        self.pages("/me/playlists", &[], 1000, None).await
    }
    pub async fn playlist(&self, id: &str) -> ApiResult<Value> {
        self.get(&format!("/playlists/{id}"), &[("additional_types", "track,episode".into())]).await
    }
    pub async fn playlist_items(&self, id: &str, max: usize) -> ApiResult<Vec<Value>> {
        let q = [("additional_types", "track,episode".to_string())];
        let new_path = format!("/playlists/{id}/items");
        let old_path = format!("/playlists/{id}/tracks");
        self.either(
            "playlist-items",
            || self.pages(&new_path, &q, max, None),
            || self.pages(&old_path, &q, max, None),
        )
        .await
    }
    pub async fn liked_tracks(&self, max: usize) -> ApiResult<Vec<Value>> {
        self.pages("/me/tracks", &[], max, None).await
    }
    /// How many songs are in Liked Songs, without fetching them.
    pub async fn liked_total(&self) -> ApiResult<u64> {
        Ok(self.get("/me/tracks", &[("limit", "1".into())]).await?["total"].as_u64().unwrap_or(0))
    }
    pub async fn saved_albums(&self) -> ApiResult<Vec<Value>> {
        self.pages("/me/albums", &[], 2000, None).await
    }
    pub async fn followed_artists(&self) -> ApiResult<Vec<Value>> {
        self.pages("/me/following", &[("type", "artist".into())], 2000, Some("artists")).await
    }
    pub async fn saved_shows(&self) -> ApiResult<Vec<Value>> {
        self.pages("/me/shows", &[], 500, None).await
    }
    pub async fn saved_episodes(&self) -> ApiResult<Vec<Value>> {
        self.pages("/me/episodes", &[], 500, None).await
    }
    pub async fn album(&self, id: &str) -> ApiResult<Value> {
        self.get(&format!("/albums/{id}"), &[]).await
    }
    pub async fn album_tracks(&self, id: &str) -> ApiResult<Vec<Value>> {
        self.pages(&format!("/albums/{id}/tracks"), &[], 500, None).await
    }
    pub async fn artist(&self, id: &str) -> ApiResult<Value> {
        self.get(&format!("/artists/{id}"), &[]).await
    }
    /// Popular songs. The top-tracks endpoint is closed to many new apps, so
    /// fall back to searching the artist's name and keeping songs that credit them.
    pub async fn artist_top_tracks(&self, id: &str, name: Option<&str>) -> ApiResult<Vec<Value>> {
        match self.get(&format!("/artists/{id}/top-tracks"), &[]).await {
            Ok(v) => {
                if let Some(t) = v["tracks"].as_array().filter(|t| !t.is_empty()) {
                    return Ok(t.clone());
                }
            }
            Err(e) if !e.gone() => return Err(e),
            Err(_) => {}
        }
        let name = match name {
            Some(n) => n.to_string(),
            None => self.artist(id).await?["name"].as_str().unwrap_or_default().to_string(),
        };
        let r = self.search(&format!("artist:\"{name}\""), "track", 50, 0).await?;
        Ok(credited_top(r["tracks"]["items"].as_array().cloned().unwrap_or_default(), id))
    }
    /// An artist's own releases, and a few they appear on. Since February 2026
    /// Spotify no longer says which are which, so each kind is asked for apart.
    /// The first of every kind come at once; the rest has to be quick, as
    /// Spotify makes who asks a lot wait.
    pub async fn artist_albums(&self, id: &str) -> ApiResult<Vec<Value>> {
        let path = format!("/artists/{id}/albums");
        let until = Instant::now() + REST;
        let ask = |group: &'static str, max: u32| {
            let (q, path) = ([("include_groups", group.to_string())], &path);
            async move {
                let mut found = self.tens_until(path, &q, 0, max, Some(until), |v| v).await?;
                let mut albums = found["items"].as_array_mut().map(std::mem::take).unwrap_or_default();
                albums.iter_mut().for_each(|album| album["album_group"] = group.into());
                ApiResult::Ok(albums)
            }
        };
        let (albums, singles, compilations, others) = tokio::join!(ask("album", 100), ask("single", 100), ask("compilation", 30), ask("appears_on", 20));
        let (mut all, mut failed) = (Vec::new(), None);
        for kind in [albums, singles, compilations, others] {
            match kind {
                Ok(some) => all.extend(some),
                Err(e) => {
                    log::warn!("some of the artist's releases: {e}");
                    failed = failed.or(Some(e));
                }
            }
        }
        match failed {
            Some(e) if all.is_empty() => Err(e),
            _ => Ok(all),
        }
    }
    pub async fn show(&self, id: &str) -> ApiResult<Value> {
        self.get(&format!("/shows/{id}"), &[]).await
    }
    pub async fn show_episodes(&self, id: &str, max: usize) -> ApiResult<Vec<Value>> {
        self.pages(&format!("/shows/{id}/episodes"), &[], max, None).await
    }
    pub async fn episode(&self, id: &str) -> ApiResult<Value> {
        self.get(&format!("/episodes/{id}"), &[]).await
    }
    pub async fn track(&self, id: &str) -> ApiResult<Value> {
        self.get(&format!("/tracks/{id}"), &[]).await
    }
    pub async fn search(&self, q: &str, types: &str, limit: u32, offset: u32) -> ApiResult<Value> {
        self.tens("/search", &[("q", q.to_string()), ("type", types.to_string())], offset, limit, |v| {
            // One kind of thing is asked for more of; all kinds come by ten.
            if v.as_object().is_some_and(|kinds| kinds.len() == 1) { v.as_object_mut().and_then(|kinds| kinds.values_mut().next()).expect("there's one") } else { v }
        })
        .await
    }
    pub async fn recently_played(&self) -> ApiResult<Value> {
        self.get("/me/player/recently-played", &[("limit", "50".into())]).await
    }
    pub async fn top_tracks(&self, range: &str, limit: u32) -> ApiResult<Value> {
        self.get("/me/top/tracks", &[("limit", limit.to_string()), ("time_range", range.to_string())]).await
    }
    pub async fn top_artists(&self, range: &str, limit: u32) -> ApiResult<Value> {
        self.get("/me/top/artists", &[("limit", limit.to_string()), ("time_range", range.to_string())]).await
    }

    // --- Playlist editing -------------------------------------------------

    pub async fn create_playlist(&self, user_id: &str, name: &str, description: &str, public: bool) -> ApiResult<Value> {
        let body = Body::Json(json!({ "name": name, "description": description, "public": public }));
        let old_path = format!("/users/{user_id}/playlists");
        self.either(
            "create-playlist",
            || self.call(Method::POST, "/me/playlists", &[], Some(&body)),
            || self.call(Method::POST, &old_path, &[], Some(&body)),
        )
        .await
    }
    /// Any of name, description, public, collaborative.
    pub async fn update_playlist(&self, id: &str, changes: Value) -> ApiResult<()> {
        self.call(Method::PUT, &format!("/playlists/{id}"), &[], Some(&Body::Json(changes))).await.map(drop)
    }
    /// A JPEG, base64 without the data: prefix, under 256 KB.
    pub async fn upload_playlist_cover(&self, id: &str, jpeg_base64: String) -> ApiResult<()> {
        self.call(Method::PUT, &format!("/playlists/{id}/images"), &[], Some(&Body::Jpeg(jpeg_base64))).await.map(drop)
    }
    pub async fn add_to_playlist(&self, id: &str, uris: &[String], position: Option<usize>) -> ApiResult<()> {
        for (i, part) in uris.chunks(100).enumerate() {
            let mut body = json!({ "uris": part });
            if let Some(p) = position {
                body["position"] = json!(p + i * 100);
            }
            let body = Body::Json(body);
            let new_path = format!("/playlists/{id}/items");
            let old_path = format!("/playlists/{id}/tracks");
            self.either(
                "playlist-add",
                || self.call(Method::POST, &new_path, &[], Some(&body)),
                || self.call(Method::POST, &old_path, &[], Some(&body)),
            )
            .await?;
        }
        Ok(())
    }
    pub async fn remove_from_playlist(&self, id: &str, uris: &[String], snapshot: Option<&str>) -> ApiResult<()> {
        let list: Vec<Value> = uris.iter().map(|u| json!({ "uri": u })).collect();
        let fresh = Body::Json(json!({ "items": list, "snapshot_id": snapshot }));
        let old = Body::Json(json!({ "tracks": list, "snapshot_id": snapshot }));
        let new_path = format!("/playlists/{id}/items");
        let old_path = format!("/playlists/{id}/tracks");
        self.either(
            "playlist-remove",
            || self.call(Method::DELETE, &new_path, &[], Some(&fresh)),
            || self.call(Method::DELETE, &old_path, &[], Some(&old)),
        )
        .await
        .map(drop)
    }
    pub async fn reorder_playlist(&self, id: &str, range_start: usize, insert_before: usize) -> ApiResult<()> {
        let body = Body::Json(json!({ "range_start": range_start, "insert_before": insert_before, "range_length": 1 }));
        let new_path = format!("/playlists/{id}/items");
        let old_path = format!("/playlists/{id}/tracks");
        self.either(
            "playlist-reorder",
            || self.call(Method::PUT, &new_path, &[], Some(&body)),
            || self.call(Method::PUT, &old_path, &[], Some(&body)),
        )
        .await
        .map(drop)
    }

    // --- Spotify Connect (other devices) ----------------------------------

    pub async fn devices(&self) -> ApiResult<Vec<Value>> {
        Ok(self.get("/me/player/devices", &[]).await?["devices"].as_array().cloned().unwrap_or_default())
    }
    pub async fn playback(&self) -> ApiResult<Value> {
        self.get("/me/player", &[("additional_types", "track,episode".into())]).await
    }
    /// The song playing and what comes next, on whichever device.
    pub async fn playback_queue(&self) -> ApiResult<Value> {
        self.get("/me/player/queue", &[]).await
    }
    pub async fn transfer(&self, device_id: &str, play: bool) -> ApiResult<()> {
        let body = Body::Json(json!({ "device_ids": [device_id], "play": play }));
        self.call(Method::PUT, "/me/player", &[], Some(&body)).await.map(drop)
    }
    pub async fn remote_play(&self, device_id: &str, body: Option<Value>) -> ApiResult<()> {
        let body = body.map(Body::Json);
        self.call(Method::PUT, "/me/player/play", &[("device_id", device_id.to_string())], body.as_ref()).await.map(drop)
    }
    pub async fn remote(&self, method: Method, action: &str, query: Query<'_>) -> ApiResult<()> {
        self.call(method, &format!("/me/player/{action}"), query, None).await.map(drop)
    }
}

/// Songs from an artist search that credit the artist, most popular first,
/// one per title, at most ten.
fn credited_top(tracks: Vec<Value>, artist_id: &str) -> Vec<Value> {
    let mut credited: Vec<Value> = tracks
        .into_iter()
        .filter(|t| t["artists"].as_array().is_some_and(|a| a.iter().any(|a| a["id"] == artist_id)))
        .collect();
    credited.sort_by_key(|t| std::cmp::Reverse(t["popularity"].as_i64().unwrap_or(0)));
    let mut seen = std::collections::HashSet::new();
    credited
        .into_iter()
        .filter(|t| seen.insert(t["name"].as_str().unwrap_or_default().to_lowercase()))
        .take(10)
        .collect()
}

/// The image closest to `size` px wide (at least that size when there is one).
pub fn img(images: &Value, size: u32) -> Option<String> {
    let mut list: Vec<&Value> = images.as_array()?.iter().collect();
    if list.is_empty() {
        return None;
    }
    list.sort_by_key(|i| i["width"].as_u64().unwrap_or(0));
    let pick = list
        .iter()
        .find(|i| i["width"].as_u64().unwrap_or(640) >= size as u64)
        .unwrap_or(list.last().unwrap());
    pick["url"].as_str().map(str::to_string)
}

/// A smaller copy of a Spotify album cover, for thumbnails: decoding a
/// 300 px cover for a 40 px row wastes memory. Other images are unchanged.
pub fn thumb(url: &str, px: u32) -> String {
    let code = match px {
        0..=64 => "4851",
        65..=300 => "1e02",
        _ => "b273",
    };
    const MARK: &str = "/image/ab67616d0000";
    if let Some(at) = url.find(MARK) {
        let start = at + MARK.len();
        if let Some(old) = url.get(start..start + 4) {
            if matches!(old, "4851" | "1e02" | "b273") {
                return format!("{}{code}{}", &url[..start], &url[start + 4..]);
            }
        }
    }
    url.to_string()
}

/// The track (or episode) inside a playlist or library entry. Spotify renamed
/// `track` to `item` in 2026; accept both.
pub fn entry_track(entry: &Value) -> &Value {
    if !entry["item"].is_null() {
        &entry["item"]
    } else {
        &entry["track"]
    }
}

fn named(v: &Value) -> Option<Named> {
    Some(Named { id: v["id"].as_str().unwrap_or_default().to_string(), name: v["name"].as_str()?.to_string() })
}

/// A track or episode object as a queue item. `album` overrides the album
/// (album pages list tracks without one) or the show for episodes.
pub fn to_item(track: &Value, album: Option<&Value>) -> Option<Item> {
    let uri = track["uri"].as_str()?;
    if track["is_local"].as_bool() == Some(true) && track["id"].is_null() {
        return None;
    }
    let name = track["name"].as_str().unwrap_or_default().to_string();
    let duration_ms = track["duration_ms"].as_u64().unwrap_or(0) as u32;
    let explicit = track["explicit"].as_bool().unwrap_or(false);
    if track["type"] == "episode" || uri.starts_with("spotify:episode:") {
        let show = album.unwrap_or(&track["show"]);
        let images = if track["images"].as_array().is_some_and(|a| !a.is_empty()) { &track["images"] } else { &show["images"] };
        return Some(Item {
            uid: 0,
            uri: uri.to_string(),
            name,
            artists: Vec::new(),
            album: None,
            show: named(show),
            image: img(images, 300),
            duration_ms,
            explicit,
        });
    }
    let album = album.unwrap_or(&track["album"]);
    Some(Item {
        uid: 0,
        uri: uri.to_string(),
        name,
        artists: track["artists"].as_array().map(|a| a.iter().filter_map(named).collect()).unwrap_or_default(),
        album: named(album),
        show: None,
        image: img(&album["images"], 300),
        duration_ms,
        explicit,
    })
}

pub fn id_of(uri: &str) -> &str {
    uri.rsplit(':').next().unwrap_or("")
}

pub fn kind_of(uri: &str) -> &str {
    uri.split(':').nth(1).unwrap_or("")
}

pub fn open_url_of(uri: &str) -> String {
    format!("https://open.spotify.com/{}/{}", kind_of(uri), id_of(uri))
}

/// A pasted open.spotify.com link or spotify: URI as (kind, id).
pub fn parse_spotify_link(text: &str) -> Option<(Kind, String)> {
    let t = text.trim();
    let valid_id = |id: &str| id.len() == 22 && id.bytes().all(|b| b.is_ascii_alphanumeric());
    if let Some(rest) = t.strip_prefix("spotify:") {
        let (kind, id) = rest.split_once(':')?;
        let kind = Kind::parse(kind)?;
        return valid_id(id).then(|| (kind, id.to_string()));
    }
    let at = t.find("open.spotify.com/")? + "open.spotify.com/".len();
    let mut parts = t[at..].split('/').filter(|p| !p.is_empty());
    let mut kind = parts.next()?;
    if kind.starts_with("intl-") {
        kind = parts.next()?;
    }
    let kind = Kind::parse(kind)?;
    let id: String = parts.next()?.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
    valid_id(&id).then_some((kind, id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_links() {
        let id = "4uLU6hMCjMI75M1A2tKUQC";
        assert_eq!(parse_spotify_link(&format!("spotify:track:{id}")), Some((Kind::Track, id.into())));
        assert_eq!(
            parse_spotify_link(&format!("https://open.spotify.com/intl-de/album/{id}?si=abc")),
            Some((Kind::Album, id.into()))
        );
        assert_eq!(parse_spotify_link("https://open.spotify.com/user/x"), None);
        assert_eq!(parse_spotify_link("spotify:track:short"), None);
    }

    #[test]
    fn thumbs_swap_size_code() {
        let url = "https://i.scdn.co/image/ab67616d0000b273abcdef";
        assert_eq!(thumb(url, 64), "https://i.scdn.co/image/ab67616d00004851abcdef");
        assert_eq!(thumb("https://example.com/x.jpg", 64), "https://example.com/x.jpg");
    }

    #[test]
    fn picks_image_size() {
        let images = json!([{ "url": "big", "width": 640 }, { "url": "small", "width": 64 }, { "url": "mid", "width": 300 }]);
        assert_eq!(img(&images, 300).as_deref(), Some("mid"));
        assert_eq!(img(&images, 1000).as_deref(), Some("big"));
        assert_eq!(img(&json!([]), 64), None);
    }

    #[test]
    fn entries_accept_item_or_track() {
        assert_eq!(entry_track(&json!({ "item": { "uri": "a" } }))["uri"], "a");
        assert_eq!(entry_track(&json!({ "track": { "uri": "b" } }))["uri"], "b");
    }

    #[test]
    fn tracks_and_episodes_become_items() {
        let t = json!({
            "uri": "spotify:track:x", "name": "Song", "duration_ms": 1000, "explicit": true,
            "artists": [{ "id": "a1", "name": "Artist" }],
            "album": { "id": "al", "name": "Album", "images": [{ "url": "c", "width": 300 }] }
        });
        let item = to_item(&t, None).unwrap();
        assert_eq!(item.artists[0].name, "Artist");
        assert_eq!(item.image.as_deref(), Some("c"));
        let e = json!({ "uri": "spotify:episode:e", "name": "Ep", "show": { "id": "s", "name": "Show", "images": [] } });
        assert_eq!(to_item(&e, None).unwrap().show.unwrap().name, "Show");
        assert!(to_item(&json!({ "uri": "spotify:local:x", "is_local": true }), None).is_none());
    }

    #[test]
    fn top_tracks_fallback_keeps_credited_unique() {
        let tracks = vec![
            json!({ "name": "A", "popularity": 10, "artists": [{ "id": "me" }] }),
            json!({ "name": "a", "popularity": 50, "artists": [{ "id": "me" }] }),
            json!({ "name": "B", "popularity": 90, "artists": [{ "id": "other" }] }),
        ];
        let top = credited_top(tracks, "me");
        assert_eq!(top.len(), 1);
        assert_eq!(top[0]["popularity"], 50);
    }
}

/// The calls behind Liked Songs and Save in, against a stand-in for Spotify's
/// server: what each request looks like on the new (February 2026) routes,
/// and the fall back to the old ones for apps that don't have them.
#[cfg(test)]
mod against_a_server {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[derive(Debug, Clone)]
    struct Request {
        method: String,
        /// Path and query, percent-decoded, without the `/v1` prefix.
        target: String,
        /// How long it says its body is.
        length: Option<usize>,
        body: Value,
    }

    type Answer = fn(&Request) -> (u16, String);

    /// Serves until the test ends. Each answer closes its connection.
    async fn serve(answer: Answer) -> (WebApi, Arc<Mutex<Vec<Request>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/v1", listener.local_addr().unwrap());
        let log: Arc<Mutex<Vec<Request>>> = Arc::default();
        let seen = log.clone();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut data = Vec::new();
                let mut buf = [0u8; 4096];
                let head_end = loop {
                    let n = socket.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        break None;
                    }
                    data.extend_from_slice(&buf[..n]);
                    if let Some(i) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                        break Some(i + 4);
                    }
                };
                let Some(head_end) = head_end else { continue };
                let head = String::from_utf8_lossy(&data[..head_end]).to_string();
                let length = head
                    .lines()
                    .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap_or(0)));
                while data.len() < head_end + length.unwrap_or(0) {
                    let n = socket.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    data.extend_from_slice(&buf[..n]);
                }
                let mut first = head.lines().next().unwrap_or("").split(' ');
                let method = first.next().unwrap_or("").to_string();
                let target = decode(first.next().unwrap_or("").trim_start_matches("/v1"));
                let body = serde_json::from_slice(&data[head_end..]).unwrap_or(Value::Null);
                let request = Request { method, target, length, body };
                let (status, text) = answer(&request);
                seen.lock().push(request);
                let reply = format!("HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len());
                let _ = socket.write_all(reply.as_bytes()).await;
                let _ = socket.shutdown().await;
            }
        });
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        let grant = Arc::new(Grant::with_token("t", http.clone()));
        let mut api = WebApi::new(http, grant);
        api.base = base;
        (api, log)
    }

    /// Enough percent-decoding for Spotify URIs and lists.
    fn decode(s: &str) -> String {
        s.replace("%3A", ":").replace("%2C", ",").replace("%2F", "/")
    }

    fn calls(log: &Arc<Mutex<Vec<Request>>>) -> Vec<String> {
        log.lock().iter().map(|r| format!("{} {}", r.method, r.target)).collect()
    }

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[tokio::test]
    async fn saving_songs_uses_the_one_library_endpoint() {
        let (api, log) = serve(|_| (200, String::new())).await;
        api.library_set(Kind::Track, &ids(&["a", "b"]), true).await.unwrap();
        api.library_set(Kind::Track, &ids(&["a"]), false).await.unwrap();
        assert_eq!(calls(&log), ["PUT /me/library?uris=spotify:track:a,spotify:track:b", "DELETE /me/library?uris=spotify:track:a"]);
    }

    /// Spotify answers "Length Required (411)" to a change that doesn't say
    /// how long it is, even when there's nothing in it.
    #[tokio::test]
    async fn every_change_says_how_long_it_is() {
        let (api, log) = serve(|_| (200, String::new())).await;
        api.remote(Method::PUT, "volume", &[("volume_percent", "40".into())]).await.unwrap();
        api.remote(Method::POST, "next", &[]).await.unwrap();
        api.remote_play("d", None).await.unwrap();
        api.remote_play("d", Some(json!({}))).await.unwrap();
        api.library_set(Kind::Track, &ids(&["a"]), true).await.unwrap();
        api.library_set(Kind::Track, &ids(&["a"]), false).await.unwrap();
        api.playback().await.unwrap();
        let lengths: Vec<_> = log.lock().iter().map(|r| r.length).collect();
        assert_eq!(lengths, [Some(0), Some(0), Some(0), Some(2), Some(0), Some(0), None]);
    }

    #[tokio::test]
    async fn an_older_app_saves_to_me_tracks_and_remembers_that() {
        let (api, log) = serve(|r| if r.target.starts_with("/me/library") { (404, r#"{"error":{"message":"Not found"}}"#.into()) } else { (200, String::new()) }).await;
        api.library_set(Kind::Track, &ids(&["a", "b"]), true).await.unwrap();
        api.library_set(Kind::Track, &ids(&["c"]), true).await.unwrap();
        assert_eq!(calls(&log), ["PUT /me/library?uris=spotify:track:a,spotify:track:b", "PUT /me/tracks?ids=a,b", "PUT /me/tracks?ids=c"], "the new route is tried once");
    }

    #[tokio::test]
    async fn a_real_error_is_not_mistaken_for_a_missing_route() {
        let (api, log) = serve(|_| (500, r#"{"error":{"message":"Server error"}}"#.into())).await;
        let e = api.library_set(Kind::Track, &ids(&["a"]), true).await.unwrap_err();
        assert_eq!((e.status, e.message.as_str()), (500, "Server error"));
        assert_eq!(calls(&log).len(), 1, "no fall back on a server error");
    }

    #[tokio::test]
    async fn asking_whether_songs_are_saved() {
        let (api, log) = serve(|_| (200, "[true,false]".into())).await;
        assert_eq!(api.library_has(Kind::Track, &ids(&["a", "b"])).await.unwrap(), [true, false]);
        assert_eq!(calls(&log), ["GET /me/library/contains?uris=spotify:track:a,spotify:track:b"]);
    }

    #[tokio::test]
    async fn adding_to_a_playlist_at_a_place_in_chunks_of_a_hundred() {
        let (api, log) = serve(|_| (201, r#"{"snapshot_id":"s2"}"#.into())).await;
        let uris: Vec<String> = (0..150).map(|i| format!("spotify:track:{i}")).collect();
        api.add_to_playlist("P", &uris, Some(3)).await.unwrap();
        let log = log.lock();
        assert_eq!(log.iter().map(|r| format!("{} {}", r.method, r.target)).collect::<Vec<_>>(), ["POST /playlists/P/items", "POST /playlists/P/items"]);
        assert_eq!(log[0].body["uris"].as_array().unwrap().len(), 100);
        assert_eq!((log[0].body["position"].as_u64(), log[1].body["position"].as_u64()), (Some(3), Some(103)));
        assert_eq!(log[1].body["uris"][0], "spotify:track:100");
    }

    #[tokio::test]
    async fn removing_from_a_playlist_on_either_route() {
        let (api, log) = serve(|r| if r.target.ends_with("/items") { (404, String::new()) } else { (200, r#"{"snapshot_id":"s3"}"#.into()) }).await;
        api.remove_from_playlist("P", &ids(&["spotify:track:a"]), Some("s2")).await.unwrap();
        let log = log.lock();
        assert_eq!(log.iter().map(|r| format!("{} {}", r.method, r.target)).collect::<Vec<_>>(), ["DELETE /playlists/P/items", "DELETE /playlists/P/tracks"]);
        assert_eq!(log[0].body, json!({ "items": [{ "uri": "spotify:track:a" }], "snapshot_id": "s2" }));
        assert_eq!(log[1].body, json!({ "tracks": [{ "uri": "spotify:track:a" }], "snapshot_id": "s2" }));
    }

    #[tokio::test]
    async fn a_new_playlist_from_save_in() {
        let (api, log) = serve(|r| match r.target.as_str() {
            "/me/playlists" => (403, String::new()),
            _ => (201, r#"{"id":"N","name":"Paper Satellites","snapshot_id":"s1"}"#.into()),
        })
        .await;
        let made = api.create_playlist("me1", "Paper Satellites", "", false).await.unwrap();
        assert_eq!((made["id"].as_str(), made["snapshot_id"].as_str()), (Some("N"), Some("s1")));
        let log = log.lock();
        assert_eq!(log.iter().map(|r| format!("{} {}", r.method, r.target)).collect::<Vec<_>>(), ["POST /me/playlists", "POST /users/me1/playlists"]);
        assert_eq!(log[1].body, json!({ "name": "Paper Satellites", "description": "", "public": false }));
    }

    #[tokio::test]
    async fn reading_a_playlist_falls_back_to_tracks() {
        let (api, log) = serve(|r| if r.target.contains("/items") { (404, String::new()) } else { (200, r#"{"items":[{"track":{"uri":"spotify:track:a"}}],"next":null}"#.into()) }).await;
        let items = api.playlist_items("P", 100).await.unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(calls(&log), ["GET /playlists/P/items?limit=50&additional_types=track,episode", "GET /playlists/P/tracks?limit=50&additional_types=track,episode"]);
    }

    /// Answers as Spotify does since February 2026: at most ten at a time, and
    /// an artist's top songs are gone.
    #[tokio::test]
    async fn an_artist_and_a_search_come_ten_at_a_time() {
        let (api, log) = serve(|r| {
            let number = |key: &str| r.target.split(['?', '&']).find_map(|p| p.strip_prefix(key)).and_then(|v| v.parse::<usize>().ok());
            let (limit, offset) = (number("limit=").unwrap_or(5), number("offset=").unwrap_or(0));
            if r.target.contains("/top-tracks") {
                return (404, String::new());
            }
            if limit > 10 {
                return (400, r#"{"error":{"status":400,"message":"Invalid limit"}}"#.into());
            }
            // They appear on one more, and Spotify fails at the singles.
            if r.target.contains("include_groups=appears_on") {
                return (200, r#"{"items":[{"id":"other"}],"total":1}"#.into());
            }
            if r.target.contains("include_groups=single") {
                return (500, String::new());
            }
            if r.target.contains("include_groups=compilation") {
                return (200, r#"{"items":[],"total":0}"#.into());
            }
            let items: Vec<Value> = (offset..(offset + limit).min(23)).map(|i| json!({ "id": i.to_string(), "name": i.to_string(), "artists": [{ "id": "A" }] })).collect();
            let page = json!({ "items": items, "total": 23, "next": null });
            (200, if r.target.starts_with("/search") { json!({ "tracks": page }) } else { page }.to_string())
        })
        .await;
        let ids = |all: &[Value]| all.iter().map(|v| v["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        let every: Vec<String> = (0..23).map(|i| i.to_string()).collect();
        let albums = api.artist_albums("A").await.unwrap();
        assert_eq!(ids(&albums[..23]), every);
        assert_eq!((albums.len(), albums[0]["album_group"].as_str(), albums[23]["album_group"].as_str()), (24, Some("album"), Some("appears_on")), "what fails doesn't cost the rest");
        assert_eq!(calls(&log).len(), 6);
        // No time left: the first ten will do.
        let hurried = api.tens_until("/artists/A/albums", &[], 0, 100, Some(Instant::now()), |v| v).await.unwrap();
        assert_eq!(hurried["items"].as_array().unwrap().len(), 10);
        assert_eq!(ids(&api.artist_top_tracks("A", Some("Paper")).await.unwrap()), every[..10]);
        assert_eq!(api.search("x", "track", 8, 0).await.unwrap()["tracks"]["items"].as_array().unwrap().len(), 8);
        assert_eq!(api.search("x", "track", 15, 0).await.unwrap()["tracks"]["items"].as_array().unwrap().len(), 15);
    }

    #[tokio::test]
    async fn a_busy_server_is_asked_again_with_the_same_token() {
        static ASKED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let (api, log) = serve(|_| if ASKED.fetch_add(1, std::sync::atomic::Ordering::Relaxed) == 0 { (429, String::new()) } else { (200, r#"{"total":7}"#.into()) }).await;
        // Renewing the token would need a sign-in, which this stand-in doesn't have.
        assert_eq!(api.liked_total().await.unwrap(), 7);
        assert_eq!(calls(&log).len(), 2);
    }

    #[tokio::test]
    async fn counting_liked_songs_without_fetching_them() {
        let (api, log) = serve(|_| (200, r#"{"total":321,"items":[]}"#.into())).await;
        assert_eq!(api.liked_total().await.unwrap(), 321);
        assert_eq!(calls(&log), ["GET /me/tracks?limit=1"]);
    }

    #[tokio::test]
    async fn a_long_list_is_asked_for_a_few_pages_at_a_time() {
        // 1,020 songs, each named by its place.
        let (api, log) = serve(|r| {
            let at = |name: &str| r.target.split(['?', '&']).find_map(|p| p.strip_prefix(name)).and_then(|v| v.parse::<usize>().ok());
            let (from, limit) = (at("offset=").unwrap_or(0), at("limit=").unwrap());
            let items: Vec<usize> = (from..(from + limit).min(1020)).collect();
            let next = (from + limit < 1020).then_some("https://unused");
            (200, json!({ "total": 1020, "limit": limit, "next": next, "items": items }).to_string())
        })
        .await;
        let all = api.liked_tracks(10_000).await.unwrap();
        assert!(all.iter().map(|v| v.as_u64().unwrap()).eq(0..1020), "all of them, in order");
        assert_eq!(calls(&log).len(), 21);
        assert_eq!(api.liked_tracks(120).await.unwrap().len(), 120);
        assert_eq!(calls(&log).len(), 24, "no more than asked for");
    }
}
