//! Spotidwid: a fast, beautiful desktop Spotify client.
mod analysis;
mod auth;
mod config;
mod engine;
mod queue;
mod sink;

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
fn save_settings(state: State<'_, AppState>, settings: Settings) -> CmdResult<()> {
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
) -> CmdResult<()> {
    state.engine().await?.play_context(items, start, name, uri);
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
        engine.play_context(items, 0, None, None);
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
pub fn run() {
    let _ = dotenvy::dotenv();
    let _ = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info,librespot=warn")).try_init();
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let config_dir = app.path().app_config_dir()?;
            let cache_dir = app.path().app_cache_dir()?;
            std::fs::create_dir_all(&config_dir)?;
            std::fs::create_dir_all(&cache_dir)?;
            let settings = Settings::load(&config_dir);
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

            });
            register_media_keys(app.handle());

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
                    if playing || was_playing {
                        let _ = handle.emit("viz", analyzer.frame());
                    }
                    was_playing = playing;
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                if window.label() == "main" {
                    let state = window.state::<AppState>();
                    state.analyzer.flush();
                }
            }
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
        ])
        .run(tauri::generate_context!())
        .expect("error while running Spotidwid");
}
