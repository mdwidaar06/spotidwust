//! Secrets the user supplies: the Spotify app's Client Secret (optional) and
//! the Spotify Soloist API key. They are read from the OS credential store
//! (Windows Credential Manager), or from the environment / a local `.env`
//! file. They are never written to settings.json, logs or the repository, and
//! the interface only ever learns whether one is set, not its value.
use anyhow::{bail, Context, Result};
use serde::Serialize;

const SERVICE: &str = "Spotidwid";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Secret {
    ClientSecret,
    SoloistApiKey,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Keyring,
    Env,
}

impl Secret {
    pub fn parse(name: &str) -> Result<Self> {
        Ok(match name {
            "client_secret" => Secret::ClientSecret,
            "soloist_api_key" => Secret::SoloistApiKey,
            other => bail!("unknown secret {other}"),
        })
    }
    fn key(self) -> &'static str {
        match self {
            Secret::ClientSecret => "client-secret",
            Secret::SoloistApiKey => "soloist-api-key",
        }
    }
    /// Environment variables checked when the credential store has nothing.
    fn env_names(self) -> &'static [&'static str] {
        match self {
            Secret::ClientSecret => &["SPOTIDWID_CLIENT_SECRET"],
            Secret::SoloistApiKey => &["SOLOIST_API_KEY", "SPOTIDWID_SOLOIST_API_KEY"],
        }
    }
    fn entry(self) -> Result<keyring::Entry> {
        keyring::Entry::new(SERVICE, self.key()).context("credential store unavailable")
    }
}

fn from_env(secret: Secret) -> Option<String> {
    secret
        .env_names()
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .map(|v| v.trim().to_string())
        .find(|v| !v.is_empty())
}

fn from_keyring(secret: Secret) -> Option<String> {
    secret
        .entry()
        .ok()?
        .get_password()
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// The value, preferring what was saved in Settings over the environment.
pub fn get(secret: Secret) -> Option<String> {
    from_keyring(secret).or_else(|| from_env(secret))
}

pub fn source(secret: Secret) -> Option<Source> {
    if from_keyring(secret).is_some() {
        Some(Source::Keyring)
    } else if from_env(secret).is_some() {
        Some(Source::Env)
    } else {
        None
    }
}

pub fn set(secret: Secret, value: &str) -> Result<()> {
    let value = value.trim();
    if value.is_empty() {
        return clear(secret);
    }
    if value.len() > 4096 || value.chars().any(char::is_control) {
        bail!("That doesn't look like a valid key");
    }
    if secret == Secret::ClientSecret && !crate::config::looks_like_client_id(value) {
        bail!("A Client Secret is 32 letters and numbers, from your app's settings in the Spotify developer dashboard.");
    }
    secret.entry()?.set_password(value)?;
    Ok(())
}

pub fn clear(secret: Secret) -> Result<()> {
    if let Ok(entry) = secret.entry() {
        let _ = entry.delete_credential();
    }
    Ok(())
}

#[derive(Serialize)]
pub struct Status {
    pub client_secret: Option<Source>,
    pub soloist_api_key: Option<Source>,
}

pub fn status() -> Status {
    Status {
        client_secret: source(Secret::ClientSecret),
        soloist_api_key: source(Secret::SoloistApiKey),
    }
}

/// Hides a secret inside text before it is shown or logged.
pub fn redact(text: &str, secret: Option<&str>) -> String {
    match secret {
        Some(s) if s.len() >= 6 => text.replace(s, "••••••"),
        _ => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_the_key() {
        assert_eq!(
            redact("soloist --api-key abcdef123 --x", Some("abcdef123")),
            "soloist --api-key •••••• --x"
        );
        assert_eq!(redact("nothing here", None), "nothing here");
    }

    #[test]
    fn parses_names() {
        assert_eq!(
            Secret::parse("client_secret").unwrap(),
            Secret::ClientSecret
        );
        assert_eq!(
            Secret::parse("soloist_api_key").unwrap(),
            Secret::SoloistApiKey
        );
        assert!(Secret::parse("other").is_err());
    }
}
