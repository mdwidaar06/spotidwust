//! What a tab is made of: sections, and rows with a name, a note and a control.
use super::STACKED;
use crate::app::settings::{Fold, Set};
use crate::ui::icons::Icon;
use crate::view::icon;
use crate::app::{App, Message};
use crate::ui::theme;
use crate::view::choice::segmented_in;
use crate::view::SEMIBOLD;
use iced::widget::{button, column, container, row, text};
use iced::{Alignment, Element, Font, Length};

pub fn heading<'a>(title: &'a str) -> Element<'a, Message> {
    container(text(title).size(theme::T_SMALL).color(theme::dim()).font(SEMIBOLD)).id(title.to_string()).padding([0.0, theme::S1]).into()
}

/// A remark under a section.
pub fn remark<'a>(words: &'a str) -> Element<'a, Message> {
    container(text(words).size(theme::T_SMALL).color(theme::dim())).padding([0.0, theme::S1]).into()
}

pub fn section<'a>(title: &'a str, rows: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let rows = container(column(rows)).padding(theme::S1).width(Length::Fill).style(theme::well_box);
    // Without a name, it belongs to what is above it.
    if title.is_empty() {
        return rows.into();
    }
    column![heading(title), rows].spacing(theme::S2).into()
}

pub fn title<'a>(label: &'a str, note: impl text::IntoFragment<'a>) -> iced::widget::Column<'a, Message> {
    let note = note.into_fragment();
    let mut title = column![text(label).size(theme::T_LABEL)].spacing(2).width(Length::Fill);
    if !note.is_empty() {
        title = title.push(text(note).size(theme::T_SMALL).color(theme::dim()));
    }
    title
}

/// A setting: its name and what it does, with the control beside them.
pub fn setting<'a>(label: &'a str, note: impl text::IntoFragment<'a>, control: Element<'a, Message>) -> Element<'a, Message> {
    if STACKED.with(|s| s.get()) {
        return found_at(label, column![title(label, note), control].spacing(theme::S2).padding([theme::S2 + 2.0, theme::S3]));
    }
    found_at(label, row![title(label, note), control].spacing(theme::S4).padding([theme::S2 + 2.0, theme::S3]).align_y(Alignment::Center))
}

/// The same with a wide control, on lines of its own under them.
pub fn under<'a>(label: &'a str, note: impl text::IntoFragment<'a>, control: Element<'a, Message>) -> Element<'a, Message> {
    found_at(label, column![title(label, note), control].spacing(theme::S2 + 2.0).padding([theme::S2 + 2.0, theme::S3]))
}

/// A row that "Find a setting" can scroll to, by its name.
fn found_at<'a>(label: &str, row: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(row).id(label.to_string()).into()
}

/// A segmented control with all of `options`.
pub fn one_of<'a, T: Copy + PartialEq>(options: &[T], chosen: T, label: fn(T) -> &'static str, set: fn(T) -> Set) -> Element<'a, Message> {
    segments(options, chosen, |o| (label(o), if o == chosen { SEMIBOLD } else { Font::DEFAULT }), set)
}

/// The same with each option's own font; closer together in a narrow page.
pub fn segments<'a, T: Copy + PartialEq>(options: &[T], chosen: T, name: impl Fn(T) -> (&'static str, Font), set: fn(T) -> Set) -> Element<'a, Message> {
    let named = options.iter().map(|o| {
        let (label, font) = name(*o);
        (label, font, set(*o).into())
    });
    segmented_in(named.collect(), options.iter().position(|o| *o == chosen).unwrap_or(0), if STACKED.with(|s| s.get()) { theme::S2 } else { theme::S3 })
}

/// Folds a tab's finer rows out and in. `hint` says what is in there while
/// it is shut; `reset` is offered while it is open and something was changed.
pub fn fold<'a>(app: &App, fold: Fold, label: &'a str, hint: &'a str, reset: Option<Message>) -> Element<'a, Message> {
    let open = app.settings.open(fold);
    let name = label;
    let arrow = icon(if open { Icon::ChevronDown } else { Icon::ChevronRight }, theme::ICON_ROW, theme::dim());
    let label = row![arrow, title(label, if open { "" } else { hint })].spacing(theme::S2 + 2.0).align_y(Alignment::Center);
    let unfold = button(label).width(Length::Fill).padding([theme::S2 + 2.0, theme::S3]).style(theme::row_button(false)).on_press(Set::Fold(fold, !open).into());
    let mut line = row![unfold].align_y(Alignment::Center);
    if let Some(reset) = reset.filter(|_| open) {
        line = line.push(container(action("Reset", reset)).padding([0.0, theme::S3]));
    }
    found_at(name, line)
}

/// The finer `rows` of a fold, opening or closing if they just were.
pub fn folded<'a>(app: &App, fold: Fold, rows: Vec<Element<'a, Message>>) -> Vec<Element<'a, Message>> {
    match app.settings.folding.filter(|(f, ..)| *f == fold) {
        Some((_, opening, since)) => vec![crate::ui::unfold::unfold(column(rows).into(), since, opening, Set::Folded.into()).into()],
        None => rows,
    }
}

pub fn switch<'a, M: Into<Message> + 'a>(app: &App, on: bool, set: fn(bool) -> M) -> Element<'a, Message> {
    crate::ui::switch::switch(on, app.motion_on()).on_toggle(move |on| set(on).into()).into()
}

/// `value` is 0..1 along the track, `label` the reading.
pub fn slider<'a>(value: f32, label: String, set: fn(f32) -> Set) -> Element<'a, Message> {
    slider_to(value, label, move |v| set(v).into(), Set::Save.into())
}

/// The same for any message, with `done` for when it's let go.
pub fn slider_to<'a>(value: f32, label: String, set: impl Fn(f32) -> Message + 'a, done: Message) -> Element<'a, Message> {
    let track = crate::ui::slider::slider(value.clamp(0.0, 1.0), set).on_release(move |_| done.clone()).width(180).height(16.0).color(theme::accent());
    row![track, text(label).size(theme::T_SMALL).color(theme::dim()).width(44).align_x(iced::alignment::Horizontal::Right)]
        .spacing(theme::S2)
        .align_y(Alignment::Center)
        .into()
}

pub fn action<'a>(label: &'a str, message: Message) -> Element<'a, Message> {
    button(text(label).size(theme::T_BODY)).padding([6.0, theme::S3]).style(theme::ghost).on_press(message).into()
}
