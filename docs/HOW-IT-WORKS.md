# How Spotidwid works inside

For anyone who wants to change something. How to build it is in [BUILDING.md](BUILDING.md), and the comment at the top
of each file says more than this page does.

## Two crates

**`crates/core`** is the player without an interface. `service.rs` has `Core`, everything the interface can ask for.

| File | What it does |
|---|---|
| `auth.rs`, `secrets.rs`, `vault.rs` | Signing in with Spotify, and keys in the system's keyring. On a Mac through its `security` tool, or each update would ask for the password |
| `web.rs` | Spotify's Web API: lists, search, the library, other devices |
| `engine.rs`, `queue.rs` | What plays, what comes next, and [librespot](https://github.com/librespot-org/librespot), which fetches and decodes it |
| `listen.rs`, `analysis.rs`, `meters.rs` | What the music sounds like at each moment: bands, beats, the wave |
| `fullwave.rs` | A song's whole waveform, measured from librespot's own cache |
| `eq.rs` | The equalizer's filters |
| `milk/` | MilkDrop: its preset files, the little language in them, and what one picture is made of |
| `lyrics.rs` | Lyrics from Spotify, then from LRCLIB |
| `words.rs` | When each word is sung, from LRCLIB, checked against the lyrics in use |
| `similar.rs` | Songs that go on after the last one, and those suggested for a playlist |
| `folders.rs` | The folders playlists are in, from Spotify's own list of them. They're only read |
| `color.rs` | The colours of a cover |
| `output/`, `speakers.rs` | The way from the decoder to the speakers: the mixer, the buffer, the sound device, and which devices there are |
| `soloist.rs`, `soloist/` | Spotify Soloist, the other player it can use: fetched from Spotify, paired once, then started and connected each time |
| `update.rs` | Finding, fetching and checking a new version |

**`crates/app`** is the interface, made with [iced](https://iced.rs) 0.14 and drawn by the graphics card.

| Folder | What's in it |
|---|---|
| `app.rs`, `app/` | The state, and what happens when something is clicked |
| `app/shown.rs`, `app/stats.rs` | How the library is listed: views, pins, folders. And the stats for nerds |
| `view/` | What's on the screen: pages, the player bar, panels, menus, Settings, the small players |
| `ui/` | The parts it's made of: theme, icons, springs, sliders, switches, menus that slide (`drop.rs`), lyrics, touch |
| `gfx/` | What the graphics card draws by a program of ours: the background, glass, visualisers, the 3-D cover |
| `platform/` | What differs from system to system: tray, media keys, window corners, taskbar, notifications |
| `live.rs` | What moves with the music |
| `prefs.rs` | What Settings keeps, and the themes |
| `demo.rs`, `demo/` | Made-up songs and a made-up tune, for pictures and measuring |

Settings are in `settings.json` in the system's folder for settings, under `com.dwidar.spotidwid`; the interface's own
are in its part `ui.native`. A choice this version doesn't know falls back to the usual one, by itself.

## When it draws

Nothing is drawn unless something moves. There's no loop that runs all the time.

- A click, a key or news from Spotify is a message. The app changes its state, builds its windows anew and draws them.
- **An animation** asks for the next picture while it moves, and stops asking when it has arrived (`ui/spring.rs`).
- **The music** moves without messages, because building the windows costs as much as drawing them. A widget without a
  size, the `Pacer`, listens to the music when its window is drawn, keeps what it heard in `live.rs`, and says when the
  next picture is due. The visualisers, the light on the beat, the background and the seek bar read it from there.
- Paused, minimised or in the tray, no picture is due.

What the visualisers show is what can be heard at that moment, not what the player is working on: that is up to a few
seconds further.

A path drawn on an iced `canvas` costs a pass over the whole window. That's fine for something still. Whatever moves is
made of boxes, or drawn by a shader.

## The looks

`ui/theme.rs` decides what differs between Liquid Glass, Acrylic, Material and Clean: colours, corners, shadows.
Views don't ask which look it is. A theme is nine choices together (`Styles` in `prefs.rs`), and the ones that come with
Spotidwid are `PRESETS`.

**The background** is one function in `gfx/glass.wgsl`, `ground`, with a style for each entry of `prefs::Background`, in
the same order.

**The glass edge** round the panels is the player bar's own, drawn over them as a thin frame (`Mode::Rim`): they have a
fill of their own, so nothing under them has to be copied or blurred.

**Glass** shows what is under it (`gfx/glass.rs`):

1. The player bar, a menu or a dialog asks for the part of the picture under it before it is drawn itself.
2. iced ends its drawing pass there, and that part is copied.
3. The copy is made smaller and bigger again a few times, which blurs it.
4. The shader draws the surface with both: bent towards the rim and blurred in the middle, with bright colours held back
   so that text stays readable. Acrylic is the blur alone, with a tint and a fine grain.

Without a graphics card, with Performance on Low, or in Material and Clean, a surface is a plain one instead.

## Programs for the graphics card

On Windows, a graphics driver without Vulkan compiles every program each time Spotidwid starts, and that takes longer the
bigger a program is: one that knew all visualisers took it more than ten seconds. So:

- Each visualiser has a file of its own in `gfx/viz/`. A program is made of `shared.wgsl`, one of those, and what draws it.
- A program is made when something is first drawn with it (`gfx/programs.rs`). The picture waits for those it can't do
  without; a visualiser is made on the side, and appears when it's ready.
- A test fails when a program gets too big.

## MilkDrop

`core/src/milk/` reads a preset, runs its formulas once for each picture, and says what to draw: a grid that bends the last
picture, and the waves, shapes and borders on top. `gfx/milk.rs` draws that. Presets can hold anything, so a formula that
never ends is stopped, numbers that aren't any become zero, and a preset that shows nothing makes way for the next one.
Programs for the graphics card inside newer presets are left out.

The library is one file in the program, `assets/milk/library.pack`: an index, and the presets in compressed blocks
(`core/src/milk/pack.rs`). Nothing of it is read before MilkDrop is opened, and then only the index and the block with
the preset. `core/examples/milk_pack.rs` makes the file; its first lines say how.

Behind the app, a picture is at most 640 pixels wide, and there are 30 a second at most. The full-screen view and the
window share it, and none of the app's rows or texts are laid out for it.

## Text and icons

`ui/typeface.rs` loads the chosen font as the one every text asks for. Icons are [Lucide](https://lucide.dev), drawn at
whole pixels. Letters are drawn a little stronger the brighter they are, as Windows does it, or light text on dark would
look thin.

## The sound

librespot only fetches and decodes. `output/` takes it from there: `mixer.rs` puts the end of one song and the start of the
next together, `ring.rs` holds what is about to be played, and `device.rs` hands it to the sound card. Little is kept
ahead, and pause, a jump and the volume act on what is about to be heard, so they work at once. The visualisers listen
to the same buffer, which is why they show what can be heard at that moment.

**Spotify Soloist** plays by itself, as a program of its own. Spotidwid talks to it over a line on this computer
(`soloist/link.rs`): it says what plays, and takes play, pause, jumps and the volume. Starting a list goes through the Web
API. Windows and macOS let Spotidwid hear what it plays, for the visualisers alone (`soloist/ears.rs`): nothing is
kept. Spotify's
[developer policy](https://developer.spotify.com/policy) doesn't allow analysing it or showing pictures in time with it.

## Other pieces worth knowing

- **Lyrics** (`ui/lyric.rs`) are one widget that draws every line itself, each on a spring of its own. Only words with
  times of their own are lit one by one.
- **Touch** (`ui/touch.rs`) lies under each window's content, and turns fingers into the mouse events that every widget
  knows: a tap, a scroll that glides on, a hold, a swipe.
- **The Winamp player** (`app/mini.rs`, `skin.rs`) is the main window in another shape. It takes its letters from the
  skin, or from an 8-bit font of its own (`pixelfont.rs`).
- **The pop-out player** (`app/widget.rs`) is a second window. On Windows, graphics drivers don't let a window be seen
  through, so this one is drawn into a picture that Windows gets with its transparency
  (`vendor/iced_wgpu/src/window/see_through.rs`).
- **Starting** (`start.rs`): if the graphics driver ended the program while it started, the next start draws without the
  graphics card, once. The log is `spotidwid.log` in the cache folder.
- **Updating** (`update.rs`): it asks GitHub for the list of versions, at most once a day and only if you agreed. The
  file is checked against its SHA-256 before it runs.
- **Jams** (`jam.rs`): the app says that it's there as one of the account's devices, joins with the link's token, and is
  told what the host plays. The built-in player plays the same songs and is kept at the same place. The people behind
  the projects Sonnuage, StarMusic and spotify-group-session wrote down how
  Spotify's service works; the code here is our own.
  With Soloist chosen, the app joins in Soloist's name, so Spotify can have it play the Jam as any Connect device. If it
  doesn't get there within a few seconds, the app starts the right song at the right place on it (`jam/steer.rs`).
  **Starting one** (`jam/host.rs`): Spotify opens it for the device that plays, tells the others what that plays, and
  passes on what they ask. Soloist knows all that. The built-in player becomes one of the account's Spotify Connect
  devices for as long as its Jam lasts (`jam/speaker.rs`).
- **Friend activity** (`friends.rs`) uses the service behind Spotify's own app. It isn't an official one, and can stop
  working any time.

## The changed libraries

`vendor/iced_wgpu` and `vendor/cryoglyph` are iced's own drawing code with small changes: sharp icons and letters, glass
that can see what is under it, and no work for what hasn't changed. The README in each lists them, and how to move to a
newer version.

## Trying it without an account

```sh
SPOTIDWID_DEMO=1 cargo run -p spotidwid
```

| Variable | |
|---|---|
| `SPOTIDWID_HOME=<folder>` | Keeps settings and caches there |
| `SPOTIDWID_DEMO_OPEN=mini,widget` | Starts with the Winamp player, or the pop-out player open; `soloist,soloist-key,soloist-go` goes through setting up Soloist |
| `SPOTIDWID_DEMO_UPDATE=new` | Pretends there's a new version (`ask`: the question whether to look for one) |
| `SPOTIDWID_TOUCH_MOUSE=1` | The left mouse button acts as a finger |
| `ICED_BACKEND=tiny-skia` | Draws without the graphics card |

## What GitHub does

| Workflow | When | What |
|---|---|---|
| `native-ci.yml` | Every push | Lints, tests and builds on Windows, Mac and Linux |
| `native-smoke.yml` | Every push that changes the app | Starts it on a real Windows and Mac desktop, clicks around, and keeps pictures |
| `mac-ears.yml` | When the listening on a Mac changes | Whether the visualisers hear another program there, and still do after an update |
| `native-measure.yml` | By hand, or when the test itself changes | Start time, memory and processor time on Windows, next to the last version |
| `release.yml` | When the version changes | Builds the installers, installs and removes one, and publishes them |

## Not tried yet

The machines that build Spotidwid have no Spotify account, no graphics card and no touchscreen. So these still need
someone to look at them: Spotify Connect and saving songs with a real account, how glass reads over bright covers on a
real screen, touch on a real touchscreen, and Spotify Soloist with a real key.
