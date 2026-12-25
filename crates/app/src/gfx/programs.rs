//! The graphics card's programs, each made the first time something is drawn
//! with it.
//!
//! A driver takes a while over a program: hundredths of a second, with
//! DirectX tenths. So a picture only waits for those it can't do without. What
//! merely adds to it, a visualiser, is made on a thread of its own: until it's
//! there the picture is drawn without, and then the app is told to draw again.
use futures::channel::mpsc as bell;
use futures::Stream;
use iced::wgpu::RenderPipeline;
use std::collections::HashMap;
use std::fmt::Debug;
use std::hash::Hash;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::Instant;

/// Programs, by what tells them apart.
pub struct Programs<Key>(HashMap<Key, Arc<OnceLock<RenderPipeline>>>);

impl<Key> Default for Programs<Key> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

impl<Key: Eq + Hash + Copy + Debug + Send + 'static> Programs<Key> {
    /// Makes this one now, unless it's there.
    pub fn need(&mut self, key: Key, make: impl FnOnce() -> RenderPipeline) {
        self.0.entry(key).or_default().get_or_init(|| {
            let _step = crate::slow::Step::new("a program for the graphics card");
            timed(key, make)
        });
    }

    /// Whether this one is there. The first to ask has it made on the side.
    pub fn want(&mut self, key: Key, make: impl FnOnce() -> RenderPipeline + Send + 'static) -> bool {
        let place = self.0.entry(key).or_insert_with(|| {
            let place = Arc::new(OnceLock::new());
            let made = place.clone();
            aside(move || {
                let _ = made.set(timed(key, make));
            });
            place
        });
        place.get().is_some()
    }

    pub fn get(&self, key: &Key) -> Option<&RenderPipeline> {
        self.0.get(key)?.get()
    }
}

/// Makes a program and notes how long that took.
fn timed(key: impl Debug, make: impl FnOnce() -> RenderPipeline) -> RenderPipeline {
    let start = Instant::now();
    let program = make();
    log::debug!("{key:?} took {} ms to make", start.elapsed().as_millis());
    program
}

type Job = Box<dyn FnOnce() + Send>;

/// The thread on the side: it does one job after the other, and sleeps when there is none.
static SIDE: Mutex<Option<(mpsc::Sender<Job>, JoinHandle<()>)>> = Mutex::new(None);
static CLOSING: AtomicBool = AtomicBool::new(false);
/// Rings after each job.
static BELL: Mutex<Option<bell::UnboundedSender<()>>> = Mutex::new(None);

/// Does `job` on the thread on the side.
pub fn aside(job: impl FnOnce() + Send + 'static) {
    let mut side = SIDE.lock().unwrap_or_else(|e| e.into_inner());
    let (jobs, _) = side.get_or_insert_with(|| {
        let (jobs, waiting) = mpsc::channel::<Job>();
        let work = move || {
            for job in waiting {
                if CLOSING.load(Ordering::Relaxed) {
                    break;
                }
                job();
                if let Some(bell) = &*BELL.lock().unwrap_or_else(|e| e.into_inner()) {
                    let _ = bell.unbounded_send(());
                }
            }
        };
        (jobs, thread::Builder::new().name("programs".into()).spawn(work).expect("a thread starts"))
    });
    let _ = jobs.send(Box::new(job));
}

/// Something each time a program is there that wasn't when it was first wanted.
pub fn ready() -> impl Stream<Item = ()> {
    let (bell, rings) = bell::unbounded();
    *BELL.lock().unwrap_or_else(|e| e.into_inner()) = Some(bell);
    rings
}

/// Waits for the program that is being made and leaves the others: a driver
/// that is still at work while the app ends may take it down.
pub fn close() {
    CLOSING.store(true, Ordering::Relaxed);
    if let Some((jobs, thread)) = SIDE.lock().unwrap_or_else(|e| e.into_inner()).take() {
        drop(jobs);
        let _ = thread.join();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::StreamExt;

    #[test]
    fn jobs_are_done_on_the_side_one_after_the_other_and_the_bell_rings() {
        let done = Arc::new(Mutex::new(Vec::new()));
        let mut rings = Box::pin(ready());
        for i in 0..5 {
            let done = done.clone();
            aside(move || done.lock().unwrap().push((i, thread::current().name().map(str::to_owned))));
        }
        for _ in 0..5 {
            assert_eq!(futures::executor::block_on(rings.next()), Some(()));
        }
        assert_eq!(*done.lock().unwrap(), (0..5).map(|i| (i, Some("programs".to_owned()))).collect::<Vec<_>>());
        // The end waits for the job at hand only.
        let (started, starts) = mpsc::channel();
        let after = done.clone();
        aside(move || {
            started.send(()).unwrap();
            thread::sleep(std::time::Duration::from_millis(50));
            after.lock().unwrap().push((5, None));
        });
        aside(|| panic!("this one is left"));
        starts.recv().unwrap();
        close();
        assert_eq!(done.lock().unwrap().len(), 6);
    }
}
