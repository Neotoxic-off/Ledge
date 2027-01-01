# Ledge roadmap

What Ledge does, and what is still to do. `+` marks what came after the first plan.

| Status | Meaning |
|---|---|
| `todo` | not started |
| `logic` | written and tested without a screen, no interface yet |
| `built` | complete and compiles, never run on the desktop |
| `fake` | checked against a fake server |
| `done` | checked on the real desktop, or with a real account |

Since 2026-12-31 the code is only compiled: the tests of `ledge-core` and of every new panel are written but have never
run. A status above `todo` says nothing more until they have.

## Steps

| Step | Content | Needs from the user |
|---|---|---|
| 1 | Foundation: panels, controls, text fields, workers, settings, styles | nothing |
| 2 | Daily use: apps, search, sound, quick settings, tray, notifications, full screen | permission to run Ledge |
| 3 | Own tools: calendar, reminders, notes, calculator, timer, alarms, bills | nothing |
| 4 | Windows: tiling, Alt+Tab, spaces, session restore | permission to run Ledge |
| 5 | Connected: music, downloads, mail, phone, Discord, updates | real accounts, at the end |
| 6 | Looks: eight styles, accents, picture, opacity, pointers, gallery | an opinion on the screenshots |
| 7 | Inside Explorer: right-click menu, windows that open from their icon | permission to restart Explorer |
| 8 | Quality: accessibility, memory, long run, review, first release | GitHub billing fixed |

## Used all day: must be perfect

| Feature | Target |
|---|---|
| Windows taskbar hidden, always given back | crash: under 2 s; hang: about 12 s |
| Switch window from the bar | 1 click (2 with several windows), under 50 ms |
| Alt+Tab | visible under 80 ms, no lost key |
| Win, then type to search | ready under 100 ms, first letter kept, app in the top 3 after 3 letters |
| Steps aside in full screen | gone within a frame, never takes the focus |
| Tray icons, overflow included, Shift+right-click takes one away | 2 clicks at most, left and right click |
| Volume, per app with the wheel, output device | 2% per step, device in 2 clicks |
| Notifications, replies, login codes | under 0.5 s, no focus taken, code in 1 click |
| Right-click menu with every Windows entry | under 150 ms; Shift opens the original |
| Clock, calendar, quick settings | 1 click to open, Esc returns the focus |

## Bar

| Feature | Step | Status |
|---|---|---|
| Windows taskbar hidden without changing a system file, given back on exit, crash or hang | 1 | done (Explorer restart simulated only) |
| Second way to hide the taskbar when a Windows update breaks the first | 8 | built |
| Windows notification banners off while Ledge runs, given back afterwards | 2 | built, off until tried (Windows stays on do not disturb, given back afterwards) |
| One bar, on the primary screen only, listing the windows of every screen | 1 | built |
| Separate pills; each one opens into its panel, in place, and turns back at once when clicked again | 1 | done (calendar only) |
| Running apps, focused app, window count | 1 | done (focus mark never seen) |
| Parts of the bar can be moved by hand, or from the keyboard | 2 | built |
| Bar at the top or at the bottom | 2 | built |
| + A click on the memory or the processor opens its panel: load, history, busiest programs, end one, open the Task Manager | 2 | built |
| Temporary pills: call, timer, downloads, message, login code, session to restore | 2 | built |
| Right-click on a pill opens its menu: what goes with it, hide it, settings, and "Add to the bar" for the modules that are hidden | 2 | built |
| Steps aside for a full-screen game or video | 2 | built |
| + Hides when it is not used, and comes back at the edge of the screen | 2 | built |
| + Light or dark colours for Windows, from the quick settings | 2 | built |
| Wheel over an app changes the volume of that app only | 2 | built |
| + Pinned apps, badges, progress, flashing apps, window previews, jump lists | 2 | built (badges and progress come with the tray icons, off until tried; not those of Store apps) |
| + Middle click or Shift+click for a new instance, wheel over the language for the next one, right-click on Start for the tools of Windows, file dropped on an icon, Show desktop, menu of the input languages | 2 | built |
| + Pills reordered from the keyboard | 2 | built |
| + Virtual desktops as dots: click, wheel, a click on the current one for the task view, a menu to add or close one | 2 | built |

## Start, search and system

| Feature | Step | Status |
|---|---|---|
| Start: every app of the PC in a grid, and one field that finds them by name | 2 | built |
| + Pinned apps first; the tools of Ledge are in the bar, in the order of the user | 2 | built |
| + Quick settings: Wi-Fi, Bluetooth, brightness, night light, airplane, snip, lock | 2 | built (airplane turns the radios off; its own icon in Windows stays off) |
| Sound: output and input devices, volume of each app | 2 | built |
| + Power: lock, sleep, sign out, restart, shut down, batteries of devices | 2 | built (batteries of some headsets missing) |
| + Tray icons, overflow included | 2 | built, off until tried |
| + Start with Windows | 2 | built |

## Notifications

| Feature | Step | Status |
|---|---|---|
| Shown from the bar under 0.5 s after the app sent it | 2 | built |
| Login code shown in large digits, copied in one click | 2 | built |
| Notifications silenced by a space | 4 | built |
| + Panel by app, clear all with undo, do not disturb | 2 | built |

## Own tools

| Feature | Step | Status |
|---|---|---|
| Notes: notebooks, headings, checkboxes, search in everything, saved while typing, one plain text file per note | 3 | built |
| Calendar: the month on one side, the day and its free time on the other | 3 | built, with an end (`15:00-16:30`) |
| "Dentist tomorrow 15:00" typed as said, for events, reminders, alarms and subscriptions | 3 | built |
| Reminders, things to do, bills and subscriptions in the calendar | 3 | built |
| Alarms, which ring while the PC is on and Ledge runs | 3 | built |
| Timer that moves into the bar when its panel closes | 3 | built |
| Calculator by click or keyboard, tape of the last results, ready to reuse | 3 | built |
| + Your day: agenda, tasks, music, timer on one panel | 3 | built |
| + AI usage: Claude Code, from its local files | 3 | built |

## Windows and desktop

| Feature | Step | Status |
|---|---|---|
| Yesterday's windows back in place, Win+Alt+0; asked after a restart, never opened alone | 4 | built |
| Spaces, Win+Alt+1 to 9: apps and web pages opened together, each in its place | 4 | built |
| Eight ready-made spaces: Focus, Play, Build, Design, Learn, Listen, Browse, Relax | 4 | built |
| Tiling, Ctrl+Alt+G: windows share the screen, swap places, change layout, by mouse or keyboard; pulling a border resizes the neighbours with it | 4 | built |
| + Automatic tiling: windows share the screen in a spiral as they open, close and minimise, on each virtual desktop apart. No window gets less than the size its program accepts: the newest one lies over the others when there is no room. A tiled window that is maximised, in full screen or minimised finds its place again. Left alone: maximised when they open, always in front, of a fixed size, of an administrator, or of an app chosen in its menu in the bar. Ctrl+Alt+F lets the active window float. Switching it off puts every window back | 4 | built |
| + Layouts: spiral, columns, rows, main and stack, wide main, main in the centre, grid, one window at a time, and columns on a strip longer than the screen, which slides to the active one (those out of sight wait behind the others: a window never goes to another screen) | 4 | built, to try |
| + Splits by keyboard: Ctrl+Alt+Shift+H, J, K, L moves the border next to the window; in the spiral, Ctrl+Alt+J turns the split and Ctrl+Alt+X swaps its sides (up to 7 windows). Ctrl+Alt+Home, End, Page Up or Page Down chooses where the next window opens, shown on the screen; the same key again gives it up | 4 | built, to try |
| + Groups: Ctrl+Alt+Shift+Home, End, Page Up or Page Down puts the window in the group of its neighbour, with tabs to click above it. Ctrl+Alt+T shows the next one, Ctrl+Alt+O takes the window out, with Shift the previous one and dissolve | 4 | built, to try |
| + Main area: Ctrl+Alt+M swaps with the main window, Ctrl+Alt+I and Ctrl+Alt+Shift+I give it one window more or less | 4 | built, to try |
| + Focus: Ctrl+Alt+N and Ctrl+Alt+Shift+N go round the windows, Ctrl+Alt+B goes back to the last one. Ctrl+Alt+K lets a window keep its own size in the middle of its zone. Ctrl+Alt+W sends it to the next screen | 4 | built, to try |
| + Two gaps, between the windows and around them; none around a single window if the user wants (off by default) | 4 | built, to try |
| + The border of the active window has the accent colour | 4 | built |
| Virtual desktops by keyboard: Win+Ctrl+1 to 9 goes there, Win+Ctrl+0 to the last one used. Win+Shift+digit sends the active window, Win+Ctrl+Shift+digit takes it along (an interface of Windows without documentation, compared with the registry before each use; it fails without harm on a Windows that changed it) | 4 | built, to try |
| Scratchpad: Ctrl+Alt+Shift+S puts the window away or takes it out, Ctrl+Alt+S shows and hides what is there. Every window comes back when Ledge stops, crashes or hangs | 4 | built, to try |
| Window kept in front, on every desktop when Windows allows it, Ctrl+Alt+P | 4 | built, to try |
| Window over the whole screen, Ctrl+Alt+Enter, or as large as the gaps allow, with Shift; the same key puts it back | 4 | built, to try |
| Floating windows: Ctrl+Alt+C centres, Win+Ctrl+Shift+arrows move by a step | 4 | built, to try |
| Win+drag moves a window from any point, with the right button resizes it from the nearest corner | 4 | built, off until tried |
| Rules for the windows of an app (tiling, size, place, desktop, screen, opacity, in front, scratchpad), in the menu of the app; words of the title in the settings file | 4 | built, to try |
| Opacity of the windows not in use, screen darkened around the active one | 4 | built, off until tried |
| Focus follows the mouse, done by Windows itself for the session | 4 | built, off until tried |
| `ledge do focus-left` and every other action, from a script of the same user | 4 | built, to try |
| Alt+Tab as a carousel or in six other styles, or the one of Windows | 4 | built |
| Windows that grow out of their icon and shrink into it, reversible halfway | 7 | built (not reversible halfway when Windows itself animates the restore) |
| Right-click menu on the desktop, files and folders, with the entries of Windows | 7 | built, off until tried |

## Connected

| Feature | Step | Status |
|---|---|---|
| Music: large cover, controls, volume, bar that moves with the sound | 5 | built |
| Lyrics line by line from lrclib.net, off until chosen | 5 | built |
| Downloads of browsers, Steam and torrents: progress, speed, time left | 5 | built (Steam: no pause or cancel, Valve documents no way) |
| Mail over IMAP or OAuth, with a connection page for each provider; secrets stay in the vault of Windows | 5 | built |
| Outlook, Hotmail, Live and MSN mailboxes, signed in at Microsoft | 5 | built (needs an application id that the user creates with an Azure account) |
| Phone (Android, KDE Connect, own Wi-Fi): read, answer, quick answer, mark as read, clear | 5 | built |
| Phone: send and receive files, pictures and the clipboard, make it ring | 5 | built |
| Phone call: shows who is ringing, silences it | 5 | built |
| Discord call in the bar: mute, deafen, devices, volume of each member, leave | 5 | fake (Discord may refuse the voice access) |
| New GitHub release: notification, download of the latest, installed after a click | 5 | built |

## Looks and settings

| Feature | Step | Status |
|---|---|---|
| Eight styles, glass first, seen live on the real panel, kept for that panel or everywhere | 6 | built |
| Eight accents, opacity of the panels, picture behind them | 6 | built |
| Animations bouncy, calm or off | 6 | built |
| Seventeen original pointers, the user's own given back on exit | 6 | built (the two waiting pointers move) |
| Gallery: new styles fetched from the repository without a new version, only when it is opened | 6 | built |
| Each feature has its own switch, all on one page | 1 | built |
| Shortcuts Win+A, B, N, X, Win+Ctrl+V, Win+Alt+T, D, M, C, each one can change; F1 shows the keys of a panel | 2 | built |
| + Warning when a shortcut is already taken; settings searched by name; undo | 6 | built |

## Quality

| Feature | Step | Status |
|---|---|---|
| At rest: little memory, no work for the processor | 8 | todo (10.4 MB private, 29 MB working set) |
| Nothing leaves the PC except the question about updates and what the user turned on | 8 | todo |
| Works without internet | 8 | built, to check without a network |
| Uninstall gives everything back and asks what to keep | 8 | built (Settings, or `ledge.exe uninstall`) |
| + Every control reached by mouse, keyboard and screen reader; targets at least 32 px | 8 | built |
| + Contrast of at least 4.5:1 in every style; Windows settings for motion, contrast, text size and scale followed | 8 | built |

Left out on purpose: licence key, payment and the move of a licence to another PC. Ledge is for personal use.

## Defaults

- On: bar, search, notifications, tray, downloads, tiling, automatic tiling, active border, window-to-icon animation, full-screen step-aside, guardian.
- Off until chosen: mail, phone, Discord, lyrics, AI usage, pointers, silent spaces, Win+drag, focus that follows the mouse, opacity and darkening of windows.
- Windows keeps Alt+Tab until its target is met. Bar at the bottom, calm motion, opaque panels.
- A phone message and the same mail or app notification appear once.
- Input is never delayed by an animation: a click during one acts at once.
