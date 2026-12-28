//! The Mac's keychain, without a question. A keychain item belongs to the
//! program that saved it, so it goes through macOS's own `security`, which
//! stays the same program whatever version this is. (Letting every program
//! read an item isn't enough: `.github/scripts/mac-keychain.sh` shows it.)
//! What an earlier version saved for itself alone is taken over if macOS lets
//! this one read it, and left alone if not: then the person signs in once more.
use anyhow::{bail, Context, Result};
use std::io::Write;
use std::process::{Command, Stdio};

/// Another name than before 0.8.1, so that those old ones are never written to.
const SERVICE: &str = "Spotidwid sign-in";
const BEFORE: &str = "Spotidwid";
/// `security` reads no longer lines than 4096 letters.
const LONGEST: usize = 4000;

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    fn SecKeychainSetUserInteractionAllowed(state: u8) -> i32;
}

/// What a version before 0.8.1 saved. macOS is told not to ask about it.
fn before(name: &str) -> Result<keyring::Entry> {
    // SAFETY: it only sets a switch of this program's own.
    if unsafe { SecKeychainSetUserInteractionAllowed(0) } != 0 {
        bail!("macOS might ask");
    }
    Ok(keyring::Entry::new(BEFORE, name)?)
}

fn security() -> Command {
    let mut command = Command::new("/usr/bin/security");
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    command
}

fn kept(name: &str) -> Option<String> {
    let found = security().args(["find-generic-password", "-s", SERVICE, "-a", name, "-w"]).stdout(Stdio::piped()).output().ok()?;
    if !found.status.success() {
        return None;
    }
    plain(std::str::from_utf8(&found.stdout).ok()?.trim())
}

pub fn read(name: &str) -> Option<String> {
    if let Some(value) = kept(name) {
        return Some(value);
    }
    let value = before(name).ok()?.get_password().ok()?;
    if let Err(e) = write(name, &value) {
        log::warn!("a sign-in from an earlier version couldn't be taken over: {e:#}");
    }
    Some(value)
}

pub fn write(name: &str, value: &str) -> Result<()> {
    let line = format!("add-generic-password -U -s \"{SERVICE}\" -a \"{name}\" -w {}\n", hex(value));
    if value.is_empty() || line.len() > LONGEST {
        bail!("the Mac's keychain can't take it");
    }
    // It goes in by the back door: every program can see what one is started with.
    let mut tool = security().arg("-i").stdin(Stdio::piped()).spawn().context("the Mac's keychain")?;
    tool.stdin.take().context("the Mac's keychain")?.write_all(line.as_bytes())?;
    tool.wait()?;
    // Read from a pipe, `security` doesn't say whether it worked.
    if kept(name).as_deref() != Some(value) {
        bail!("the Mac's keychain didn't take it");
    }
    Ok(())
}

pub fn remove(name: &str) {
    for service in [SERVICE, BEFORE] {
        let _ = security().args(["delete-generic-password", "-s", service, "-a", name]).status();
    }
}

/// In letters that mean nothing to `security`.
fn hex(value: &str) -> String {
    value.bytes().map(|b| format!("{b:02x}")).collect()
}

fn plain(hex: &str) -> Option<String> {
    let digits = hex.as_bytes();
    if !digits.len().is_multiple_of(2) {
        return None;
    }
    let bytes = digits.chunks(2).map(|two| u8::from_str_radix(std::str::from_utf8(two).ok()?, 16).ok()).collect::<Option<Vec<_>>>()?;
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anything_comes_back_as_it_was() {
        for value in ["AQD-x_9", "a \"quoted\" one\\n", "é€"] {
            assert_eq!(plain(&hex(value)).as_deref(), Some(value));
        }
        assert_eq!(plain("abc"), None);
        assert_eq!(plain("zz"), None);
    }

    /// One step of `.github/scripts/mac-keychain.sh`, which runs them in
    /// copies of this program that macOS takes for different versions.
    #[test]
    #[ignore = "writes to the keychain"]
    fn one_version_after_another() {
        let step = std::env::var("VAULT_STEP").unwrap_or_default();
        let old = || keyring::Entry::new(BEFORE, "try").unwrap();
        match step.as_str() {
            "old-saves" => old().set_password("from 0.8.0").unwrap(),
            "takes-over" => assert_eq!(read("try").as_deref(), Some("from 0.8.0")),
            "cannot" => assert_eq!(read("try"), None),
            "saves" => write("try", "new").unwrap(),
            "reads" => assert_eq!(read("try").as_deref(), Some("new")),
            "saves-again" => {
                write("try", "newer").unwrap();
                assert_eq!(read("try").as_deref(), Some("newer"));
            }
            "reads-again" => assert_eq!(read("try").as_deref(), Some("newer")),
            "removes" => {
                remove("try");
                assert_eq!(read("try"), None);
                let old = security().args(["find-generic-password", "-s", BEFORE, "-a", "try"]).status().unwrap();
                assert!(!old.success(), "the old one is gone too");
            }
            _ => panic!("which step?"),
        }
    }
}
