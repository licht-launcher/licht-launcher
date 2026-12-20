# Releasing Licht Launcher

## Codenames

Each `0.x` release gets the name of a flower, in German, in this order:

| Version | Codename  | Meaning    |
| ------- | --------- | ---------- |
| 0.1     | Lilie     | lily       |
| 0.2     | Iris      | iris       |
| 0.3     | Rose      | rose       |
| 0.4     | Immergrün | periwinkle |
| 0.5     | Anemone   | anemone    |
| 0.6     | Narzisse  | daffodil   |
| 0.7     | Edelweiß  | edelweiss  |

From 0.8 on, the list continues (to be defined together with the project owner).

## Where the codename appears

- GitHub Release title.
- Installer file name (e.g. `Licht-Launcher-0.1.0-Lilie`).
- "About" screen, next to the version.

## Rules

- Commits follow Conventional Commits.
- Releases are produced by CI from a tag (see [Roadmap](../ROADMAP.md), item 10.3).
- Keep the notice "not affiliated with Mojang Studios or Microsoft" in the README and in the release notes.

## Release artifacts

| Platform | Artifact | In-app updates |
| -------- | -------- | -------------- |
| Windows  | `-windows-x64-installer.exe` (installer app, current user) | Yes, through the NSIS setup it installs |
| Windows  | `-windows-x64-setup.exe` (NSIS, current user) | Yes |
| Windows  | `-windows-x64.msi` (WiX, all users) | No, new versions are installed by hand |
| Windows  | `-windows-x64-portable.exe` | No, new versions are downloaded by hand |
| Linux    | `-linux-x64.AppImage` | Yes |
| Linux    | `-linux-x64.deb` | Yes, through the .deb (asks for the admin password) |
| Linux    | `-linux-x64.flatpak` | No, disabled inside the sandbox |

The AppImage is the portable Linux download; the raw Linux binary is not published.

MSI versions must be numeric (`major.minor.patch`, major and minor up to 255,
patch up to 65535); WiX rejects pre-release suffixes such as `0.4.0-beta`. The
release workflow checks this before the quality checks run.

### Windows installer app

`-windows-x64-installer.exe` is the app in `installer/`, built after the launcher
with `LICHT_INSTALLER_PAYLOAD` pointing at that release's `-windows-x64-setup.exe`,
which it embeds and runs silently (see [Development](DEVELOPMENT.md#installer)).
It installs the same per-user NSIS installation, so later versions arrive through
the NSIS entry of the updater manifest; the installer app itself is not part of
the manifest. Keep publishing `-windows-x64-setup.exe`: the updater downloads it.

### Windows portable build

The bundler writes the installer type (NSIS, MSI, AppImage, .deb) only into the
copy of the executable it packages, and the updater installs new versions through
that type. The portable executable is `target/release/licht.exe`, which has no
type; without one the updater would fall back to the NSIS entry and install a
second launcher. A release build without an installer type therefore reports
updates as unavailable (Settings points to GitHub Releases). Development builds
keep the updater.

### Flatpak

`flatpak/app.licht.launcher.yml` repackages the `.deb` from the Linux build on the
GNOME runtime, which provides WebKitGTK 4.1. The release workflow:

1. copies the `.deb` to `flatpak/licht-launcher.deb`;
2. runs `flatpak-builder` and `flatpak build-bundle` to produce the `.flatpak` file.

Inside the sandbox the launcher detects `/.flatpak-info` and reports updates as
managed by Flatpak instead of downloading packages itself. Users install a newer
bundle with `flatpak install --user <file>.flatpak`.

By default Flatpak redirects the app's data directory to `~/.var/app/app.licht.launcher`, so
an installation from the `.deb` or AppImage keeps its own data and instances; the
Flatpak starts empty.

## Updates

Licht uses the Tauri v2 updater with GitHub Releases. Release notes belong in each
GitHub Release. The workflow publishes signed Windows NSIS, Windows MSI, Linux
AppImage and Linux .deb update artifacts, plus the manifest read by the updater.
The manifest lists `windows-x86_64-msi` and `linux-x86_64-deb` entries next to the
generic `windows-x86_64` (NSIS) and `linux-x86_64` (AppImage) ones; the updater
picks the entry matching how the launcher was installed. The .deb update runs
`dpkg -i` through `pkexec` (or a graphical/terminal `sudo` fallback):

```text
https://github.com/licht-launcher/licht-launcher/releases/latest/download/latest.json
```

Updater signatures verify update packages. They are separate from Windows
publisher signing; status and responsibilities live in the
[code signing policy](CODE_SIGNING.md).

### Signing key

The public key is committed in `src-tauri/tauri.conf.json`. Configure these
repository secrets before publishing:

- `TAURI_SIGNING_PRIVATE_KEY`: contents of the key generated with
  `pnpm tauri signer generate`.
- `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: empty for the current key, or the password
  chosen for a protected key.

Never commit or log the private key. Installed applications accept updates signed
for their shipped public key. Key rotation requires an update signed with the old
key that carries the new public key. Losing the private key prevents further
signed updates for those installs; users must reinstall manually.

### User flow

- Windows updates install silently (`installMode: quiet`): the launcher closes,
  the NSIS installer runs without a window and reopens the launcher. Silent
  installs cannot raise a UAC prompt, so the all-users MSI reports updates as
  unavailable and Settings points to GitHub Releases.
- The launcher window shows startup and update progress before the launcher
  itself; no separate window opens. With **Automatic updates** on, release builds
  check for an update there before the launcher opens, then download, verify and
  install it and restart. If the check or download fails, the installed version opens with a
  warning. Development builds only update at startup when asked to.
- **Automatic updates** also checks after the main window opens and every 30 minutes
  while no verified package is waiting to be applied. Available updates download
  in the background; installation always requires **Restart to update**.
- Turning automatic updates off cancels automatic checks/downloads. Manual
  checks and downloads remain available, and verified cached packages are kept.
- Existing preferences migrate conservatively: automatic updates are enabled
  only when both automatic checking and automatic startup installation were on.
- Packages and metadata live in the settings directory's `cache/app-updates`.
  Cache reads verify SHA1 and the Minisign signature using the configured public
  key, including the updater's configured signed-version policy.
- After reopening, a cached package needs an online manifest check before it can
  be installed. Matching versions and signatures reuse the package instead of
  downloading it again. Packages for an already installed version are removed.
- Settings and the title bar provide explicit update actions. Before installing,
  downloads are suspended. Windows drains launcher services in the updater's
  exit callback; Linux uses the normal restart/shutdown path after installation.
- **Later** dismisses the ready notification without deleting the package or
  changing preferences. With **Automatic updates** off, reopening the app never
  installs automatically.
- Failures leave the installed launcher available and expose a retry in Updates.
  An unsuccessful installation attempt still requires another explicit action.
