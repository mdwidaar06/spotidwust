//! Notes in the log what holds the window up. Everything on screen is drawn
//! by one thread: whatever takes it long is seen as a stutter.
use std::fmt::{self, Debug, Write};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

/// A few frames: what takes longer is noticed.
const LONG: Duration = Duration::from_millis(30);
/// Worth knowing when looking for more, with the log set to `debug`.
const SHORT: Duration = Duration::from_millis(2);
/// The time between two pictures of something that moves, when it is a stutter.
const GAP: Duration = Duration::from_millis(80);
/// Longer than this nothing was moving, or the computer slept.
const REST: Duration = Duration::from_millis(1500);

/// The most notes in one run: a slow computer mustn't write all the time.
const MOST: u32 = 300;

/// Whether there is room for one more note.
fn room() -> bool {
    static NOTES: AtomicU32 = AtomicU32::new(0);
    NOTES.load(Ordering::Relaxed) < MOST && NOTES.fetch_add(1, Ordering::Relaxed) < MOST
}

/// Something the window waits for: noted when it's over, if it took long.
pub struct Step {
    what: Name,
    start: Instant,
}

impl Step {
    pub fn new(what: &'static str) -> Self {
        Self { what: Name(what.into()), start: Instant::now() }
    }

    /// By the names `message` starts with, and never what it holds: that may be private.
    pub fn of(message: &impl Debug) -> Self {
        Self { what: Name::of(message), start: Instant::now() }
    }
}

impl Drop for Step {
    fn drop(&mut self) {
        let took = self.start.elapsed();
        if took >= LONG && room() {
            log::info!("slow: {} took {} ms", self.what.0, took.as_millis());
        } else if took >= SHORT {
            log::debug!("{} took {:.1} ms", self.what.0, took.as_secs_f32() * 1000.0);
        }
    }
}

/// Notes a stutter in something that moves: `gap` since the picture before.
pub fn frame(gap: Duration) {
    if (GAP..REST).contains(&gap) && room() {
        log::info!("slow: {} ms between two pictures", gap.as_millis());
    }
}

/// Notes how far the start has got, each part once: that's what the time
/// from the click to the window is made of.
pub fn started(what: &'static str) {
    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    static SAID: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let after = START.elapsed().as_millis();
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    if !said.contains(&what) {
        said.push(what);
        log::info!("start: {what} after {after} ms");
    }
}

struct Name(String);

impl Name {
    fn of(message: &impl Debug) -> Self {
        let mut name = Self(String::with_capacity(32));
        // It stops where the names do.
        let _ = write!(name, "{message:?}");
        Self(name.0.trim_end_matches('(').to_string())
    }
}

impl Write for Name {
    fn write_str(&mut self, part: &str) -> fmt::Result {
        for c in part.chars() {
            let name = c.is_ascii_alphabetic() || c == '_' || c == '(';
            if !name || self.0.len() >= 32 {
                return Err(fmt::Error);
            }
            self.0.push(c);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    #[allow(dead_code)]
    enum Told {
        Plain,
        Typed(String),
        Inner(Option<Box<Told>>),
        Named { secret: u32 },
    }

    #[test]
    fn a_step_is_named_without_what_it_holds() {
        let name = |told| Name::of(&told).0;
        assert_eq!(name(Told::Plain), "Plain");
        assert_eq!(name(Told::Typed("my secret".into())), "Typed");
        assert_eq!(name(Told::Named { secret: 7 }), "Named");
        assert_eq!(name(Told::Inner(Some(Box::new(Told::Typed("no".into()))))), "Inner(Some(Typed");
    }
}
