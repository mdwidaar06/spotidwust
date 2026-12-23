//! A stand-in for Spotify Soloist, for the tests: it takes the same options
//! and speaks the same way, but plays nothing and never leaves this computer.
//! What it does is written behind the program itself: `build=<when>;mode=<how>;`.
use futures_util::{SinkExt, StreamExt};
use std::path::PathBuf;
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;

fn option(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|arg| arg == name).and_then(|at| args.get(at + 1)).cloned()
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let me = std::fs::read(std::env::current_exe().unwrap()).unwrap();
    let tail = String::from_utf8_lossy(&me[me.len() - 60..]).into_owned();
    let said = |name: &str| tail.split(&format!("{name}=")).nth(1).and_then(|rest| rest.split(';').next()).unwrap_or_default().to_string();
    if args.iter().any(|arg| arg == "--version") {
        println!("soloist 1.2.3 build {} (a date)", said("build"));
        return;
    }
    let data = PathBuf::from(option(&args, "--data-dir").unwrap());
    println!("key {}", option(&args, "--api-key").unwrap());
    // Only one may use the folder at a time, and each start is counted.
    let starts = data.join("starts");
    let count = std::fs::read_to_string(&starts).map_or(0, |n| n.parse::<u32>().unwrap());
    std::fs::write(starts, (count + 1).to_string()).unwrap();
    std::fs::write(data.join("name"), option(&args, "--device-name").unwrap()).unwrap();
    match said("mode").as_str() {
        "expired" => std::process::exit(10),
        "broken" => std::process::exit(1),
        _ => {}
    }
    std::fs::write(data.join("soloist.pid"), std::process::id().to_string()).unwrap();
    let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    std::fs::write(data.join("ws.addr"), "127.0.0.1").unwrap();
    std::fs::write(data.join("ws.port"), server.local_addr().unwrap().port().to_string()).unwrap();
    let (stream, _) = server.accept().await.unwrap();
    let mut line = tokio_tungstenite::accept_async(stream).await.unwrap();
    // The Spotify app "pairs" it with this file, which stays, like the real one's sign-in.
    let session = data.join("session");
    let mut signed_in = None;
    loop {
        let now = session.exists();
        if signed_in != Some(now) {
            signed_in = Some(now);
            line.send(Message::text(format!("{{\"type\":\"auth_state\",\"logged_in\":{now}}}"))).await.unwrap();
        }
        if said("mode") == "crash" {
            std::process::exit(3);
        }
        if let Ok(asked) = tokio::time::timeout(Duration::from_millis(30), line.next()).await {
            match asked {
                Some(Ok(Message::Text(text))) if text.contains("get_state") => {
                    line.send(Message::text(r#"{"type":"playback_state","status":"idle","audio_quality":{"tier":"lossless","source_bit_depth":24}}"#)).await.unwrap();
                }
                Some(Ok(_)) => {}
                _ => return,
            }
        }
    }
}
