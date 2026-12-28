//! Where sign-ins and keys are kept: the system's own store. Each is read once
//! and then remembered, as they are asked for all the time.
//!
//! On a Mac the store goes by the program that saved something, and without a
//! paid certificate every version is another program to it: after an update it
//! asked for the Mac's password for each thing, at every look. So there they
//! are kept for every program of this user, like the files in their folder,
//! and nothing here ever makes macOS ask.
use anyhow::Result;
use parking_lot::Mutex;
use std::collections::HashMap;

/// What was read or saved since the start.
static KNOWN: Mutex<Option<HashMap<&'static str, String>>> = Mutex::new(None);

fn remember(name: &'static str, value: Option<&str>) {
    let mut known = KNOWN.lock();
    let known = known.get_or_insert_default();
    match value {
        Some(value) => known.insert(name, value.to_string()),
        None => known.remove(name),
    };
}

/// Nothing if it isn't there or can't be read.
pub fn read(name: &'static str) -> Option<String> {
    if let Some(value) = KNOWN.lock().as_ref().and_then(|known| known.get(name).cloned()) {
        return Some(value);
    }
    let value = store::read(name).filter(|value| !value.is_empty())?;
    remember(name, Some(&value));
    Some(value)
}

/// Kept until the app closes even if it can't be saved.
pub fn write(name: &'static str, value: &str) -> Result<()> {
    remember(name, Some(value));
    store::write(name, value)
}

pub fn remove(name: &'static str) {
    remember(name, None);
    store::remove(name);
}

#[cfg(not(target_os = "macos"))]
mod store {
    use anyhow::{Context, Result};

    fn entry(name: &str) -> Result<keyring::Entry> {
        keyring::Entry::new("Spotidwid", name).context("credential store unavailable")
    }

    pub fn read(name: &str) -> Option<String> {
        entry(name).ok()?.get_password().ok()
    }

    pub fn write(name: &str, value: &str) -> Result<()> {
        Ok(entry(name)?.set_password(value)?)
    }

    pub fn remove(name: &str) {
        if let Ok(entry) = entry(name) {
            let _ = entry.delete_credential();
        }
    }
}

#[cfg(target_os = "macos")]
#[path = "vault/mac.rs"]
mod store;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_read_once_is_remembered_until_it_goes() {
        remember("test-only", Some("one"));
        assert_eq!(read("test-only").as_deref(), Some("one"));
        remember("test-only", Some("two"));
        assert_eq!(read("test-only").as_deref(), Some("two"));
        remember("test-only", None);
        assert_eq!(KNOWN.lock().as_ref().and_then(|known| known.get("test-only").cloned()), None);
    }
}
