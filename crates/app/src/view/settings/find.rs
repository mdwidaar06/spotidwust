//! Finding a setting by a word of its name, or of what people call it.
use crate::app::settings::{Fold, Set, Tab};
use crate::app::Message;
use crate::ui::icons::Icon;
use crate::ui::theme;
use crate::view::icon;
use iced::widget::{button, column, container, row, space, text};
use iced::{Alignment, Element, Length};

/// A setting to find: where it is, its name there, and other words for it.
pub struct Entry {
    pub tab: Tab,
    pub fold: Option<Fold>,
    pub name: &'static str,
    pub words: &'static str,
}

impl Entry {
    /// What it's called where it is, to scroll to it.
    fn place(&self) -> &'static str {
        match self.name {
            "Lyrics font" => "Lyrics",
            "Lyrics size" => "Size",
            "Buttons in the player bar" => "Buttons",
            "Sign out" => "Account",
            name => name,
        }
    }
}

const fn at(tab: Tab, name: &'static str, words: &'static str) -> Entry {
    Entry { tab, fold: None, name, words }
}

const fn folded(tab: Tab, fold: Fold, name: &'static str, words: &'static str) -> Entry {
    Entry { tab, fold: Some(fold), name, words }
}

/// Every setting, in the order of the tabs.
pub const INDEX: &[Entry] = &[
    at(Tab::Look, "Design", "new old classic look clean calm quiet modern animation"),
    at(Tab::Look, "Light or dark", "mode theme white black night day system bright shade"),
    at(Tab::Look, "Themes", "theme preset style skin surprise save my own design name folder custom template"),
    at(Tab::Look, "Surfaces", "glass acrylic material clean look frosted"),
    at(Tab::Look, "Background", "backdrop gradient flow still solid"),
    at(Tab::Look, "Logo", "icon symbol picture taskbar tray title groove echo smile"),
    folded(Tab::Look, Fold::Look, "Corners", "round radius square"),
    folded(Tab::Look, Fold::Look, "Colour in panels", "tint color"),
    folded(Tab::Look, Fold::Look, "Blur", "soft frost"),
    folded(Tab::Look, Fold::Look, "Panel opacity", "transparent see through solid"),
    folded(Tab::Look, Fold::Look, "Flow speed", "background movement slow fast"),
    at(Tab::Colours, "Colours", "color palette accent cover album one colour custom hex"),
    at(Tab::Colours, "Palettes", "color multi gradient own new"),
    folded(Tab::Colours, Fold::Colours, "Colour strength", "color vivid saturation"),
    folded(Tab::Colours, Fold::Colours, "Gradient colours", "color mix two three"),
    at(Tab::Colours, "Follow the album's colours", "color cover song playing window background match"),
    at(Tab::Colours, "Buttons too", "album color colours accent cover highlights"),
    at(Tab::Colours, "Pages take their cover's colour", "album playlist page color tint"),
    at(Tab::Text, "Font", "typeface text import ttf otf install own"),
    at(Tab::Text, "Weight", "bold light thin strong text"),
    at(Tab::Text, "Size", "scale zoom larger smaller text interface big"),
    at(Tab::Text, "Lyrics font", "typeface text"),
    at(Tab::Sound, "Playback engine", "soloist audio api key device name"),
    at(Tab::Sound, "Play on", "sound audio output device headphones speakers default choose"),
    at(Tab::Sound, "Quality", "bitrate kbps stream data audio"),
    at(Tab::Sound, "Volume levelling", "normalisation normalization normalise leveling loudness even same"),
    at(Tab::Sound, "Stats for nerds", "quality bitrate kbps sample rate codec stream information details real"),
    at(Tab::Sound, "Autoplay", "similar songs radio end of playlist queue keep playing recommended"),
    at(Tab::Sound, "Crossfade", "gapless fade blend transition between songs seconds"),
    at(Tab::Sound, "Spotify Soloist", "status version connected quality lossless normalize volume loudness turn off pair"),
    at(Tab::Sound, "Equalizer", "eq equaliser preset bass treble bands"),
    at(Tab::Player, "Seek bar", "progress wave waveform line dots"),
    folded(Tab::Player, Fold::Player, "Buttons in the player bar", "hide show queue lyrics sleep devices pop-out full screen"),
    at(Tab::Player, "Album cover", "art tilted flat now playing"),
    at(Tab::Player, "Cover change", "art animation flip slide"),
    at(Tab::Player, "Pop-out player", "widget mini small window"),
    at(Tab::Player, "Winamp player", "classic skin mini wsz"),
    at(Tab::Player, "Winamp skins", "skins themes winamp wsz import add remove library mini player"),
    at(Tab::Visualisers, "Visualiser", "viz bars liquid player bar music"),
    at(Tab::Visualisers, "Look behind the app", "viz visualiser blur blurred clear custom visibility visible see not soft sharp glow equalizer background bars"),
    folded(Tab::Visualisers, Fold::Lights, "Bass", "viz left middle treble"),
    at(Tab::Visualisers, "Now playing shows", "lyrics visualiser visualizer both panel under cover"),
    at(Tab::Visualisers, "Spectrum", "viz bars now playing full screen"),
    at(Tab::Visualisers, "Go wild when it's loud", "viz visualiser spectrum full screen crazy burst loud noise energy"),
    folded(Tab::Visualisers, Fold::Bursts, "Sharper colours", "viz visualiser spectrum full screen now playing wild loud vivid color"),
    folded(Tab::Visualisers, Fold::Bursts, "How easily it bursts", "viz visualiser spectrum full screen wild loud sensitivity"),
    at(Tab::Visualisers, "Colours from MilkDrop", "milkdrop colors accent buttons background"),
    at(Tab::Visualisers, "Behind the whole app", "milkdrop viz visualiser background backdrop wallpaper window"),
    at(Tab::Visualisers, "Strength", "milkdrop background behind app dim bright visible readable"),
    folded(Tab::Visualisers, Fold::Milk, "MilkDrop resolution", "sharp sharpness quality pixels 720p 1080p 1440p 4k blurry"),
    folded(Tab::Visualisers, Fold::Milk, "MilkDrop frames per second", "fps frame rate framerate smooth 30 60 120"),
    folded(Tab::Visualisers, Fold::Milk, "Change presets", "milkdrop viz visualiser full screen timer seconds"),
    folded(Tab::Visualisers, Fold::Milk, "Shuffle presets", "milkdrop random order"),
    at(Tab::Visualisers, "Your own presets", "milkdrop milk files folder add import"),
    at(Tab::Visualisers, "Sensitivity", "viz visualiser equalizer height higher taller gain strength"),
    at(Tab::Visualisers, "Light on the background", "viz visualiser equalizer glow colour color strength amount visible blur"),
    at(Tab::Visualisers, "Reaction", "viz calm normal lively custom how lively smooth jumpy strength fluid"),
    folded(Tab::Visualisers, Fold::Lights, "Light up with the beat", "viz flash glow bright pulse light"),
    folded(Tab::Visualisers, Fold::Lights, "Light up when they're high", "viz tall loud glow bright shine flash light"),
    folded(Tab::Visualisers, Fold::Lights, "Light up with the bass", "viz deep kick glow bright shine flash light"),
    folded(Tab::Visualisers, Fold::Lights, "How bright", "viz light up strength glow shine high bass"),
    folded(Tab::Visualisers, Fold::Lights, "Colours that move", "viz color colour change hue drift shift"),
    at(Tab::Visualisers, "Pulse with the bass", "background beat glow swell"),
    at(Tab::Visualisers, "Bass pulse", "background beat strength amount wild crazy strong hard kick"),
    at(Tab::Visualisers, "Frames per second", "fps frame rate smooth performance 30 60 120 screen refresh hz"),
    at(Tab::Lyrics, "Movement", "lyrics animation pulse glide fade bounce stage"),
    at(Tab::Lyrics, "Lyrics size", "text large small"),
    at(Tab::Lyrics, "Alignment", "lyrics left centre center"),
    at(Tab::Lyrics, "Soft focus", "lyrics blur"),
    at(Tab::Lyrics, "Blur behind the words", "lyrics full screen fullscreen background frosted readable"),
    at(Tab::Lyrics, "Light on the words", "lyrics full screen fullscreen glow reflect reflection colour color"),
    at(Tab::Lyrics, "Lyrics timing", "sync offset delay early late earlier later nudge seconds"),
    at(Tab::Lyrics, "Look for them on", "lyrics source spotify lrclib"),
    at(Tab::Lyrics, "Word by word", "lyrics karaoke words syllable sync timed"),
    at(Tab::App, "Account", "sign out in spotify client id redirect address uri register authorize premium setup guide"),
    at(Tab::App, "Window buttons", "close minimise maximise mac windows traffic lights left right title bar"),
    at(Tab::App, "Menu bar", "mac song name title artist beside icon top click player length paused"),
    at(Tab::App, "Close to the tray", "minimise hide window background"),
    at(Tab::App, "Song notifications", "toast alert"),
    at(Tab::App, "Collapse Your Library", "sidebar narrow icons"),
    at(Tab::App, "Motion", "animation reduce spring"),
    at(Tab::App, "Performance", "fps frame rate low rich battery cpu smooth"),
    at(Tab::App, "In use now", "cpu processor ram memory resources"),
    at(Tab::App, "Sign out", "account spotify log out"),
    at(Tab::App, "Keyboard shortcuts", "keys hotkeys"),
    at(Tab::App, "Report a bug", "problem issue help broken crash feedback contact github"),
    at(Tab::App, "Updates", "version new check download"),
];

/// The settings that have every word typed: in their name, their tab's, or their other words.
pub fn found(find: &str) -> impl Iterator<Item = &'static Entry> {
    let find = find.to_lowercase();
    let words: Vec<String> = find.split_whitespace().map(str::to_string).collect();
    INDEX.iter().filter(move |e| {
        let all = format!("{} {} {}", e.name, e.tab.label(), e.words).to_lowercase();
        if e.name == "Menu bar" && !crate::platform::menu_bar() {
            return false;
        }
        // Each word typed starts a word of the setting's.
        words.iter().all(|w| all.split_whitespace().any(|word| word.starts_with(w.as_str())))
    })
}

/// What was found, each a way to its tab.
pub fn results<'a>(find: &str) -> iced::widget::Column<'a, Message> {
    let rows: Vec<Element<'a, Message>> = found(find)
        .map(|e| {
            let line = row![
                icon(e.tab.icon(), theme::ICON_ROW, theme::dim()),
                text(e.name).size(theme::T_LABEL),
                space::horizontal(),
                text(e.tab.label()).size(theme::T_SMALL).color(theme::dim()),
                icon(Icon::ChevronRight, 14.0, theme::dim()),
            ]
            .spacing(theme::S2 + 2.0)
            .align_y(Alignment::Center);
            button(container(line).center_y(Length::Fill)).width(Length::Fill).height(40).padding([0.0, theme::S3]).style(theme::row_button(false)).on_press(Set::Found(e.tab, e.fold, e.place()).into()).into()
        })
        .collect();
    if rows.is_empty() {
        return column![container(text("No setting of that name. Try another word for it.").size(theme::T_BODY).color(theme::dim())).padding([theme::S3, theme::S1])];
    }
    column![super::section("", rows)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tab_can_be_found() {
        for tab in Tab::ALL {
            assert!(INDEX.iter().any(|e| e.tab == tab), "{tab:?}");
            assert!(found(tab.label()).any(|e| e.tab == tab), "{tab:?} by its name");
        }
        // By a word of the name, by another word for it, by several, in any case.
        let names = |find: &str| found(find).map(|e| e.name).collect::<Vec<_>>();
        assert_eq!(names("corner"), ["Corners"]);
        assert_eq!(names("ROUND"), ["Corners"]);
        assert!(names("lyrics font").contains(&"Lyrics font"));
        assert!(names("zoom").contains(&"Size"));
        assert!(names("no such thing").is_empty());
    }
}
