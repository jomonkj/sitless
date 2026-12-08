# Sitless

A small desktop app for people who sit for long hours. Sitless tells you when to stand up, shows you a short, gentle movement for each break, and keeps a simple daily back-pain log.

> **Status:** early development. There is no release yet. See [docs/SPEC.md](docs/SPEC.md) for the plan.

## Not medical advice

Sitless does not find the cause of back pain and does not replace a doctor or physiotherapist. See a doctor soon if you have:

- Pain that goes down one or both legs
- Numbness or weakness in your legs
- Numbness around your bottom or genitals
- New problems when you pass urine or stool
- Pain that gets worse each week

## Planned for v0.1

- Break reminders (default: 2 minutes after every 30 minutes of sitting) and a longer walking break every 2 hours
- A full-screen pause on all monitors, with snooze (once) and skip (two clicks)
- A warning 1 minute before each break
- Breaks wait during meetings and full-screen apps
- Idle, sleep and lock detection
- 8 gentle exercises that you can edit, plus your own
- A daily pain score from 0 to 10, and 7-day and 30-day history
- Everything configurable in Settings or in `config.toml`
- All data stays on your computer: no account, no cloud, no analytics

Mac, Windows and Linux. Built with [Tauri 2](https://tauri.app), Rust and React.

## Exercises

Each break shows one of 8 gentle exercises, in turn: stand and walk, standing back extension, hip flexor stretch, shoulder rolls, calf raises, standing side bend, march on the spot and chest opener. Each has a short reason and 3 steps. They are based on the NHS guidance on back pain: [nhs.uk/conditions/back-pain](https://www.nhs.uk/conditions/back-pain/).

Move gently. Stop if you feel sharp pain, numbness or pain down your leg.
## Install

Download the installer for your system from [Releases](https://github.com/jomonkj/sitless/releases/latest):

| System | File |
|---|---|
| macOS, Apple silicon (M1 and later) | `Sitless_<version>_aarch64.dmg` |
| macOS, Intel | `Sitless_<version>_x64.dmg` |
| Windows | `Sitless_<version>_x64-setup.exe` or `.msi` |
| Linux | `.AppImage`, `.deb` or `.rpm` |

The installers are not code-signed yet, so macOS and Windows warn you the first time. This is expected for a free open-source app without a paid signing certificate.

### macOS

1. Open the `.dmg` and drag Sitless to Applications.
2. Open Sitless. macOS says it "cannot be opened because Apple cannot check it for malicious software" (or that it "is damaged"). Click **Done** or **Cancel**.
3. Open **System Settings → Privacy & Security**, scroll down to the message about Sitless and click **Open Anyway**. Enter your password, then click **Open**.

You only do this once. If macOS still says the app is damaged, run this in Terminal and open it again:

```sh
xattr -dr com.apple.quarantine /Applications/Sitless.app
```

### Windows

1. Run the `-setup.exe` (or the `.msi`).
2. If Windows shows **"Windows protected your PC"** (SmartScreen), click **More info**, then **Run anyway**.

### Linux

- `.deb`: `sudo apt install ./Sitless_<version>_amd64.deb`
- `.AppImage`: `chmod +x Sitless_*.AppImage` and run it.

Linux support is **best effort** in v0.1: it is tested less than macOS and Windows, and some parts depend on your desktop.

**Tray icon.** Sitless lives in the tray through AppIndicator (`libayatana-appindicator3`, which the `.deb` installs). KDE Plasma, Cinnamon, MATE, Xfce and Budgie show it as is. **GNOME** (Ubuntu's default desktop included) hides tray icons unless you add an extension: install **AppIndicator and KStatusNotifierItem Support** from [extensions.gnome.org](https://extensions.gnome.org/extension/615/appindicator-support/) (Ubuntu already ships it as `gnome-shell-extension-appindicator`). On Linux, clicking the icon opens its menu; the countdown next to the icon shows only where the desktop supports labels.

**What Sitless can see:**

| | X11 | Wayland |
|---|---|---|
| Idle time | Yes | KDE, Sway, Hyprland, COSMIC and other compositors with `ext-idle-notify`; GNOME through Mutter |
| Sleep, wake, lock | Yes, through systemd-logind | Yes, through systemd-logind |
| Meeting apps and full-screen apps | Yes | No: Wayland does not let apps see other apps' windows, so breaks do not wait for meetings |

Without systemd-logind, Sitless cannot see sleep or lock, but treats a long time without input as being away.

### Updates

Sitless checks GitHub Releases for a new version when it starts and once a day. When one is found, it asks you first; nothing is installed until you click **Install and restart**. Updates are signed, and Sitless refuses an update whose signature does not match.

To turn automatic checks off, untick **Check for updates automatically** in the tray menu. With checks off, Sitless makes no network connections. You can still pick **Check for updates…** at any time. The choice is saved as `check_for_updates` under `[general]` in `config.toml`, and the same switch is in Settings > General.

## Development

`bun install`, then `bun tauri dev`. **Debug builds only** (they are ignored in release builds) read these environment variables, for trying Sitless without waiting or touching your real data:

| Variable | Effect |
|---|---|
| `SITLESS_SITTING_SECS`, `SITLESS_BREAK_SECS`, `SITLESS_IDLE_SECS` | Sitting time, break length and idle limit in seconds instead of the settings' minutes |
| `SITLESS_DATA_DIR` | Folder for `data.json` and `config.toml` instead of the app data folder |
| `SITLESS_NO_AUTOSTART` | Leave start at login as it is |

## Making a release (maintainers)

1. Set the same version in `src-tauri/tauri.conf.json`, `package.json` and the workspace `Cargo.toml`, and commit.
2. `git tag v0.1.0 && git push origin v0.1.0`. The Release workflow builds the installers on macOS, Windows and Linux and attaches them to a **draft** release, with `latest.json` for the updater.
3. Check the draft, then publish it. Installed apps only see an update once the release is published and not marked pre-release.

The workflow needs the repository secrets `TAURI_SIGNING_PRIVATE_KEY` (the updater key made with `bun tauri signer generate`) and, if that key has a password, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. The matching public key is in `src-tauri/tauri.conf.json`. Keep a backup of the private key: without it, installed copies can't be updated.

## Roadmap (v0.2 and later)

Standing desk mode, weekly summary, daily goal and streak, pain location and notes, exercise drawings, CSV export, more languages.

## Not planned

Cloud sync, accounts, a mobile app, hydration or eye reminders, camera posture detection, medical diagnosis.

## License

[MIT](LICENSE)
