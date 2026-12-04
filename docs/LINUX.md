# Linux distros, desktops, and permissions

How emobie behaves across popular Linux packaging formats and desktop
environments. Companion to [`MACROS.md`](MACROS.md) (input helper).

## Install

emobie is installed from the AUR: [`emobie-bin`](https://aur.archlinux.org/packages/emobie-bin)
(prebuilt) or [`emobie`](https://aur.archlinux.org/packages/emobie) (built from source), on
Arch, Manjaro, CachyOS and other Arch-based systems. The package carries the input helper, its
udev rules and its polkit policy; Expand asks for access through polkit. On uQ, Bindle installs
it for you. There are no `.deb`, `.rpm`, AppImage or Flatpak builds; on another distribution,
build it from source (see the [README](../README.md)).

The AUR package's PKGBUILD is [`packaging/aur/emobie/PKGBUILD`](../packaging/aur/emobie/PKGBUILD);
each release fills in its version and checksum. A pacman install is updated by pacman, so
emobie's own updater only tells you a new version exists.

## Desktop environments

### Tray / taskbar

emobie uses **StatusNotifierItem** (`ksni`) on Linux.

| Desktop | What you need |
|---------|----------------|
| **KDE Plasma** | Built-in StatusNotifier — works out of the box |
| **Cinnamon / Mint** | Enable the **System Tray** applet; Mint uses `xapp-sn-watcher` |
| **GNOME** | Install an **AppIndicator / KStatusNotifierItem** Shell extension (e.g. [AppIndicator and KStatusNotifierItem Support](https://extensions.gnome.org/extension/615/appindicator-support/)). Without it, tray may fail and close will quit instead of hide |
| **XFCE / MATE** | Enable a StatusNotifier / AppIndicator panel plugin |
| **COSMIC / Hyprland / Sway** | Untested — tray and global hotkeys may be limited |

Settings shows a hint when the tray fails to start.

### Pin (always-on-top)

| Session | Behavior |
|---------|----------|
| **X11** (any DE) | GTK keep-above — reliable |
| **Plasma Wayland** | KWin `keepAbove` via a KWin script loaded over D-Bus (no `qdbus` needed) |
| **Other Wayland** (GNOME, etc.) | Compositor may ignore pin; Settings warns when pin is limited |

### Launch on startup

| Install | Mechanism |
|---------|-----------|
| The AUR package, or built from source | Writes `~/.config/autostart/emobie.desktop` |

### Global hotkeys

Summon and macro hotkeys use the Tauri global-shortcut plugin. Behavior depends
on the compositor; some Wayland sessions restrict global shortcuts.

## Permissions (expand / auto-paste)

Text expansion needs three layers on every distro:

| Layer | What | How |
|-------|------|-----|
| **Helper daemon** | `emobie-inputd` on the **host** (same user as the desktop session) | In the AUR package; a copy built from source installs it for your user on first Expand |
| **Keyboard read** | Open `/dev/input/event*` — **only for Expand as you type**, and only while it is on | Opt-in Grant installs `98-emobie-keyboard-read.rules`: a read ACL for group `emobie-input` on keyboards and pointers (device groups unchanged). **Remove keyboard access** undoes it. Needs `acl` |
| **Text inject** | Erase trigger + insert expansion into the focused app | **`/dev/uinput`** via the same Grant (required on Wayland/Plasma — Enigo virtual-keyboard is often unavailable); short ASCII types as keys; rich text uses clipboard (`wl-copy` / arboard) + paste chords; X11 can fall back to Enigo |

Grant’s udev rule sets `GROUP=emobie-input MODE=0660` on `/dev/uinput` and applies a session
`setfacl` so Expand works without logout. Every build ships the same
rules template; only Grant installs it into `/etc/udev/rules.d/`.

**Verify your setup** (from a desktop terminal):

```bash
bash scripts/verify-expand-setup.sh
```

### Distro packages

| Distro | `acl` (setfacl) | Notes |
|--------|-----------------|-------|
| Ubuntu / Debian / Mint | `pkexec apt-get install acl` | Usually preinstalled |
| Fedora / RHEL | `pkexec dnf install acl` | See SELinux below |
| openSUSE | `pkexec zypper install acl` | |
| Arch / CachyOS | `pkexec pacman -S acl` | Expand auto-installs host helper |

### Grant (Polkit) paths

| Install | pkexec target |
|---------|---------------|
| The AUR package | `/usr/share/emobie/setup-input-access.sh` |
| Built from source (user helper) | `/usr/local/share/emobie/setup-input-access.sh` (created on first Grant) |
| Fallback | `pkexec /usr/local/share/emobie/setup-input-access.sh` |

1. **systemd --user** runs `emobie-inputd` (same user as the session — never root)
2. **udev** + group `emobie-input` (and optional **setfacl**) grant `/dev/uinput` write; the opt-in read rule adds `/dev/input` read for Expand as you type
3. **Polkit** prompts once for `setup-input-access.sh`

Expand treats access as ready only when **both** are true:

- the helper can open a keyboard now (`can_listen`, may use a session ACL), **and**
- permanent config exists: group `emobie-input` in `/etc/group`,
  `/etc/udev/rules.d/99-emobie-input.rules` **and**
  `/etc/udev/rules.d/98-emobie-keyboard-read.rules` (all matching this build)

On Wayland, inject also needs a writable `/dev/uinput` (same Grant). Without it the helper
reports `can_inject=false` even if a compositor socket exists — Enigo alone cannot reach
native Wayland apps such as Cursor or many Plasma clients. Rich expansions use the
clipboard; install **`wl-clipboard`** (`wl-copy` / `wl-paste`) when possible. Clipboard
restore after paste is **off by default** in Settings (avoids Plasma restore races).

If listen works but the group/udev files are missing (common after a partial Grant,
orphaned GID, or ACL-only session), emobie re-runs Grant instead of skipping it.
A source build's Grant stages the setup script **and** the udev/polkit/SELinux siblings under
`/usr/local/share/emobie/` so Polkit always has the assets it needs. The staged files
are the exact bytes embedded in the emobie binary — never copies taken from
`~/.local/share/emobie` — and the root script refuses to run
unless it and its directory are root-owned.

### SELinux (Fedora / RHEL)

On a system with SELinux (emobie built from source there), if Expand/Grant fails with
permission errors after a successful Polkit prompt:

```bash
# Confirm the helper can open input nodes after Grant + restart
systemctl --user status emobie-inputd.service
ls -la /dev/input/event* | head
# Optional: temporary permissive check while debugging (revert afterward)
# pkexec --keep-cwd setenforce 0
```

Report AVC denials with `ausearch -m avc -ts recent | grep emobie` and open an
issue if SELinux blocks the helper. Session `setfacl` usually avoids needing a
logout even when group membership is delayed. See `packaging/selinux/README.md`.

## Tray / taskbar icons

On Wayland, the compositor matches the window **app id** to a `.desktop` file
basename. emobie sets the GTK app id to `io.github.asafelobotomy.emobie` (the same as
`Icon=` / `StartupWMClass=` in the desktop entry). If you
see a generic Wayland “W” icon after a local install, refresh icons and relaunch:

```bash
npm run icons:user
# or after a release build:
# bash scripts/install-user-icons.sh
update-desktop-database ~/.local/share/applications
gtk-update-icon-cache -f -t ~/.local/share/icons/hicolor
```

Quit and restart emobie after installing icons so Plasma picks up the new app id.

## Updates

With **Check for updates on startup** enabled, Settings shows a banner when a
newer [GitHub Release](https://github.com/asafelobotomy/emobie/releases) exists. The banner
only tells you: emobie never installs an update itself. The AUR package is updated by pacman
(`bindleup`, or your AUR helper); a copy built from source is updated by building the new
version.

Favorites, recents, and custom macros are stored in the app preference file and
mirrored to `~/.local/share/emobie/preferences.json` so they survive updates. On startup the active store is
authoritative for every list it already has (so deletions stick); the other
copies only fill in what it lacks, e.g. on a fresh install.

## CachyOS notes

CachyOS is Arch-based. Typical setup:

1. Install `emobie-bin` (or `emobie`) from the AUR
2. Enable **Expand** in Settings and grant access when asked
3. On **Plasma** (common default): pin + tray + Grant are on the supported path.
   Optional `pacman -S wl-clipboard` for richer expansions. Clipboard restore is
   off by default. Complex Unicode can also use a system `eitype` binary (libei).

## Related docs

- [`MACROS.md`](MACROS.md) — macros layers and helper security
- [`README.md`](../README.md) — quick install table
