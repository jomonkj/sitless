# Sitless v0.1 — Spec

Status: confirmed 2026-12-08. Prototype: https://claude.ai/artifact/GuVAPtepxSRownAChwr2C6

## 1. Goal

A desktop tray app that makes people who sit for long hours stand up and move at regular times, and records a daily back-pain score. Open source (MIT) at `github.com/jomonkj/sitless`. Local folder `~/projects/me/sitless`.

Sitless is not medical advice. The first-run screen and the README say so and list the warning signs that need a doctor.

## 2. Scope

### In v0.1

| Area | Behaviour |
|---|---|
| Schedule | Default 30 min sitting → 2 min break. Every 4 short breaks → 10 min walking break. All values configurable. |
| Warning | Notice 60 s before each break, with next exercise, **Start now** and **OK**. Can turn off. |
| Idle | Idle ≥ `idle_min` (default 2) counts as a break and resets the sitting timer. |
| Sleep / lock | Timer stops. On return, timer starts from zero. |
| Pause screen | Borderless, always-on-top window on every monitor. Main monitor: exercise + countdown. Others: countdown + "Break time". Closes on its own at 0:00. |
| Snooze | 5 min, once per break. |
| Skip | Needs a second click within the same break. |
| Pause 1 hour | Menu item; ends on its own. |
| Meetings | No break starts while a full-screen app, or an app from the list, is in front. Default list: Zoom, Microsoft Teams, Google Meet, FaceTime (Slack can be added). The break waits and starts when the user leaves that app. No camera or microphone access. |
| Active hours | Start time, end time, active days. Quiet outside them. |
| Exercises | 8 built-in, text steps only, from NHS back-pain guidance. Turn each on/off, edit, add own. At least 1 must stay on. |
| Pain check-in | 0–10 at the first break of each day. Dismissible. |
| History | 7 / 30 days: sitting time, breaks taken / skipped, pain score. |
| Tray | Icon + minutes to next break. Menu: Take a break now (⌘⇧B), Pause for 1 hour (⌘⇧P), History, Settings, Quit. |
| Settings | Sections: Breaks, Active hours, Exercises, Meetings, Sound and keys, General, Data and config. |
| Config | Every setting also in `config.toml` in the app data folder, same names. Hot reload. Bad file → keep last good settings, show the error line. Import / export settings. |
| Data | Local JSON only. Delete all data (second click to confirm). No cloud, no analytics. |
| Sound | Soft sound at break start and end. Volume, mute. |
| Shortcuts | Global, changeable. |
| Look | Light / dark / system theme. Keyboard use, screen-reader labels, reduce motion, readable at 200% zoom. |
| Start at login | On by default. |
| Updates | Tauri updater from GitHub Releases. Asks before install. Can turn off. |
| First run | Disclaimer, warning signs, schedule presets, start-at-login switch, **I understand, start**. |

### Roadmap (v0.2+, in README)
Standing desk mode, weekly summary, daily goal and streak, pain location and notes, exercise drawings, CSV export, more languages.

### Not planned (in README)
Cloud sync, accounts, mobile app, hydration and eye reminders, camera posture detection, medical diagnosis or treatment plans.

## 3. Architecture

```
sitless/
├─ crates/sitless-core/     pure Rust: state machine, Clock trait, rules, data + config models
├─ src-tauri/               Tauri 2 shell: tray, windows per monitor, OS adapters, persistence, IPC events
│  └─ src/platform/{macos,windows,linux}.rs   idle time, front app, full-screen detection
├─ src/                     React + TypeScript UI (Vite, Bun)
└─ .github/workflows/       ci.yml, release.yml (tauri-action)
```

- **`sitless-core`** has no I/O. Input: events (`Tick(now)`, `Idle(secs)`, `Sleep`, `Wake`, `Lock`, `Unlock`, `FrontApp{name, fullscreen}`, `UserAction(..)`, `ConfigChanged`). Output: new state + effects (`ShowWarning`, `StartBreak{kind, exercise}`, `EndBreak`, `AskPain`, `PlaySound`, `Persist`).
- **Clock** is a trait. Tests use a fake clock. The real clock uses monotonic time for durations and wall time only for active hours, days and midnight.
- **Webview timers are not used for scheduling.** The Rust core sends state to the UI as events.
- **OS adapters**
  - Idle: macOS IOKit `HIDIdleTime`; Windows `GetLastInputInfo`; Linux XScreenSaver / Wayland idle-notify.
  - Sleep/lock: macOS `NSWorkspace` notifications; Windows `WM_POWERBROADCAST` / `WTS_SESSION_*`; Linux logind D-Bus.
  - Front app + full screen: per-OS window APIs.
- **Persistence**: `data.json` with `schema_version`, atomic write (temp file + fsync + rename), migrations on load. `config.toml` parsed with `toml` + validation.

## 4. Quality targets (pass/fail)

| # | Check | Command | Pass |
|---|---|---|---|
| 1 | Core tests | `cargo test --workspace` | all pass |
| 2 | Property tests | `PROPTEST_CASES=10000 cargo test -p sitless-core` | all pass |
| 3 | Coverage | `cargo llvm-cov -p sitless-core --fail-under-lines 90` | ≥ 90% lines |
| 4 | Lint | `cargo clippy --all-targets -- -D warnings` | 0 warnings |
| 5 | Licences | `cargo deny check` | pass |
| 6 | Crash-safe data | test kills process mid-write, reloads | no data loss |
| 7 | Config fuzz | proptest on random TOML input | no panic; last good settings kept |
| 8 | Memory | `footprint` on all Sitless processes (incl. WebKit helpers), after 1 h in tray, M4 Mac | ≤ 80 MB total |
| 9 | CPU | `top -l 60 -stats pid,cpu` while waiting | ≤ 0.5% average |
| 10 | Timer accuracy | real 8 h run; break-start log vs schedule | every break within ±5 s |
| 11 | Sleep | `pmset sleepnow`, 5 min, wake | timer starts from zero (log) |
| 12 | Installer size | `du -h` on `.dmg` | ≤ 15 MB |
| 13 | Accessibility | `axe-core` on all 6 screens | 0 serious / critical |
| 14 | Privacy | `nettop` 1 h with updates off | 0 connections |
| 15 | CI | GitHub Actions macOS, Windows, Ubuntu | green |
| 16 | Smoke | WebDriver + `xvfb` on Ubuntu CI | app starts, pause screen opens |

### Property-test rules (`sitless-core`)
- Remaining sitting time is never below 0.
- At most one break is active.
- Snooze succeeds at most once per break.
- Idle ≥ limit resets the sitting timer.
- Sleep, lock, wall-clock jumps, DST changes and midnight never start a break early or skip the daily reset.
- No break starts outside active hours or while a meeting app / full-screen app is in front.
- A long break follows exactly every N completed short breaks.

## 5. Milestones

1. Repo, CI skeleton, `sitless-core` state machine + property tests (targets 1–5).
2. Persistence + config (6, 7).
3. Tauri shell: tray, pause windows per monitor, macOS adapters.
4. UI screens from the prototype, accessibility (13).
5. Windows + Linux adapters, smoke test (15, 16).
6. Measurements on this Mac (8–12, 14), README, release workflow, tag `v0.1.0` after a few days of real use.

Every measured number goes in the report with the command that produced it. A failed target is reported with its output.

## 6. Needs the user's yes before it runs
1. Install Rust with the official `rustup` installer.
2. Create the public GitHub repository `jomonkj/sitless`.
