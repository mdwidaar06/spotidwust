# Setting up Spotidwid on Windows

This is for the native Spotidwid (version 0.3 and later): one small program, no
webview, no Node.js. It takes about five minutes. You need:

- Windows 10 or 11, 64-bit
- **Spotify Premium** (Spotify only lets Premium accounts play through
  third-party players, and since February 2026 only Premium accounts can own a
  developer app)
- A free Spotify developer app (step 1)

## 1. Make your Spotify developer app

1. Go to <https://developer.spotify.com/dashboard> and sign in with your
   Spotify account.
2. Press **Create app**. Any name and description will do (for example
   "Spotidwid for me").
3. Under **Redirect URIs** type exactly this and press **Add**:

   ```
   http://127.0.0.1:8989/login
   ```

   It has to be `127.0.0.1`, not `localhost`, and no slash at the end.
4. Under **Which API/SDKs are you planning to use?** tick **Web API**.
5. Tick the box to agree to Spotify's terms and press **Save**.
6. Open the app's **Settings** and copy the **Client ID** (32 letters and
   numbers). You'll paste it into Spotidwid in step 3.

You don't need the Client Secret. Spotidwid signs in with PKCE, which is made
for desktop apps and works without one.

**Other people:** an app in Spotify's development tier only works for you and
up to 5 people you add under **User Management** in the dashboard (their name
and the email of their Spotify account). Each of them needs Premium.

## 2. Install Spotidwid

### The installer (recommended)

1. Download **[Spotidwid-Setup-x64.exe](https://github.com/mdwidaar06/spotidwust/releases/latest/download/Spotidwid-Setup-x64.exe)**.
   This link always gives the newest version. Older versions and release notes
   are on the [Releases page](https://github.com/mdwidaar06/spotidwust/releases).
2. Run it. The installer walks you through:
   - **Welcome**
   - **License Agreement**: Spotidwid is free and open source under the MIT
     licence. Press **I Agree**.
   - **Install location**: `%LOCALAPPDATA%\Spotidwid` by default. It installs
     for your Windows account only, so it doesn't ask for administrator rights.
   - **Start menu folder**
   - **Finish**: tick **Create desktop shortcut** if you want one, and
     **Run Spotidwid** to start it now.
3. Spotidwid is now in the Start menu. To remove it later: **Settings → Apps →
   Installed apps → Spotidwid → Uninstall**. The uninstaller asks whether to
   delete your settings and cache too.

**Updating:** download and run the newest installer. It finds the installed
copy and replaces it; your settings stay. It also finds the old Tauri version
of Spotidwid (0.2) and offers to remove it first. Your settings folder is the
same one, so your Client ID carries over. If Spotidwid asks you to sign in
again, do so once.

**Quiet install** (for scripts): `Spotidwid-Setup-x64.exe /S` installs without
any pages. Add `/NS` to skip the shortcuts and `/R` to start Spotidwid
afterwards.

### Is it the real file? (signature and checksum)

- **Signature:** when the installer is code-signed, Windows' prompt names the
  publisher, and right-click → **Properties → Digital Signatures** shows the
  certificate. Builds made before signing is set up show *Unknown publisher*.
  See [Windows warnings](#windows-warnings) below.
- **Checksum:** every download has a `.sha256` file next to it on the Releases
  page. In PowerShell:

  ```powershell
  Get-FileHash .\Spotidwid-Setup-x64.exe -Algorithm SHA256
  ```

  The hash must match the one in `Spotidwid-Setup-x64.exe.sha256`.

### Portable (no install)

Download
**[Spotidwid-Portable-x64.exe](https://github.com/mdwidaar06/spotidwust/releases/latest/download/Spotidwid-Portable-x64.exe)**,
put it in any folder and run it. It keeps its settings in the same place as
the installed version (below), so you can switch between the two.

### Windows warnings

Windows SmartScreen checks who made a program and how many people have run it.

- **Signed build, still a warning:** SmartScreen can show *Windows protected
  your PC* for a newly signed program until enough people have installed it.
  The prompt then names the publisher. Choose **More info → Run anyway**. The
  warning goes away by itself as the program builds a reputation.
- **Unsigned build:** the same prompt says *Unknown publisher*. Check the
  checksum above, then **More info → Run anyway**.
- **"This app might harm your device" or the file is deleted:** your antivirus
  flagged it. Check the checksum, then report it to the antivirus maker as a
  false positive. Please also open an issue so we know.

### Build it yourself

Open **PowerShell** and install the tools with winget (each line can take a few
minutes; accept any prompts):

```powershell
winget install --id Git.Git -e
winget install --id Rustlang.Rustup -e
winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```

Close PowerShell and open a new one so it picks up the new tools, then:

```powershell
rustup default stable-msvc
git clone -b native-iced https://github.com/mdwidaar06/spotidwust.git
cd spotidwust
cargo run --release -p spotidwid
```

The first build takes 5 to 10 minutes (it compiles librespot and the interface);
later builds take seconds. The program is `target\release\spotidwid.exe`.

To make the same installer the Releases page has:

```powershell
cargo install cargo-packager --locked --version 0.11.8
cargo packager -c packaging/packager.json -f nsis   # the installer goes to dist\
```

## 3. First start

The welcome screen has three steps:

1. **Your Spotify app:** paste your **Client ID** and press **Save**.
2. **Sign in:** press **Sign in to Spotify**. Your browser opens Spotify's
   consent page; press **Agree**, then go back to Spotidwid.
3. **Playback:** press **Set up playback here**. This is a second sign-in, for
   the audio player itself (Spotify only streams full quality to its own client
   identity, so this one uses the same client as Spotify's desktop app).

That's it. Your library, playlists and Home appear, and music plays here at up
to 320 kbps. Until playback is set up, Spotidwid can still control Spotify on
your phone or another device (the devices button in the player bar).

## Optional secrets

Spotidwid never stores secrets in the repository or in `settings.json`. Sign-ins
are kept in Windows Credential Manager. For the two optional secrets, use a
`.env` file (the Soloist API key can also be saved in
[Settings → Sound](#spotify-soloist-optional-playback-engine)): copy
[`.env.example`](.env.example) to `.env` and fill in what you need. Spotidwid looks for `.env` next to `spotidwid.exe`, then in
`%APPDATA%\com.dwidar.spotidwid\`, then in the current folder (the repo folder
when you run from source). `.env` is in `.gitignore`, so it won't be committed.

| Value | `.env` name |
| --- | --- |
| Client ID (instead of the welcome screen) | `SPOTIDWID_CLIENT_ID` |
| Client Secret (optional, not needed) | `SPOTIDWID_CLIENT_SECRET` |
| Soloist API key | `SOLOIST_API_KEY` |

Values you saved in the old Tauri version's Settings are still read from
Credential Manager.

## Spotify Soloist (optional playback engine)

[Spotify Soloist](https://developer.spotify.com/documentation/soloist) is
Spotify's own Spotify Connect player for desktop computers. Spotidwid can use it
instead of its built-in player. Set it up in **Settings → Sound → Playback
engine**:

1. Set **Engine** to **Spotify Soloist**. The rows to set it up appear below.
2. **Get Soloist → Open page** takes you to Spotify for Developers. Download
   Soloist for **Windows x86_64** there and create a **Soloist API key** (the
   account needs Premium). Keep the key private.
3. Next to **soloist.exe location**, press **Browse…** and choose
   `soloist.exe`. (Spotidwid also finds it by itself next to `spotidwid.exe` or
   on your PATH; **Reset** goes back to looking there.)
4. Paste the key into **API key** and press **Save**. It goes to Windows
   Credential Manager, never into `settings.json` or the log, and the field
   empties again. The row then says *Saved in the system keyring*; **Remove**
   deletes it.
5. If you like, change the **Device name**: how Soloist shows up in Spotify
   Connect (**Spotidwid** unless you change it).
6. Press **Start**. The status line says when Soloist is running, and as soon
   as it shows up as a device, what's playing moves to it. From then on
   Spotidwid starts Soloist by itself when it opens (the music waits for you
   to press play).
7. The first time only: open Spotify on your phone, tap the devices button and
   choose the device called **Spotidwid** (or the name you gave it) to pair
   Soloist with your account.

Instead of saving the key in Settings, you can put it in `.env` as
`SOLOIST_API_KEY=...` (see [Optional secrets](#optional-secrets)). Settings
then says the key is read from your `.env` file; a key saved in Settings takes
its place.

With Soloist you don't need **Set up playback here** on the welcome screen.
Spotidwid controls playback through Spotify Connect, so the live waveform,
spectrum, equalizer and queue reordering (which need the built-in player)
aren't available. To switch back, set **Engine** to **Built-in**: Soloist
stops and the built-in player takes over.

## Everyday tips

- **Make it yours:** *Settings → Look* has seven themes, each one click, and
  **Surprise me**, which mixes one. Your own mix is kept. The styles of the
  player bar and of the lyrics are under *Player* and *Lyrics*.
- **Right-click** a song, playlist, album, artist or podcast for everything you
  can do with it.
- **Tray:** turn on *Settings → App → Close to the tray*. Left-click the tray
  icon to bring the window back; right-click for play/pause, next, previous, the
  Winamp player, the pop-out player and quit.
- **Media keys and the Windows media overlay** work out of the box, including
  headset buttons and the lock screen.
- **Pop-out player** (Ctrl Shift P): a small always-on-top window with the
  controls and waveform. The queue and lyrics pull down from it, and you can
  drag songs between it and the main window.
- **Winamp player** (Ctrl M), with classic `.wsz` skins (*Settings → App →
  Winamp skin*).
- **Paste a Spotify link** (open.spotify.com/...) into the search box to open it.
- **Sleep timer:** the moon button in the player bar.
- **Shortcuts:** press **?** anywhere to see them all.

## Troubleshooting

| What you see | What to do |
| --- | --- |
| Browser says *INVALID_CLIENT: Invalid redirect URI* | The Redirect URI in your developer app must be exactly `http://127.0.0.1:8989/login`. Save the app settings after adding it. |
| *User not registered in the Developer Dashboard* or 403 errors | Add the account under **User Management** in your developer app, or sign in with the account that owns the app. |
| *port 8989 is in use* | Another program uses that port. Close it, or restart Windows, then sign in again. |
| Library loads but nothing plays | Press **Set up playback here**, and check the account has Premium. |
| No sound | Check the Windows output device and volume mixer; Spotidwid plays to the default output device. |
| A section such as *New releases* or *Popular* is empty | Spotify closed some Web API features to new developer apps in 2026. Spotidwid hides or works around them (Popular songs come from search instead). |
| Soloist doesn't appear as a device | Pair it once from the Spotify app on your phone (step 7 above). |
| Settings says Soloist is *Not found* | Press **Browse…** next to **soloist.exe location** and choose `soloist.exe`. |
| Spotidwid closes while it starts | Start it again. That start draws without the graphics card, once, and says so. If it keeps happening, update your graphics driver; `spotidwid.old.log` in `%LOCALAPPDATA%\com.dwidar.spotidwid\` holds what the run before logged. |
| It feels slow, or the fan speeds up | *Settings → App → Performance → Low* stops the blur and the moving colours. |
| *Windows protected your PC* | See [Windows warnings](#windows-warnings). |
| The installer says *Spotidwid is running! Click OK to kill it* | Press **OK** and it closes Spotidwid for you, or press **Cancel**, quit Spotidwid from its tray icon (**Quit Spotidwid**) and run the installer again. |

## Starting over

- Sign out: *Settings → App → Sign out*, near the bottom (hold the button).
- Remove saved sign-ins and secrets: in Windows **Credential Manager → Windows
  Credentials**, delete the entries with *Spotidwid* in their name.
- Settings file: `%APPDATA%\com.dwidar.spotidwid\settings.json`
- Audio cache, waveforms and the log: `%LOCALAPPDATA%\com.dwidar.spotidwid\`
- The uninstaller can delete both folders for you.
