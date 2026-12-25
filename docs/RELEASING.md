# Releasing Spotidwid

Installers for Windows, macOS and Linux are built by GitHub Actions
([`.github/workflows/release.yml`](../.github/workflows/release.yml)) and published as a GitHub
Release. The download links in the README always point to the newest release:

| File | Link |
|---|---|
| Windows installer | `https://github.com/mdwidaar06/spotidwust/releases/latest/download/Spotidwid-Setup-x64.exe` |
| Windows portable | `https://github.com/mdwidaar06/spotidwust/releases/latest/download/Spotidwid-Portable-x64.exe` |
| macOS (universal) | `https://github.com/mdwidaar06/spotidwust/releases/download/v0.7.12/Spotidwid-macOS.dmg` (joins each release later than the others, see below: raise the version in the README's two links once it has) |
| Linux AppImage | `https://github.com/mdwidaar06/spotidwust/releases/latest/download/Spotidwid-Linux-x86_64.AppImage` |
| Linux .deb | `https://github.com/mdwidaar06/spotidwust/releases/latest/download/Spotidwid-Linux-amd64.deb` |

Each file has a `.sha256` checksum next to it. `releases/latest` skips drafts and pre-releases.

## Publishing a version

1. Raise the version in [`Cargo.toml`](../Cargo.toml) under `[workspace.package]`: the last
   number for fixes (`0.3.1`), the middle one for new features (`0.4.0`).
2. Add a section for it at the top of [`CHANGELOG.md`](../CHANGELOG.md), headed
   `## [0.4.0] - <date>`. It becomes the release notes.
3. Commit and push to `native-iced`.

The **Release** workflow sees a version that has no tag yet. It builds every installer, signs them
if signing is set up (below), creates the tag `v0.4.0` on that commit and publishes the release:
the download table, that version's changelog section, then a list of the changes. A push that
doesn't raise the version publishes nothing.

The Mac's disk image comes from the **Mac** workflow, so that Windows and Linux don't wait for
GitHub's Macs. It builds the image, tries it on an Apple chip and an Intel one, and adds it to the
release when all went well.

Push nothing else until the release is out: GitHub refuses to make the tag when the commit isn't
the newest on the branch any more and workflow files changed since the last release.

Pushing a tag like `v0.4.0` by hand does the same. A tag that doesn't match the version in
`Cargo.toml` stops the build, so the installer and the app's Settings page never show different
versions.

Pushing a change to `packaging/` or to the workflow on `native-iced` (without a new version)
builds the installers without publishing anything. Get them under **Actions → Release → the run →
Artifacts**. You can also start that build by hand with **Run workflow**.

## Code signing

Without signing, the installers work, but Windows SmartScreen says *Unknown publisher* and macOS
Gatekeeper asks people to confirm the first launch. Signing turns on by itself once the secrets
below exist. Add them in the repository under **Settings → Secrets and variables → Actions → New
repository secret**. Nothing else needs to change. Secrets never go in the repository.

**What signing does and doesn't do on Windows.** A signature names you as the publisher and
proves the file hasn't been changed. It doesn't buy instant trust: SmartScreen can still show
*Windows protected your PC* (with your name on it) for a newly signed app until enough people have
installed it. Reputation builds up on the signing identity, so keep signing every release with the
same one. EV certificates no longer skip this either. The only way to have no warning from day
one is the Microsoft Store (below).

### Windows

**Option A: Azure Artifact Signing** (formerly Trusted Signing; Basic is about US$9.99 a month for
5,000 signatures). Microsoft checks your identity first: as an individual, your legal name and
address must match a government ID, and that name goes in the certificate. Individuals can sign up
only in the USA and Canada; organisations in more countries. Create an Artifact Signing account and
a certificate profile in the Azure portal, plus an app registration (service principal) with the
*Certificate Profile Signer* role (its full name starts with *Trusted Signing* or *Artifact
Signing*, depending on when you look), then add:

| Secret | Value |
|---|---|
| `AZURE_TENANT_ID` | Directory (tenant) ID of the app registration |
| `AZURE_CLIENT_ID` | Application (client) ID |
| `AZURE_CLIENT_SECRET` | A client secret of the app registration |
| `AZURE_TRUSTED_SIGNING_ENDPOINT` | The account's endpoint, for example `https://eus.codesigning.azure.net` |
| `AZURE_TRUSTED_SIGNING_ACCOUNT` | The signing account name |
| `AZURE_TRUSTED_SIGNING_PROFILE` | The certificate profile name |

The secret names still say *Trusted Signing*; that's fine. This path uses `trusted-signing-cli`
and hasn't been tried against a real account yet. The first release with it will show whether it
works (the workflow fails loudly if a file isn't validly signed).

**Option B: a code-signing certificate you can export as a `.pfx`.**

| Secret | Value |
|---|---|
| `WINDOWS_CERTIFICATE` | The `.pfx` file, base64-encoded (`base64 -w0 cert.pfx`, or `[Convert]::ToBase64String([IO.File]::ReadAllBytes("cert.pfx"))` in PowerShell) |
| `WINDOWS_CERTIFICATE_PASSWORD` | The `.pfx` password |

Certificates from public CAs issued since June 2023 keep their key on a hardware token or in a
cloud HSM, so most can't be exported as a `.pfx`. CAs' cloud signing services (for example
SSL.com eSigner or Certum SimplySign) each need their own signing tool; ask and the workflow can
be taught one.

**Option C: SignPath Foundation** (free for open-source projects under an OSI-approved licence;
Spotidwid's MIT licence qualifies). You apply, and they decide; small projects are sometimes
turned down. The certificate is issued to SignPath Foundation, so Windows names *SignPath
Foundation* as the publisher, not you. Signing then runs through SignPath's GitHub action, which
needs a small workflow change.

**Option D: the Microsoft Store.** An individual developer account is free. Store installs show no
SmartScreen warning at all, because the Store signs MSIX packages itself. The Store also accepts
`.exe` installers, but only ones already signed with a certificate from a trusted CA, so that
doesn't avoid buying one. Making an MSIX package would be new work; cargo-packager doesn't make
one.

All the options above sign the app, the uninstaller and the installer (see
[`packaging/sign-windows.ps1`](../packaging/sign-windows.ps1)).

#### Checking that signing works, without a certificate

**Actions → Release → Run workflow**, tick **Test signing**, and run it. The Windows build then
signs everything with a throwaway certificate that only that GitHub machine trusts, and the
**Check the Windows installer** step prints each file's signature. Those artifacts are named
`Spotidwid-Windows-test-signed`; nothing is published, and a tag build never uses the throwaway
certificate.

Every Windows build, signed or not, also installs the setup silently, checks the installed files,
the Start menu shortcut and the program's version details, checks the signatures when signing is
set up, and uninstalls again. A release can't go out with an installer that doesn't install, or
with an unsigned file once signing is set up.

#### Signing on your own PC

With a `.pfx` file, set `WINDOWS_CERTIFICATE_FILE` to its path and `WINDOWS_CERTIFICATE_PASSWORD`
to its password, and add a sign command to `packaging/packager.json` (use the full path to the
script):

```json
"windows": { "signCommand": "pwsh -NoProfile -File C:/path/to/spotidwust/packaging/sign-windows.ps1 %1" }
```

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
