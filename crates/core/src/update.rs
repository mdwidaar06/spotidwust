//! New versions of Spotidwid: what GitHub's releases say, which file fits this
//! computer, and fetching it. Nothing here runs unless it is asked to, and
//! nothing about the user is sent.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The newest releases, as GitHub's API lists them (public, no token).
pub const RELEASES: &str = "https://api.github.com/repos/mdwidaar06/spotidwust/releases?per_page=20";
/// Where to look by hand, when there is no file for this computer.
pub const PAGE: &str = "https://github.com/mdwidaar06/spotidwust/releases";

/// No installer of ours comes near this; anything bigger is not ours.
const MAX_BYTES: u64 = 500 * 1024 * 1024;
/// The list of releases, and a checksum file.
const MAX_LIST: u64 = 4 * 1024 * 1024;
const MAX_SUM: u64 = 4 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u64, pub u64, pub u64);

impl Version {
    /// `v0.7.1` or `0.7.1`; anything else (a release candidate, a name) is none.
    pub fn parse(tag: &str) -> Option<Version> {
        let mut parts = tag.strip_prefix('v').unwrap_or(tag).split('.').map(|p| p.bytes().all(|b| b.is_ascii_digit()).then(|| p.parse::<u64>().ok()).flatten());
        let version = Version(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(version)
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// Which of a release's files this computer takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    WindowsSetup,
    WindowsPortable,
    Mac,
    AppImage,
    Deb,
    /// Something we don't build for: the release page it is.
    Other,
}

impl Platform {
    pub fn file(self) -> Option<&'static str> {
        match self {
            Platform::WindowsSetup => Some("Spotidwid-Setup-x64.exe"),
            Platform::WindowsPortable => Some("Spotidwid-Portable-x64.exe"),
            Platform::Mac => Some("Spotidwid-macOS.dmg"),
            Platform::AppImage => Some("Spotidwid-Linux-x86_64.AppImage"),
            Platform::Deb => Some("Spotidwid-Linux-amd64.deb"),
            Platform::Other => None,
        }
    }

    /// `installed`: the Windows uninstaller sits beside the program.
    /// `appimage`: running from an AppImage.
    fn of(os: &str, arch: &str, installed: bool, appimage: bool) -> Platform {
        match os {
            "windows" if installed => Platform::WindowsSetup,
            "windows" => Platform::WindowsPortable,
            "macos" => Platform::Mac,
            "linux" if arch != "x86_64" => Platform::Other,
            "linux" if appimage => Platform::AppImage,
            "linux" => Platform::Deb,
            _ => Platform::Other,
        }
    }

    pub fn here() -> Platform {
        let installed = std::env::current_exe().ok().and_then(|exe| exe.parent().map(installed_in)).unwrap_or(false);
        Platform::of(std::env::consts::OS, std::env::consts::ARCH, installed, std::env::var_os("APPIMAGE").is_some())
    }
}

/// Whether the program running can put a new version in its own place. Other
/// files (a .deb, a .dmg) are for the user to open.
pub fn replaces_itself(platform: Platform) -> bool {
    match platform {
        // Its installer asks for no rights: it installs for this user only.
        Platform::WindowsSetup => true,
        // Another user's, or on something read-only.
        Platform::WindowsPortable | Platform::AppImage => program(platform).and_then(|p| Some(may_write(p.parent()?))).unwrap_or(false),
        Platform::Mac | Platform::Deb | Platform::Other => false,
    }
}

/// The file that a new version takes the place of.
fn program(platform: Platform) -> Option<PathBuf> {
    match platform {
        Platform::AppImage => std::env::var_os("APPIMAGE").map(PathBuf::from),
        _ => std::env::current_exe().ok(),
    }
}

fn may_write(folder: &Path) -> bool {
    let probe = folder.join(format!(".spotidwid-{}", std::process::id()));
    let may = std::fs::File::create(&probe).is_ok();
    let _ = std::fs::remove_file(&probe);
    may
}

/// Tells the program started after an update to wait until the old one is gone.
pub const AFTER: &str = "SPOTIDWID_AFTER_UPDATE";

/// Puts the downloaded `file` in the place of the program running, which must
/// be about to end, and starts it if it's to go on (`restart`).
pub fn apply(platform: Platform, file: &Path, restart: bool) -> std::io::Result<()> {
    use std::process::Command;
    if platform == Platform::WindowsSetup {
        // Without its pages (/S) or new shortcuts (/NS). It starts Spotidwid itself (/R).
        return Command::new(file).args(["/S", "/NS"]).args(restart.then_some("/R")).spawn().map(drop);
    }
    if !matches!(platform, Platform::WindowsPortable | Platform::AppImage) {
        return Err(std::io::ErrorKind::Unsupported.into());
    }
    let program = program(platform).ok_or(std::io::ErrorKind::NotFound)?;
    let swapped = swap(file, &program);
    if restart {
        // The old one, if the new one didn't get there.
        Command::new(&program).env(AFTER, "1").env_remove("APPIMAGE").env_remove("APPDIR").env_remove("ARGV0").spawn()?;
    }
    swapped
}

/// Beside `program`, with `ending` after its name.
fn beside(program: &Path, ending: &str) -> PathBuf {
    let mut name = program.as_os_str().to_owned();
    name.push(ending);
    name.into()
}

/// Puts a copy of `file` where `program` is. A running program can't be
/// written over, but moved aside. If anything fails, all is as before.
fn swap(file: &Path, program: &Path) -> std::io::Result<()> {
    let (new, old) = (beside(program, ".new"), beside(program, ".old"));
    let copied = std::fs::copy(file, &new).and_then(|_| ready(new.clone())).and_then(|new| {
        let _ = std::fs::remove_file(&old);
        std::fs::rename(program, &old)?;
        std::fs::rename(&new, program).inspect_err(|_| {
            let _ = std::fs::rename(&old, program);
        })
    });
    if copied.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    // Windows only lets it go once it has ended: `tidy` does it then.
    let _ = std::fs::remove_file(&old);
    copied
}

/// Where the download of `version` is kept until it's installed.
pub fn kept(cache: &Path, version: Version) -> PathBuf {
    cache.join("updates").join(version.to_string())
}

/// Takes away what earlier updates left behind.
pub fn tidy(cache: &Path, running: Version) {
    for folder in std::fs::read_dir(cache.join("updates")).into_iter().flatten().flatten() {
        if folder.file_name().to_str().and_then(Version::parse).is_some_and(|v| v <= running) {
            let _ = std::fs::remove_dir_all(folder.path());
        }
    }
    let platform = Platform::here();
    if matches!(platform, Platform::WindowsPortable | Platform::AppImage) {
        if let Some(old) = program(platform).map(|p| beside(&p, ".old")).filter(|old| old.is_file()) {
            let _ = std::fs::remove_file(old);
        }
    }
}

/// The installer leaves its uninstaller beside the program.
fn installed_in(folder: &Path) -> bool {
    folder.join("uninstall.exe").is_file()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub notes: String,
    pub page: String,
    pub assets: Vec<Asset>,
}

/// The published versions in GitHub's answer, newest first. Drafts,
/// pre-releases and tags that aren't versions are left out.
pub fn read(answer: &Value) -> Vec<Release> {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let mut releases: Vec<Release> = answer
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["draft"] != true && r["prerelease"] != true)
        .filter_map(|r| {
            let assets = r["assets"].as_array().into_iter().flatten();
            Some(Release {
                version: Version::parse(r["tag_name"].as_str()?)?,
                notes: text(&r["body"]),
                page: text(&r["html_url"]),
                assets: assets.map(|a| Asset { name: text(&a["name"]), url: text(&a["browser_download_url"]), size: a["size"].as_u64().unwrap_or(0) }).collect(),
            })
        })
        .collect();
    releases.sort_by_key(|r| std::cmp::Reverse(r.version));
    releases
}

/// A file to fetch, with where its checksum is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Download {
    pub name: &'static str,
    pub url: String,
    pub sum_url: String,
    /// 0 when GitHub didn't say.
    pub size: u64,
}

/// A newer version than the one running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    pub version: Version,
    /// The notes of every version above the running one, newest first.
    pub notes: Vec<(Version, String)>,
    /// The newest one's page.
    pub page: String,
    /// None when there is no file for this computer.
    pub file: Option<Download>,
}

pub fn newer(releases: &[Release], running: Version, platform: Platform) -> Option<Update> {
    let mut above: Vec<&Release> = releases.iter().filter(|r| r.version > running).collect();
    above.sort_by_key(|r| std::cmp::Reverse(r.version));
    let newest = *above.first()?;
    let asset = |name: &str| newest.assets.iter().find(|a| a.name == name);
    // A file without its checksum can't be checked, so it isn't offered.
    let file = platform.file().and_then(|name| {
        let (file, sum) = (asset(name)?, asset(&format!("{name}.sha256"))?);
        Some(Download { name, url: file.url.clone(), sum_url: sum.url.clone(), size: file.size })
    });
    // Only a GitHub page is ever opened in the browser.
    let page = if newest.page.starts_with("https://github.com/") { newest.page.clone() } else { PAGE.to_string() };
    Some(Update { version: newest.version, notes: above.iter().map(|r| (r.version, r.notes.clone())).collect(), page, file })
}

/// A client for this and nothing else: https only, also after a redirect, and
/// no time limit on the whole transfer (only on a silent one).
pub fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent("Spotidwid")
        .https_only(true)
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| format!("Couldn't start the connection: {e}"))
}

const OFFLINE: &str = "Couldn't reach GitHub. Check your internet connection.";
const STOPPED: &str = "The download stopped. Check your internet connection and try again.";
const MISMATCH: &str = "The downloaded file didn't match its checksum, so it was deleted. Try again.";

/// Plain http is only for the stand-in server of the tests.
fn secure(url: &str) -> bool {
    url.starts_with("https://") || (cfg!(test) && url.starts_with("http://127.0.0.1:"))
}

async fn get(client: &reqwest::Client, url: &str) -> Result<reqwest::Response, String> {
    if !secure(url) {
        return Err("The download address isn't a secure one.".into());
    }
    let response = client.get(url).send().await.map_err(|e| {
        log::info!("update: {e}");
        OFFLINE.to_string()
    })?;
    match response.status().as_u16() {
        200..=299 => Ok(response),
        403 | 429 => Err("GitHub is busy just now. Try again in a little while.".into()),
        status => Err(format!("GitHub didn't answer properly (error {status}). Try again later.")),
    }
}

/// A short answer, whole.
async fn small(client: &reqwest::Client, url: &str, limit: u64) -> Result<Vec<u8>, String> {
    let mut response = get(client, url).await?;
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| OFFLINE.to_string())? {
        data.extend_from_slice(&chunk);
        if data.len() as u64 > limit {
            return Err("GitHub's answer was too long to read.".into());
        }
    }
    Ok(data)
}

/// Asks `url` (`RELEASES`) whether there is something newer than `running`.
pub async fn check(client: &reqwest::Client, url: &str, running: Version, platform: Platform) -> Result<Option<Update>, String> {
    let data = small(client, url, MAX_LIST).await?;
    let answer: Value = serde_json::from_slice(&data).map_err(|_| "GitHub's answer couldn't be read.".to_string())?;
    if !answer.is_array() {
        return Err("GitHub's answer couldn't be read.".into());
    }
    Ok(newer(&read(&answer), running, platform))
}

/// The user's Downloads folder.
pub fn downloads_dir() -> Option<PathBuf> {
    dirs::download_dir().or_else(|| dirs::home_dir().map(|home| home.join("Downloads")))
}

/// The checksum in a `.sha256` file: "<64 hex digits>  <name>".
fn sum_in(text: &str) -> Option<String> {
    let sum = text.split_whitespace().next()?;
    (sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit())).then(|| sum.to_ascii_lowercase())
}

fn hex(hash: Sha256) -> String {
    hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn sum_of(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let (mut hash, mut buffer) = (Sha256::new(), [0u8; 64 * 1024]);
    loop {
        match file.read(&mut buffer)? {
            0 => return Ok(hex(hash)),
            n => hash.update(&buffer[..n]),
        }
    }
}

/// `name`, or "name (1)" and so on: what is already there is left alone (it may
/// even be the program that is running).
fn free_name(folder: &Path, name: &str) -> PathBuf {
    let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
    (1..100)
        .map(|n| folder.join(format!("{stem} ({n}).{extension}")))
        .fold(folder.join(name), |found, next| if found.exists() { next } else { found })
}

/// Fetches the file into `folder` and checks it, calling `progress` with the
/// bytes so far and the total (0 if unknown). A file that is already there and
/// matches isn't fetched again.
pub async fn download(client: &reqwest::Client, what: &Download, folder: &Path, mut progress: impl FnMut(u64, u64)) -> Result<PathBuf, String> {
    let disk = |e: std::io::Error| format!("Couldn't save the download: {e}");
    let sum = small(client, &what.sum_url, MAX_SUM).await?;
    let sum = sum_in(&String::from_utf8_lossy(&sum)).ok_or("The checksum for this file couldn't be read.")?;
    std::fs::create_dir_all(folder).map_err(disk)?;
    let same = folder.join(what.name);
    if sum_of(&same).is_ok_and(|found| found == sum) {
        return ready(same).map_err(disk);
    }
    let target = free_name(folder, what.name);
    let mut part = target.clone().into_os_string();
    part.push(".part");
    let part = PathBuf::from(part);
    let fetched = fetch(client, what, &part, &mut progress).await;
    let done = match fetched {
        Ok(found) if found == sum => std::fs::rename(&part, &target).map_err(disk),
        Ok(_) => Err(MISMATCH.to_string()),
        Err(e) => Err(e),
    };
    if let Err(e) = done {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    ready(target).map_err(disk)
}

/// Streams the file to `part` and says what its checksum turned out to be.
async fn fetch(client: &reqwest::Client, what: &Download, part: &Path, progress: &mut impl FnMut(u64, u64)) -> Result<String, String> {
    let too_big = || "The download is far bigger than it should be, so it was stopped.".to_string();
    let disk = |e: std::io::Error| format!("Couldn't save the download: {e}");
    let limit = if what.size > 0 { what.size.min(MAX_BYTES) } else { MAX_BYTES };
    let mut response = get(client, &what.url).await?;
    let total = response.content_length().unwrap_or(what.size);
    if total > limit {
        return Err(too_big());
    }
    let mut file = std::fs::File::create(part).map_err(disk)?;
    let (mut hash, mut done) = (Sha256::new(), 0u64);
    while let Some(chunk) = response.chunk().await.map_err(|_| STOPPED.to_string())? {
        done += chunk.len() as u64;
        if done > limit {
            return Err(too_big());
        }
        hash.update(&chunk);
        file.write_all(&chunk).map_err(disk)?;
        progress(done, total);
    }
    file.flush().map_err(disk)?;
    Ok(hex(hash))
}

/// An AppImage must be allowed to run.
fn ready(path: PathBuf) -> std::io::Result<PathBuf> {
    #[cfg(unix)]
    if path.to_string_lossy().contains(".AppImage") {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(path)
}

// --- Release notes ------------------------------------------------------------------

/// A stretch of text in one weight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub bold: bool,
}

/// A line of the notes, as it is to be shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Heading(Vec<Span>),
    /// `level` 0 for the outer list.
    Bullet { level: u8, spans: Vec<Span> },
    Paragraph(Vec<Span>),
}

/// The simple Markdown of our release notes, without its marks and without
/// the download table every release starts with.
pub fn blocks(notes: &str) -> Vec<Block> {
    enum Kind {
        Heading,
        Bullet(u8),
        Paragraph,
    }
    let mut lines: Vec<(Kind, String)> = Vec::new();
    // Whether the next line may belong to the one before it.
    let mut open = false;
    for line in notes.lines() {
        let words = line.trim();
        // Tables, pictures and hints about installing are for the web page.
        let skip = words.starts_with(['|', '<', '>'])
            || words.starts_with("![")
            || words == "## Download"
            || words.starts_with("Each file has a `.sha256`")
            || words.starts_with("**Full Changelog**");
        if words.is_empty() || skip {
            open = false;
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        if words.starts_with('#') {
            lines.push((Kind::Heading, words.trim_start_matches('#').trim().to_string()));
            open = false;
        } else if let Some(item) = ["- ", "* ", "+ "].iter().find_map(|mark| words.strip_prefix(mark)) {
            lines.push((Kind::Bullet((indent / 2).min(2) as u8), item.trim().to_string()));
            open = true;
        } else if let Some((_, last)) = lines.last_mut().filter(|_| open) {
            last.push(' ');
            last.push_str(words);
        } else {
            lines.push((Kind::Paragraph, words.to_string()));
            open = true;
        }
    }
    lines
        .into_iter()
        .map(|(kind, words)| match kind {
            Kind::Heading => Block::Heading(spans(&words)),
            Kind::Bullet(level) => Block::Bullet { level, spans: spans(&words) },
            Kind::Paragraph => Block::Paragraph(spans(&words)),
        })
        .collect()
}

/// Bold stays; italics, code marks and link addresses go.
fn spans(words: &str) -> Vec<Span> {
    let plain = unlink(words).replace('`', "");
    plain
        .split("**")
        .enumerate()
        .map(|(i, part)| Span { text: unstress(part), bold: i % 2 == 1 })
        .filter(|span| !span.text.is_empty())
        .collect()
}

/// `[text](address)` becomes `text`.
fn unlink(words: &str) -> String {
    let mut out = String::new();
    let mut rest = words;
    while let Some(open) = rest.find('[') {
        let link = rest[open + 1..].split_once("](").and_then(|(text, after)| after.split_once(')').map(|(_, rest)| (text, rest)));
        match link {
            Some((text, after)) if !text.contains('[') => {
                out.push_str(&rest[..open]);
                out.push_str(text);
                rest = after;
            }
            _ => {
                out.push_str(&rest[..=open]);
                rest = &rest[open + 1..];
            }
        }
    }
    out + rest
}

/// Takes the stars of *italics* away; a star on its own (2 * 3) stays.
fn unstress(words: &str) -> String {
    let chars: Vec<char> = words.chars().collect();
    let letter = |i: Option<usize>| i.and_then(|i| chars.get(i)).is_some_and(|c| !c.is_whitespace());
    chars.iter().enumerate().filter(|&(i, &c)| c != '*' || !(letter(i.checked_sub(1)) || letter(Some(i + 1)))).map(|(_, c)| *c).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_version_takes_the_old_ones_place() {
        let dir = std::env::temp_dir().join(format!("spotidwid-swap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (program, file) = (dir.join("Spotidwid.AppImage"), dir.join("fetched.AppImage"));
        std::fs::write(&program, "old").unwrap();
        assert!(swap(&file, &program).is_err(), "nothing was fetched");
        assert_eq!(std::fs::read_to_string(&program).unwrap(), "old");
        std::fs::write(&file, "new").unwrap();
        swap(&file, &program).unwrap();
        assert_eq!(std::fs::read_to_string(&program).unwrap(), "new");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&program).unwrap().permissions().mode() & 0o111, 0o111, "it can be run");
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "nothing is left behind");

        // Downloads of this version and older ones go, a newer one stays.
        for v in [Version(0, 7, 6), Version(0, 7, 7), Version(0, 7, 8)] {
            std::fs::create_dir_all(kept(&dir, v)).unwrap();
        }
        tidy(&dir, Version(0, 7, 7));
        let left: Vec<_> = std::fs::read_dir(dir.join("updates")).unwrap().flatten().map(|f| f.file_name()).collect();
        assert_eq!(left, ["0.7.8"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_some_can_replace_themselves() {
        assert!(replaces_itself(Platform::WindowsSetup));
        assert!(!replaces_itself(Platform::Deb) && !replaces_itself(Platform::Mac) && !replaces_itself(Platform::Other));
        assert!(apply(Platform::Deb, Path::new("x"), false).is_err());
    }
    use serde_json::json;

    /// Cut down from what the API answers, with the notes our releases have.
    fn answer() -> Value {
        let asset = |tag: &str, name: &str, size: u64| json!({ "name": name, "size": size, "browser_download_url": format!("https://github.com/mdwidaar06/spotidwust/releases/download/{tag}/{name}") });
        let release = |tag: &str, body: &str| {
            let names = ["Spotidwid-Setup-x64.exe", "Spotidwid-Portable-x64.exe", "Spotidwid-macOS.dmg", "Spotidwid-Linux-x86_64.AppImage", "Spotidwid-Linux-amd64.deb"];
            let assets: Vec<Value> = names.iter().flat_map(|n| [asset(tag, n, 9), asset(tag, &format!("{n}.sha256"), 90)]).collect();
            json!({ "tag_name": tag, "draft": false, "prerelease": false, "body": body, "html_url": format!("https://github.com/mdwidaar06/spotidwust/releases/tag/{tag}"), "assets": assets })
        };
        let mut draft = release("v3.0.0", "not yet");
        draft["draft"] = json!(true);
        let mut early = release("v2.0.0", "not yet");
        early["prerelease"] = json!(true);
        json!([draft, early, release("v0.9.9", "nine"), release("v0.10.0", "ten"), release("nightly", "odd"), release("v0.7.0", "seven")])
    }

    #[test]
    fn reads_the_published_versions_newest_first() {
        let found = read(&answer());
        assert_eq!(found.iter().map(|r| r.version.to_string()).collect::<Vec<_>>(), ["0.10.0", "0.9.9", "0.7.0"]);
        assert_eq!(found[0].assets.len(), 10);
        assert_eq!(read(&json!({ "message": "API rate limit exceeded" })), []);
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert!(Version::parse("v0.10.0") > Version::parse("v0.9.9"));
        assert_eq!(Version::parse("0.7.1"), Some(Version(0, 7, 1)));
        for odd in ["v1.2", "v1.2.3.4", "v1.2.3-rc1", "v1.+2.3", "latest", ""] {
            assert_eq!(Version::parse(odd), None, "{odd}");
        }
    }

    #[test]
    fn offers_the_newest_with_the_notes_of_all_above() {
        let releases = read(&answer());
        let update = newer(&releases, Version(0, 7, 0), Platform::Deb).unwrap();
        assert_eq!(update.version, Version(0, 10, 0));
        assert_eq!(update.notes, [(Version(0, 10, 0), "ten".into()), (Version(0, 9, 9), "nine".into())]);
        assert!(update.page.ends_with("/tag/v0.10.0"));
        assert_eq!(newer(&releases, Version(0, 10, 0), Platform::Deb), None);
        assert_eq!(newer(&releases, Version(1, 0, 0), Platform::Deb), None);
    }

    #[test]
    fn picks_the_file_for_this_computer() {
        let releases = read(&answer());
        for (platform, name) in [
            (Platform::of("windows", "x86_64", true, false), "Spotidwid-Setup-x64.exe"),
            (Platform::of("windows", "x86_64", false, false), "Spotidwid-Portable-x64.exe"),
            (Platform::of("macos", "aarch64", false, false), "Spotidwid-macOS.dmg"),
            (Platform::of("linux", "x86_64", false, true), "Spotidwid-Linux-x86_64.AppImage"),
            (Platform::of("linux", "x86_64", false, false), "Spotidwid-Linux-amd64.deb"),
        ] {
            let file = newer(&releases, Version(0, 7, 0), platform).unwrap().file.unwrap();
            assert_eq!(file.name, name);
            assert!(file.url.ends_with(name) && file.sum_url.ends_with(&format!("{name}.sha256")));
        }
        assert_eq!(Platform::of("linux", "aarch64", false, false), Platform::Other);
        assert_eq!(newer(&releases, Version(0, 7, 0), Platform::Other).unwrap().file, None);
        let mut unchecked = releases.clone();
        unchecked[0].assets.retain(|a| !a.name.ends_with(".sha256"));
        assert_eq!(newer(&unchecked, Version(0, 7, 0), Platform::Deb).unwrap().file, None);
    }

    #[test]
    fn the_uninstaller_tells_an_installed_copy() {
        let folder = scratch("installed");
        assert!(!installed_in(&folder));
        std::fs::write(folder.join("uninstall.exe"), "x").unwrap();
        assert!(installed_in(&folder));
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn notes_lose_their_marks_and_the_download_table() {
        let notes = "## Download\n\n| System | Installer |\n|---|---|\n| **Windows** | [x](https://x) |\n\n\
                     Each file has a `.sha256` checksum next to it. Setup help: [S](u).\n\n\
                     > **Windows warns you?** Click on.\n>\n> More.\n\n<img src=\"p\">\n![p](p)\n\n\
                     A **big** one, 2 * 3 ways,\nin two lines.\n\n### New\n- *Liquid Glass* is\n  [here](https://x) `now`.\n  - Nested\n\n**Full Changelog**: u";
        let text = |spans: &[Span]| spans.iter().map(|s| if s.bold { format!("<{}>", s.text) } else { s.text.clone() }).collect::<String>();
        let shown: Vec<String> = blocks(notes)
            .iter()
            .map(|b| match b {
                Block::Heading(s) => format!("H {}", text(s)),
                Block::Bullet { level, spans } => format!("{level} {}", text(spans)),
                Block::Paragraph(s) => format!("P {}", text(s)),
            })
            .collect();
        assert_eq!(shown, ["P A <big> one, 2 * 3 ways, in two lines.", "H New", "0 Liquid Glass is here now.", "1 Nested"]);
    }

    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("spotidwid-update-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// The SHA-256 of "new version".
    fn right_sum() -> String {
        let mut hash = Sha256::new();
        hash.update(b"new version");
        hex(hash)
    }

    /// Answers `/file` with the file and `/sum` with `sum`, until the test ends.
    async fn serve(sum: String) -> Download {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut head = [0u8; 4096];
                let n = socket.read(&mut head).await.unwrap_or(0);
                let body = if head[..n].starts_with(b"GET /sum") { format!("{sum}  Spotidwid-Linux-amd64.deb\n") } else { "new version".to_string() };
                let reply = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                let _ = socket.write_all(reply.as_bytes()).await;
                let _ = socket.shutdown().await;
            }
        });
        Download { name: "Spotidwid-Linux-amd64.deb", url: format!("{base}/file"), sum_url: format!("{base}/sum"), size: 11 }
    }

    fn plain_client() -> reqwest::Client {
        reqwest::Client::builder().no_proxy().build().unwrap()
    }

    #[tokio::test]
    async fn downloads_checks_and_keeps_what_was_there() {
        let folder = scratch("good");
        std::fs::write(folder.join("Spotidwid-Linux-amd64.deb"), "something else").unwrap();
        let what = serve(right_sum()).await;
        let mut seen = Vec::new();
        let path = download(&plain_client(), &what, &folder, |done, total| seen.push((done, total))).await.unwrap();
        assert_eq!(path, folder.join("Spotidwid-Linux-amd64 (1).deb"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new version");
        assert_eq!(seen.last(), Some(&(11, 11)));
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2, "no .part left");
        let _ = std::fs::remove_dir_all(folder);
    }

    #[tokio::test]
    async fn a_wrong_checksum_deletes_the_file() {
        let folder = scratch("bad");
        let what = serve("0".repeat(64)).await;
        let e = download(&plain_client(), &what, &folder, |_, _| {}).await.unwrap_err();
        assert_eq!(e, MISMATCH);
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[tokio::test]
    async fn only_https_addresses_are_fetched() {
        let folder = scratch("http");
        let what = Download { name: "Spotidwid-Linux-amd64.deb", url: "http://example.com/f".into(), sum_url: "http://example.com/s".into(), size: 0 };
        assert!(download(&plain_client(), &what, &folder, |_, _| {}).await.is_err());
        assert!(check(&client().unwrap(), "ftp://example.com", Version(0, 0, 0), Platform::Deb).await.is_err());
        let _ = std::fs::remove_dir_all(folder);
    }

    /// The real thing, against the published releases (the smoke test runs it:
    /// `cargo test -p spotidwid-core -- --ignored published`). Machines that
    /// share an address may be told to wait, which isn't ours to fix.
    #[tokio::test]
    #[ignore = "downloads the newest release from GitHub"]
    async fn the_published_release_can_be_found_and_fetched() {
        let client = client().unwrap();
        let update = match check(&client, RELEASES, Version(0, 0, 0), Platform::here()).await {
            Err(e) if e.contains("busy") => return eprintln!("skipped: {e}"),
            answer => answer.unwrap().expect("a release newer than 0.0.0"),
        };
        let shown: usize = update.notes.iter().map(|(_, notes)| blocks(notes).len()).sum();
        println!("newest: {}, {} versions, {shown} lines of notes, {:?}", update.version, update.notes.len(), update.file);
        assert!(shown > 0, "no notes to show");
        let folder = scratch("published");
        let what = update.file.expect("a file for this computer");
        let mut last = (0, 0);
        let path = download(&client, &what, &folder, |done, total| last = (done, total)).await.unwrap();
        assert_eq!(last, (what.size, what.size));
        assert_eq!(std::fs::metadata(&path).unwrap().len(), what.size);
        // Once more: it's there already, so nothing is fetched.
        assert_eq!(download(&client, &what, &folder, |_, _| panic!("fetched again")).await.unwrap(), path);
        let _ = std::fs::remove_dir_all(folder);
    }
}
