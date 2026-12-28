//! Spotidwid, native: an iced interface over `spotidwid-core`. No webview.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod covers;
mod demo;
mod designs;
mod gfx;
mod live;
mod logo;
mod pixelfont;
mod platform;
mod prefs;
mod skin;
mod slow;
mod start;
mod ui;
mod view;

use app::App;
use std::cell::RefCell;
use std::sync::Arc;

fn main() -> iced::Result {
    slow::started("nothing");
    platform::firewall::run_if_asked();
    spotidwid_core::service::load_env_files(None);

    // A second launch shows the running window and exits. A separate profile
    // (SPOTIDWID_HOME, used for demos and tests) runs alongside instead.
    let bus = platform::bus();
    if std::env::var_os("SPOTIDWID_HOME").is_none() && !platform::single::claim() {
        return Ok(());
    }

    let (config_dir, cache_dir) = match std::env::var_os("SPOTIDWID_HOME") {
        Some(home) => {
            let home = std::path::PathBuf::from(home);
            (home.join("config"), home.join("cache"))
        }
        None => spotidwid_core::service::default_dirs(),
    };
    start::log_to(&cache_dir);
    // Demos are for looking at the real thing, crash or no crash.
    let died = !demo::enabled() && start::begin(&config_dir);
    if died {
        log::warn!("the last start didn't get through: drawing without the graphics card this time");
        std::env::set_var("ICED_BACKEND", "tiny-skia");
    }
    let events: spotidwid_core::Events = Arc::new(|event| platform::send(platform::Ext::Core(Box::new(event))));
    let core = match spotidwid_core::Core::new(config_dir, cache_dir, events) {
        Ok(core) => core,
        Err(e) => {
            log::error!("Spotidwid couldn't start: {e}");
            std::process::exit(1);
        }
    };

    slow::started("the player");
    let start = RefCell::new(Some((core, bus)));

    // A daemon rather than a one-window application: besides the main window
    // (opened in `App::boot`, where the saved geometry puts it) there is the
    // pop-out player's.
    let ended = iced::daemon(
        move || {
            let (core, bus) = start.borrow_mut().take().expect("the app boots once");
            slow::started("the event loop");
            let booted = App::boot(core, bus, died);
            slow::started("the app");
            booted
        },
        App::update,
        view::window,
    )
    .title(App::title)
    // Nothing here goes by iced's own theme. Without one it leaves the windows
    // to the system, which then says when it turns light or dark.
    .theme(|_: &App, _| None::<iced::Theme>)
    .style(|_, _| iced::theme::Style { background_color: iced::Color::TRANSPARENT, text_color: ui::theme::text() })
    .subscription(App::subscription)
    .scale_factor(App::scale_factor)
    .antialiasing(true)
    .run();
    gfx::programs::close();
    // The last thing: the new version takes this one's place.
    app::updates::install_kept();
    ended
}
