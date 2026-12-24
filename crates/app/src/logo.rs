//! The app's logos, one of which is chosen in Settings. The title bar shows it
//! as a drawing, windows and the tray as a picture made from the same drawing.
use serde::{Deserialize, Serialize};
use std::cell::Cell;

macro_rules! file {
    ($name:literal) => {
        include_bytes!(concat!("../assets/logos/", $name, ".svg")).as_slice()
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Logo {
    #[default]
    GrooveLight,
    Groove,
    EchoSunset,
    Echo,
    EchoDay,
    EchoBright,
    EchoNight,
    Play,
    PlayWave,
    PlayBars,
    PlayDisc,
    PlayGlass,
    Tide,
    Pulse,
    Halo,
    Vinyl,
    Ribbon,
    Cassette,
    Note,
    Buddy,
    Blocks,
    Bloom,
    Night,
    Smile,
    Classic,
}

thread_local! {
    static CHOSEN: Cell<Logo> = const { Cell::new(Logo::GrooveLight) };
}

/// The app sets it as it starts and when another one is chosen.
pub fn choose(logo: Logo) {
    CHOSEN.with(|c| c.set(logo));
}

pub fn chosen() -> Logo {
    CHOSEN.with(Cell::get)
}

impl Logo {
    pub const ALL: [Logo; 25] = [
        Logo::GrooveLight,
        Logo::Groove,
        Logo::EchoSunset,
        Logo::Echo,
        Logo::EchoDay,
        Logo::EchoBright,
        Logo::EchoNight,
        Logo::Play,
        Logo::PlayWave,
        Logo::PlayBars,
        Logo::PlayDisc,
        Logo::PlayGlass,
        Logo::Tide,
        Logo::Pulse,
        Logo::Halo,
        Logo::Vinyl,
        Logo::Ribbon,
        Logo::Cassette,
        Logo::Note,
        Logo::Buddy,
        Logo::Blocks,
        Logo::Bloom,
        Logo::Night,
        Logo::Smile,
        Logo::Classic,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Logo::GrooveLight => "Groove light",
            Logo::Groove => "Groove",
            Logo::EchoSunset => "Echo sunset",
            Logo::Echo => "Echo",
            Logo::EchoDay => "Echo day",
            Logo::EchoBright => "Echo bright",
            Logo::EchoNight => "Echo night",
            Logo::Play => "Play",
            Logo::PlayWave => "Play wave",
            Logo::PlayBars => "Play bars",
            Logo::PlayDisc => "Play disc",
            Logo::PlayGlass => "Play glass",
            Logo::Tide => "Tide",
            Logo::Pulse => "Pulse",
            Logo::Halo => "Halo",
            Logo::Vinyl => "Vinyl",
            Logo::Ribbon => "Ribbon",
            Logo::Cassette => "Cassette",
            Logo::Note => "Note",
            Logo::Buddy => "Buddy",
            Logo::Blocks => "Blocks",
            Logo::Bloom => "Bloom",
            Logo::Night => "Night",
            Logo::Smile => "Smile",
            Logo::Classic => "Classic",
        }
    }

    fn master(self) -> &'static [u8] {
        match self {
            Logo::GrooveLight => file!("groove-light"),
            Logo::Groove => file!("groove"),
            Logo::EchoSunset => file!("echo-sunset"),
            Logo::Echo => file!("echo"),
            Logo::EchoDay => file!("echo-day"),
            Logo::EchoBright => file!("echo-bright"),
            Logo::EchoNight => file!("echo-night"),
            Logo::Play => file!("play"),
            Logo::PlayWave => file!("play-wave"),
            Logo::PlayBars => file!("play-bars"),
            Logo::PlayDisc => file!("play-disc"),
            Logo::PlayGlass => file!("play-glass"),
            Logo::Tide => file!("tide"),
            Logo::Pulse => file!("pulse"),
            Logo::Halo => file!("halo"),
            Logo::Vinyl => file!("vinyl"),
            Logo::Ribbon => file!("ribbon"),
            Logo::Cassette => file!("cassette"),
            Logo::Note => file!("note"),
            Logo::Buddy => file!("buddy"),
            Logo::Blocks => file!("blocks"),
            Logo::Bloom => file!("bloom"),
            Logo::Night => file!("night"),
            Logo::Smile => file!("smile"),
            Logo::Classic => file!("classic"),
        }
    }

    /// Its drawing for `px` pixels, and how many of them it's made for if it's
    /// only sharp at that size. Some have simpler ones for small sizes.
    pub fn drawing(self, px: f32) -> (&'static [u8], Option<f32>) {
        if px > 44.0 {
            return (self.master(), None);
        }
        match self {
            Logo::GrooveLight => (file!("groove-light-small"), None),
            Logo::Groove => (file!("groove-small"), None),
            Logo::Classic => {
                let sizes = [(16.0, file!("classic-16")), (20.0, file!("classic-20")), (24.0, file!("classic-24")), (32.0, file!("classic-32")), (40.0, file!("classic-40"))];
                let (size, file) = sizes.into_iter().min_by(|a, b| (a.0 - px).abs().total_cmp(&(b.0 - px).abs())).expect("there are five");
                (file, Some(size))
            }
            _ => (self.master(), None),
        }
    }

    /// It as a picture, `px` high and wide: RGBA.
    pub fn picture(self, px: u32) -> Option<Vec<u8>> {
        let tree = resvg::usvg::Tree::from_data(self.drawing(px as f32).0, &resvg::usvg::Options::default()).ok()?;
        let mut canvas = resvg::tiny_skia::Pixmap::new(px, px)?;
        let scale = px as f32 / tree.size().width();
        resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut canvas.as_mut());
        Some(canvas.pixels().iter().flat_map(|p| {
            let p = p.demultiply();
            [p.red(), p.green(), p.blue(), p.alpha()]
        }).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_logo_can_be_drawn_at_every_size() {
        for logo in Logo::ALL {
            for px in [16, 24, 32, 40, 48, 256] {
                let picture = logo.picture(px).unwrap();
                assert_eq!(picture.len(), (px * px * 4) as usize, "{logo:?}");
                // Its middle is solid and its corners are round.
                let middle = ((px / 2 * px + px / 2) * 4 + 3) as usize;
                assert!(picture[middle] == 255 && picture[3] < 128, "{logo:?} at {px}");
            }
        }
    }

    #[test]
    fn the_names_are_kept_and_an_unknown_one_is_the_usual() {
        let mut names: Vec<_> = Logo::ALL.iter().map(|l| l.label()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), Logo::ALL.len());
        assert_eq!(serde_json::to_value(Logo::EchoSunset).unwrap(), "echo-sunset");
        assert_eq!(Logo::default(), Logo::GrooveLight);
    }
}
