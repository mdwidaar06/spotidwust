//! Spotify Soloist as an alternative playback engine.
//!
//! Soloist is Spotify's own Spotify Connect player for desktops (Windows
//! x86_64, Linux, Apple Silicon). Spotidwid starts it as a background process
//! with your Soloist API key and a device name; Soloist then shows up as a
//! Spotify Connect device, and the interface plays to it through the Web API
//! just like any other device. What it plays, and simple commands, go over a
//! line of its own (`link`), at once. Spotidwid does not bundle Soloist: download it
//! from Spotify for Developers and point Settings at soloist.exe (or put it
//! next to Spotidwid.exe or on PATH).
mod link;

pub use link::Heard;

use crate::secrets::{self, Secret};
use crate::Transport;
use anyhow::{anyhow, bail, Context, Result};
use parking_lot::Mutex;
use serde::Serialize;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use crate::events::{Event, Events};

const LOG_LINES: usize = 200;

#[cfg(windows)]
const EXE: &str = "soloist.exe";
#[cfg(not(windows))]
const EXE: &str = "soloist";

/// What Settings shows about Soloist. Its log lines have the API key
/// redacted, so it is safe to print.
#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub running: bool,
    pub binary: Option<String>,
    pub device_name: String,
    pub log: Vec<String>,
    pub error: Option<String>,
}

#[derive(Default)]
pub struct Soloist {
    child: Mutex<Option<Child>>,
    /// The port it was told to listen on, and the line to it.
    port: Mutex<Option<u16>>,
    link: Mutex<Option<link::Link>>,
    log: Arc<Mutex<VecDeque<String>>>,
    device_name: Mutex<String>,
    error: Mutex<Option<String>>,
}

/// Where soloist.exe is: the path from Settings, else next to Spotidwid, else PATH.
pub fn find_binary(configured: &str) -> Option<PathBuf> {
    let configured = configured.trim().trim_matches('"');
    if !configured.is_empty() {
        let path = PathBuf::from(configured);
        return path.is_file().then_some(path);
    }
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
    {
        let candidate = dir.join(EXE);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|dir| dir.join(EXE))
            .find(|p| p.is_file())
    })
}

/// Why Soloist can't start: it isn't where Settings, Spotidwid's folder or PATH say.
pub fn not_found_message() -> String {
    format!("Spotify Soloist wasn't found. Download it from Spotify for Developers, then choose {EXE} in Settings → Playback engine.")
}

/// Why Soloist can't start: there's no API key in the keyring or `.env`.
pub const NO_KEY_MESSAGE: &str = "Add your Soloist API key in Settings → Playback engine.";

/// Device names go on Soloist's command line, so keep them plain.
pub fn clean_device_name(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).take(60).collect();
    let name = name.trim();
    if name.is_empty() {
        "Spotidwid".into()
    } else {
        name.into()
    }
}

impl Soloist {
    fn push_log(log: &Mutex<VecDeque<String>>, line: String) {
        let mut log = log.lock();
        if log.len() >= LOG_LINES {
            log.pop_front();
        }
        log.push_back(line);
    }

    pub fn is_running(&self) -> bool {
        let mut child = self.child.lock();
        match child.as_mut().map(|c| c.try_wait()) {
            Some(Ok(None)) => true,
            Some(Ok(Some(status))) => {
                *self.error.lock() = Some(format!("Soloist stopped ({status})"));
                *child = None;
                false
            }
            Some(Err(_)) | None => false,
        }
    }

    pub fn status(&self, configured_path: &str) -> Status {
        Status {
            running: self.is_running(),
            binary: find_binary(configured_path).map(|p| p.display().to_string()),
            device_name: self.device_name.lock().clone(),
            log: self.log.lock().iter().cloned().collect(),
            error: self.error.lock().clone(),
        }
    }

    pub fn start(&self, events: &Events, configured_path: &str, device_name: &str) -> Result<()> {
        if self.is_running() {
            return Ok(());
        }
        let binary = find_binary(configured_path).ok_or_else(|| anyhow!(not_found_message()))?;
        let key = secrets::get(Secret::SoloistApiKey).ok_or_else(|| anyhow!(NO_KEY_MESSAGE))?;
        let name = clean_device_name(device_name);
        let mut command = Command::new(&binary);
        command
            .arg("--device-name")
            .arg(&name)
            // The only way Soloist takes its key: it reads no file and no variable.
            .arg("--api-key")
            .arg(&key)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // On this computer only: the line has no password.
        let port = link::free_port();
        if let Some(port) = port {
            command.arg("--ws").arg(format!("127.0.0.1:{port}"));
        }
        if let Some(dir) = binary.parent() {
            command.current_dir(dir);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command
            .spawn()
            .with_context(|| format!("couldn't start {}", binary.display()))?;
        self.log.lock().clear();
        *self.error.lock() = None;
        *self.device_name.lock() = name.clone();
        Self::push_log(
            &self.log,
            format!("Started {} as \"{name}\"", binary.display()),
        );
        for stream in [
            child
                .stdout
                .take()
                .map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
            child
                .stderr
                .take()
                .map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
        ]
        .into_iter()
        .flatten()
        {
            let log = self.log.clone();
            let events = events.clone();
            let key = key.clone();
            std::thread::spawn(move || {
                // By bytes: Windows programs don't always write UTF-8, and a
                // reader that gave up would leave Soloist writing to nobody.
                for line in BufReader::new(stream).split(b'\n').map_while(Result::ok) {
                    let line = secrets::redact(String::from_utf8_lossy(&line).trim_end(), Some(&key));
                    Self::push_log(&log, line.clone());
                    events(Event::SoloistLog(line));
                }
            });
        }
        *self.child.lock() = Some(child);
        *self.port.lock() = port;
        // Notice quickly when it exits straight away (bad key, wrong file).
        std::thread::sleep(std::time::Duration::from_millis(400));
        if !self.is_running() {
            let tail: Vec<String> = self
                .log
                .lock()
                .iter()
                .rev()
                .take(4)
                .rev()
                .cloned()
                .collect();
            bail!("Soloist stopped right after starting. {}", tail.join(" "));
        }
        Ok(())
    }

    /// Opens the line to the Soloist that was just started. Needs a tokio runtime.
    pub fn connect(&self, events: &Events) {
        if let Some(port) = self.port.lock().take() {
            *self.link.lock() = Some(link::Link::open(port, events.clone()));
        }
    }

    /// Asks the running Soloist directly. False: it has to go through the Web API.
    pub fn transport(&self, action: Transport) -> bool {
        self.link.lock().as_ref().is_some_and(|link| link.transport(action))
    }

    /// Soloist says by itself what it plays, so nobody has to ask.
    pub fn tells(&self) -> bool {
        self.link.lock().as_ref().is_some_and(link::Link::active)
    }

    pub fn stop(&self) {
        *self.link.lock() = None;
        if let Some(mut child) = self.child.lock().take() {
            let _ = child.kill();
            let _ = child.wait();
            Self::push_log(&self.log, "Stopped".into());
        }
    }
}

impl Drop for Soloist {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_names_are_cleaned() {
        assert_eq!(clean_device_name("  Desk\n"), "Desk");
        assert_eq!(clean_device_name(""), "Spotidwid");
        assert_eq!(clean_device_name(&"x".repeat(100)).len(), 60);
    }

    #[test]
    fn missing_configured_binary_is_none() {
        assert!(find_binary("/definitely/not/here/soloist.exe").is_none());
    }

    #[test]
    fn errors_point_at_settings() {
        for message in [not_found_message(), NO_KEY_MESSAGE.to_string()] {
            assert!(message.contains("Settings → Playback engine"), "{message}");
            assert!(!message.contains("settings.json"), "{message}");
        }
        assert!(not_found_message().contains(EXE));
    }
}
