//! Spotidwid, native: an iced interface over `spotidwid-core`. No webview.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod covers;
mod demo;
mod gfx;
mod platform;
mod prefs;
mod skin;
mod ui;
mod view;

use app::App;
use std::cell::RefCell;
use std::sync::Arc;

fn main() -> iced::Result {
    spotidwid_core::service::load_env_files(None);
    let _ = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info,librespot=warn,wgpu=warn,naga=warn,iced_wgpu=warn"))
        .try_init();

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
    let events: spotidwid_core::Events = Arc::new(|event| platform::send(platform::Ext::Core(Box::new(event))));
    let core = match spotidwid_core::Core::new(config_dir, cache_dir, events) {
        Ok(core) => core,
        Err(e) => {
            eprintln!("Spotidwid couldn't start: {e}");
            std::process::exit(1);
        }
    };

    // Window geometry comes from the saved preferences, before the app boots.
    let prefs = prefs::Prefs::from_ui(&core.settings().ui);
    let window = app::window_settings(&prefs);
    let start = RefCell::new(Some((core, bus)));

    iced::application(
        move || {
            let (core, bus) = start.borrow_mut().take().expect("the app boots once");
            App::boot(core, bus)
        },
        App::update,
        view::view,
    )
    .title("Spotidwid")
    .theme(|_: &App| ui::theme::theme())
    .style(|_, _| iced::theme::Style { background_color: iced::Color::TRANSPARENT, text_color: ui::theme::TEXT })
    .subscription(App::subscription)
    .window(window)
    .antialiasing(true)
    .run()
}
