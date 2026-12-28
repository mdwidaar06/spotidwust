//! The Text tab: the font, how heavy and how large it is, with a few lines
//! set in it. Your own font is one installed on the computer or a font file
//! brought in; the list of them is read when it is opened.
use super::rows::{action, heading, one_of, section, setting};
use super::STACKED;
use crate::app::settings::{font_list_id, Fonts, Set};
use crate::app::{App, Message};
use crate::prefs::{InterfaceSize, OwnFont, Prefs, TextWeight, Typeface};
use crate::ui::line::one_line;
use crate::ui::icons::Icon;
use crate::ui::{theme, typeface};
use crate::view::choice::segmented_in;
use crate::view::{icon, BOLD, SEMIBOLD};
use iced::font::Weight;
use iced::widget::{button, column, container, row, scrollable, space, text, text_input, Space};
use iced::{Alignment, Element, Font, Length};

pub fn tab(app: &App) -> iced::widget::Column<'_, Message> {
    let p = &app.prefs;
    let (now, start) = (p, Prefs::default());
    let changed = (now.typeface, &now.font, now.text_weight, now.interface_size, now.lyrics_typeface) != (start.typeface, &start.font, start.text_weight, start.interface_size, start.lyrics_typeface);
    let mut top = row![heading("In your font")].align_y(Alignment::Center);
    if changed {
        top = top.push(space::horizontal()).push(action("Reset", Set::ResetText.into()));
    }

    let listing = app.settings.fonts.as_ref();
    let applied = typeface::applied();
    let font_note = match &p.font {
        Some(own) if !applied.found => format!("{} isn't there any more. The typeface is used.", own.name()),
        Some(own) => format!("Set in {}.", own.name()),
        None => "Other scripts use your computer's font.".to_string(),
    };
    let weight_note = match (applied.weighted, p.text_weight) {
        (false, TextWeight::Light) => "This font has nothing lighter than its regular.",
        (false, _) => "This font has nothing heavier than its regular.",
        _ => "Lighter or stronger, where the font has the faces for it.",
    };
    let mut rows = vec![
        setting("Size", "Everything in the window, larger or smaller.", one_of(&InterfaceSize::ALL, p.interface_size, InterfaceSize::label, Set::InterfaceSize)),
        setting("Font", font_note, faces(p, listing.is_some())),
    ];
    if let Some(fonts) = listing {
        rows.push(list(p, fonts, app.motion_on()));
    }
    rows.extend([
        setting("Weight", weight_note, one_of(&TextWeight::ALL, p.text_weight, TextWeight::label, Set::TextWeight)),
        setting("Lyrics", "A typeface for the lyrics alone.", lyrics_faces(p.lyrics_typeface)),
    ]);
    column![column![top, sample()].spacing(theme::S2), section("", rows)]
}

/// A few lines as the window sets them: a title, a heading, and text with numbers.
fn sample<'a>() -> Element<'a, Message> {
    let lines = column![
        text("Glasshouse").size(theme::T_TITLE).font(BOLD),
        text("Next in queue").size(theme::T_HEADING).font(SEMIBOLD),
        text("Paper Satellites by The Quiet Arcade, 2:33. Then Small Hours, 3:37.").size(theme::T_BODY),
        text("Playlist with 40 songs, 2 hr 18 min").size(theme::T_SMALL).color(theme::dim()),
    ]
    .spacing(theme::S1 + 2.0);
    container(lines).padding([theme::S4, theme::S4 + 2.0]).width(Length::Fill).style(theme::well_box).into()
}

/// The typefaces, each named in itself, and a way in to your own.
fn faces<'a>(p: &Prefs, listing: bool) -> Element<'a, Message> {
    let own = p.font.is_some() || listing;
    let chosen = if own { Typeface::ALL.len() } else { Typeface::ALL.iter().position(|f| *f == p.typeface).unwrap_or(0) };
    let mut options: Vec<(&'static str, Font, Message)> = (Typeface::ALL.iter().enumerate())
        .map(|(i, face)| (face.label(), typeface::sample(*face, if i == chosen { Weight::Semibold } else { Weight::Normal }), Set::Typeface(*face).into()))
        .collect();
    options.push(("Your own", if own { SEMIBOLD } else { Font::DEFAULT }, Set::FontList(!listing).into()));
    segmented_in(options, chosen, if STACKED.with(|s| s.get()) { theme::S2 } else { theme::S3 })
}

fn lyrics_faces<'a>(chosen: Option<Typeface>) -> Element<'a, Message> {
    let at = chosen.map_or(0, |face| 1 + Typeface::ALL.iter().position(|f| *f == face).unwrap_or(0));
    let mut options: Vec<(&'static str, Font, Message)> = vec![("Same", if at == 0 { SEMIBOLD } else { Font::DEFAULT }, Set::LyricsTypeface(None).into())];
    options.extend((Typeface::ALL.iter().enumerate()).map(|(i, face)| (face.label(), typeface::sample(*face, if i + 1 == at { Weight::Semibold } else { Weight::Normal }), Set::LyricsTypeface(Some(*face)).into())));
    segmented_in(options, at, if STACKED.with(|s| s.get()) { theme::S2 } else { theme::S3 })
}

/// How tall a font's row is, and how many show before the list scrolls.
const FONT_ROW: f32 = 32.0;
const FONT_ROWS: f32 = 6.5;

/// The fonts to choose your own from: those brought in, then those installed.
fn list<'a>(p: &'a Prefs, fonts: &'a Fonts, motion: bool) -> Element<'a, Message> {
    let find = text_input("Find a font", &fonts.find).on_input(|s| Set::FontFind(s).into()).padding([6.0, theme::S2 + 2.0]).size(theme::T_BODY).width(Length::Fill).style(theme::input);
    let bring = button(row![icon(Icon::Plus, 14.0, theme::dim()), text("Bring in a font file").size(theme::T_BODY)].spacing(theme::S1 + 2.0).align_y(Alignment::Center))
        .padding([6.0, theme::S3])
        .style(theme::ghost)
        .on_press(Set::FontImport.into());
    let head: Element<'a, Message> = if STACKED.with(|s| s.get()) { column![find, bring].spacing(theme::S2).into() } else { row![find, bring].spacing(theme::S2).align_y(Alignment::Center).into() };

    // Brought in: each with a way to delete it.
    let brought = fonts.imported.iter().map(|file| {
        let own = OwnFont::Imported(file.clone());
        let on = p.font.as_ref() == Some(&own);
        let remove = button(container(icon(Icon::Trash2, 14.0, theme::dim())).center(Length::Fill)).width(28).height(28).padding(0).style(theme::row_button(false)).on_press(Set::FontRemove(file.clone()).into());
        let remove = crate::view::tip_for(remove, "Delete this font file");
        row![font_row(own.name().to_string(), "Brought in", on, own), remove].spacing(theme::S1).align_y(Alignment::Center).into()
    });

    // Installed: only the rows in view are built.
    let found: Vec<&String> = fonts.found().collect();
    let shown = FONT_ROW * FONT_ROWS;
    let first = ((fonts.offset / FONT_ROW).floor() as usize).saturating_sub(1).min(found.len());
    let last = (first + (shown / FONT_ROW).ceil() as usize + 3).min(found.len());
    let visible = found[first..last].iter().map(|name| {
        let own = OwnFont::Installed((*name).clone());
        let on = p.font.as_ref() == Some(&own);
        font_row((*name).clone(), "", on, own)
    });
    let installed: Element<'a, Message> = if found.is_empty() {
        container(text(if fonts.installed.is_empty() { "No fonts were found on this computer." } else { "No font of that name. Check the spelling, or bring in its file." }).size(theme::T_SMALL).color(theme::dim()))
            .padding([theme::S3, theme::S2])
            .into()
    } else {
        let rows = column![Space::new().height(first as f32 * FONT_ROW)].extend(visible).push(Space::new().height((found.len() - last) as f32 * FONT_ROW));
        let list = scrollable(container(rows).padding(iced::Padding { right: theme::S3, ..iced::Padding::ZERO }))
            .id(font_list_id())
            .on_scroll(|v| Set::FontScrolled(v.absolute_offset().y).into())
            .height(shown.min(found.len() as f32 * FONT_ROW))
            .style(theme::scroll).auto_scroll(true);
        crate::ui::bounce::bounce(list, motion).inside().into()
    };
    column![head, column(brought), installed].spacing(theme::S2).padding([theme::S1, theme::S3]).into()
}

/// A font to choose, by name. The name is set in the interface's font: its
/// own would have to be read from its file first.
fn font_row<'a>(name: String, note: &'a str, on: bool, own: OwnFont) -> Element<'a, Message> {
    let mark: Element<'a, Message> = if on { icon(Icon::Check, 14.0, theme::accent()) } else { Space::new().width(14).into() };
    let mut line = row![mark, one_line(name).size(theme::T_BODY).font(if on { SEMIBOLD } else { Font::DEFAULT })].spacing(theme::S2).align_y(Alignment::Center);
    if !note.is_empty() {
        line = line.push(space::horizontal()).push(text(note).size(theme::T_SMALL).color(theme::dim()));
    }
    button(container(line).center_y(Length::Fill).clip(true)).width(Length::Fill).height(FONT_ROW).padding([0.0, theme::S2]).style(theme::row_button(on)).on_press(Set::Font(own).into()).into()
}
