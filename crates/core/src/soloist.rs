//! Spotify Soloist, the other player Spotidwid can use.
//!
//! Soloist is Spotify's own Spotify Connect player without a window. Spotidwid
//! fetches it from Spotify, keeps it up to date, and runs it in the background
//! with the user's own Soloist key. The first time, it has to be chosen once
//! in the Spotify app, which signs it in ("pairing"). Soloist keeps that
//! sign-in, so from then on it's connected a moment after each start. It's a
//! Spotify Connect device like any other, and the interface plays to it
//! through the Web API.
//!
//! How it's set up, run and recovered follows Spotifast, and parts are adapted
//! from it (MIT, see THIRD_PARTY.md).
mod install;
mod owned;
mod quality;

pub use quality::Quality;

use crate::events::{Event, Events};
use crate::secrets::{self, Secret};
use anyhow::{bail, ensure, Context, Result};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::sync::watch;
use tokio_tungstenite::{tungstenite::Message, WebSocketStream};

/// How long Soloist may take to open its line to Spotidwid.
const START_LIMIT: Duration = Duration::from_secs(20);
/// How often to look whether it has.
const PORT_LOOK: Duration = Duration::from_millis(100);
/// How often to ask whether it's still signed in, and whether to look for a newer one.
const TICK: Duration = Duration::from_secs(30);
/// A line that breaks twice within this time isn't going to hold.
const RECONNECT_WINDOW: Duration = Duration::from_secs(30);
/// How much of what Soloist says is kept in its log.
const LOG_LIMIT: usize = 1 << 20;

/// Why Soloist stopped or couldn't start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Spotify makes none for this kind of computer.
    Unsupported,
    InvalidKey,
    Download,
    NotReady,
    SlowStart,
    Stopped,
    Unstable,
    Expired,
    /// Spotify's current build keeps crashing here, and there's no other.
    BadBuild,
    Other(String),
}

impl Failure {
    /// Whether starting it again could help without anybody doing something.
    pub fn retries(&self) -> bool {
        !matches!(self, Self::Unsupported | Self::InvalidKey | Self::Expired | Self::BadBuild)
    }

    pub fn message(&self) -> String {
        match self {
            Self::Unsupported => "Spotify doesn't make Soloist for this kind of computer. The built-in player still works.",
            Self::InvalidKey => "That doesn't look like a Soloist key.",
            Self::Download => "Soloist couldn't be downloaded from Spotify. Check the internet connection and try again.",
            Self::NotReady => "Soloist stopped while starting. Check your Soloist key and this computer's sound output.",
            Self::SlowStart => "Soloist took too long to start.",
            Self::Stopped => "Soloist stopped unexpectedly.",
            Self::Unstable => "Soloist keeps losing its connection.",
            Self::Expired => "This Soloist has expired, and Spotify hasn't put out a new one yet. Is this computer's date right?",
            Self::BadBuild => "Spotify's current Soloist keeps crashing on this computer. Use the built-in player until Spotify puts out a new one.",
            Self::Other(error) => return error.clone(),
        }
        .into()
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message())
    }
}
impl std::error::Error for Failure {}

/// How far Soloist has got.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Off,
    Starting,
    /// There's no key yet.
    NeedsKey,
    Downloading { received: u64, total: u64 },
    /// It runs, and isn't signed in: it waits to be chosen in the Spotify app
    /// under this name. At each start it's here for a moment as well.
    Pairing { name: String, program: PathBuf },
    /// Signed in.
    Ready { name: String, version: String },
    Failed(Failure),
}

/// Whether Spotify makes Soloist for this kind of computer.
pub fn supported() -> bool {
    install::supported()
}

/// Whether this can be a key at all.
pub fn looks_like_key(key: &str) -> bool {
    let key = key.trim();
    !key.is_empty() && key.len() <= 4096 && key.bytes().all(|b| b.is_ascii_graphic())
}

/// Device names go on Soloist's command line, so keep them plain.
/// Empty: Spotidwid gives it one.
pub fn clean_device_name(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).take(60).collect();
    let name = name.trim();
    // The name every one had before 0.7.6.
    if name == "Spotidwid" { String::new() } else { name.trim_start_matches('-').into() }
}

/// What to start Soloist with.
#[derive(Clone, Debug, Default)]
pub struct Start {
    /// Comes back with each `Event::Soloist`, to tell one start from the next.
    pub run: u64,
    pub device_name: String,
    /// 0 to 1.
    pub volume: f64,
}

pub struct Soloist {
    config: Config,
    running: tokio::sync::Mutex<Option<Running>>,
}

#[derive(Clone)]
struct Config {
    dir: PathBuf,
    http: reqwest::Client,
    events: Events,
    source: String,
    key: fn() -> Option<String>,
}

struct Running {
    stop: watch::Sender<bool>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.stop.send(true);
    }
}

impl Soloist {
    /// `dir` holds the program and its sign-in.
    pub fn new(dir: PathBuf, http: reqwest::Client, events: Events) -> Self {
        let config = Config { dir, http, events, source: install::SOURCE.into(), key: || secrets::get(Secret::SoloistApiKey) };
        Self { config, running: tokio::sync::Mutex::default() }
    }

    /// Starts Soloist, anew if it runs. What becomes of it comes as `Event::Soloist`.
    pub async fn start(&self, start: Start) {
        let mut running = self.running.lock().await;
        finish(running.take()).await;
        let (stop, stopped) = watch::channel(false);
        let config = self.config.clone();
        let task = tokio::spawn(async move {
            let tell = Tell { run: start.run, events: config.events.clone() };
            if let Err(error) = run(&config, &start, &tell, stopped).await {
                log::warn!("Soloist failed: {error:#}");
                let failure = error.downcast_ref::<Failure>().cloned().unwrap_or_else(|| Failure::Other(format!("Soloist couldn't start: {error}")));
                tell.status(Status::Failed(failure));
            }
        });
        *running = Some(Running { stop, task });
    }

    pub async fn stop(&self) {
        finish(self.running.lock().await.take()).await;
    }

    /// Stops it and forgets its sign-in, which belongs to one account.
    pub async fn forget(&self) {
        let mut running = self.running.lock().await;
        finish(running.take()).await;
        let _ = tokio::fs::remove_dir_all(data_dir(&self.config.dir)).await;
    }

    /// Stops it as Spotidwid closes, without waiting for long. The system
    /// ends it with Spotidwid in any case (see `owned`).
    pub fn close(&self) {
        let Ok(mut running) = self.running.try_lock() else { return };
        let Some(running) = running.take() else { return };
        let _ = running.stop.send(true);
        let until = Instant::now() + Duration::from_millis(500);
        while !running.task.is_finished() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

async fn finish(running: Option<Running>) {
    let Some(mut running) = running else { return };
    let _ = running.stop.send(true);
    let _ = (&mut running.task).await;
}

fn data_dir(dir: &Path) -> PathBuf {
    dir.join("account")
}

struct Tell {
    run: u64,
    events: Events,
}

impl Tell {
    fn status(&self, status: Status) {
        (self.events)(Event::Soloist(self.run, status));
    }
    fn downloading(&self) -> impl Fn(u64, u64) + Send + Sync + '_ {
        |received, total| self.status(Status::Downloading { received, total })
    }
}

/// Everything one run of the program needs.
struct Player<'a> {
    config: &'a Config,
    builds: &'a Path,
    data: &'a Path,
    name: &'a str,
    key: &'a str,
    volume: u32,
    tell: &'a Tell,
}

/// How a run of the program ended.
enum Outcome {
    Stopped,
    Expired,
    /// It ended by itself. `early`: before it proved to work here.
    Crashed { early: bool },
}

async fn run(config: &Config, start: &Start, tell: &Tell, mut stopped: watch::Receiver<bool>) -> Result<()> {
    ensure!(install::supported(), Failure::Unsupported);
    tell.status(Status::Starting);
    let get = config.key;
    // The keyring may wait for the user to unlock it.
    let Some(key) = tokio::task::spawn_blocking(get).await? else {
        tell.status(Status::NeedsKey);
        return Ok(());
    };
    ensure!(looks_like_key(&key), Failure::InvalidKey);
    let builds = config.dir.join("builds");
    let data = data_dir(&config.dir);
    for dir in [&config.dir, &builds, &data] {
        install::private_dir(dir).with_context(|| format!("couldn't make {}", dir.display()))?;
    }
    let name = match clean_device_name(&start.device_name) {
        name if name.is_empty() => {
            // Spotify's list may still have one of another computer, or an old one.
            let instance = install::instance_id(&config.dir).await?;
            format!("Spotidwid ({})", &format!("{:x}", Sha256::digest(instance.as_bytes()))[..4])
        }
        name => name,
    };
    let volume = (start.volume.clamp(0.0, 1.0) * 100.0).round() as u32;
    let player = Player { config, builds: &builds, data: &data, name: &name, key: key.trim(), volume, tell };
    let mut build = tokio::select! {
        _ = stopped.changed() => return Ok(()),
        build = installed(&player) => build?,
    };
    let _ = install::collect(&builds, &install::kept(&builds, &build).await).await;
    let mut renewed = false;
    loop {
        if *stopped.borrow() {
            return Ok(());
        }
        let current = install::saved(&builds, "current.json").await;
        match play(&player, &build, stopped.clone()).await {
            Ok(Outcome::Stopped) => return Ok(()),
            Ok(Outcome::Expired) if !renewed => {
                renewed = true;
                build = tokio::select! {
                    _ = stopped.changed() => return Ok(()),
                    build = fetch(&player) => build?,
                };
            }
            Ok(Outcome::Expired) => bail!(Failure::Expired),
            Ok(Outcome::Crashed { early }) => {
                if !early || !bad_now(&builds, &build).await? {
                    bail!(Failure::Stopped);
                }
                // This one doesn't work here: back to the one before.
                let trial = install::trial(&builds).await;
                let previous = install::saved(&builds, "previous.json").await.filter(|p| p.digest != build.digest && !trial.is_bad(&p.digest));
                let Some(previous) = previous else { bail!(Failure::BadBuild) };
                log::warn!("going back to Soloist {}", previous.label());
                install::remember(&builds, "current.json", &previous).await?;
                for pointer in ["previous.json", "pending.json"] {
                    let _ = tokio::fs::remove_file(builds.join(pointer)).await;
                }
                build = previous;
            }
            Err(error) => {
                // A new one that doesn't even start: the one before does.
                let Some(current) = current.filter(|current| current.digest != build.digest) else { return Err(error) };
                log::warn!("Soloist {} didn't start: {error:#}", build.label());
                let _ = tokio::fs::remove_file(builds.join("pending.json")).await;
                // It may have become the current one by now: then this one's end is final.
                install::remember(&builds, "current.json", &current).await?;
                build = current;
            }
        }
    }
}

/// The build to run: the newest that's here and works, or else Spotify's.
async fn installed(player: &Player<'_>) -> Result<install::Build> {
    let trial = install::trial(player.builds).await;
    for pointer in ["pending.json", "current.json", "previous.json"] {
        if let Some(build) = install::saved(player.builds, pointer).await.filter(|build| !trial.is_bad(&build.digest)) {
            return Ok(build);
        }
    }
    fetch(player).await
}

async fn fetch(player: &Player<'_>) -> Result<install::Build> {
    let progress = player.tell.downloading();
    let build = install::download(player.builds, &player.config.http, &player.config.source, &progress).await.context(Failure::Download)?;
    log::info!("Soloist {} downloaded", build.label());
    ensure!(!install::trial(player.builds).await.is_bad(&build.digest), Failure::BadBuild);
    Ok(build)
}

/// Notes that `build` ended early, and whether it did so often enough in a row to be given up.
async fn bad_now(builds: &Path, build: &install::Build) -> Result<bool> {
    let mut trial = install::trial(builds).await;
    let bad = trial.crashed(build);
    install::record(builds, &trial).await?;
    log::warn!("Soloist {} ended soon after it started{}", build.label(), if bad { " again: it won't be used any more" } else { "" });
    Ok(bad)
}

/// Notes that `build` works here.
async fn prove(builds: &Path, build: &install::Build) -> Result<()> {
    let mut trial = install::trial(builds).await;
    let before = trial.clone();
    trial.proved(build);
    if trial != before {
        install::record(builds, &trial).await?;
    }
    Ok(())
}

type Line = WebSocketStream<TcpStream>;

async fn connect(port: u16) -> Result<Line> {
    let work = async {
        let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await?;
        let (line, _) = tokio_tungstenite::client_async(format!("ws://127.0.0.1:{port}"), stream).await?;
        anyhow::Ok(line)
    };
    tokio::time::timeout(Duration::from_secs(5), work).await.context("Soloist's line didn't open in time")?
}

async fn ask(line: &mut Line, what: &str) -> Result<()> {
    Ok(line.send(Message::text(json!({ "command": what }).to_string())).await?)
}

/// What Soloist says next.
async fn hear(line: &mut Line) -> Result<Value> {
    loop {
        match line.next().await.context("Soloist's line closed")?? {
            Message::Text(text) => {
                if let Ok(said) = serde_json::from_str(&text) {
                    return Ok(said);
                }
            }
            Message::Close(_) => bail!("Soloist's line closed"),
            _ => {}
        }
    }
}

/// Runs the program until it ends or is stopped.
async fn play(player: &Player<'_>, build: &install::Build, mut stopped: watch::Receiver<bool>) -> Result<Outcome> {
    let Player { builds, data, name, key, tell, .. } = *player;
    for file in ["ws.addr", "ws.port"] {
        let _ = tokio::fs::remove_file(data.join(file)).await;
    }
    let (ours, account) = (builds.to_owned(), data.to_owned());
    let _ = tokio::task::spawn_blocking(move || reclaim(&ours, &account)).await;

    let program = build.path(builds);
    let mut command = tokio::process::Command::new(&program);
    command
        .args(["--device-name", name, "--api-key", key, "--ws", "127.0.0.1:0", "--cache-size", "512", "--verbose"])
        .args(["--initial-volume", &player.volume.to_string()])
        .arg("--data-dir")
        .arg(data)
        .arg("--cache-dir")
        .arg(data.join("cache"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // no window
    let (mut child, bond) = owned::spawn(command).await.context(Failure::NotReady)?;
    log::info!("Soloist {} started", build.label());
    let started = Instant::now();
    let outputs = [child.stdout.take().map(|s| Box::new(s) as Output), child.stderr.take().map(|s| Box::new(s) as Output)];
    keep_output(data.join("soloist-output.log"), key.to_owned(), outputs.into_iter().flatten()).await;

    let mut open = false;
    let mut played = false;
    let work = async {
        let port = loop {
            if let Some(exit) = child.try_wait()? {
                log::warn!("Soloist ended before it was ready ({exit})");
                if exit.code() == Some(10) {
                    return Ok(Outcome::Expired);
                }
                bail!(Failure::NotReady);
            }
            if let Some(port) = tokio::fs::read_to_string(data.join("ws.port")).await.ok().and_then(|text| text.trim().parse::<u16>().ok()).filter(|port| *port != 0) {
                break port;
            }
            ensure!(started.elapsed() < START_LIMIT, Failure::SlowStart);
            tokio::time::sleep(PORT_LOOK).await;
        };
        let mut line = connect(port).await.context(Failure::SlowStart)?;
        install::adopt(builds, build).await?;
        open = true;
        tell.status(Status::Pairing { name: name.into(), program: program.clone() });
        let mut signed_in = false;
        let mut proven = false;
        let mut quality = None;
        let mut checked = build.checked;
        let mut broke: Option<Instant> = None;
        let mut newer: Option<tokio::task::JoinHandle<()>> = None;
        let mut tick = tokio::time::interval_at(tokio::time::Instant::now() + TICK, TICK);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            let went = tokio::select! {
                exit = child.wait() => {
                    let exit = exit?;
                    log::warn!("Soloist ended ({exit})");
                    return Ok(ended(exit.code(), played, started.elapsed()));
                }
                _ = tick.tick() => {
                    if !proven && started.elapsed() >= install::TRIAL {
                        prove(builds, build).await?;
                        proven = true;
                    }
                    let waiting = install::trial(builds).await.waiting(build);
                    let due = install::Build { checked, ..build.clone() }.due(install::now(), waiting);
                    if due && newer.as_ref().is_none_or(|task| task.is_finished()) {
                        checked = install::now();
                        newer = Some(tokio::spawn(look_for_newer(player.config.clone(), builds.to_owned(), build.clone())));
                    }
                    ask(&mut line, "get_auth_state").await
                }
                said = hear(&mut line) => match said {
                    Ok(said) => {
                        let kind = said["type"].as_str().unwrap_or_default();
                        if kind == "auth_state" {
                            let now = said["logged_in"].as_bool().unwrap_or(false);
                            if now != signed_in {
                                signed_in = now;
                                tell.status(if now {
                                    Status::Ready { name: name.into(), version: build.version.clone() }
                                } else {
                                    Status::Pairing { name: name.into(), program: program.clone() }
                                });
                            }
                        }
                        if matches!(kind, "playback_state" | "playback_changed") && said["status"] == "playing" && !played {
                            played = true;
                            prove(builds, build).await?;
                            proven = true;
                        }
                        if kind == "playback_state" {
                            let now = quality::of(&said["audio_quality"]);
                            if now != quality {
                                quality = now;
                                (tell.events)(Event::SoloistQuality(now));
                            }
                        }
                        // Being signed in, it can say what it plays.
                        if kind == "auth_state" && signed_in { ask(&mut line, "get_state").await } else { Ok(()) }
                    }
                    Err(error) => Err(error),
                },
            };
            if let Err(error) = went {
                // One break is a hiccup; two in a row are a player that won't hold.
                if broke.is_some_and(|at| at.elapsed() < RECONNECT_WINDOW) {
                    bail!(Failure::Unstable);
                }
                broke = Some(Instant::now());
                log::warn!("Soloist's line broke: {error:#}");
                line = connect(port).await.context(Failure::Unstable)?;
            }
        }
    };
    let result = tokio::select! {
        _ = stopped.changed() => Ok(Outcome::Stopped),
        result = work => result,
    };
    // When it crashes, its line may break before its end is seen.
    let result = match result {
        Err(error) if open => match tokio::time::timeout(Duration::from_secs(2), child.wait()).await {
            Ok(Ok(exit)) => {
                log::warn!("Soloist ended ({exit}): {error:#}");
                Ok(ended(exit.code(), played, started.elapsed()))
            }
            _ => Err(error),
        },
        result => result,
    };
    let _ = child.kill().await;
    bond.release();
    (tell.events)(Event::SoloistQuality(None));
    result
}

/// What an end nobody asked for means. A build that ends early without having
/// played, other than on purpose, may not work here.
fn ended(code: Option<i32>, played: bool, ran: Duration) -> Outcome {
    match code {
        Some(10) => Outcome::Expired,
        code => Outcome::Crashed { early: code != Some(0) && !played && ran < install::TRIAL },
    }
}

/// Builds work for 90 days: fetches the next one in time, for the next start.
async fn look_for_newer(config: Config, builds: PathBuf, build: install::Build) {
    let result = async {
        let mut next = install::download(&builds, &config.http, &config.source, &|_, _| {}).await?;
        next.checked = install::now();
        if next.digest != build.digest && next.built > build.built && !install::trial(&builds).await.is_bad(&next.digest) {
            log::info!("Soloist {} is ready for the next start", next.label());
            return install::remember(&builds, "pending.json", &next).await;
        }
        install::remember(&builds, "current.json", &install::Build { checked: install::now(), ..build }).await
    };
    if let Err(error) = result.await {
        log::warn!("couldn't look for a newer Soloist: {error:#}");
    }
}

type Output = Box<dyn AsyncRead + Send + Unpin>;

/// A line without what could be somebody's: the ends of addresses, which may
/// hold sign-ins, and long identifiers. Song ids are shorter.
fn private(line: &str) -> String {
    const LONG: usize = 26;
    let words = line.split_inclusive(char::is_whitespace).map(|word| match (word.find("://"), word.find('?')) {
        (Some(_), Some(query)) => format!("{}?…{}", &word[..query], if word.ends_with(char::is_whitespace) { " " } else { "" }),
        _ => word.to_string(),
    });
    let words: String = words.collect();
    let part_of_id = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
    let parts = words.split_inclusive(|c| !part_of_id(c)).map(|part| match part.trim_end_matches(|c| !part_of_id(c)) {
        id if id.len() >= LONG => format!("…{}", &part[id.len()..]),
        _ => part.to_string(),
    });
    parts.collect()
}

/// Keeps what Soloist says in a file of its own, without the key. It has to be
/// read in any case, or Soloist would wait for somebody to.
async fn keep_output(path: PathBuf, key: String, outputs: impl Iterator<Item = Output>) {
    let file = std::sync::Arc::new(tokio::sync::Mutex::new((tokio::fs::File::create(path).await.ok(), 0)));
    for output in outputs {
        let (file, key) = (file.clone(), key.clone());
        tokio::spawn(async move {
            // By bytes: Windows programs don't always write UTF-8.
            let mut lines = BufReader::new(output).split(b'\n');
            while let Ok(Some(line)) = lines.next_segment().await {
                let line = private(&secrets::redact(String::from_utf8_lossy(&line).trim_end(), Some(&key))) + "\n";
                let mut file = file.lock().await;
                file.1 += line.len();
                if file.1 > LOG_LIMIT {
                    file.0 = None;
                }
                if let Some(file) = &mut file.0 {
                    let _ = file.write_all(line.as_bytes()).await;
                    let _ = file.flush().await;
                }
            }
        });
    }
}

/// Stops a Soloist an earlier Spotidwid left running: only one at a time can
/// use the folder. Nothing but our own copies is ever stopped, whatever has
/// that number now.
fn reclaim(builds: &Path, data: &Path) {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let pid = std::fs::read_to_string(data.join("soloist.pid")).ok().and_then(|text| text.trim().parse().ok()).map(Pid::from_u32);
    let (Some(pid), Ok(builds)) = (pid, builds.canonicalize()) else { return };
    let mut system = System::new();
    system.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, ProcessRefreshKind::nothing().with_exe(UpdateKind::Always));
    let Some(process) = system.process(pid) else { return };
    let ours = process.exe().and_then(|exe| exe.canonicalize().ok()).is_some_and(|exe| exe.starts_with(&builds));
    if !ours || !process.kill() {
        return;
    }
    log::info!("stopped a Soloist left running by an earlier Spotidwid");
    let until = Instant::now() + Duration::from_secs(2);
    while !gone(&mut system, pid) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Whether a stopped program has let go of everything.
fn gone(system: &mut sysinfo::System, pid: sysinfo::Pid) -> bool {
    use sysinfo::{ProcessRefreshKind, ProcessStatus, ProcessesToUpdate};
    system.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, ProcessRefreshKind::nothing());
    system.process(pid).is_none_or(|process| process.status() == ProcessStatus::Zombie)
}

#[cfg(test)]
mod tests;
