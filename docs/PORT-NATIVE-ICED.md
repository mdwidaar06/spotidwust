# Port Spotidwid from Tauri + Svelte to a native Rust app using iced (priority)

Repo: `mdwidaar06/Spotidwid`. Read `HANDOFF.md` and `README.md` first. Work on a new branch `native-iced`, and keep the Tauri app on `main` working until the port has caught up.

Goal: a native app for Windows, macOS and Linux with no webview. Target memory is about 40–80 MB, and idle CPU should be close to zero: redraw only when something changes. It must still look splendid.

Keep and reuse the Rust core from `src-tauri/src`:

* librespot 0.8 playback, the equalizer (`eq.rs`), `sink.rs`, the analyser and waveform cache, and `queue.rs`;
* PKCE sign-in (`auth.rs`), the keyring secrets (`secrets.rs`), `soloist.rs` and `config.rs`.

Move it into a Cargo workspace: a `core` crate with no UI code, plus an `app` crate for the iced interface. Keep `vergen` pinned at 9.0.6.

Replace the Tauri-specific parts:

* Tray: the `tray-icon` crate.
* Media overlay and media keys: `souvlaki` (it needs an HWND on Windows).
* Single instance, notifications, global shortcuts and the file dialog: native crates such as `notify-rust`, `global-hotkey` and `rfd`.
* Window: frameless with custom window controls, and Mica/Acrylic on Windows where possible (for example with `window-vibrancy`).

Interface to rebuild in iced, all screens:

* Home, Library (filter and sort), Search (tabs, top result, recent searches, pasted links), Artist, Album, Playlist (edit, cover upload, reorder), Show, Your Episodes, Top music, Liked Songs, Settings with a section nav, onboarding.
* Player bar, queue panel (drag from anywhere on a row, other rows slide aside, the lifted row tilts with its speed), lyrics panel (Spotify, then LRCLIB, click a line to seek), Now Playing panel and full screen, devices menu, sleep timer, context menu.
* 10-band equalizer UI with a response curve and presets; Winamp `.wsz` mini player at 1×/2×/3× with the window sized to fit exactly; waveform seek bar; spectrum; oscilloscope.
* The Spotify Web API layer (port `src/lib/spotify.ts` to Rust with reqwest), including the February 2026 endpoint fallbacks.

Looks (wgpu shaders through iced's custom shader widget):

* Real liquid glass: blur plus refraction at the rim, used only on floating elements (player bar, menus, search) to keep it cheap. (Reference: `src/lib/liquid.ts` builds the rounded-lens displacement map.)
* Translucent panels with no live blur; a faint album-colour hue that drifts slowly at a low update rate.
* Album colour tints only the player bar and visualisers; full-width liquid visualiser behind the player bar (`src/viz/BarGlow.svelte`).
* Lucide icons; rose-red waveform logo (`public/logo.svg`).
* Spring animations: gliding segmented-control selector (Apple Music style), magnetic play button, liquid heart, hold-to-confirm, button-to-progress, menus that grow from where you clicked (`src/lib/motion.ts`).
* Every animation turns off with a setting and with the OS reduced-motion setting.

Usability:

* Scrolling the mouse wheel over the volume slider changes volume. Also on the seek bar, and on the EQ bands and every other slider.
* Middle-click the volume icon to mute.
* Double-click a row to play; Enter plays the selected row; arrow keys move the selection.
* Media keys work while the app is in the background; all keyboard shortcuts from the current app are kept.
* Back and forward on mouse buttons 4 and 5; hover tooltips on icon buttons.
* The app remembers window size and position, the last page and the scroll position on each page.

Efficiency rules:

* No continuous redraw loops.
* Visualiser data stays inside the process and is drawn only while a visualiser is on screen and the window is visible.
* Pause all animation when the window is minimised or hidden.
* List thumbnails use 64 px images; long lists are virtualised.
* A Performance setting with Low / Balanced / Rich levels.

Secrets: the client secret and Soloist key stay in the OS keyring or a local `.env`, never in the repo.

Order of work:

1. Workspace and core crate, then a window with the glass shader, the player bar and working playback. Report memory and CPU at this point.
2. Library and search.
3. Everything else.
4. Update the GitHub Actions workflow to build for Windows, macOS and Linux.

Commit at each step, and run `cargo clippy` and `cargo test` before each commit.

Expect weeks of work rather than one session. Step 1 is the checkpoint where you can judge both the look and the memory use.
