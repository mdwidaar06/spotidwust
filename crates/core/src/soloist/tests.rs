//! The whole way through with a stand-in Soloist (`examples/fake_soloist.rs`)
//! and a stand-in for the place it's downloaded from, on this computer only.
use super::*;
use std::sync::Arc;
use tokio::io::AsyncReadExt;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};

const LONG: Duration = Duration::from_secs(30);

/// The stand-in itself. `cargo test` builds it, but not when it's asked for a few tests only.
fn stand_in() -> &'static Vec<u8> {
    static PROGRAM: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    PROGRAM.get_or_init(|| {
        let built = std::process::Command::new(env!("CARGO"))
            .args(["build", "--offline", "-q", "--example", "fake_soloist", "--message-format=json"])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .unwrap();
        assert!(built.status.success(), "the stand-in doesn't build: {}", String::from_utf8_lossy(&built.stderr));
        // Where it is differs from one Cargo to the next, so Cargo has to say it.
        let said = String::from_utf8(built.stdout).unwrap();
        let program = said.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok()).find_map(|m| m["executable"].as_str().map(PathBuf::from));
        std::fs::read(program.unwrap()).unwrap()
    })
}

/// The stand-in as Spotify would pack it.
fn archive(built: u64, mode: &str) -> Vec<u8> {
    let mut program = stand_in().clone();
    program.extend(format!("{:>60}", format!("build={built};mode={mode};")).bytes());
    if cfg!(windows) {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file("soloist.exe", zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut zip, &program).unwrap();
        return zip.finish().unwrap().into_inner();
    }
    let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
    let mut header = tar::Header::new_gnu();
    header.set_size(program.len() as u64);
    header.set_mode(0o755);
    header.set_cksum();
    tar.append_data(&mut header, "soloist", program.as_slice()).unwrap();
    tar.into_inner().unwrap().finish().unwrap()
}

/// Gives out what `shelf` holds, and counts how often.
struct Shop {
    shelf: Arc<parking_lot::Mutex<Vec<u8>>>,
    sold: Arc<std::sync::atomic::AtomicU32>,
    address: String,
}

impl Shop {
    async fn open(goods: Vec<u8>) -> Self {
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", server.local_addr().unwrap());
        let shelf = Arc::new(parking_lot::Mutex::new(goods));
        let sold = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let (goods, count) = (shelf.clone(), sold.clone());
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = server.accept().await {
                let mut asked = [0; 4096];
                let _ = stream.read(&mut asked).await;
                let goods = goods.lock().clone();
                count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let head = format!("HTTP/1.1 {}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", if goods.is_empty() { "404 Not Found" } else { "200 OK" }, goods.len());
                let _ = stream.write_all(head.as_bytes()).await;
                let _ = stream.write_all(&goods).await;
            }
        });
        Self { shelf, sold, address }
    }
    fn stock(&self, goods: Vec<u8>) {
        *self.shelf.lock() = goods;
    }
    fn sold(&self) -> u32 {
        self.sold.load(std::sync::atomic::Ordering::Relaxed)
    }
}

struct Bench {
    soloist: Soloist,
    dir: PathBuf,
    told: UnboundedReceiver<(u64, Status)>,
    /// What it plays and what's next, and what went wrong.
    news: UnboundedReceiver<Event>,
    shop: Shop,
}

impl Bench {
    async fn new(goods: Vec<u8>) -> Self {
        let dir = std::env::temp_dir().join(format!("spotidwid-soloist-{:x}", rand::random::<u64>()));
        let (tell, told) = unbounded_channel();
        let (more, news) = unbounded_channel();
        let events: Events = Arc::new(move |event| match event {
            Event::Soloist(run, status) => drop(tell.send((run, status))),
            event => drop(more.send(event)),
        });
        let analyzer = Analyzer::new(dir.join("waveforms"));
        let shop = Shop::open(goods).await;
        let mut soloist = Soloist::new(dir.clone(), reqwest::Client::builder().no_proxy().build().unwrap(), events, analyzer);
        soloist.config.source = shop.address.clone();
        soloist.config.key = || Some("test-key".into());
        Self { soloist, dir, told, news, shop }
    }
    async fn start(&self, run: u64) {
        self.soloist.start(Start { run, volume: 0.5, ..Start::default() }).await;
    }
    /// Waits for a status like this one, whatever else is said before.
    async fn until(&mut self, what: &str, like: impl Fn(&Status) -> bool) -> (u64, Status) {
        let mut heard = Vec::new();
        let wait = async {
            loop {
                let (run, status) = self.told.recv().await.unwrap();
                if like(&status) {
                    return (run, status);
                }
                heard.push(status);
            }
        };
        match tokio::time::timeout(LONG, wait).await {
            Ok(found) => found,
            Err(_) => panic!("never {what}, but {heard:?}"),
        }
    }
    /// Waits for news like this.
    async fn news<T>(&mut self, what: &str, like: impl Fn(Event) -> Option<T>) -> T {
        let wait = async {
            loop {
                if let Some(found) = like(self.news.recv().await.unwrap()) {
                    return found;
                }
            }
        };
        tokio::time::timeout(LONG, wait).await.unwrap_or_else(|_| panic!("never {what}"))
    }
    fn account(&self) -> PathBuf {
        data_dir(&self.dir)
    }
    fn starts(&self) -> String {
        std::fs::read_to_string(self.account().join("starts")).unwrap()
    }
    async fn done(self) {
        self.soloist.stop().await;
        std::fs::remove_dir_all(&self.dir).expect("nothing holds the folder any more");
    }
}

fn pairing(status: &Status) -> bool {
    matches!(status, Status::Pairing { .. })
}
fn ready(status: &Status) -> bool {
    matches!(status, Status::Ready { .. })
}
fn failed(status: &Status) -> bool {
    matches!(status, Status::Failed(_))
}

/// The point of it all: paired once, it's connected at every start after that.
#[tokio::test(flavor = "multi_thread")]
async fn it_is_paired_once_and_connects_by_itself_from_then_on() {
    let mut bench = Bench::new(archive(install::now(), "ok")).await;
    bench.start(1).await;
    bench.until("downloading", |s| matches!(s, Status::Downloading { received: 0, total } if *total > 0)).await;
    let (run, Status::Pairing { name, program }) = bench.until("pairing", pairing).await else { unreachable!() };
    assert_eq!(run, 1);
    assert!(name.starts_with("Spotidwid (") && program.is_file(), "{name}");
    // It waits for as long as it takes.
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(bench.told.try_recv().is_err());

    // Chosen in the Spotify app.
    std::fs::write(bench.account().join("session"), "").unwrap();
    let (_, status) = bench.until("ready", ready).await;
    assert_eq!(status, Status::Ready { name: name.clone(), version: "1.2.3".into() });
    bench.soloist.stop().await;

    // Spotidwid starts again.
    bench.start(2).await;
    assert_eq!(bench.until("ready again", ready).await, (2, status));
    assert_eq!(bench.shop.sold(), 1, "downloaded once");
    assert_eq!(std::fs::read_to_string(bench.account().join("name")).unwrap(), name);

    // Started while it runs: anew, and only once.
    bench.start(3).await;
    assert_eq!(bench.until("ready a third time", ready).await.0, 3);
    assert_eq!(bench.starts(), "3");
    let log = std::fs::read_to_string(bench.account().join("soloist-output.log")).unwrap();
    assert!(log.contains("key ••••••") && !log.contains("test-key"), "{log}");

    // Signed out in the Spotify app, then paired again.
    std::fs::remove_file(bench.account().join("session")).unwrap();
    bench.until("pairing once more", pairing).await;
    std::fs::write(bench.account().join("session"), "").unwrap();
    bench.until("ready once more", ready).await;

    // Another account starts from nothing, with the program still there.
    bench.soloist.forget().await;
    assert!(!bench.account().exists());
    bench.start(4).await;
    assert_eq!(bench.until("pairing for another account", pairing).await.0, 4);
    assert_eq!(bench.shop.sold(), 1);
    bench.done().await;
}

/// Everything the player bar and the queue do goes straight to Soloist, and
/// what it answers comes back.
#[tokio::test(flavor = "multi_thread")]
async fn it_says_what_it_plays_and_does_what_it_is_told() {
    let mut bench = Bench::new(archive(install::now(), "ok")).await;
    assert!(bench.soloist.transport(Transport::Next, true).await.is_err(), "not running");
    std::fs::create_dir_all(bench.account()).unwrap();
    std::fs::write(bench.account().join("session"), "").unwrap();
    bench.start(7).await;
    let plays = |e| if let Event::SoloistPlays(7, heard) = e { heard.active.then_some(heard) } else { None };
    let heard = bench.news("playing", plays).await;
    assert!(heard.player.playing && heard.player.position_ms >= 7000);
    assert_eq!(heard.player.item.unwrap().name, "One");
    let queue = bench.news("a queue", |e| if let Event::SoloistQueue(7, q) = e { Some(q) } else { None }).await;
    assert_eq!((queue.current.unwrap().name.as_str(), queue.queue[0].uri.as_str()), ("One", "spotify:track:two"));

    let soloist = &bench.soloist;
    soloist.transport(Transport::Volume(0.3), true).await.unwrap();
    soloist.transport(Transport::Repeat(crate::queue::Repeat::Track), true).await.unwrap();
    soloist.queue_add(&["spotify:track:a".into(), "spotify:track:b".into()]).await.unwrap();
    soloist.skip(2).await.unwrap();
    soloist.transport(Transport::Seek(9000), true).await.unwrap();
    soloist.transport(Transport::Toggle, true).await.unwrap();
    let heard = bench.news("paused", |e| plays(e).filter(|h| !h.player.playing)).await;
    assert!((heard.player.volume - 0.3).abs() < 1e-9, "{}", heard.player.volume);
    let orders: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(bench.account().join("orders")).unwrap()).unwrap();
    let orders: Vec<_> = orders.iter().map(|o| o["command"].as_str().unwrap()).collect();
    assert_eq!(orders, ["set_volume", "set_repeat_context", "set_repeat_track", "add_to_queue", "add_to_queue", "skip_next", "skip_next", "seek", "pause"]);
    bench.done().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn it_plays_as_well_as_it_was_told() {
    let mut bench = Bench::new(archive(install::now(), "ok")).await;
    std::fs::create_dir_all(bench.account()).unwrap();
    std::fs::write(bench.account().join("session"), "").unwrap();
    // Chosen while it runs: it starts again with the new wish.
    for (run, (level, plays)) in [(0, Quality::Normal), (4, Quality::VeryHigh), (5, Quality::Lossless(None)), (3, Quality::High)].into_iter().enumerate() {
        bench.soloist.start(Start { run: run as u64, volume: 0.5, wishes: Wishes { quality: level, normalise: true }, ..Start::default() }).await;
        let said = bench.news("a quality", |e| if let Event::SoloistQuality(Some(quality)) = e { Some(quality) } else { None }).await;
        assert_eq!(said, plays);
    }
    assert_eq!(bench.starts(), "4");
    bench.done().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_start_stops_one_left_running() {
    let mut bench = Bench::new(archive(install::now(), "ok")).await;
    bench.start(1).await;
    bench.until("pairing", pairing).await;
    let pid = std::fs::read_to_string(bench.account().join("soloist.pid")).unwrap();
    // Another Spotidwid, as after a crash: it knows nothing of the first one's.
    let (tell, mut told) = unbounded_channel();
    let events: Events = Arc::new(move |event| {
        if let Event::Soloist(_, status) = event {
            let _ = tell.send(status);
        }
    });
    let mut other = Soloist::new(bench.dir.clone(), reqwest::Client::new(), events, bench.soloist.config.analyzer.clone());
    other.config = Config { events: other.config.events.clone(), ..bench.soloist.config.clone() };
    other.start(Start::default()).await;
    bench.until("stopped", failed).await;
    while !pairing(&tokio::time::timeout(LONG, told.recv()).await.unwrap().unwrap()) {}
    assert_ne!(std::fs::read_to_string(bench.account().join("soloist.pid")).unwrap(), pid);
    other.stop().await;
    bench.done().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_expired_one_is_replaced_by_itself() {
    let mut bench = Bench::new(archive(install::now(), "expired")).await;
    // By the time it's started, Spotify has a new one.
    bench.start(1).await;
    bench.until("expired", |s| *s == Status::Failed(Failure::Expired)).await;
    assert_eq!(bench.shop.sold(), 2, "it looked for a new one before giving up");
    bench.shop.stock(archive(install::now(), "ok"));
    bench.start(2).await;
    bench.until("pairing", pairing).await;
    bench.done().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn one_that_crashes_makes_way_for_the_one_before() {
    let mut bench = Bench::new(archive(install::now() - 100, "ok")).await;
    bench.start(1).await;
    bench.until("pairing", pairing).await;
    bench.soloist.stop().await;
    // The next build, fetched ahead of time, crashes at each start.
    let builds = bench.dir.join("builds");
    bench.shop.stock(archive(install::now(), "crash"));
    let current = install::saved(&builds, "current.json").await.unwrap();
    look_for_newer(bench.soloist.config.clone(), builds.clone(), current.clone()).await;
    assert_ne!(install::saved(&builds, "pending.json").await.unwrap().digest, current.digest);
    bench.start(2).await;
    assert_eq!(bench.until("stopped", failed).await.1, Status::Failed(Failure::Stopped));
    // The interface starts it again by itself.
    bench.start(3).await;
    // The new one gets as far as pairing before it crashes, so that alone says
    // nothing: how long it takes to go back depends on the computer.
    let back = async {
        while install::saved(&builds, "current.json").await.is_none_or(|now| now.digest != current.digest) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    tokio::time::timeout(LONG, back).await.expect("it goes back to the old one");
    bench.until("pairing with the old one", pairing).await;
    bench.done().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn it_says_why_it_cannot_start() {
    let mut bench = Bench::new(Vec::new()).await;
    bench.start(1).await;
    assert_eq!(bench.until("no download", failed).await.1, Status::Failed(Failure::Download));
    bench.shop.stock(archive(install::now(), "broken"));
    bench.start(2).await;
    assert_eq!(bench.until("not ready", failed).await.1, Status::Failed(Failure::NotReady));
    bench.shop.stock(b"not an archive".to_vec());
    std::fs::remove_dir_all(bench.dir.join("builds")).unwrap();
    bench.start(3).await;
    assert_eq!(bench.until("no archive", failed).await.1, Status::Failed(Failure::Download));
    bench.soloist.config.key = || None;
    bench.start(4).await;
    bench.until("no key", |s| *s == Status::NeedsKey).await;
    bench.soloist.config.key = || Some("two words".into());
    bench.start(5).await;
    assert_eq!(bench.until("a wrong key", failed).await.1, Status::Failed(Failure::InvalidKey));
    bench.done().await;
}

#[test]
fn names_and_keys_are_kept_plain() {
    assert_eq!(clean_device_name("  Desk\n"), "Desk");
    assert_eq!(clean_device_name("--pair"), "pair");
    assert_eq!((clean_device_name(""), clean_device_name("Spotidwid")), (String::new(), String::new()));
    assert_eq!(clean_device_name(&"x".repeat(100)).len(), 60);
    assert!(looks_like_key(" abc.DEF-1 ") && !looks_like_key("") && !looks_like_key("a b"));
}

#[test]
fn its_log_names_nobody() {
    assert_eq!(private("GET https://spclient.wg.spotify.com/metadata?token=abc&market=x done"), "GET https://spclient.wg.spotify.com/metadata?… done");
    assert_eq!(private("restored [session:31zz3bafwfzcoutttfs7rdg67ca4] id=5bda7d0a-e14f-490f-a362-06502dd229f2"), "restored [session:…] id=…");
    let kept = "playing spotify:track:2q0pew6PrdLSZI2TYcJBMd \"Palisades\" [1:00 / 3:09] bitrate: 1400000 bits/s";
    assert_eq!(private(kept), kept);
}

#[test]
fn what_its_log_says_of_the_quality_is_kept_at_hand() {
    let words = Words::default();
    note(&words, "connected\n");
    for n in 0..9 {
        note(&words, &format!("Bitrate: {n}\n"));
    }
    assert_eq!(words.lock().iter().map(String::as_str).collect::<Vec<_>>(), ["Bitrate: 4", "Bitrate: 5", "Bitrate: 6", "Bitrate: 7", "Bitrate: 8"]);
}
