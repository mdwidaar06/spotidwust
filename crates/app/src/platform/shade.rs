//! Whether the system's own windows are light or dark, and when that changes.
use iced::{Subscription, Task};

/// Asks once. Linux says it at the start of `changes`.
pub fn now() -> Task<Option<bool>> {
    if cfg!(target_os = "linux") { Task::none() } else { iced::system::theme().map(light) }
}

/// Each change from now on, `true` for light (None: the system doesn't say).
#[cfg(not(target_os = "linux"))]
pub fn changes() -> Subscription<Option<bool>> {
    iced::system::theme_changes().map(light)
}

fn light(mode: iced::theme::Mode) -> Option<bool> {
    match mode {
        iced::theme::Mode::Light => Some(true),
        iced::theme::Mode::Dark => Some(false),
        iced::theme::Mode::None => None,
    }
}

#[cfg(target_os = "linux")]
pub fn changes() -> Subscription<Option<bool>> {
    use ashpd::desktop::settings::{ColorScheme, Settings};
    use futures::StreamExt;
    // GNOME says "no preference" for its light side.
    fn light(scheme: ColorScheme) -> Option<bool> {
        Some(!matches!(scheme, ColorScheme::PreferDark))
    }
    Subscription::run(|| {
        futures::stream::once(async move {
            let settings = match Settings::new().await {
                Ok(settings) => settings,
                Err(e) => {
                    log::info!("the desktop doesn't say whether it is light or dark: {e}");
                    return futures::stream::empty().boxed();
                }
            };
            let Ok(first) = settings.color_scheme().await else { return futures::stream::empty().boxed() };
            let now = futures::stream::iter([light(first)]);
            match settings.receive_color_scheme_changed().await {
                Ok(later) => now.chain(later.map(light)).boxed(),
                Err(_) => now.boxed(),
            }
        })
        .flatten()
    })
}
