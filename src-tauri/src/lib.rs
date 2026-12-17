//! Spotidwid: a fast, beautiful desktop Spotify client.
mod analysis;
mod auth;
mod config;
mod engine;
mod eq;
mod media;
mod queue;
mod secrets;
mod sink;
mod soloist;

use analysis::Analyzer;
use auth::{Grant, Kind};
use config::Settings;
use engine::{Engine, PlayerState};
use queue::{Item, List, Repeat, Snapshot};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub struct AppState {
    config_dir: PathBuf,
    cache_dir: PathBuf,
    settings: parking_lot::Mutex<Settings>,
    web: Arc<Grant>,
    playback: Arc<Grant>,
    engine: tokio::sync::Mutex<Option<Arc<Engine>>>,
    analyzer: Arc<Analyzer>,
    soloist: Arc<soloist::Soloist>,
    eq: Arc<eq::Equalizer>,
}

impl AppState {
    async fn engine(&self) -> CmdResult<Arc<Engine>> {
        let engine = self.engine.lock().await.clone();
        let engine = engine.ok_or("The built-in player isn't set up yet. Choose \"Set up playback here\".")?;
        engine.ensure_session().await.map_err(err)?;
        Ok(engine)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AuthStatus {
    client_id: String,
    client_id_valid: bool,
    web: bool,
    playback: bool,
    engine_ready: bool,
    redirect_uri: String,
}

#[tauri::command]
async fn auth_status(state: State<'_, AppState>) -> CmdResult<AuthStatus> {
    let client_id = state.settings.lock().client_id.clone();
    Ok(AuthStatus {
        client_id_valid: config::looks_like_client_id(&client_id),
        client_id,
        web: state.web.has_refresh_token(),
        playback: state.playback.has_refresh_token(),
        engine_ready: state.engine.lock().await.is_some(),
        redirect_uri: Kind::Web.redirect_uri(),
    })
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings.lock().clone()
}

#[tauri::command]
fn save_settings(state: State<'_, AppState>, mut settings: Settings) -> CmdResult<()> {
    // The equalizer has its own command; never let an older copy overwrite it.
    settings.equalizer = state.settings.lock().equalizer.clone();
    if !settings.client_id.is_empty() && !config::looks_like_client_id(&settings.client_id) {
        return Err("A Client ID is 32 letters and numbers, from your app in the Spotify developer dashboard.".into());
    }
    state.web.set_client_id(settings.client_id.trim());
    settings.save(&state.config_dir).map_err(err)?;
    *state.settings.lock() = settings;
    Ok(())
}

#[tauri::command]
async fn sign_in(app: AppHandle, state: State<'_, AppState>, kind: String) -> CmdResult<()> {
    let grant = if kind == "playback" { state.playback.clone() } else { state.web.clone() };
    let opener = app.clone();
    grant
        .sign_in(move |url| {
            let _ = opener.opener().open_url(url, None::<&str>);
        })
        .await
        .map_err(err)
}

#[tauri::command]
async fn sign_out(state: State<'_, AppState>) -> CmdResult<()> {
    if let Some(engine) = state.engine.lock().await.take() {
        engine.shutdown();
    }
    state.web.forget().map_err(err)?;
    state.playback.forget().map_err(err)?;
    Ok(())
}

#[tauri::command]
async fn web_token(state: State<'_, AppState>) -> CmdResult<String> {
    state.web.token().await.map_err(err)
}

#[tauri::command]
async fn engine_start(app: AppHandle, state: State<'_, AppState>) -> CmdResult<PlayerState> {
    let mut slot = state.engine.lock().await;
    if let Some(engine) = slot.as_ref() {
        return Ok(engine.state());
    }
    let settings = state.settings.lock().clone();
    let engine = Engine::start(
        app,
        state.playback.clone(),
        state.analyzer.clone(),
        state.eq.clone(),
        state.cache_dir.clone(),
        settings.bitrate,
        settings.normalisation,
        settings.gapless,
        settings.volume,
    )
    .await
    .map_err(err)?;
    let player_state = engine.state();
    *slot = Some(engine);
    Ok(player_state)
}

#[tauri::command]
async fn engine_restart(app: AppHandle, state: State<'_, AppState>) -> CmdResult<PlayerState> {
    if let Some(engine) = state.engine.lock().await.take() {
        engine.shutdown();
    }
    engine_start(app, state).await
}

#[tauri::command]
async fn player_state(state: State<'_, AppState>) -> CmdResult<PlayerState> {
    Ok(match state.engine.lock().await.as_ref() {
        Some(engine) => engine.state(),
        None => PlayerState::default(),
    })
}

#[tauri::command]
async fn play_context(
    state: State<'_, AppState>,
    items: Vec<Item>,
    start: usize,
    name: Option<String>,
    uri: Option<String>,
    position_ms: Option<u32>,
) -> CmdResult<()> {
    state.engine().await?.play_context(items, start, name, uri, position_ms.unwrap_or(0));
    Ok(())
}

#[tauri::command]
async fn queue_get(state: State<'_, AppState>) -> CmdResult<Snapshot> {
    Ok(match state.engine.lock().await.as_ref() {
        Some(engine) => engine.snapshot(),
        None => Snapshot::default(),
    })
}

#[tauri::command]
async fn queue_add(state: State<'_, AppState>, items: Vec<Item>, next: bool) -> CmdResult<()> {
    let engine = state.engine().await?;
    let start_now = engine.queue.lock().current().is_none();
    if start_now {
        engine.play_context(items, 0, None, None, 0);
        return Ok(());
    }
    if next {
        engine.queue.lock().play_next(items);
    } else {
        engine.queue.lock().add(items);
    }
    engine.emit_queue();
    Ok(())
}

#[tauri::command]
async fn queue_move(
    state: State<'_, AppState>,
    from_list: List,
    from: usize,
    to_list: List,
    to: usize,
) -> CmdResult<()> {
    let engine = state.engine().await?;
    engine.queue.lock().move_item(from_list, from, to_list, to);
    engine.emit_queue();
    Ok(())
}

#[tauri::command]
async fn queue_remove(state: State<'_, AppState>, list: List, index: usize) -> CmdResult<()> {
    let engine = state.engine().await?;
    engine.queue.lock().remove(list, index);
    engine.emit_queue();
    Ok(())
}

#[tauri::command]
async fn queue_clear(state: State<'_, AppState>) -> CmdResult<()> {
    let engine = state.engine().await?;
    engine.queue.lock().clear_queue();
    engine.emit_queue();
    Ok(())
}

#[tauri::command]
async fn queue_jump(state: State<'_, AppState>, list: List, index: usize) -> CmdResult<()> {
    state.engine().await?.jump(list, index);
    Ok(())
}

#[tauri::command]
async fn transport(state: State<'_, AppState>, action: String, value: Option<f64>) -> CmdResult<()> {
    let engine = state.engine().await?;
    match action.as_str() {
        "toggle" => engine.toggle(),
        "play" => engine.play(),
        "pause" => engine.pause(),
        "next" => engine.next(),
        "previous" => engine.previous(),
        "seek" => engine.seek(value.unwrap_or(0.0).max(0.0) as u32),
        "volume" => {
            let volume = value.unwrap_or(0.8);
            engine.set_volume(volume);
            let mut settings = state.settings.lock();
            settings.volume = volume;
            let _ = settings.save(&state.config_dir);
        }
        "shuffle" => engine.set_shuffle(value.unwrap_or(0.0) > 0.5),
        other => return Err(format!("unknown action {other}")),
    }
    Ok(())
}

#[tauri::command]
async fn set_repeat(state: State<'_, AppState>, repeat: Repeat) -> CmdResult<()> {
    state.engine().await?.set_repeat(repeat);
    Ok(())
}

#[tauri::command]
fn waveform(state: State<'_, AppState>, track_id: String) -> Vec<f32> {
    state.analyzer.waveform(&track_id)
}

/// Spotify's own synced lyrics, through the playback session. The interface
/// falls back to LRCLIB when this has nothing.
#[tauri::command]
async fn spotify_lyrics(state: State<'_, AppState>, track_id: String) -> CmdResult<Option<String>> {
    let Some(engine) = state.engine.lock().await.clone() else { return Ok(None) };
    let Ok(id) = librespot_core::SpotifyId::from_base62(&track_id) else { return Ok(None) };
    match engine.session().spclient().get_lyrics(&id).await {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(_) => Ok(None),
    }
}

#[tauri::command]
fn read_skin(path: String) -> CmdResult<tauri::ipc::Response> {
    let lower = path.to_lowercase();
    if !(lower.ends_with(".wsz") || lower.ends_with(".zip")) {
        return Err("Choose a Winamp skin (.wsz)".into());
    }
    let bytes = std::fs::read(&path).map_err(err)?;
    if bytes.len() > 20 * 1024 * 1024 {
        return Err("That skin file is too large".into());
    }
    Ok(tauri::ipc::Response::new(bytes))
}

/// Applies equalizer settings straight away and saves them.
#[tauri::command]
fn set_equalizer(state: State<'_, AppState>, equalizer: eq::EqSettings) -> CmdResult<eq::EqSettings> {
    let equalizer = equalizer.sanitized();
    state.eq.set(equalizer.clone());
    let mut settings = state.settings.lock();
    settings.equalizer = equalizer.clone();
    settings.save(&state.config_dir).map_err(err)?;
    Ok(equalizer)
}

#[tauri::command]
fn secret_status() -> secrets::Status {
    secrets::status()
}

/// Saves (or, with an empty value, removes) a secret in the OS credential store.
#[tauri::command]
fn set_secret(state: State<'_, AppState>, name: String, value: String) -> CmdResult<secrets::Status> {
    let secret = secrets::Secret::parse(&name).map_err(err)?;
    secrets::set(secret, &value).map_err(err)?;
    if secret == secrets::Secret::ClientSecret {
        // The library sign-in has to be redone with (or without) the secret.
        let id = state.settings.lock().client_id.clone();
        state.web.set_client_id("");
        state.web.set_client_id(id.trim());
    }
    Ok(secrets::status())
}

#[tauri::command]
fn soloist_status(state: State<'_, AppState>) -> soloist::Status {
    let path = state.settings.lock().soloist_path.clone();
    state.soloist.status(&path)
}

#[tauri::command]
async fn soloist_start(app: AppHandle, state: State<'_, AppState>) -> CmdResult<soloist::Status> {
    let (path, name) = {
        let s = state.settings.lock();
        (s.soloist_path.clone(), s.soloist_device_name.clone())
    };
    let soloist = state.soloist.clone();
    let worker_app = app.clone();
    let worker_path = path.clone();
    tauri::async_runtime::spawn_blocking(move || soloist.start(&worker_app, &worker_path, &name))
        .await
        .map_err(err)?
        .map_err(err)?;
    Ok(state.soloist.status(&path))
}

#[tauri::command]
fn soloist_stop(state: State<'_, AppState>) -> soloist::Status {
    state.soloist.stop();
    let path = state.settings.lock().soloist_path.clone();
    state.soloist.status(&path)
}

#[tauri::command]
fn media_update(app: AppHandle, now: media::NowPlaying) {
    if let Some(tray) = app.tray_by_id("main") {
        let tip = match (&now.title, &now.artist) {
            (Some(t), Some(a)) if !a.is_empty() => format!("{t} · {a}"),
            (Some(t), _) => t.clone(),
            _ => "Spotidwid".into(),
        };
        // Windows limits tray tooltips to 127 characters.
        let _ = tray.set_tooltip(Some(tip.chars().take(120).collect::<String>()));
    }
    media::update(&app, now);
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    version: String,
    config_dir: String,
    cache_dir: String,
    cache_bytes: u64,
}

fn dir_size(path: &std::path::Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else { return 0 };
    entries
        .flatten()
        .map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => dir_size(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

#[tauri::command]
fn app_info(app: AppHandle, state: State<'_, AppState>) -> AppInfo {
    AppInfo {
        version: app.package_info().version.to_string(),
        config_dir: state.config_dir.display().to_string(),
        cache_dir: state.cache_dir.display().to_string(),
        cache_bytes: dir_size(&state.cache_dir.join("audio")) + dir_size(&state.cache_dir.join("waveforms")),
    }
}

/// Deletes downloaded audio and saved waveforms. Safe while playing: files in
/// use are skipped and the cache refills as you listen.
#[tauri::command]
fn clear_cache(state: State<'_, AppState>, waveforms: bool) -> u64 {
    let mut dirs = vec![state.cache_dir.join("audio").join("files")];
    if waveforms {
        dirs.push(state.cache_dir.join("waveforms"));
    }
    let before: u64 = dirs.iter().map(|d| dir_size(d)).sum();
    for dir in &dirs {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let _ = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
            }
        }
    }
    let after: u64 = dirs.iter().map(|d| dir_size(d)).sum();
    before.saturating_sub(after)
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    app.exit(0);
}

pub(crate) fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        memory_target(&window, false);
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    let show = MenuItem::with_id(app, "show", "Show Spotidwid", true, None::<&str>)?;
    let toggle = MenuItem::with_id(app, "toggle", "Play / pause", true, None::<&str>)?;
    let next = MenuItem::with_id(app, "next", "Next", true, None::<&str>)?;
    let previous = MenuItem::with_id(app, "previous", "Previous", true, None::<&str>)?;
    let mini = MenuItem::with_id(app, "mini", "Mini player", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Spotidwid", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let separator2 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&show, &separator, &toggle, &next, &previous, &mini, &separator2, &quit])?;
    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("Spotidwid")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_main(app),
            "quit" => app.exit(0),
            "mini" => {
                show_main(app);
                let _ = app.emit("tray-mini", ());
            }
            action => {
                let _ = app.emit("media-key", action.to_string());
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

fn register_media_keys(app: &AppHandle) {
    use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Shortcut, ShortcutState};
    let keys = [
        (Code::MediaPlayPause, "toggle"),
        (Code::MediaTrackNext, "next"),
        (Code::MediaTrackPrevious, "previous"),
        (Code::MediaStop, "pause"),
    ];
    for (code, action) in keys {
        let shortcut = Shortcut::new(None, code);
        let action = action.to_string();
        let result = app.global_shortcut().on_shortcut(shortcut, move |app, _, event| {
            if event.state() == ShortcutState::Pressed {
                let _ = app.emit("media-key", action.clone());
            }
        });
        if let Err(e) = result {
            log::warn!("media key not registered: {e}");
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
/// Loads `.env` files without overriding variables that are already set. The
/// first file to set a variable wins: next to Spotidwid.exe, then the
/// settings folder, then the current folder (the repo when running from source).
fn load_env_files(config_dir: Option<&std::path::Path>) {
    if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(std::path::Path::to_path_buf)) {
        let _ = dotenvy::from_path(dir.join(".env"));
    }
    if let Some(dir) = config_dir {
        let _ = dotenvy::from_path(dir.join(".env"));
    }
    let _ = dotenvy::dotenv();
}

pub fn run() {
    load_env_files(None);
    let _ = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info,librespot=warn")).try_init();
    tauri::Builder::default()
        // Opening Spotidwid a second time brings the running window forward.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show_main(app)))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_notification::init())

        .setup(|app| {
            let config_dir = app.path().app_config_dir()?;
            let cache_dir = app.path().app_cache_dir()?;
            std::fs::create_dir_all(&config_dir)?;
            std::fs::create_dir_all(&cache_dir)?;
            load_env_files(Some(&config_dir));
            let settings = Settings::load(&config_dir);
            let eq_settings = settings.equalizer.clone();
            let http = reqwest::Client::builder().timeout(Duration::from_secs(30)).build()?;
            let web = Arc::new(Grant::new(Kind::Web, settings.client_id.trim(), http.clone()));
            let playback = Arc::new(Grant::new(Kind::Playback, auth::PLAYBACK_CLIENT_ID, http.clone()));
            let analyzer = Analyzer::new(cache_dir.join("waveforms"));
            app.manage(AppState {
                config_dir,
                cache_dir,
                settings: parking_lot::Mutex::new(settings),
                web,
                playback,
                engine: tokio::sync::Mutex::new(None),
                analyzer: analyzer.clone(),
                soloist: Arc::new(soloist::Soloist::default()),
                eq: Arc::new(eq::Equalizer::new(eq_settings)),
            });
            // The OS media overlay gets the media keys when it is available;
            // otherwise fall back to global shortcuts.
            if !media::init(app.handle()) {
                register_media_keys(app.handle());
            }
            build_tray(app.handle())?;

            // About 30 frames a second of visualizer data while music plays.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let mut was_playing = false;
                loop {
                    std::thread::sleep(Duration::from_millis(33));
                    let state = handle.state::<AppState>();
                    let playing = state
                        .engine
                        .try_lock()
                        .ok()
                        .and_then(|slot| slot.as_ref().map(|e| e.is_playing()))
                        .unwrap_or(was_playing);
                    // Nothing to draw while the window is hidden in the tray or
                    // minimised: skip the frames (the waveform is still recorded
                    // by the analyser and fetched again when the window returns).
                    let visible = handle
                        .get_webview_window("main")
                        .map(|w| w.is_visible().unwrap_or(true) && !w.is_minimized().unwrap_or(false))
                        .unwrap_or(true);
                    if visible && (playing || was_playing) {
                        let _ = handle.emit("viz", analyzer.frame());
                    } else if !visible {
                        std::thread::sleep(Duration::from_millis(200));
                    }
                    was_playing = playing;
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::Focused(focused) if window.label() == "main" => {
                // Minimised or hidden: let WebView2 drop caches and memory it can rebuild.
                if let Some(w) = window.app_handle().get_webview_window("main") {
                    let hidden = !w.is_visible().unwrap_or(true) || w.is_minimized().unwrap_or(false);
                    memory_target(&w, !*focused && hidden);
                }
            }
            tauri::WindowEvent::CloseRequested { api, .. } if window.label() == "main" => {
                let state = window.state::<AppState>();
                if state.settings.lock().close_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                    if let Some(w) = window.app_handle().get_webview_window("main") { memory_target(&w, true); }
                }
            }
            tauri::WindowEvent::Destroyed if window.label() == "main" => {
                let state = window.state::<AppState>();
                state.analyzer.flush();
                state.soloist.stop();
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            auth_status,
            get_settings,
            save_settings,
            sign_in,
            sign_out,
            web_token,
            engine_start,
            engine_restart,
            player_state,
            play_context,
            queue_get,
            queue_add,
            queue_move,
            queue_remove,
            queue_clear,
            queue_jump,
            transport,
            set_repeat,
            waveform,
            spotify_lyrics,
            read_skin,
            secret_status,
            set_secret,
            set_equalizer,
            soloist_status,
            soloist_start,
            soloist_stop,
            media_update,
            app_info,
            clear_cache,
            quit_app,
        ])
        .build(tauri::generate_context!())
        .expect("error while starting Spotidwid")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                let state = app.state::<AppState>();
                state.soloist.stop();
                state.analyzer.flush();
            }
        });
}

/// WebView2's memory target: "low" while the window is hidden or minimised
/// makes it release caches and memory it can rebuild; "normal" when shown.
#[cfg(windows)]
fn memory_target(window: &tauri::WebviewWindow, low: bool) {
    let _ = window.with_webview(move |wv| unsafe {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        };
        use windows_core::Interface;
        if let Ok(core) = wv.controller().CoreWebView2() {
            if let Ok(core19) = core.cast::<ICoreWebView2_19>() {
                let level = if low { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL };
                let _ = core19.SetMemoryUsageTargetLevel(level);
            }
        }
    });
}

#[cfg(not(windows))]
fn memory_target(_window: &tauri::WebviewWindow, _low: bool) {}
