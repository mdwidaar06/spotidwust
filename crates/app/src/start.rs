//! Starting safely. Release builds have no console, so what the app logs goes
//! to a file too. And a start that never got through (a graphics driver can
//! take the whole app down) is followed by one without the graphics card.
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The most one run writes to its log file.
const LOG_LIMIT: usize = 2 << 20;

/// Logs to the console and to `spotidwid.log` in `dir`, next to the log of the
/// run before (`spotidwid.old.log`).
pub fn log_to(dir: &Path) {
    let levels = env_logger::Env::default().default_filter_or("info,librespot=warn,wgpu=warn,naga=warn,iced_wgpu=warn");
    let mut logger = env_logger::Builder::from_env(levels);
    let path = dir.join("spotidwid.log");
    let _ = fs::create_dir_all(dir);
    let _ = fs::rename(&path, dir.join("spotidwid.old.log"));
    if let Ok(file) = File::create(&path) {
        logger.target(env_logger::Target::Pipe(Box::new(Log { file, left: LOG_LIMIT })));
    }
    let _ = logger.try_init();
    let print = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("{info}");
        print(info);
    }));
}

/// The console, and the file until it's full.
struct Log {
    file: File,
    left: usize,
}

impl Write for Log {
    fn write(&mut self, line: &[u8]) -> io::Result<usize> {
        // Without a console there is nothing to print to: that's fine.
        let _ = io::stderr().write_all(line);
        if line.len() <= self.left {
            self.left -= line.len();
            let _ = self.file.write_all(line);
        }
        Ok(line.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

/// The note that the app is starting.
static NOTE: OnceLock<PathBuf> = OnceLock::new();

/// Leaves a note in `dir` that the app is starting. True when the last
/// start's is still there: that one never got through.
pub fn begin(dir: &Path) -> bool {
    let note = dir.join("starting");
    let died = note.exists();
    if fs::create_dir_all(dir).and_then(|()| fs::write(&note, "")).is_ok() {
        let _ = NOTE.set(note);
    }
    died
}

/// The app has been running well for a while, or was closed.
pub fn done() {
    if let Some(note) = NOTE.get() {
        let _ = fs::remove_file(note);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_that_never_finished_is_noticed_by_the_next() {
        let dir = std::env::temp_dir().join(format!("spotidwid-start-{}", std::process::id()));
        assert!(!begin(&dir), "the first start ever");
        assert!(begin(&dir), "the last one died");
        done();
        assert!(!begin(&dir), "the last one got through");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_log_file_stops_when_it_is_full() {
        let path = std::env::temp_dir().join(format!("spotidwid-log-{}", std::process::id()));
        let mut log = Log { file: File::create(&path).unwrap(), left: 10 };
        for line in ["12345\n", "6789\n", "abc\n"] {
            assert_eq!(log.write(line.as_bytes()).unwrap(), line.len());
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), "12345\nabc\n");
        fs::remove_file(&path).unwrap();
    }
}
