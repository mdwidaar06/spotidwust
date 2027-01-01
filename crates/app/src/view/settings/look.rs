//! The Look tab: themes, and the single styles of the window.
use crate::ui::drop::drop;
use super::rows::{folded, action, fold, heading, one_of, remark, section, setting, slider, under};
use super::{ROW_SIDES, WAVE};
use crate::app::settings::{Fold, Set};
use crate::app::{App, Message};
use crate::designs::{Folder, Saved, Shelf, BUILT_IN, NAME};
use crate::logo::Logo;
use crate::gfx::glass::{self, Mode, Scene};
use crate::prefs::{Background, Corners, Design, Look, Prefs, Shade, Styles, PRESETS};
use crate::ui::line::one_line;
use crate::ui::icons::Icon;
use crate::ui::{theme, typeface};
use crate::view::choice::{even_rows, grid, tiles, Tile};
use crate::view::{icon, SEMIBOLD};
use iced::font::Weight;
use iced::widget::{button, column, container, row, space, stack, svg, text, text_input, Space};
use iced::{Alignment, Border, Color, Element, Length, Padding};

/// The narrowest a theme's card gets, and the space between them.
const CARD: f32 = 150.0;
const CARD_GAP: f32 = theme::S3;

pub fn tab(app: &App, width: f32) -> iced::widget::Column<'_, Message> {
    let p = &app.prefs;
    let surprise = button(row![icon(Icon::Sparkles, 14.0, theme::dim()), text("Surprise me").size(theme::T_SMALL)].spacing(theme::S1 + 2.0).align_y(Alignment::Center))
        .padding([6.0, theme::S3])
        .style(theme::ghost)
        .on_press(Set::Surprise.into());
    let save = p.design_in_use().is_none().then(|| button(row![icon(Icon::Plus, 14.0, theme::dim()), text("Save this design").size(theme::T_SMALL)].spacing(theme::S1 + 2.0).align_y(Alignment::Center))
        .padding([6.0, theme::S3])
        .style(theme::ghost)
        .on_press(Set::DesignSave.into()));
    let design = setting("Design", "New is quieter, and moves without a bounce. Classic is how it was. Both go with every theme.", one_of(&Design::ALL, p.design, Design::label, Set::Design));
    let shade = section("Overall", vec![design, setting("Light or dark", "Every theme below has both. With MilkDrop behind the app it stays dark.", one_of(&Shade::ALL, p.shade, Shade::label, Set::Shade))]);
    let themes = column![
        row![heading("Themes"), space::horizontal()].push(save).push(surprise).spacing(theme::S2).align_y(Alignment::Center),
        gallery(app, width),
        remark("A theme sets everything at once, and you can change any of it after. Your colours, sizes and sound stay as they are. A design you save keeps its colours too."),
    ]
    .spacing(theme::S3);

    let (now, start) = (p, Prefs::default());
    let changed = (now.blur, now.panel_opacity, now.flow_speed, now.panel_tint, now.corners) != (start.blur, start.panel_opacity, start.flow_speed, start.panel_tint, start.corners);
    let mut own = vec![
        setting("Surfaces", surfaces_note(p.look), one_of(&Look::ALL, p.look, Look::label, Set::Look)),
        setting("Background", "How the colours behind the window move.", one_of(&Background::ALL, p.background, Background::label, Set::Background)),
        fold(app, Fold::Look, "Fine-tune", "Corners, colour in panels, blur, opacity and speed.", changed.then(|| Set::ResetFine.into())),
    ];
    if app.settings.shows(Fold::Look) {
        own.extend(folded(app, Fold::Look, fine(app)));
    }
    let logos = Logo::ALL.into_iter().map(|logo| Tile {
        picture: container(svg(crate::ui::icons::logo(logo, 80.0).0).width(40).height(40)).center_x(Length::Fill).into(),
        label: logo.label(),
        on: logo == p.logo,
        message: Set::Logo(logo).into(),
    });
    let logo = under("Logo", "In the title bar, the taskbar and the tray. A shortcut on the desktop keeps the usual one.", tiles(width - ROW_SIDES, logos.collect()));
    column![shade, themes, section("Make it yours", own), section("The app's logo", vec![logo])]
}

/// The rows most people never need.
fn fine(app: &App) -> Vec<Element<'_, Message>> {
    let p = &app.prefs;
    let mut rows = vec![setting("Corners", "Of panels, cards and buttons.", one_of(&Corners::ALL, p.corners, Corners::label, Set::Corners))];
    // Material takes all its shades from the colour already.
    if p.look != Look::Material {
        rows.push(setting("Colour in panels", "How much of the colour the panels take.", slider(p.panel_tint, format!("{:.0}%", p.panel_tint * 100.0), Set::PanelTint)));
    }
    if p.look.floats() {
        rows.push(setting("Blur", "How soft things look through menus and the player bar.", slider(p.blur, format!("{:.0}%", p.blur * 200.0), Set::Blur)));
    }
    rows.push(setting("Panel opacity", "How solid the panels are.", slider((p.panel_opacity - 0.15) / 0.8, format!("{:.0}%", p.panel_opacity * 100.0), |v| Set::PanelOpacity(0.15 + v * 0.8))));
    rows.push(setting("Flow speed", "How fast the background moves. All the way left holds it still.", slider(p.flow_speed / 2.0, format!("{:.0}%", p.flow_speed * 100.0), |v| Set::FlowSpeed(v * 2.0))));
    rows
}

fn surfaces_note(look: Look) -> &'static str {
    match look {
        Look::Glass => "Floating things bend what is under them.",
        Look::Acrylic => "Floating things are frosted, as in Windows.",
        Look::Material => "Round shapes in shades of the cover.",
        Look::Clean => "Flat panels and thin lines, no blur.",
    }
}

/// The folders, and what's in the open one.
fn gallery(app: &App, width: f32) -> Element<'_, Message> {
    let p = &app.prefs;
    let there = |shelf: &Shelf| !matches!(shelf, Shelf::Own(id) if p.design_folders.iter().all(|f| f.id != *id));
    let open = app.settings.shelf.filter(there).unwrap_or_else(|| p.shelf_in_use());
    let of = |folder: Option<u32>| p.designs.iter().filter(move |d| d.folder == folder);
    let tab = |name: &str, shelf: Shelf| {
        let on = shelf == open;
        button(text(name.to_string()).size(theme::T_BODY).font(if on { SEMIBOLD } else { iced::Font::DEFAULT }))
            .padding([5.0, theme::S3])
            .style(theme::option(on))
            .on_press(Set::Shelf(shelf).into())
            .into()
    };
    let mut folders: Vec<Element<'_, Message>> = BUILT_IN.iter().enumerate().map(|(i, (name, _))| tab(name, Shelf::BuiltIn(i))).collect();
    folders.push(tab("Yours", Shelf::Yours));
    folders.extend(p.design_folders.iter().map(|f| tab(if f.name.trim().is_empty() { "No name" } else { &f.name }, Shelf::Own(f.id))));
    let new = row![icon(Icon::Plus, 14.0, theme::dim()), text("New folder").size(theme::T_BODY).color(theme::dim())].spacing(theme::S1).align_y(Alignment::Center);
    folders.push(button(new).padding([5.0, theme::S3]).style(theme::ghost).on_press(Set::FolderNew.into()).into());
    let folders = row(folders).spacing(theme::S1 + 2.0).wrap().vertical_spacing(theme::S1 + 2.0);

    let now = p.styles();
    let in_use = p.design_in_use().map(|d| d.id);
    // How wide the cards are doesn't depend on how many there are, so nothing jumps between folders.
    let per_row = even_rows(BUILT_IN[0].1.len(), width, CARD, CARD_GAP);
    let card_width = (width - CARD_GAP * (per_row - 1) as f32) / per_row as f32;
    let saved = |d: &'_ Saved| (d.styles, d.id, in_use == Some(d.id));
    let mut cards: Vec<Element<'_, Message>> = Vec::new();
    match open {
        Shelf::BuiltIn(i) => {
            let chosen = now.preset().filter(|_| in_use.is_none());
            for name in BUILT_IN[i].1 {
                let Some((at, preset)) = PRESETS.iter().enumerate().find(|(_, preset)| preset.name == *name) else { continue };
                cards.push(card(app, Some(preset.styles), preset.name, preset.note, chosen == Some(at), card_width, Set::Styles(preset.styles)));
            }
        }
        Shelf::Yours | Shelf::Own(_) => {
            let folder = if let Shelf::Own(id) = open { Some(id) } else { None };
            for d in of(folder) {
                let (styles, id, on) = saved(d);
                cards.push(card(app, Some(styles), &d.name, "Saved by you", on, card_width, Set::DesignUse(id)));
            }
            // The mix in use, or the one a theme replaced, as long as it isn't saved.
            let mixed = now.preset().is_none() && in_use.is_none();
            let mix = if mixed { Some(now) } else { p.mine.filter(|mine| p.designs.iter().all(|d| d.styles != *mine)) };
            if let Some(mix) = mix.filter(|_| open == Shelf::Yours) {
                cards.push(card(app, Some(mix), "Not saved yet", "A mix of your own", mixed, card_width, Set::Styles(mix)));
            }
        }
    }
    let shown: Element<'_, Message> = if cards.is_empty() {
        let words = if open == Shelf::Yours { "Nothing here yet. Change anything below until you like it, then press “Save this design”." } else { "Nothing here yet. “Save this design” puts how it looks now in this folder." };
        container(text(words).size(theme::T_BODY).color(theme::dim())).padding(theme::S4).width(Length::Fill).style(theme::well_box).into()
    } else {
        grid(cards.into_iter(), per_row, CARD_GAP)
    };
    let mut all = column![folders, shown].spacing(theme::S3);
    if let Shelf::Own(id) = open {
        if let Some(folder) = p.design_folders.iter().find(|f| f.id == id) {
            all = all.push(edit_folder(folder));
        }
    }
    // The one chosen, wherever it is: its name, its folder, and what became of it since.
    let chosen = app.settings.design.or(in_use).and_then(|id| p.designs.iter().find(|d| d.id == id));
    if let Some(design) = chosen.filter(|d| d.folder.map_or(Shelf::Yours, Shelf::Own) == open) {
        all = all.push(edit_design(app, design));
    }
    all.into()
}

fn name_field<'a>(name: &str, change: fn(String) -> Set) -> Element<'a, Message> {
    text_input("Name", name).on_input(move |s| change(s).into()).padding([6.0, theme::S2 + 2.0]).size(theme::T_LABEL).width(NAME as f32 * 7.5).style(theme::input).into()
}

fn edit_folder(folder: &Folder) -> Element<'_, Message> {
    let delete: Element<'_, Message> = crate::ui::hold::hold("Delete folder", Set::FolderDelete.into()).danger(true).into();
    section("", vec![setting("This folder", "Give it a name. Deleting it keeps its designs: they move to Yours.", row![name_field(&folder.name, Set::FolderName), delete].spacing(theme::S2).align_y(Alignment::Center).into())])
}

/// A folder to move a design to.
#[derive(Debug, Clone, PartialEq)]
struct Place(Option<u32>, String);

impl std::fmt::Display for Place {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

fn edit_design<'a>(app: &'a App, design: &'a Saved) -> Element<'a, Message> {
    let p = &app.prefs;
    let delete: Element<'a, Message> = crate::ui::hold::hold("Delete", Set::DesignDelete.into()).danger(true).into();
    let mut rows = vec![setting("This design", "Its name.", row![name_field(&design.name, Set::DesignName), delete].spacing(theme::S2).align_y(Alignment::Center).into())];
    if !p.design_folders.is_empty() {
        let folders: Vec<Place> = std::iter::once(Place(None, "Yours".into())).chain(p.design_folders.iter().map(|f| Place(Some(f.id), f.name.clone()))).collect();
        let at = folders.iter().find(|f| f.0 == design.folder).cloned();
        let pick = drop(folders, at, |f| Set::DesignMove(f.0).into(), 180.0, app.motion_on());
        rows.push(setting("Folder", "Where it is.", pick.into()));
    }
    if !p.looks_like(design) {
        rows.push(setting("You changed something", "Keep the change in this design, or press its card to go back to how it was.", action("Save changes", Set::DesignUpdate.into())));
    }
    section("", rows)
}

fn card<'a>(app: &'a App, styles: Option<Styles>, name: &'a str, note: &'a str, on: bool, width: f32, choose: Set) -> Element<'a, Message> {
    let inner = width - theme::S2 * 2.0;
    let height = (inner * 0.6).round();
    let picture: Element<'a, Message> = match &styles {
        Some(styles) => picture(app, styles, height),
        None => container(icon(Icon::Palette, 22.0, theme::faint())).center_x(Length::Fill).center_y(height).style(theme::rounded(PICTURE_RADIUS, theme::well())).into(),
    };
    // A theme goes by its own typeface.
    let named = styles.map_or(SEMIBOLD, |s| typeface::sample(s.typeface, Weight::Semibold));
    let names = column![
        one_line(name).size(theme::T_BODY).font(named),
        one_line(note).size(theme::T_CAPTION).color(theme::dim()),
    ]
    .spacing(1)
    .width(Length::Fill)
    .clip(true);
    let body = column![picture, container(names).padding([0.0, 2.0])].spacing(theme::S2).width(Length::Fill);
    button(body).padding(theme::S2).width(Length::Fill).style(theme::option(on)).on_press_maybe((!on).then(|| choose.into())).into()
}

const PICTURE_RADIUS: f32 = 6.0;

/// A theme in small, drawn large enough to tell at a glance: its real
/// backdrop, a corner of a panel with a cover on it, and the player bar with
/// its own shape, material and seek bar.
fn picture<'a>(app: &App, styles: &Styles, height: f32) -> Element<'a, Message> {
    let key = crate::view::key_of(&format!("{styles:?}"));
    app.in_styles(styles, |scene| {
        let scene = Scene { viz: if styles.visualiser.on() { 0.9 } else { 0.0 }, pulse: 0.0, still: true, ..scene };
        let album = theme::key(scene.album);
        let look = scene.look;
        let edged = |fill: Color, radius: f32, rim: Color| {
            move |t: &iced::Theme| container::Style { border: Border { radius: radius.into(), width: if rim.a > 0.0 { 1.0 } else { 0.0 }, color: rim }, ..theme::rounded(radius, fill)(t) }
        };
        let line = |length: f32, alpha: f32| container(Space::new().width(length).height(3)).style(theme::rounded(1.5, theme::with_alpha(theme::text(), alpha)));

        // A corner of the page: a cover, a name, and a button in the look's shape.
        let cover = container(Space::new().width(30).height(30)).style(theme::rounded(theme::radius_cover() * 0.75, album));
        let button = container(Space::new().width(24).height(9)).style(theme::rounded(theme::radius_button().min(4.5), theme::accent()));
        let names = column![line(44.0, 0.85), line(28.0, 0.4), button].spacing(5);
        let panel_line = match look {
            Look::Material => Color::TRANSPARENT,
            // The light along a panel's edge, in small.
            Look::Glass if !theme::fresh() => theme::wash(0.28),
            _ => theme::border(),
        };
        let panel = container(row![cover, names].spacing(8).align_y(Alignment::Center))
            .padding(8)
            .width(Length::Fill)
            .height(Length::Fill)
            .clip(true)
            .style(edged(theme::surface(), theme::radius() * 0.5, panel_line));

        // The player bar: the play button and the theme's own seek bar.
        let ball = container(Space::new().width(12).height(12)).style(theme::rounded(if look == Look::Material { 4.0 } else { 6.0 }, album));
        let seek = crate::ui::slider::slider(0.42, |_| Message::Set(Set::Save)).wave(&WAVE, WAVE.len()).wave_style(styles.seek_style, true, false).height(styles.seek_style.height(true).min(14.0)).color(album);
        let (fill, rim, radius) = match look {
            Look::Glass => (Color { a: if theme::light() { 0.55 } else { 0.16 }, ..Color::WHITE }, Color { a: if theme::light() { 0.9 } else { 0.5 }, ..Color::WHITE }, 12.0f32),
            Look::Acrylic => (theme::with_alpha(theme::surface_strong(), 0.86), theme::wash(0.12), 3.0),
            Look::Material => (theme::tones().container, Color::TRANSPARENT, 12.0),
            Look::Clean => (theme::surface_strong(), theme::border(), 5.0),
        };
        let bar = container(row![ball, crate::view::choice::still(seek)].spacing(7).align_y(Alignment::Center)).padding([0.0, 8.0]).height(24).center_y(24).width(Length::Fill).style(edged(fill, theme::round(radius), rim));
        // Glass floats over the page; the others sit under it.
        let window: Element<'a, Message> = if look == Look::Glass {
            stack![panel, column![space::vertical(), container(bar).padding(Padding { bottom: 5.0, left: 7.0, right: 7.0, top: 0.0 })]].into()
        } else {
            column![panel, bar].spacing(4).into()
        };
        let window = container(window).padding(6).width(Length::Fill).height(height).clip(true);
        glass::glass(key, Mode::Picture { radius: theme::round(PICTURE_RADIUS) }, scene, window).shadow(0.0).into()
    })
}
