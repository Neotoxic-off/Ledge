# Ledge features

Status: `todo`, `logic` (tested without a screen), `fake` (works against a fake server), `done` (checked on the real
desktop or a real account).

## First: used all day, must be perfect

| # | Feature | Target | Status |
|---|---|---|---|
| 1 | Windows taskbar hidden, always given back | crash: under 2 s; hang: about 12 s | done (Explorer restart simulated only) |
| 2 | Switch window from the bar | 1 click (2 with several windows), under 50 ms | todo |
| 3 | Alt+Tab, six styles or the Windows one | visible under 80 ms, no lost key | todo |
| 4 | Win, then type to search | ready under 100 ms, first letter kept, app in the top 3 after 3 letters | todo |
| 5 | Steps aside in full screen | gone within a frame, never takes the focus | todo |
| 6 | Tray icons, overflow included | 2 clicks at most, left and right click | todo |
| 7 | Volume, per app with the wheel, output device | 2% per step, device in 2 clicks | todo |
| 8 | Notifications, replies, login codes | under 0.5 s, no focus taken, code in 1 click | todo |
| 9 | Right-click menu with every Windows entry | under 150 ms; Shift opens the original | todo |
| 10 | Clock, calendar, quick settings | 1 click to open, Esc returns the focus | todo |

## Bar

| Feature | Status |
|---|---|
| Separate pills that turn into their panel in place | todo |
| Reorder pills by dragging or by keyboard; top or bottom; one switch per feature | todo |
| Active mark, window count, badges, progress, flashing apps, window previews, jump lists | todo |
| Middle click for a new instance, file dropped on an icon, Show desktop, input language | todo |
| Temporary pills: call, timer, downloads, phone message, login code | todo |
| Reduced bar (apps and clock) on the second screen, each screen listing its own windows | todo |

## Panels

| Panel | Status |
|---|---|
| Quick settings: Wi-Fi, Bluetooth, volume, brightness, night light, airplane, snip, lock | todo |
| Sound: output and input devices, volume per app | todo |
| Power: lock, sleep, restart, shut down, device batteries | todo |
| Your day: greeting, agenda, music, timer, tasks, memory, disk | todo |
| AI usage: Claude Code, from its local files | todo |
| Mail: several mailboxes, unread filter | todo |
| Phone: messages, replies, files, clipboard, ring, calls | todo |
| Notes | todo |
| Calendar, reminders, alarms, bills and subscriptions | todo |
| Music: cover, controls, shuffle, repeat, visualiser, lyrics | todo |
| Calculator with a tape; timer | todo |
| Downloads: browsers, Steam, torrents | todo |
| Discord call | todo |
| Look: seven styles with live preview and undo, per panel or everywhere, opacity, picture | todo |
| Settings, shortcuts with a conflict warning | todo |

## Windows and desktop

| Feature | Status |
|---|---|
| Session restore (Win+Alt+0): Ask, Always or Never | todo |
| Spaces (Win+Alt+1 to 9), optional silent mode | todo |
| Tiling (Ctrl+Alt+G) | todo |
| Windows that open from, and close into, their icon | todo |
| Seventeen original pointers | todo |
| Start with Windows | todo |

## Updates

| Feature | Status |
|---|---|
| New GitHub release: notification, download of the latest, installed after a click | todo |

## Rules for every screen

- Input is never delayed by an animation: a click during one acts at once.
- Mouse, keyboard and screen reader all reach every control. Targets are at least 32 px.
- Text contrast is at least 4.5:1 in every style and accent, over a picture too. Colour is never the only sign.
- Windows settings for reduced motion, high contrast, text size and scale are followed.

## Defaults

- On: bar, search, notifications, tray, downloads, tiling, full-screen step-aside, guardian.
- Off until chosen: mail, phone, Discord, lyrics, AI usage, pointers, silent spaces, window-to-icon animation.
- Windows keeps Alt+Tab until target 3 is met. Bar at the bottom, calm motion, opaque panels.
- A phone message and the same mail or app notification appear once.
