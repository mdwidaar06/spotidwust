//! Spotify sign-in with OAuth 2 PKCE and a loopback redirect, as Spotifast
//! does (MIT, github.com/crmne/spotifast): one grant for the Web API with your
//! own Client ID, and one for playback with the client identity librespot
//! streams with. Refresh tokens are kept in the OS credential store.
use anyhow::{anyhow, bail, Context, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use parking_lot::Mutex;
use rand::RngCore;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// The client identity librespot streams with (Spotify's desktop client).
pub const PLAYBACK_CLIENT_ID: &str = "65b708073fc0480ea92a077233ca87bd";
pub const PLAYBACK_PORT: u16 = 8898;
/// Register exactly `http://127.0.0.1:8989/login` in your developer app.
pub const WEB_PORT: u16 = 8989;
pub const REDIRECT_PATH: &str = "/login";

pub const PLAYBACK_SCOPES: &[&str] = &["streaming"];
pub const WEB_SCOPES: &[&str] = &[
    "ugc-image-upload",
    "playlist-modify-private",
    "playlist-modify-public",
    "playlist-read-collaborative",
    "playlist-read-private",
    "user-follow-modify",
    "user-follow-read",
    "user-library-modify",
    "user-library-read",
    "user-modify-playback-state",
    "user-read-currently-playing",
    "user-read-playback-position",
    "user-read-playback-state",
    "user-read-private",
    "user-read-recently-played",
    "user-top-read",
];

const AUTHORIZE_URL: &str = "https://accounts.spotify.com/authorize";
const TOKEN_URL: &str = "https://accounts.spotify.com/api/token";
const KEYRING_SERVICE: &str = "Spotidwid";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Web,
    Playback,
}

impl Kind {
    fn port(self) -> u16 {
        match self {
            Kind::Web => WEB_PORT,
            Kind::Playback => PLAYBACK_PORT,
        }
    }
    fn scopes(self) -> &'static [&'static str] {
        match self {
            Kind::Web => WEB_SCOPES,
            Kind::Playback => PLAYBACK_SCOPES,
        }
    }
    fn key(self) -> &'static str {
        match self {
            Kind::Web => "web-refresh-token",
            Kind::Playback => "playback-refresh-token",
        }
    }
    pub fn redirect_uri(self) -> String {
        format!("http://127.0.0.1:{}{REDIRECT_PATH}", self.port())
    }
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: Option<u64>,
}

#[derive(Clone)]
struct Access {
    token: String,
    expires: Instant,
}

/// One grant: its client id, the access token in memory, the refresh token in
/// the credential store.
pub struct Grant {
    kind: Kind,
    client_id: Mutex<String>,
    access: Mutex<Option<Access>>,
    http: reqwest::Client,
}

fn random_token(bytes: usize) -> String {
    let mut buffer = vec![0u8; bytes];
    rand::thread_rng().fill_bytes(&mut buffer);
    URL_SAFE_NO_PAD.encode(buffer)
}

fn keyring_entry(kind: Kind) -> Result<keyring::Entry> {
    keyring::Entry::new(KEYRING_SERVICE, kind.key()).context("credential store unavailable")
}

impl Grant {
    pub fn new(kind: Kind, client_id: &str, http: reqwest::Client) -> Self {
        Self {
            kind,
            client_id: Mutex::new(client_id.to_string()),
            access: Mutex::new(None),
            http,
        }
    }

    /// A grant that already holds an access token, for tests against a
    /// stand-in server.
    #[cfg(test)]
    pub(crate) fn with_token(token: &str, http: reqwest::Client) -> Self {
        let grant = Self::new(Kind::Web, "test", http);
        *grant.access.lock() = Some(Access { token: token.into(), expires: Instant::now() + std::time::Duration::from_secs(3600) });
        grant
    }

    pub fn set_client_id(&self, id: &str) {
        let mut current = self.client_id.lock();
        if *current != id {
            *current = id.to_string();
            *self.access.lock() = None;
            let _ = self.forget();
        }
    }

    /// Drops the access token in memory so the next request refreshes it
    /// (after Spotify answered 401 to a token that looked valid).
    pub fn invalidate(&self) {
        *self.access.lock() = None;
    }

    pub fn client_id(&self) -> String {
        self.client_id.lock().clone()
    }

    pub fn has_refresh_token(&self) -> bool {
        keyring_entry(self.kind)
            .and_then(|e| e.get_password().map_err(Into::into))
            .map(|t| !t.is_empty())
            .unwrap_or(false)
    }

    pub fn forget(&self) -> Result<()> {
        *self.access.lock() = None;
        if let Ok(entry) = keyring_entry(self.kind) {
            let _ = entry.delete_credential();
        }
        Ok(())
    }

    /// Opens the browser at Spotify's consent page and waits for the redirect.
    pub async fn sign_in(&self, open: impl Fn(&str)) -> Result<()> {
        let client_id = self.client_id();
        if client_id.is_empty() {
            bail!("Add your Spotify Client ID in Settings first.");
        }
        let verifier = random_token(48);
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let state = random_token(18);
        let redirect = self.kind.redirect_uri();
        let url = format!(
            "{AUTHORIZE_URL}?client_id={client_id}&response_type=code&redirect_uri={}&code_challenge_method=S256&code_challenge={challenge}&state={state}&scope={}",
            urlencoding::encode(&redirect),
            urlencoding::encode(&self.kind.scopes().join(" "))
        );
        let listener = TcpListener::bind(("127.0.0.1", self.kind.port()))
            .await
            .with_context(|| format!("port {} is in use", self.kind.port()))?;
        open(&url);
        let code = tokio::time::timeout(Duration::from_secs(600), wait_for_code(&listener, &state))
            .await
            .map_err(|_| anyhow!("sign-in timed out"))??;
        let response: TokenResponse = self
            .token_request()
            .form(&[
                ("grant_type", "authorization_code"),
                ("code", code.as_str()),
                ("redirect_uri", redirect.as_str()),
                ("client_id", client_id.as_str()),
                ("code_verifier", verifier.as_str()),
            ])
            .send()
            .await?
            .error_for_status()
            .context("Spotify refused the sign-in")?
            .json()
            .await?;
        self.store(response)?;
        Ok(())
    }

    /// A POST to Spotify's token endpoint. PKCE needs no Client Secret; if
    /// you saved one for your own app it is sent as HTTP Basic auth, which
    /// Spotify also accepts. The playback grant never uses it.
    fn token_request(&self) -> reqwest::RequestBuilder {
        let request = self.http.post(TOKEN_URL);
        if self.kind != Kind::Web {
            return request;
        }
        match crate::secrets::get(crate::secrets::Secret::ClientSecret) {
            Some(secret) => request.basic_auth(self.client_id(), Some(secret)),
            None => request,
        }
    }

    fn store(&self, response: TokenResponse) -> Result<String> {
        if let Some(refresh) = &response.refresh_token {
            keyring_entry(self.kind)?.set_password(refresh)?;
        }
        let expires = Instant::now() + Duration::from_secs(response.expires_in.unwrap_or(3600).saturating_sub(90));
        *self.access.lock() = Some(Access { token: response.access_token.clone(), expires });
        Ok(response.access_token)
    }

    /// A valid access token, refreshed when it is about to expire.
    pub async fn token(&self) -> Result<String> {
        if let Some(access) = self.access.lock().clone() {
            if access.expires > Instant::now() {
                return Ok(access.token);
            }
        }
        let refresh = keyring_entry(self.kind)?
            .get_password()
            .map_err(|_| anyhow!("not signed in"))?;
        let client_id = self.client_id();
        let response = self
            .token_request()
            .form(&[
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh.as_str()),
                ("client_id", client_id.as_str()),
            ])
            .send()
            .await?;
        if response.status() == reqwest::StatusCode::BAD_REQUEST {
            self.forget()?;
            bail!("Spotify ended this sign-in; please sign in again");
        }
        let response: TokenResponse = response.error_for_status()?.json().await?;
        self.store(response)
    }
}

async fn wait_for_code(listener: &TcpListener, state: &str) -> Result<String> {
    loop {
        let (mut stream, _) = listener.accept().await?;
        let mut buffer = vec![0u8; 8192];
        let read = match tokio::time::timeout(Duration::from_secs(5), stream.read(&mut buffer)).await {
            Ok(Ok(n)) => n,
            _ => continue,
        };
        let request = String::from_utf8_lossy(&buffer[..read]);
        let Some(target) = request.lines().next().and_then(|line| line.split_whitespace().nth(1)) else {
            continue;
        };
        if !target.starts_with(REDIRECT_PATH) {
            let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n").await;
            continue;
        }
        let query = target.split_once('?').map(|(_, q)| q).unwrap_or("");
        let mut code = None;
        let mut got_state = None;
        let mut error = None;
        for pair in query.split('&') {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            let v = urlencoding::decode(v).map(|s| s.into_owned()).unwrap_or_default();
            match k {
                "code" => code = Some(v),
                "state" => got_state = Some(v),
                "error" => error = Some(v),
                _ => {}
            }
        }
        let ok = got_state.as_deref() == Some(state) && code.is_some();
        let body = if ok {
            "<html><body style=\"font-family:system-ui;background:#111;color:#eee;display:grid;place-items:center;height:100vh\"><h2>Signed in. You can close this tab and go back to Spotidwid.</h2></body></html>"
        } else {
            "<html><body style=\"font-family:system-ui\"><h2>Sign-in didn't complete. Go back to Spotidwid and try again.</h2></body></html>"
        };
        let _ = stream
            .write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes())
            .await;
        if let Some(error) = error {
            bail!("Spotify sign-in failed: {error}");
        }
        if ok {
            return Ok(code.unwrap());
        }
    }
}
