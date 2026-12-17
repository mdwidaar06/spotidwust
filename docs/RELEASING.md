# Releasing Spotidwid

Installers for Windows, macOS and Linux are built by GitHub Actions
([`.github/workflows/release.yml`](../.github/workflows/release.yml)) and published as a GitHub
Release. The download links in the README always point to the newest release:

| File | Link |
|---|---|
| Windows installer | `https://github.com/mdwidaar06/spotidwust/releases/latest/download/Spotidwid-Setup-x64.exe` |
| Windows portable | `https://github.com/mdwidaar06/spotidwust/releases/latest/download/Spotidwid-Portable-x64.exe` |
| macOS (universal) | `https://github.com/mdwidaar06/spotidwust/releases/latest/download/Spotidwid-macOS.dmg` |
| Linux AppImage | `https://github.com/mdwidaar06/spotidwust/releases/latest/download/Spotidwid-Linux-x86_64.AppImage` |
| Linux .deb | `https://github.com/mdwidaar06/spotidwust/releases/latest/download/Spotidwid-Linux-amd64.deb` |

Each file has a `.sha256` checksum next to it. `releases/latest` skips drafts and pre-releases.

## Publishing a version

1. Set the new version in [`Cargo.toml`](../Cargo.toml) under `[workspace.package]` (for example
   `version = "0.4.0"`). Commit and push.
2. Tag that commit and push the tag:

   ```sh
   git tag v0.4.0
   git push origin v0.4.0
   ```

3. The **Release** workflow builds every installer, signs them if signing is set up (below), and
   publishes the release with notes generated from the commits. A tag that doesn't match the
   version in `Cargo.toml` stops the build. It's there so the installer and the app's Settings page
   never show different versions.

Pushing a change to `packaging/` or to the workflow on `native-iced` builds the installers
without publishing anything. Get them under **Actions → Release → the run → Artifacts**. You can
also start that build by hand with **Run workflow**.

## Code signing

Without signing, the installers work, but Windows SmartScreen and macOS Gatekeeper warn on first
launch. The README tells people how to get past the warning. Signing turns on by itself once the
secrets below exist. Add them in the repository under **Settings → Secrets and variables →
Actions → New repository secret**. Nothing else needs to change.

### Windows

**Option A: Azure Trusted Signing** (recommended; about US$10 a month; Microsoft checks your
identity first). Create a Trusted Signing account and a certificate profile in the Azure portal,
plus an app registration (service principal) with the *Trusted Signing Certificate Profile Signer*
role, then add:

| Secret | Value |
|---|---|
| `AZURE_TENANT_ID` | Directory (tenant) ID of the app registration |
| `AZURE_CLIENT_ID` | Application (client) ID |
| `AZURE_CLIENT_SECRET` | A client secret of the app registration |
| `AZURE_TRUSTED_SIGNING_ENDPOINT` | The account's endpoint, for example `https://eus.codesigning.azure.net` |
| `AZURE_TRUSTED_SIGNING_ACCOUNT` | The Trusted Signing account name |
| `AZURE_TRUSTED_SIGNING_PROFILE` | The certificate profile name |

**Option B: a code-signing certificate you can export as a `.pfx`.**

| Secret | Value |
|---|---|
| `WINDOWS_CERTIFICATE` | The `.pfx` file, base64-encoded (`base64 -w0 cert.pfx`, or `[Convert]::ToBase64String([IO.File]::ReadAllBytes("cert.pfx"))` in PowerShell) |
| `WINDOWS_CERTIFICATE_PASSWORD` | The `.pfx` password |

Certificates from public CAs issued since June 2023 keep their key on a hardware token or in a
cloud HSM, so most can't be exported as a `.pfx`. For signing in CI, Option A is usually the
practical one. Both options sign the app, the installer and the uninstaller (see
[`packaging/sign-windows.ps1`](../packaging/sign-windows.ps1)). SmartScreen may keep warning
for a while after you start signing, until the app builds up reputation.

### macOS

You need the Apple Developer Program (US$99 a year).

1. In Xcode or on developer.apple.com, create a **Developer ID Application** certificate. Export
   it from Keychain Access as a `.p12` with a password.
2. Create an app-specific password at [account.apple.com](https://account.apple.com) (Sign-In and
   Security → App-Specific Passwords) for notarisation.
3. Add:

| Secret | Value |
|---|---|
| `APPLE_CERTIFICATE` | The `.p12`, base64-encoded (`base64 -i cert.p12`) |
| `APPLE_CERTIFICATE_PASSWORD` | The `.p12` password |
| `APPLE_SIGNING_IDENTITY` | The certificate's name, for example `Developer ID Application: Your Name (TEAMID1234)` |
| `APPLE_ID` | Your Apple Account email |
| `APPLE_PASSWORD` | The app-specific password |
| `APPLE_TEAM_ID` | Your 10-character Team ID |

With these set, the app is signed with the hardened runtime, notarised and stapled, and the DMG
is signed. Without them, the app gets an ad-hoc signature (Apple Silicon needs one to run) and
Gatekeeper asks people to confirm the first launch.

## Building installers locally

```sh
cargo install cargo-packager --locked --version 0.11.8
cargo packager -c packaging/packager.json -f deb,appimage    # Linux
cargo packager -c packaging/packager.json -f nsis            # Windows
bash packaging/package-macos.sh packaging/packager.json      # macOS (for this Mac's chip; CI builds the universal app)
```

The files go to `dist/`. cargo-packager reads every path in `packaging/packager.json` relative to
the `packaging/` folder.
