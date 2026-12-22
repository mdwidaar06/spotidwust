//! Settings → Playback engine (the state and the switching are in
//! `app::engine`): how the built-in player plays, or what it takes to set up
//! Spotify Soloist and start it.
use super::choice::segmented;
use super::settings::{setting, slider_to};
use crate::app::engine::{self, Eng, Engine, KeyDraft};
use crate::app::{App, Message};
use crate::ui::icons::Icon;
use crate::ui::progress::{progress_button, progress_button_maybe, Progress};
use crate::ui::theme;
use iced::widget::{button, row, text, text_input, Space};
use iced::{Alignment, Element, Theme};
use spotidwid_core::engine::MOST_CROSSFADE;
use spotidwid_core::secrets::Source;

/// The API key and device name fields.
const FIELD: f32 = 200.0;

/// The rows of the "Playback engine" section.
pub fn rows(app: &App) -> Vec<Element<'_, Message>> {
    let e = &app.engine;
    let choice = segmented(Engine::ALL.iter().map(|x| (x.label(), Eng::Use(*x).into())).collect(), Engine::ALL.iter().position(|x| *x == e.engine).unwrap_or(0));
    let mut rows = vec![setting("Engine", e.engine.note(), choice)];
    if e.engine == Engine::BuiltIn {
        const QUALITIES: [(&str, u16); 3] = [("96 kbps", 96), ("160 kbps", 160), ("320 kbps", 320)];
        let quality = segmented(QUALITIES.map(|(label, kbps)| (label, Eng::Quality(kbps).into())).to_vec(), QUALITIES.iter().position(|q| q.1 == e.kbps).unwrap_or(2));
        rows.push(setting("Quality", "320 sounds best, 96 needs the least data.", quality));
        let levelling = crate::ui::switch::switch(e.levelling, app.motion_on()).on_toggle(|on| Eng::Levelling(on).into());
        rows.push(setting("Volume levelling", "Every song about as loud as the others.", levelling.into()));
        let reading = if e.crossfade > 0.0 { format!("{} s", e.crossfade) } else { "Off".into() };
        let crossfade = slider_to(e.crossfade / MOST_CROSSFADE, reading, |v| Eng::Crossfade(v).into(), Eng::Play.into());
        rows.push(setting("Crossfade", "One song fades into the next. An album played in order stays as it is, without a gap.", crossfade));
        return rows;
    }

    rows.push(setting(
        "Get Soloist",
        "Download Soloist from Spotify for Developers. Spotidwid doesn't include it.",
        ghost("Open page", Some(Message::OpenUrl(engine::DOWNLOAD_URL.into()))),
    ));

    let mut location = row![ghost("Browse…", Some(Eng::Browse.into()))].spacing(theme::S2);
    if !e.path.trim().is_empty() {
        location = location.push(ghost("Reset", Some(Eng::ResetPath.into())));
    }
    rows.push(setting(engine::location_label(), engine::location_note(e.status.binary.as_deref(), &e.path), location.into()));

    let save = (!e.key_input.is_blank()).then_some(Message::Engine(Eng::SaveKey));
    let field = text_input(if e.key.is_some() { "Paste a new key" } else { "Paste your API key" }, e.key_input.as_str())
        .secure(true)
        .on_input(|s| Eng::KeyInput(KeyDraft::new(s)).into())
        .on_submit_maybe(save.clone())
        .size(theme::T_BODY)
        .padding([6.0, 10.0])
        .width(FIELD)
        .style(theme::input);
    let mut key = row![field, ghost("Save", save)].spacing(theme::S2).align_y(Alignment::Center);
    if e.key == Some(Source::Keyring) {
        key = key.push(ghost("Remove", Some(Eng::RemoveKey.into())));
    }
    rows.push(setting("API key", engine::key_note(e.key), key.into()));

    let name = text_input("Spotidwid", &e.device_input)
        .id(engine::device_input_id())
        .on_input(|s| Eng::DeviceName(s).into())
        .on_submit(Eng::SaveDeviceName.into())
        .size(theme::T_BODY)
        .padding([6.0, 10.0])
        .width(FIELD)
        .style(theme::input);
    rows.push(setting("Device name", "How Soloist shows up in Spotify Connect.", name.into()));

    // A start under way (or its tick or cross) shows on the Start button; then Stop, while it runs.
    let action = if e.start == Progress::Idle && e.status.running {
        progress_button(Icon::Square, "Stop", Progress::Idle, Eng::Stop.into())
    } else {
        progress_button_maybe(Icon::Play, "Start", e.start, e.ready().then_some(Eng::Start.into()))
    };
    rows.push(setting("Soloist", e.status_line(), action));
    rows.push(setting("First time", engine::pairing_hint(&e.device_saved), Space::new().into()));
    rows
}

/// A secondary button as elsewhere in Settings; greyed out without a message.
fn ghost<'a>(label: &'a str, on_press: Option<Message>) -> Element<'a, Message> {
    let enabled = on_press.is_some();
    button(text(label).size(theme::T_BODY))
        .padding([6.0, theme::S3])
        .style(move |t: &Theme, status| {
            let mut style = theme::ghost(t, status);
            if !enabled {
                style.text_color = theme::FAINT;
            }
            style
        })
        .on_press_maybe(on_press)
        .into()
}
