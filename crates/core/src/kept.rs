//! The song that played last, with its queue, kept for when the app opens again.
use crate::queue::{Item, Queue, Snapshot};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Kept {
    pub queue: Queue,
    #[serde(default)]
    pub position_ms: u32,
}

fn path(dir: &Path) -> PathBuf {
    dir.join("last-song.json")
}

impl Kept {
    /// What Soloist plays, of which only what is shown is known.
    pub fn shown(current: Item, next: &Snapshot, position_ms: u32) -> Self {
        Self { queue: Queue::shown(current, next), position_ms }
    }

    /// The one kept in this folder. None if there is none, or it can't be read.
    pub fn load(dir: &Path) -> Option<Self> {
        let kept: Self = serde_json::from_slice(&std::fs::read(path(dir)).ok()?).ok()?;
        kept.queue.current()?;
        kept.queue.claim_uids();
        Some(kept)
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        let tmp = dir.join("last-song.json.tmp");
        std::fs::write(&tmp, serde_json::to_vec(self)?)?;
        std::fs::rename(tmp, path(dir))
    }

    pub fn forget(dir: &Path) {
        let _ = std::fs::remove_file(path(dir));
    }
}
