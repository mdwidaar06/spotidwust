//! How Soloist is to play: how good, and whether songs are brought to a like
//! loudness. It has no command for either, but reads them as it starts from a
//! file of its own, as Spotify's other players do. The way there is Spotifast's.
use std::path::Path;

/// How good it may play, by Spotify's own numbers. Any other: as Spotify sees fit.
pub const LEVELS: [(u8, &str); 4] = [(2, "Normal"), (3, "High"), (4, "Very high"), (5, "Lossless")];

/// Songs that don't come that good play as good as they do.
pub const BEST: u8 = 5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wishes {
    pub quality: u8,
    pub normalise: bool,
}

impl Default for Wishes {
    fn default() -> Self {
        Self { quality: 0, normalise: true }
    }
}

impl Wishes {
    fn lines(self) -> [(&'static str, Option<String>); 4] {
        let quality = LEVELS.iter().any(|(level, _)| *level == self.quality).then(|| self.quality.to_string());
        // The one for networks that cost nothing is only read once it's said to have been taken over.
        let taken_over = quality.is_some().then(|| "true".to_string());
        [("audio.play_bitrate_enumeration", quality.clone()), ("audio.play_bitrate_non_metered_enumeration", quality), ("audio.play_bitrate_non_metered_migrated", taken_over), ("audio.normalize_v2", Some(self.normalise.to_string()))]
    }

    /// `text` with these wishes in it. All else in it stays.
    fn written(self, text: &str) -> String {
        let lines = self.lines();
        let ours = |line: &str| lines.iter().any(|(key, _)| line.strip_prefix(key).is_some_and(|rest| rest.starts_with('=')));
        let kept = text.lines().filter(|line| !ours(line)).map(str::to_string);
        let new = lines.iter().filter_map(|(key, value)| Some(format!("{key}={}", value.as_ref()?)));
        kept.chain(new).map(|line| line + "\n").collect()
    }
}

/// Writes them down in Soloist's folder, for everyone who is signed in there.
/// Only while it isn't running.
pub fn leave(data: &Path, wishes: Wishes) {
    let settings = data.join("settings");
    if std::fs::create_dir_all(&settings).is_err() {
        return;
    }
    let users = std::fs::read_dir(settings.join("Users")).into_iter().flatten().flatten().map(|user| user.path().join("prefs")).filter(|path| path.is_file());
    for path in std::iter::once(settings.join("prefs")).chain(users) {
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(_) => continue,
        };
        let new = wishes.written(&text);
        if new == text {
            continue;
        }
        let part = path.with_extension("spotidwid");
        if let Err(e) = std::fs::write(&part, new).and_then(|()| std::fs::rename(&part, &path)) {
            log::warn!("couldn't tell Soloist how to play: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wishes_leave_the_rest_alone() {
        let text = "app.locale=\"en\"\naudio.play_bitrate_enumeration=2\naudio.gapless=true\n";
        let best = Wishes { quality: 5, normalise: false }.written(text);
        assert_eq!(best, "app.locale=\"en\"\naudio.gapless=true\naudio.play_bitrate_enumeration=5\naudio.play_bitrate_non_metered_enumeration=5\naudio.play_bitrate_non_metered_migrated=true\naudio.normalize_v2=false\n");
        assert_eq!(Wishes { quality: 5, normalise: false }.written(&best), best, "written once");
        let own = Wishes { quality: 0, normalise: true }.written(&best);
        assert!(!own.contains("play_bitrate") && own.contains("audio.normalize_v2=true\n"));
        assert!(!Wishes { quality: 77, normalise: true }.written("").contains("77"));
    }

    #[test]
    fn everyone_signed_in_gets_them() {
        let dir = std::env::temp_dir().join(format!("spotidwid-wishes-{}", std::process::id()));
        let user = dir.join("settings/Users/someone");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::write(user.join("prefs"), "a=1\n").unwrap();
        leave(&dir, Wishes { quality: 4, normalise: true });
        for path in [dir.join("settings/prefs"), user.join("prefs")] {
            assert!(std::fs::read_to_string(path).unwrap().contains("enumeration=4"));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
