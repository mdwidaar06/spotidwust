# Setting up Spotidwid on Windows

This takes about 15 minutes the first time (most of it is waiting for downloads
and the first build). You need:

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
for desktop apps and works without one. If you want to use it anyway, see
"Optional secrets" below.

**Other people:** an app in Spotify's personal (development) tier only works for
you and up to 5 people you add under **User Management** in the dashboard (their
name and the email of their Spotify account). Each of them needs Premium.

## 2. Install Spotidwid

### Option A: download the installer (no tools needed)

1. Open <https://github.com/mdwidaar06/Spotidwid/actions> (you must be signed in
   to GitHub).
2. Click the newest **Windows build** run with a green tick.
3. At the bottom, under **Artifacts**, download **Spotidwid-Windows-installer**.
4. Unzip it and run `Spotidwid_..._x64-setup.exe` (or the `.msi`).
5. Windows SmartScreen may say "Windows protected your PC" because the
   installer isn't code-signed. Click **More info → Run anyway**.

### Option B: build it yourself

Open **PowerShell** and install the tools with winget (each line can take a few
minutes; accept any prompts):

```powershell
winget install --id Git.Git -e
winget install --id OpenJS.NodeJS.LTS -e
winget install --id Rustlang.Rustup -e
winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```

Close PowerShell and open a new one so it picks up the new tools, then:

```powershell
rustup default stable-msvc
git clone https://github.com/mdwidaar06/Spotidwid.git
cd Spotidwid
npm ci
npm run tauri dev      # runs Spotidwid with live reload
```

To make an installer instead:

```powershell
npm run tauri build    # installer in src-tauri\target\release\bundle\nsis\
```

The first build compiles librespot and the Rust core and takes 5-10 minutes;
later builds take seconds. Or run `scripts\setup-windows.ps1`, which does all of
the above and stops with a clear message if something is missing.

WebView2 (what draws the interface) is already part of Windows 10 and 11. If it
is missing, the installer downloads it.

## 3. First start

1. Paste your **Client ID** on the welcome screen and press **Sign in with
   Spotify**. Your browser opens Spotify's consent page; press **Agree**, then
   go back to Spotidwid.
2. To play music on this computer, open **Settings → Spotify account** and press
   **Set up playback**. This is a second sign-in, for the audio player itself
   (Spotify only streams full quality to its own client identity, so this one
   uses the same client as Spotify's desktop app).
3. Done. Your library, playlists and Home appear, and music plays here at up to
   320 kbps.

Until playback is set up, Spotidwid can still control Spotify on your phone or
another device (the devices button in the player bar).

## Optional secrets

Spotidwid never stores secrets in the repository or in `settings.json`. You can
give them to it in either of two ways:

- **In Settings** (recommended). They're saved in Windows Credential Manager
  under "Spotidwid" and are never shown again.
- **In a `.env` file.** Copy `.env.example` to `.env` and fill in what you
  need. Spotidwid looks for `.env` next to `Spotidwid.exe`, then in
  `%APPDATA%\com.dwidar.spotidwid\`, then in the current folder (the repo folder
  when you run from source). `.env` is in `.gitignore`, so it won't be
  committed.

| Value | `.env` name | Settings |
| --- | --- | --- |
| Client ID | `SPOTIDWID_CLIENT_ID` | Spotify account |
| Client Secret (optional) | `SPOTIDWID_CLIENT_SECRET` | Spotify account → Client Secret |
| Soloist API key | `SOLOIST_API_KEY` | Playback engine |

A value saved in Settings wins over the same value in `.env`.

## Spotify Soloist (optional playback engine)

[Spotify Soloist](https://developer.spotify.com/documentation/soloist) is
Spotify's own Spotify Connect player for desktop computers. Spotidwid can use it
instead of its built-in player:

1. In the Spotify developer dashboard, download Soloist for **Windows x86_64**
   and create a **Soloist API key** (the account needs Premium). Keep the key
   private.
2. Put `soloist.exe` next to `Spotidwid.exe`, or anywhere and choose it in
   **Settings → Playback engine → soloist.exe**.
3. In **Settings → Playback engine** choose **Spotify Soloist**, paste the API
   key and press **Save**, then **Start Soloist**.
4. The first time only: open Spotify on your phone, tap the devices button and
   choose the device called **Spotidwid** (or the name you picked) to pair
   Soloist with your account. After that Spotidwid starts Soloist and switches
   to it on its own.

With Soloist, Spotidwid controls playback through Spotify Connect, so the live
waveform, spectrum and queue reordering (which need the built-in player) aren't
available. Switch back to **Built-in player** any time.

## Everyday tips

- **Tray:** turn on *Settings → Behaviour → Close button keeps Spotidwid
  playing in the tray*. Left-click the tray icon to bring the window back;
  right-click for play/pause, next, previous, mini player and quit.
- **Media keys and the Windows media overlay** work out of the box, including
  headset buttons and the lock screen.
- **Paste a Spotify link** (open.spotify.com/...) into the search box to open it.
- **Sleep timer:** the moon button in the player bar.
- **Shortcuts:** listed in Settings, and in the README.

## Troubleshooting

| What you see | What to do |
| --- | --- |
| Browser says *INVALID_CLIENT: Invalid redirect URI* | The Redirect URI in your developer app must be exactly `http://127.0.0.1:8989/login`. Save the app settings after adding it. |
| *User not registered in the Developer Dashboard* or 403 errors | Add the account under **User Management** in your developer app, or sign in with the account that owns the app. |
| *port 8989 is in use* | Another program uses that port. Close it, or restart Windows, then sign in again. |
| Library loads but nothing plays | Press **Set up playback** in Settings, and check the account has Premium. |
| No sound | Check the Windows output device and volume mixer; Spotidwid plays to the default output device. Then *Settings → Audio → Apply audio changes*. |
| A section such as *New releases* or *Popular* is empty | Spotify closed some Web API features to new developer apps in 2026. Spotidwid hides or works around them (Popular songs come from search instead). |
| Soloist doesn't appear as a device | Check the log under *Settings → Playback engine*. Pair it once from the Spotify app on your phone (step 4 above). |
| SmartScreen blocks the installer | **More info → Run anyway** (the installer isn't code-signed). |

## Starting over

- Sign out: *Settings → Spotify account → Sign out of everything*.
- Remove saved secrets: the **Remove** buttons in Settings, or delete the
  "Spotidwid" entries in Windows **Credential Manager → Windows Credentials**.
- Settings file: `%APPDATA%\com.dwidar.spotidwid\settings.json`
- Audio cache and waveforms: `%LOCALAPPDATA%\com.dwidar.spotidwid\` (or
  *Settings → Storage → Clear*).
