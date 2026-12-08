# Accessibility checks

`bun run test:a11y` runs axe-core, keyboard, reduced-motion and 200% zoom
tests on every Sitless window (the webview screens), in Chromium with the
Tauri calls mocked. See `axe.spec.ts`, `keyboard.spec.ts`, `motion.spec.ts`,
`zoom.spec.ts` and `keys.spec.ts`.

## The tray menu: manual check

The tray icon and its menu are native OS menus, not web pages, so axe-core
cannot scan them and no automated test here covers them. Check them by hand
before each release.

Every item has a plain text label (no icon-only items):

| Item | Label |
|---|---|
| Status (not clickable) | "Next break in N min", "Reminders paused", "Outside active hours", "On a break", "Not started yet" |
| Long break (not clickable) | "Long break after N more breaks", "Next break is a long break", "Long breaks off" |
| Today (not clickable) | "Today: N taken, N skipped" |
| History | "History" |
| Take a break now | "Take a break now" (with its shortcut) |
| Pause | "Pause for 1 hour", or "Resume reminders" while paused (with its shortcut) |
| Settings | "Settings…" |
| Quit | "Quit Sitless" |

The icon's tooltip is the status line, and on macOS and Linux the text next
to the icon is the minutes to the next break ("Paused", "Off", "Break" or
"After meeting" otherwise).

### macOS (VoiceOver)

1. Turn on VoiceOver (Cmd+F5).
2. Press VO+M twice (VO is Control+Option) to move to the menu bar extras,
   then the arrow keys to reach Sitless. VoiceOver reads the minutes or the
   state.
3. Press VO+Space to open the menu. Arrow down through every item: each is
   read by its label above; the three status lines are read as dimmed.
4. Press Return on **Settings…**: the Settings window opens in front and
   VoiceOver moves into it. Press Escape to close it.
5. Open the menu again, choose **Pause for 1 hour**, reopen: the item now
   reads "Resume reminders" and the status "Reminders paused".
6. Check the shortcuts work with the menu closed: Cmd+Shift+B starts a
   break, Cmd+Shift+P pauses or resumes.

### Windows (Narrator) and Linux (Orca)

1. Windows: Win+B moves focus to the notification area; arrow to Sitless and
   press Shift+F10 or the Menu key. Linux: open the indicator with the
   desktop's keyboard shortcut for the panel.
2. Arrow through the menu: each item is read by its label above.
3. Return on an item runs it, as on macOS.

Pass: every item is reached by keyboard alone, read by its label, and runs
with Return.
