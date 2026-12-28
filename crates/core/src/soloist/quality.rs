//! How good what Spotify Soloist plays is, as it says over its line
//! (<https://developer.spotify.com/documentation/soloist/reference/websocket-api>).
use serde_json::Value;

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

impl Quality {
    /// The number `LEVELS` has for it.
    pub fn level(self) -> u8 {
        match self {
            Quality::Low => 1,
            Quality::Normal => 2,
            Quality::High => 3,
            Quality::VeryHigh => 4,
            Quality::Lossless(_) => 5,
        }
    }
}

/// From a `playback_state`'s `audio_quality`.
pub fn of(said: &Value) -> Option<Quality> {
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
    use serde_json::json;

    #[test]
    fn it_understands_what_soloist_says() {
        let of = |tier: &str, bits: Value| of(&json!({ "tier": tier, "source_bit_depth": bits }));
        assert_eq!(of("lossless", json!(24)), Some(Quality::Lossless(Some(24))));
        assert_eq!(of("lossless", Value::Null), Some(Quality::Lossless(None)));
        assert_eq!(of("very_high", Value::Null), Some(Quality::VeryHigh));
        assert_eq!((of("unknown", Value::Null), of("newer", json!(9))), (None, None));
        // One from before Soloist told it.
        assert_eq!(super::of(&json!({ "type": "playback_state" })["audio_quality"]), None);
    }
}
