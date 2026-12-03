<p align="center">
  <img src="branding/emobie-icon-transparent.png" alt="emobie" width="128" height="128" />
</p>

<h1 align="center">emobie</h1>

[![ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/U5R225QZH3)

<p align="center">
  <strong>Compact Linux-first emoji palette for content creators</strong>
</p>

<p align="center">
  Browse the full Unicode set · search · copy · pin · tray · global hotkey
</p>

<p align="center">
  <a href="https://github.com/asafelobotomy/emobie/releases/latest"><img src="https://img.shields.io/github/v/release/asafelobotomy/emobie?style=flat-square&label=release&color=1a6b5a" alt="Latest release" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-3dba9a?style=flat-square" alt="MIT License" /></a>
  <a href="https://github.com/asafelobotomy/emobie/releases"><img src="https://img.shields.io/badge/platform-Linux-1a6b5a?style=flat-square" alt="Linux" /></a>
  <a href="https://github.com/asafelobotomy/emobie/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/asafelobotomy/emobie/ci.yml?branch=main&style=flat-square&label=CI" alt="CI" /></a>
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#features">Features</a> ·
  <a href="#develop">Develop</a> ·
  <a href="#build--package">Build</a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>

---

## Install

emobie is packaged for Arch Linux (and CachyOS, Manjaro) on the AUR, the only install route:
[`emobie`](https://aur.archlinux.org/packages/emobie), for example `paru -S emobie`; pacman then
updates it. On uQ, Bindle installs it for you. See [`docs/LINUX.md`](docs/LINUX.md).

App ID: `io.github.asafelobotomy.emobie`

Linux tray, pin, startup, and SELinux notes: [`docs/LINUX.md`](docs/LINUX.md).

---

## Features

| | |
|---|---|
| **Catalog** | Full Unicode emoji set via emojibase, with categories and search (name, tags, shortcodes) |
| **Favorites & recents** | Right-click to favorite; recent history with configurable size |
| **Macros** | Custom trigger → expansion cards (+ to add), optional favorited-emoji shortcodes/emoticons, per-macro hotkeys, YAML import/export; deleted macros can be restored. `emobie macro …` from the command line |
| **Updates** | Optional startup check for a new release; pacman (the AUR package) installs it |
| **Copy** | One-click clipboard copy; optional auto-paste when the host input helper is available |
| **Font style** | Type text and copy it in one of 30 Unicode look-alike styles (bold, script, fraktur, circled, small caps, upside down…); the same styles can be set on a macro |
| **Expand** | Opt-in as-you-type text expansion: type a trigger anywhere to replace it (one admin prompt for keyboard access — see [docs/MACROS.md](docs/MACROS.md)) |
| **Summon** | Global hotkey (default `Ctrl+Shift+Space`; letters/numbers need a modifier) and system tray |
| **Layout** | Resize freely — horizontal, square, or vertical; frameless by default (optional title bar in Settings) |
| **Pin** | Always-on-top from the toolbar or tray (X11, Plasma Wayland, and GNOME Wayland after a one-time shortcut setup in Settings; other Wayland compositors may ignore) |
| **Look** | Light / dark / system theme, emoji size, and skin tone defaults |
| **Sort** | Default order, name, type, first used, or number of uses |
| **uQ** | On the [uQ](https://github.com/asafelobotomy/uq) desktop: type `:` in look=see>do_ to search emoji (favourites and recents first; Enter copies, Shift+Enter types), emobie follows uQ's theme, and Settings → Apps has an Emoji and macros page — see [uq/README.md](uq/README.md) |

**Tray:** left-click shows emobie · right-click for Show / Hide / Pin / Quit  
**Close:** hides to tray — quit from Settings or the tray menu

---

## Develop

**Prerequisites**

- Node.js 22.6+ (`npm test` uses `--experimental-strip-types`)
- Rust (stable)

Debian / Ubuntu:

```bash
sudo apt update
sudo apt install -y \
  libwebkit2gtk-4.1-dev \
  libayatana-appindicator3-dev \
  librsvg2-dev \
  patchelf \
  build-essential \
  curl wget file \
  libssl-dev \
  libxdo-dev
```

Fedora:

```bash
sudo dnf install \
  webkit2gtk4.1-devel \
  libayatana-appindicator-gtk3-devel \
  librsvg2-devel \
  openssl-devel
```

**Run**

```bash
npm install
npm run tauri dev
```

```bash
npm test          # unit smoke tests
npm run build     # frontend typecheck + Vite build
npm run test:provider   # emobie-provider (uQ launcher), incl. a private D-Bus test
```

**Emoji data.** `src/data/emoji.json` is generated from emojibase by
`npm run emoji:build` and committed; the app imports it and packages install it
as `/usr/share/emobie/emoji.json` for `emobie-provider`. After bumping
`emojibase-data` or editing `src/data/extraEmoticons.ts`, run `npm run emoji:build`
(CI's `npm run emoji:check` fails on a stale file).

**uq-tokens.** `src/vendor/uq-tokens/` is vendored from uQ's `web/uq-tokens`
(`uq-tokens.js` unchanged; `uq-tokens.css` holds emobie's palette as fallbacks).
To update, copy the new `uq-tokens.js` over it and update its pin in
`uq/native.toml` (`scripts/check-uq-native.sh --sync ../uq`).

---

## Build & package

The AUR package builds from source (`npm run tauri build -- --no-bundle`, then the helpers);
see [`packaging/aur/emobie/PKGBUILD`](packaging/aur/emobie/PKGBUILD). For a local test build:

```bash
cd packaging/aur/emobie && makepkg -si
```

---

## Releases

Tags matching `vX.Y.Z` run GitHub Actions to publish a release with notes from [`CHANGELOG.md`](CHANGELOG.md) and the AUR files (`aur` artifact).

```bash
# Keep package.json, Cargo.toml, and tauri.conf.json versions in sync
git tag v0.6.10
git push origin v0.6.10
```

Or run the **Release** workflow from the Actions tab.

---

## Notes

- Global shortcuts and tray icons can differ on Wayland vs X11 depending on your compositor. On **GNOME**, install an AppIndicator / KStatusNotifierItem extension for the tray ([details](docs/LINUX.md)).
- Optional **auto-paste** injects a Ctrl+V via host `emobie-inputd` (see [docs/MACROS.md](docs/MACROS.md)); **Expand as you type** additionally reads the keyboard while on. Clipboard copy always works without the helper. Diagnose setup with `npm run verify:expand`.
- Preferences live under `~/.local/share/io.github.asafelobotomy.emobie/…` (older builds used
  `com.emobie.app`), with a durable mirror at `~/.local/share/emobie/preferences.json`.
- Under **uQ**, Super+. opens uQ's emoji search, so emobie's own summon hotkey stays off
  (emobie checks for `org.uq.Desktop1` on the session bus when it starts; macro hotkeys still
  work). emobie's look follows uQ's theme while Settings → Theme is "System".
- Pin is reliable on X11 and Plasma Wayland. On GNOME Wayland it needs a one-time shortcut
  setup (Settings → "Set up GNOME pin shortcut") since Mutter has no external always-on-top
  API — emobie binds GNOME's own unused `toggle-above` keybinding instead. Other Wayland
  compositors may still ignore pin.

---

## License

[MIT](LICENSE) © aSafeLobotomy
