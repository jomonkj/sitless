# Measurement run (ticket #17, spec targets 8–12 and 14)

Scripts for the M4 Mac. Each one prints `PASS` or `FAIL`, the number, and the
command that produced it, and exits 1 on a fail. They need only macOS tools
(`footprint`, `top`, `nettop`, `pmset`, `du`) and the Command Line Tools (`cc`
builds a tiny helper, `responsible.c`, that finds the WebKit helper processes
Sitless is responsible for: macOS starts them through launchd, so they are
not its children).

| Script | Target | Limit |
|---|---|---|
| `size.sh [dmg]` | 12 installer | `du -h` on the .dmg ≤ 15 MB (15,000,000 bytes) |
| `memory.sh` | 8 memory | `footprint` summed over Sitless + its WebKit helpers ≤ 80 MB (80,000,000 bytes) |
| `cpu.sh [samples]` | 9 CPU | `top -l 61 -s 1 -stats pid,cpu`, first sample dropped, ≤ 0.5% average |
| `timer.sh <log> [hours]` | 10 timer | every scheduled break starts within ±5 s of when it was due, over 8 h |
| `sleep.sh <log> [minutes]` | 11 sleep | after `pmset sleepnow` ≥ 5 min, countdown back at the full sitting time |
| `privacy.sh [seconds]` | 14 privacy | `nettop` for 1 h with updates off: 0 connections |
| `run-app.sh [--scratch]` | | starts Sitless with its log in `~/sitless-measure-<time>.log` |

`run-app.sh` never changes start at login (`SITLESS_NO_AUTOSTART=1`).
`--scratch` uses a new empty data folder with updates off, so your real
settings and history are not touched.

The timer log line (added for this ticket) looks like:

```
sitless: 2026-12-08 10:30:00 break-start scheduled offset=+0.412s due_ms=1765186200000 at_ms=1765186200412
```

`offset` is wall-clock time from when the countdown was due (fixed when it
started) to when the break opened. `held` (a meeting or full-screen app was in
front) and `on-demand` (Take a break now) breaks are listed but not judged.

## Run order

Quit any running Sitless first. Run everything from the repo root.

1. **Build and size** (2 min).
   ```
   bun install --frozen-lockfile
   bun tauri build --bundles dmg
   scripts/measure/size.sh
   ```
   Then install the .dmg into /Applications. (Without the updater signing key,
   add `--config '{"bundle":{"createUpdaterArtifacts":false}}'` to the build.)

2. **Privacy** (1 h). Updates must be off.
   ```
   scripts/measure/run-app.sh --scratch      # note the pid and data dir
   scripts/measure/privacy.sh 3600
   ```
   Leave the Mac alone or work normally; let at least one break happen.

3. **Memory and CPU** (1 h, can be the same hour as step 2). With Sitless
   in the tray for 1 h, no Sitless window open and more than 2 min to the next
   break:
   ```
   scripts/measure/memory.sh
   scripts/measure/cpu.sh 60
   ```
   Then `kill <pid>` and delete the scratch data dir.

4. **Timer accuracy** (a full 8 h working day, your real settings).
   ```
   scripts/measure/run-app.sh                # note the log path
   ```
   Work normally. Take breaks as they come (Snooze and Skip are fine; they
   start a new countdown). Do not put the Mac to sleep or lock it if you can
   avoid it: that stops the countdown, which is correct but means fewer
   breaks to measure. At the end of the day, before quitting Sitless:
   ```
   scripts/measure/timer.sh ~/sitless-measure-<time>.log 8
   ```

5. **Sleep** (10 min; can be done during step 4, at the end).
   Wait until the tray shows at least 3 min less than your sitting time, then:
   ```
   pmset sleepnow
   ```
   Wait 5 min, wake and unlock, then:
   ```
   scripts/measure/sleep.sh ~/sitless-measure-<time>.log 30   # your sitting minutes
   ```

6. Quit Sitless (tray → Quit, or `kill <pid>`), delete
   `~/sitless-measure-*.log` once the results are posted.

## Results comment for issue #1

Paste each script's last two lines. A failed target keeps its full output.

```markdown
## v0.1 measurements, M4 Mac (macOS <version>, Sitless <commit>)

| # | Target | Result | Number | Command |
|---|---|---|---|---|
| 8 | Memory, 1 h in tray | PASS/FAIL | __ MB (limit 80 MB) | `scripts/measure/memory.sh` (footprint over pids __) |
| 9 | CPU while waiting | PASS/FAIL | __% average over 60 s (limit 0.5%) | `scripts/measure/cpu.sh 60` |
| 10 | Timer accuracy, 8 h | PASS/FAIL | __ breaks, worst offset __ s (limit ±5 s) | `scripts/measure/timer.sh <log> 8` |
| 11 | Sleep 5 min | PASS/FAIL | countdown back at __ min after __ s | `pmset sleepnow`; `scripts/measure/sleep.sh <log> 30` |
| 12 | Installer size | PASS/FAIL | __ MB (limit 15 MB) | `du -h <dmg>` via `scripts/measure/size.sh` |
| 14 | Privacy, 1 h, updates off | PASS/FAIL | __ connections (limit 0) | `nettop -n -L 3600 -s 1` via `scripts/measure/privacy.sh 3600` |

<details><summary>Script output</summary>

(paste the full output of each script here)

</details>
```
