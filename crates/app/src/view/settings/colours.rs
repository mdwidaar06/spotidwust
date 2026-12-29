//! The Colours tab: where the window's colours come from. The cover, one
//! colour, or a palette of several, each on a tile in its real colours; and
//! an editor for palettes of your own.
use super::rows::{folded, action, fold, one_of, section, setting, slider, switch};
use super::STACKED;
use crate::app::settings::{Editing, Fold, Set};
use crate::app::{App, Message};
use crate::prefs::{ColorSource, Colours, GradientColors, Look, BUTTONS, PALETTES, PALETTE_NAME, SWATCHES};
use crate::ui::icons::Icon;
use crate::ui::picker::picker;
use crate::ui::theme;
use crate::view::choice::{tiles, Tile};
use crate::view::{icon, SEMIBOLD};
use iced::gradient::Linear;
use iced::widget::{button, column, container, row, text, text_input, Space};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Radians};
use spotidwid_core::color::Rgb;

pub fn tab(app: &App, width: f32) -> iced::widget::Column<'_, Message> {
    let p = &app.prefs;
    let source = p.color_source;
    let in_use = p.colours();
    let own = p.own_palette();
    let mut all = vec![
        Tile { picture: swatch(app.cover_backdrop(), None, Some(Icon::Disc3)), label: "The cover", on: in_use.is_none() && source != ColorSource::Custom, message: Set::ColorSource(ColorSource::Album).into() },
        Tile { picture: swatch([p.custom(); 3], None, None), label: "One colour", on: source == ColorSource::Custom, message: Set::ColorSource(ColorSource::Custom).into() },
    ];
    all.extend(PALETTES.iter().map(|s| Tile { picture: palette(s.colours), label: s.name, on: in_use.is_some() && own.is_none() && p.palette == s.key, message: Set::Palette(s.key.to_string()).into() }));
    all.extend(p.palettes.iter().enumerate().map(|(i, mine)| Tile { picture: palette(mine.colours()), label: &mine.name, on: own == Some(i), message: Set::Palette(mine.key()).into() }));
    let plus = container(icon(Icon::Plus, 18.0, theme::dim())).center(Length::Fill).style(theme::rounded(SWATCH_RADIUS, theme::well()));
    all.push(Tile { picture: plus.into(), label: "New palette", on: false, message: Set::PaletteNew.into() });

    // What the chosen one lets you change.
    let chosen: Element<'_, Message> = match (own, in_use, source) {
        (Some(i), Some(colours), _) => editor(app, i, colours),
        (None, Some(_), _) => section("", vec![setting("A palette that comes with Spotidwid", "Make a copy to change its colours and name it.", action("Make a copy", Set::PaletteNew.into()))]),
        (_, None, ColorSource::Custom) => section("", vec![setting("Your colour", "Pick one, or type a code like #1ed760.", swatches(app))]),
        _ => section("", vec![setting("Colours of the cover", "The window takes the colours of the song playing.", action("Keep these", Set::PaletteNew.into()))]),
    };

    // First what most people look for: what takes the album's colour.
    let follows = in_use.is_none() && source != ColorSource::Custom;
    let mut album = vec![setting("Follow the album's colours", "The window and the player bar take the colours of the song playing.", switch(app, follows, Set::FollowAlbum))];
    if follows && p.look != Look::Material {
        album.push(setting("Buttons too", "Highlights and switches also take the album's colour.", switch(app, p.album_colors, Set::AlbumColors)));
    }
    album.push(setting("Pages take their cover's colour", "Albums, playlists and Liked Songs, each on its own page only.", switch(app, p.page_colors, Set::PageColors)));

    let mut fine = vec![setting("Colour strength", "How strongly the background colours the window.", slider(p.color_strength, format!("{:.0}%", p.color_strength * 100.0), Set::ColorStrength))];
    if in_use.is_none() {
        fine.push(setting(
            "Gradient colours",
            "How many colours the background mixes. Auto takes what the cover has.",
            one_of(&GradientColors::ALL, p.gradient_colors, GradientColors::label, Set::GradientColors),
        ));
    }
    let mut rows = vec![fold(app, Fold::Colours, "Fine-tune", "How strong the colours are, and where they go.", None)];
    if app.settings.shows(Fold::Colours) {
        rows.extend(folded(app, Fold::Colours, fine));
    }
    column![section("Album colours", album), column![tiles(width, all), chosen].spacing(theme::S3), section("", rows)]
}

const SWATCH_RADIUS: f32 = 6.0;

/// A palette as it is: its three background colours running into each other
/// as they do behind the window, and the colour of its buttons as a dot.
fn palette<'a>(colours: Colours) -> Element<'a, Message> {
    let [a, b, c, buttons] = colours;
    swatch([a, b, c], Some(buttons), None)
}

fn swatch<'a>(back: [Rgb; 3], dot: Option<Rgb>, mark: Option<Icon>) -> Element<'a, Message> {
    let [a, b, c] = back.map(color);
    let field = Linear::new(Radians(std::f32::consts::FRAC_PI_2 + 0.5)).add_stop(0.0, a).add_stop(0.55, b).add_stop(1.0, c);
    let inside: Element<'a, Message> = match (dot, mark) {
        (Some(dot), _) => {
            let dot = theme::lifted(color(dot));
            // A dark ring keeps the dot apart from a background of its own colour.
            let ring = move |_: &iced::Theme| container::Style { background: Some(dot.into()), border: Border { radius: 999.0.into(), width: 2.0, color: Color::from_rgba(0.0, 0.0, 0.0, 0.45) }, ..container::Style::default() };
            container(container(Space::new().width(16).height(16)).style(ring)).align_right(Length::Fill).align_bottom(Length::Fill).padding(5).into()
        }
        (None, Some(mark)) => container(icon(mark, 16.0, theme::on(b))).center(Length::Fill).into(),
        (None, None) => Space::new().into(),
    };
    container(inside)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style { background: Some(Background::Gradient(field.into())), border: Border { radius: SWATCH_RADIUS.into(), ..Border::default() }, ..container::Style::default() })
        .into()
}

fn color(c: Rgb) -> Color {
    Color::from_rgb8(c.0, c.1, c.2)
}

/// What each colour of a palette is for.
const SLOTS: [(&str, &str); 4] = [
    ("Main", "The strongest colour behind the window."),
    ("Second", "Behind the window, and where the seek bar and visualisers run to."),
    ("Third", "Behind the window, and where they end."),
    ("Buttons", "Buttons, switches and what is chosen. A dark colour is drawn lighter, so it reads."),
];

/// The palette of yours that is in use: its name, its four colours, and a
/// picker for the one being changed.
fn editor<'a>(app: &'a App, index: usize, colours: Colours) -> Element<'a, Message> {
    let mine = &app.prefs.palettes[index];
    let stacked = STACKED.with(|s| s.get());
    let name = text_input("Name", &mine.name).on_input(|s| Set::PaletteName(s).into()).padding([6.0, theme::S2 + 2.0]).size(theme::T_LABEL).width(if stacked { Length::Fill } else { Length::Fixed(PALETTE_NAME as f32 * 9.0) }).style(theme::input);
    let delete: Element<'a, Message> = crate::ui::hold::hold("Delete", Set::PaletteDelete.into()).danger(true).into();
    let head = row![name, Space::new().width(Length::Fill), delete].spacing(theme::S3).align_y(Alignment::Center);

    let slot = app.settings.editing.as_ref().map_or(0, |e| e.slot);
    let chips = row((0..=BUTTONS).map(|i| chip(i, colours[i], i == slot))).spacing(theme::S2);

    let fallback = Editing { slot, hsv: crate::ui::picker::Hsv::of(colours[slot]), code: None };
    let editing = app.settings.editing.as_ref().unwrap_or(&fallback);
    let wheel = picker(editing.hsv, |hsv| Set::PalettePick(hsv).into()).on_release(Set::Save.into());
    let hex = colours[slot].hex();
    let typed = editing.code.clone().unwrap_or(hex);
    let code = text_input("#rrggbb", &typed).on_input(|s| Set::PaletteCode(s).into()).padding([6.0, theme::S2 + 2.0]).size(theme::T_BODY).width(104).style(theme::input);
    let about = column![text(SLOTS[slot].0).size(theme::T_LABEL).font(SEMIBOLD), text(SLOTS[slot].1).size(theme::T_SMALL).color(theme::dim()), code].spacing(theme::S2);
    let pick: Element<'a, Message> = if stacked {
        column![wheel, about].spacing(theme::S3).into()
    } else {
        row![container(wheel).width(Length::FillPortion(3)), container(about).width(Length::FillPortion(2))].spacing(theme::S4).into()
    };
    let body = column![head, chips, pick].spacing(theme::S3).padding(theme::S3 - theme::S1);
    container(body).padding(theme::S1).width(Length::Fill).style(theme::well_box).into()
}

/// One of a palette's colours, to click on and change.
fn chip<'a>(slot: usize, c: Rgb, on: bool) -> Element<'a, Message> {
    let fill = color(c);
    let disc = container(Space::new().width(26).height(26)).style(move |_| container::Style {
        background: Some(fill.into()),
        border: Border { radius: 999.0.into(), width: 1.0, color: theme::wash(0.18) },
        ..container::Style::default()
    });
    let label = text(SLOTS[slot].0).size(theme::T_SMALL).font(if on { SEMIBOLD } else { Font::DEFAULT }).color(if on { theme::text() } else { theme::dim() });
    button(row![disc, label].spacing(theme::S2).align_y(Alignment::Center))
        .padding([theme::S1 + 2.0, theme::S2 + 2.0])
        .width(Length::Fill)
        .style(theme::option(on))
        .on_press(Set::PaletteSlot(slot).into())
        .into()
}

/// The swatches and a field for your own colour.
fn swatches(app: &App) -> Element<'_, Message> {
    let current = app.prefs.custom();
    let dots = SWATCHES.iter().map(|hex| {
        let c = Rgb::parse(hex).unwrap_or(Rgb::ROSE);
        let fill = color(c);
        let on = c == current;
        button(Space::new().width(24).height(24))
            .padding(0)
            .style(move |_, status| button::Style {
                background: Some(fill.into()),
                border: Border {
                    radius: 999.0.into(),
                    width: if on { 2.0 } else if matches!(status, button::Status::Hovered) { 1.5 } else { 0.0 },
                    color: if on { theme::text() } else { theme::with_alpha(theme::text(), 0.5) },
                },
                ..button::Style::default()
            })
            .on_press(Set::Color((*hex).to_string()).into())
            .into()
    });
    let typed = app.settings.colour.as_deref().unwrap_or(&app.prefs.custom_color);
    let field = text_input("#rrggbb", typed).on_input(|s| Set::ColorDraft(s).into()).padding([5.0, theme::S2]).size(theme::T_SMALL).width(84).style(theme::input);
    column![row(dots).spacing(4).align_y(Alignment::Center), field].spacing(theme::S2).align_x(Alignment::End).into()
}
