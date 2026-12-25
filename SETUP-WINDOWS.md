# Setting up Spotidwid

It takes about five minutes, once. You need **Spotify Premium** (Spotify only lets Premium accounts play in other
players) and Windows 10 or 11, a Mac with macOS 11 or later, or Linux. The steps are the same on all of them; the
installing part below is for Windows.

## 1. Get your free key from Spotify

Spotify wants everyone who uses a player like this one to have a key of their own, a "developer app".

1. Go to <https://developer.spotify.com/dashboard> and sign in with your Spotify account.
2. Click **Create app**. Any name and description will do, for example "Spotidwid for me".
3. Under **Redirect URIs** type exactly this and click **Add**:

   ```
   http://127.0.0.1:8989/login
   ```

   It has to be `127.0.0.1`, not `localhost`, without a slash at the end.
4. Tick **Web API**, agree to Spotify's terms, and click **Save**.
5. Open the app's **Settings** and copy the **Client ID**: 32 letters and numbers. You don't need the Client Secret.

The key works for you, and for up to 5 people you add under **User Management** in the dashboard. They need Premium too.

## 2. Install Spotidwid

1. Download **[Spotidwid-Setup-x64.exe](https://github.com/mdwidaar06/spotidwust/releases/latest/download/Spotidwid-Setup-x64.exe)**
   and open it. The link always gives the newest version.
2. If Windows says *Windows protected your PC*, click **More info**, then **Run anyway**. [Why?](#windows-warnings)
3. Follow the installer. It doesn't need administrator rights.

**Without installing:** download
**[Spotidwid-Portable-x64.exe](https://github.com/mdwidaar06/spotidwust/releases/latest/download/Spotidwid-Portable-x64.exe)**,
put it in any folder and open it. It uses the same settings as the installed one.

**Updating:** Spotidwid can look for new versions by itself, or when you click **Check for updates** in *Settings → App*.
It downloads a new one while you listen; then click **Update ready** at the top and **Restart to update**.
You can also just run the newest installer. Your settings stay.

**Removing it:** *Settings → Apps → Installed apps* in Windows. It asks whether to delete your settings and the cache too.

## 3. The first start

The welcome screen has three steps:

1. **Your key:** paste the Client ID and click **Save**.
2. **Sign in:** click **Sign in to Spotify**. Your browser opens; click **Agree**, then go back to Spotidwid.
3. **Playback:** click **Set up playback here**. This is a second sign-in, for the part that plays the music.

That's it. Without the third step, Spotidwid still controls Spotify on your phone and other devices.

## Windows warnings

Windows warns about programs it hasn't seen on many computers yet, and louder when they aren't signed. Spotidwid isn't
signed yet, because that needs a certificate that costs money. Installing a new version from inside Spotidwid avoids the
warning.

To be sure that the file is ours, compare its checksum. In PowerShell:

```powershell
Get-FileHash .\Spotidwid-Setup-x64.exe -Algorithm SHA256
```

It has to be the same as in `Spotidwid-Setup-x64.exe.sha256` on the
[Releases page](https://github.com/mdwidaar06/spotidwust/releases/latest).

If your antivirus deletes the file, check that first, then report it to the maker of the antivirus as a false alarm, and
please [tell us](https://github.com/mdwidaar06/spotidwust/issues).

## If something goes wrong

| What you see | What to do |
| --- | --- |
| The browser says *INVALID_CLIENT: Invalid redirect URI* | The Redirect URI in your developer app must be exactly `http://127.0.0.1:8989/login`. Save the app after adding it. |
| *User not registered in the Developer Dashboard*, or error 403 | Add the account under **User Management** in your developer app, or sign in with the account that owns the app. |
| *port 8989 is in use* | Another program uses it. Close that, or restart the computer, then sign in again. |
| The library is there but nothing plays | Click **Set up playback here**, and check that the account has Premium. |
| *Spotify won't let the built-in player play this* | Spotify refuses its songs to players like this one on some accounts, mostly newer ones. Nothing is wrong with your sign-in. Use [Spotify Soloist](#spotify-soloist-optional). |
| No sound | Look at the output device and the volume mixer. Spotidwid plays on the computer's default device. |
| A section such as *Popular* is empty | Spotify has closed some things to new developer apps. Spotidwid hides them or finds another way. |
| It feels slow, or the fan speeds up | *Settings → App → Performance → Low*, or fewer pictures a second in *Settings → Visualisers*. |
| Spotidwid closes while it starts | Start it again: that start draws without the graphics card, once, and tells you. If it keeps happening, update your graphics driver. |
| The installer says *Spotidwid is running* | Click **OK** and it closes it for you. |

Nothing there helps? [Write to us](https://github.com/mdwidaar06/spotidwust/issues) and add `spotidwid.log` from
`%LOCALAPPDATA%\com.dwidar.spotidwid`.

## Starting over

- **Sign out:** *Settings → App*, hold the button.
- **Saved sign-ins:** in Windows' **Credential Manager → Windows Credentials**, delete what has *Spotidwid* in its name.
- **Settings:** `%APPDATA%\com.dwidar.spotidwid\settings.json`
- **Cache, waveforms and the log:** `%LOCALAPPDATA%\com.dwidar.spotidwid`

## Spotify Soloist (optional)

[Soloist](https://developer.spotify.com/documentation/soloist) is Spotify's own player without a window. Spotidwid can
play through it instead of its built-in player. It can do lossless, and it also plays on accounts where Spotify refuses
its songs to the built-in player. Volume, seeking, skipping, shuffle, repeat, the queue, the waveform and the visualisers
work as with the built-in player. The equalizer doesn't. To move songs in the queue or take them out, Spotidwid also needs
its own connection to Spotify (**Allow** in the settings). It needs Spotify Premium.

Spotidwid sets it up with you, once:

1. In *Settings → Sound → Playback engine*, set **Engine** to **Spotify Soloist**. (A new Spotidwid asks by itself.)
2. Click **Open Spotify's Soloist page**, copy your key there, paste it into Spotidwid and click **Download Soloist**.
   Your computer's own password store keeps the key. Spotidwid downloads Soloist straight from Spotify.
3. Open the Spotify app **on this computer**, on the same account, and play a song. Click its devices button and choose
   the name Spotidwid shows you, such as **Spotidwid (1a2b)**.

From then on Spotidwid starts Soloist and connects to it by itself, each time. It also keeps it up to date.

**It isn't in the list, or it's "unavailable"?**

- Use the Spotify app on this computer for the first time, not the phone. On a phone the Windows firewall often gets in
  the way. *Soloist isn't in the list* in the setup has a button that lets your own network reach Soloist.
- Spotify, Spotidwid and the key have to be on the same Premium account.
- Turn off a VPN for that moment. Close the Spotify app and open it again.
- An old **Spotidwid** in the list, without letters and numbers after it, is one from before 0.7.6. Don't choose that one.

To go back, set **Engine** to **Built-in**.

## Keys in a file (optional)

If you'd rather keep keys in a file than type them into Spotidwid, copy [`.env.example`](.env.example) to `.env`, fill in
what you need, and put it next to `spotidwid.exe` or in `%APPDATA%\com.dwidar.spotidwid`.

| Name | What it is |
| --- | --- |
| `SPOTIDWID_CLIENT_ID` | The Client ID, instead of pasting it on the welcome screen |
| `SPOTIDWID_CLIENT_SECRET` | The Client Secret. Spotidwid works without it |
| `SOLOIST_API_KEY` | The Soloist API key |

Keep that file to yourself. Spotidwid never writes keys into its settings or its log.
