//! How good what Spotify Soloist plays is. Soloist says so over a WebSocket of
//! its own, on this computer only
//! (<https://developer.spotify.com/documentation/soloist/reference/websocket-api>).
//! This only listens: nothing is ever asked of Soloist here.
use crate::events::{Event, Events};
use futures_util::StreamExt;
use serde_json::Value;
use std::net::{Ipv4Addr, SocketAddr};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;

/// How long to wait before trying the line again.
const AGAIN: Duration = Duration::from_millis(500);
/// Soloist opens its port soon after it starts, or not at all.
const TRIES: u32 = 40;

/// The quality of what Soloist plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    Low,
    Normal,
    High,
    VeryHigh,
    /// With the bits of each sample, once they're known.
    Lossless(Option<u8>),
}

/// Listens for as long as it's kept. Dropped, it stops.
pub struct Listener(tokio::task::JoinHandle<()>);

impl Drop for Listener {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Listener {
    /// Listens to the Soloist on `port`. Needs a tokio runtime.
    pub fn open(port: u16, events: Events) -> Self {
        Self(tokio::spawn(async move {
            let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
            let mut tries = 0;
            while tries < TRIES {
                match listen(address, &events).await {
                    // It was open: count anew.
                    Ok(()) => {
                        tries = 0;
                        events(Event::SoloistQuality(None));
                    }
                    Err(e) => log::debug!("listening to Soloist: {e}"),
                }
                tries += 1;
                tokio::time::sleep(AGAIN).await;
            }
            log::info!("Soloist opened no line: it can't tell its quality");
        }))
    }
}

/// A port nobody uses, for Soloist to take. A new one each time: the line has
/// no password.
pub fn free_port() -> Option<u16> {
    let socket = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
    Some(socket.local_addr().ok()?.port())
}

/// Passes on what Soloist says until the line closes.
async fn listen(address: SocketAddr, events: &Events) -> anyhow::Result<()> {
    let stream = TcpStream::connect(address).await?;
    let (mut line, _) = tokio_tungstenite::client_async(format!("ws://{address}"), stream).await?;
    let mut last = None;
    while let Some(Ok(said)) = line.next().await {
        let Message::Text(said) = said else { continue };
        let Ok(said) = serde_json::from_str::<Value>(&said) else { continue };
        // It's only told along with everything else about the song.
        if said["type"] != "playback_state" {
            continue;
        }
        let now = quality(&said["audio_quality"]);
        if now != last {
            last = now;
            events(Event::SoloistQuality(now));
        }
    }
    Ok(())
}

fn quality(said: &Value) -> Option<Quality> {
    match said["tier"].as_str()? {
        "low" => Some(Quality::Low),
        "normal" => Some(Quality::Normal),
        "high" => Some(Quality::High),
        "very_high" => Some(Quality::VeryHigh),
        "lossless" => Some(Quality::Lossless(said["source_bit_depth"].as_u64().and_then(|bits| bits.try_into().ok()))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::SinkExt;
    use serde_json::json;
    use std::sync::Arc;

    #[test]
    fn it_understands_what_soloist_says() {
        let of = |tier: &str, bits: Value| quality(&json!({ "tier": tier, "source_bit_depth": bits }));
        assert_eq!(of("lossless", json!(24)), Some(Quality::Lossless(Some(24))));
        assert_eq!(of("lossless", Value::Null), Some(Quality::Lossless(None)));
        assert_eq!(of("very_high", Value::Null), Some(Quality::VeryHigh));
        assert_eq!((of("unknown", Value::Null), of("newer", json!(9))), (None, None));
        // One from before Soloist told it.
        assert_eq!(quality(&json!({ "type": "playback_state" })["audio_quality"]), None);
    }

    /// A made-up Soloist on this computer.
    #[tokio::test]
    async fn news_is_passed_on_once_and_ends_with_the_line() {
        let server = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let (news, mut told) = tokio::sync::mpsc::unbounded_channel();
        let events: Events = Arc::new(move |event| {
            if let Event::SoloistQuality(quality) = event {
                let _ = news.send(quality);
            }
        });
        let _listener = Listener::open(server.local_addr().unwrap().port(), events);
        let (stream, _) = server.accept().await.unwrap();
        let mut soloist = tokio_tungstenite::accept_async(stream).await.unwrap();
        let state = |bits: Value| Message::text(json!({ "type": "playback_state", "audio_quality": { "tier": "lossless", "source_bit_depth": bits } }).to_string());
        for said in [Message::text("{\"type\":\"auth_state\",\"logged_in\":true}"), state(Value::Null), state(Value::Null), state(json!(16)), Message::text("no json")] {
            soloist.send(said).await.unwrap();
        }
        assert_eq!(told.recv().await.unwrap(), Some(Quality::Lossless(None)));
        assert_eq!(told.recv().await.unwrap(), Some(Quality::Lossless(Some(16))));
        drop(soloist);
        assert_eq!(told.recv().await.unwrap(), None);
    }
}
