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

## Roadmap (v0.2 and later)

Standing desk mode, weekly summary, daily goal and streak, pain location and notes, exercise drawings, CSV export, more languages.

## Not planned

Cloud sync, accounts, a mobile app, hydration or eye reminders, camera posture detection, medical diagnosis.

## License

[MIT](LICENSE)
