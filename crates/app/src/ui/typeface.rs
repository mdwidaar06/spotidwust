//! The interface's typeface. Every text asks for "the sans-serif"; this says
//! which font that is, so a change reaches all of them at once.
use crate::prefs::Typeface;
use iced::advanced::graphics::text::cosmic_text::{fontdb::Source, Family};
use iced::advanced::graphics::text::{font_system, FontSystem};
use iced::font::{Font, Weight};
use std::borrow::Cow;
use std::sync::{Arc, OnceLock};

/// Regular, semibold and bold of each: open fonts, cut down to the Latin,
/// Greek and Cyrillic letters they have (see `assets/fonts/README.md`).
/// Anything else comes from the system's fonts, as always.
static FILES: [&[u8]; 9] = [
    include_bytes!("../../assets/fonts/GoogleSans-Regular.ttf"),
    include_bytes!("../../assets/fonts/GoogleSans-SemiBold.ttf"),
    include_bytes!("../../assets/fonts/GoogleSans-Bold.ttf"),
    include_bytes!("../../assets/fonts/GoogleSansRounded-Regular.ttf"),
    include_bytes!("../../assets/fonts/GoogleSansRounded-SemiBold.ttf"),
    include_bytes!("../../assets/fonts/GoogleSansRounded-Bold.ttf"),
    include_bytes!("../../assets/fonts/PixelifySans-Regular.ttf"),
    include_bytes!("../../assets/fonts/PixelifySans-SemiBold.ttf"),
    include_bytes!("../../assets/fonts/PixelifySans-Bold.ttf"),
];

/// What the text engine calls its own sans-serif, which leads to the
/// system's font.
static SYSTEM: OnceLock<&'static str> = OnceLock::new();

/// The name a typeface goes by in the font database.
fn family(face: Typeface, fonts: &mut FontSystem) -> &'static str {
    let system = SYSTEM.get_or_init(|| {
        let db = fonts.raw().db_mut();
        for file in FILES {
            db.load_font_source(Source::Binary(Arc::new(file)));
        }
        Box::leak(db.family_name(&Family::SansSerif).to_string().into_boxed_str())
    });
    match face {
        Typeface::System => system,
        Typeface::Google => "Google Sans",
        Typeface::Rounded => "Google Sans Rounded",
        Typeface::Pixel => "Pixelify Sans",
    }
}

/// Sets the interface in `face`.
pub fn apply(face: Typeface) {
    let Ok(mut fonts) = font_system().write() else { return };
    let name = family(face, &mut fonts);
    let db = fonts.raw().db_mut();
    if db.family_name(&Family::SansSerif) == name {
        return;
    }
    db.set_sans_serif_family(name);
    // Loading a font is what tells every text to lay itself out again. This
    // is a collection with no fonts in it.
    fonts.load_font(Cow::Owned(b"ttcf\0\x01\0\0\0\0\0\0".to_vec()));
}

/// `face` itself, whatever the interface is set in: for naming it in Settings.
pub fn sample(face: Typeface, weight: Weight) -> Font {
    let name = font_system().write().map(|mut fonts| family(face, &mut fonts)).unwrap_or("");
    Font { weight, ..Font::with_name(name) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_of_typeface_reaches_every_text() {
        let now = || {
            let mut fonts = font_system().write().unwrap();
            let version = fonts.version();
            (fonts.raw().db_mut().family_name(&Family::SansSerif).to_string(), version, fonts.raw().db().len())
        };
        apply(Typeface::System);
        let (system, before, faces) = now();
        apply(Typeface::Pixel);
        let (pixel, after, same) = now();
        assert_eq!(pixel, "Pixelify Sans");
        assert!(after > before, "texts are told to lay themselves out again");
        assert_eq!(faces, same, "and no font is added for it");
        // The same again changes nothing.
        apply(Typeface::Pixel);
        assert_eq!(now().1, after);
        apply(Typeface::System);
        assert_eq!(now().0, system);
    }

    #[test]
    fn every_typeface_has_its_three_weights() {
        // Nothing is applied here: the other test runs at the same time, on the same fonts.
        let mut fonts = font_system().write().unwrap();
        for face in [Typeface::Google, Typeface::Rounded, Typeface::Pixel] {
            let name = family(face, &mut fonts);
            let mut weights: Vec<u16> = fonts.raw().db().faces().filter(|f| f.families.iter().any(|(n, _)| n == name)).map(|f| f.weight.0).collect();
            weights.sort_unstable();
            assert_eq!(weights, [400, 600, 700], "{name}");
        }
    }
}
