# Ledge art direction: buildable specification
Units: dip at 100% scale. P = primary 1920x1080, V = portrait 1080x1920, used only when the primary screen is portrait: the bar is on the primary screen only. "Ink" = `#0C0D0F`.
## 0. Direction
- **Islands of glass (chosen).** The bar is a row of capsules, one per subject, each with its soft shadow, 8 apart. A pill grows into its panel, which stands on the line of the bar and covers it. Menus float 10 above what opens them. The tools, the status and the clock share one capsule when they stand side by side.
- **One sheet (rejected).** A single wide sheet with hairlines hid where a subject ends, and covered more of the screen.
- **Glass.** The live blurred picture of what is behind, cut to the round shape of the sheet, under a tint of the body colour at the chosen opacity (72% at least, so that text stays readable on any wallpaper), with a rim of light from white 24% at the top to 14% at the bottom. What casts the shadow is 2 pixels smaller than the sheet: no dark line shows on an edge, and a faint sheen over the top 48.
## 1. Principles
- One object: what opens comes out of the button that was pressed, and goes back into it.
- Leaving is faster than arriving: a panel closes in about 230 ms, without a bounce.
- A panel opens complete: what it shows is read ahead, never while the user watches.
- One accent; white for the value that is active. Text is at least 12, secondary text at least 5:1.
- The bar never moves under the pointer: a second click on the same pixel closes the panel.
- One main action per panel, at the bottom right, next to the bar.
## 2. Bar
| Item | Value |
|---|---|
| Height, islands | h 44, r 22, 8 from the screen edge, 8 apart, each with a shadow (blur 28, 6 down, 30%). The light under the pointer is 4 inside the island, r 18: same centre. Pointer hits extend to the screen edge |
| Zones | Left: live (music, timer, download, call). Centre: launcher and apps, centred on screen. Right: status, clock. Zones never push each other. On V: same order, w 1064; live pill max 200 (icon + one value), clock shows time only, apps max 13 slots, then a "+N" slot |
| Meters | Each has its own graph. Memory, which fills up: ring 26 with its sign inside, percent, GB. Processor, which changes all the time: sign, percent, trace of the last 24 readings on a fading ground. Accent, `warn` from 80%, `danger` from 95% |
| Extra pills, off at first | Graphics card: like the processor. Disk: the ring, then "212 GB free" for the drive of Windows. Network 98 wide, whatever the speed: download above upload, 12. Show desktop: a circle of 44. Read every 2 seconds, only while they are in the bar |
| App slot | 42x44, icon 28, always drawn from a larger picture. Under the pointer icons grow like a lens: up to 1.4 times, fading out over 96 on each side |
| Tools | Notes, calendar, your day, timer, calculator, mail, settings by default; the user picks, orders and removes them. Slots as for the status: thin signs of the Windows icon font, one family, no coloured tiles. What waits is counted in a badge |
| Status, clock | Status slot 34, glyph 16 from the Windows icon font. Clock: date 13/400 `text2`, 8, time 13/600, 12 or 24 hours as in Windows; it opens the day. The language opens a menu of 260 with rows of 36 |
| Music pill | w 220 (V 200): cover 28 r 14 at x 6, title 13/600 one line, progress 2 high on the pill floor. No dancing bars |
| Running, focused | Running: dash 6x2 r 1 `text2`, y 34. Two or more windows: two dashes 6 with a gap of 3. Focused: dash 18x2 `accent`, y 34, plus slot fill `s2`. Width moves 6 to 18 with spring Quick |
| Attention, badge | Attention: dash 18x2 `warn` + fill `warn` at 16%, two pulses of 600 ms then steady. Never endless. Badge: h 16, min w 16, r 8, `accent` fill, Ink 11/700, "99+" cap, 2 px ring in bar colour, overlaps icon top right by 6 |
| Desktops | Just before the apps, only with two desktops or more. Slot 26, dot 8 in `text1` at 35%; current: capsule 22x8 `accent`, which slides and stretches with spring Quick. A small "+" fades in at the end under the pointer; its room is kept so that nothing moves |
| Hover, press | A soft light glides under the pointer from slot to slot. After a short rest the name of the control shows above it. A press sinks. A starting app hops until its window is there, 12 times at most. Action fires on release |
| Focus, open pill | Keyboard focus: 2 px `text1` ring, offset 2, r + 2. Visible in every style |
| Drag, reorder | Starts at 6 of travel; item scale 1.06, shadow level 2, opacity 1, follows pointer 1:1 (no spring). Neighbour swaps when the item centre passes its centre, hysteresis 8. Free slot is an empty 40 gap, no dashed box. Esc returns it. Alt+Shift+arrows does the same by keyboard |
## 3. Tokens (dark base; styles override in section 4)
| Token | Hex | Contrast |
|---|---|---|
| `s0` bar, body | `#0C0D0F` | text1 17.8, text2 10.4, text3 8.2 |
| `s1` row | `#17191C` | text1 16.1, text2 9.4, text3 7.4 |
| `s2` control, hover, selected | `#23262A` | text1 13.9, text2 8.1, text3 6.4 |
| `s3` pressed, track | `#30343A` | text1 11.5, text2 6.7, text3 5.3 |
| `text1` / `text2` / `text3` | `#F4F5F6` / `#B9BEC5` / `#A3A9B2` | text3 only for units, time stamps, placeholders |
| `line` | `#30343A` 1 px | decoration only (1.4:1), never the only edge of a control |
| `edge` control outline | `#828B96` (Ledger `#6F7883`) | at least 3.16 on every style (3:1 needed). Body and pill outer edge: white 10%, 1 px inside |
| `danger` / `ok` / `warn` | `#FF5C52` / `#3ECF7A` / `#FFB02E` | 5.0 / 7.5 / 8.3 on s2; always with a glyph and a word |

Shadow 1 (body): y 8, blur 24, black 36%. Shadow 2 (drag, menu): y 12, blur 32, black 44%. Pre-rendered nine-slice bitmaps, never a live blur of their own. Previews and the switcher are opaque.

| Accent | Dark styles | Ink on it | Light style (Ledger) | On `#ECEFF2` |
|---|---|---|---|---|
| Azure | `#5AB4FF` | 8.7 | `#0A5FB4` | 5.5 |
| Teal | `#35CDB4` | 9.8 | `#0B6E60` | 5.3 |
| Moss | `#8CCB5E` | 10.0 | `#3F6B1E` | 5.5 |
| Amber | `#F5B83D` | 10.9 | `#7F5600` | 5.6 |
| Coral | `#FF8A70` | 8.4 | `#AE3A20` | 5.3 |
| Rose | `#FF85AE` | 8.5 | `#AC2A5C` | 5.6 |
| Iris | `#A99BFF` | 8.2 | `#5746C0` | 6.0 |
| Chalk | `#E4E6E9` | 15.5 | `#3A3D42` | 9.4 |

Accent is for: main action, value the user sets, on-state, focused app, badge, today. Never for: body text, titles, separators, icons at rest, shadows, glows, gradients, danger, more than one filled button per panel. Default Teal. Text on accent is Ink (dark) or white (light).

| Type role | Family | Size/line, weight |
|---|---|---|
| Figure XL / L | Segoe UI Variable Display | 56/60, 600 / 32/36, 600, tracking -1% |
| Title | Segoe UI Variable Display | 20/26, 600 |
| Body, bar and label | Segoe UI Variable Text | Body 14/20, 400 or 600; bar and label 13/18, 600 or 400 |
| Caption | Segoe UI Variable Small | 12/16, 400. Nothing smaller except badge 11/700 |

Tabular figures (`tnum`) for time, sizes, percentages, money. Sentence case. One ellipsis at the end; file names ellipsize in the middle. Text follows the Windows text size setting up to 150%: rows grow, never clip. Grid 4. Body padding 16, gap 8, group gap 12. Row 44 (one line), 56 (two lines). Minimum target 32x32, usual 40. Body r 20, row r 12, control r 10.
## 4. Seven styles
Same hit rectangles in every style; a style only redraws five primitives (slider, tile, row, figure, button). Accent stays the user's choice.
| Style | Idea | Slider (area 56 high) | Tile (56 high), on-state | List row | Big number |
|---|---|---|---|---|---|
| **Glass** (default) | Floating sheets of live glass | Name and value above a thick capsule filled with the accent | Sheet with a round badge; on = badge filled with the accent, and a word | White 8% rows, r 14 | 56/600 |
| **Strata** | Shelves: every row rests on its floor | Row fill `s1`; its floor is the track, 4 high, full width, accent part = value; 4x16 upright marker; label left, value right | `s1` slab; on = floor 4 high accent + glyph accent | Slabs with 2 gap; outer corners r 12, inner r 3 | 56/600 sitting on a 4 floor |
| **Vernier** | A moving ruler under a fixed index | Ruler tape slides under a central 2 px accent index; ticks every 8, tall each fifth; value above index | No box; 1 px frame `edge`; on = corner notch 10x10 accent + "On" | Hairline each row, columns aligned on tab stops | Bahnschrift 56/300, unit 14 raised |
| **Ledger** | Cool white account sheet (light) | Value is a right-aligned figure underlined by 2 px over value%; minus and plus 32 at the ends | Checkbox column 20 + label; on = filled box with check | Label, dotted leader, right figure; no cards | 40/600 right-aligned, double rule below |
| **Enamel** | Street plate: thick outline, label cut into it | Outlined tube h 20, 2 px `text1`; solid bead 14 accent | 2 px outline, label breaks the top line; on = 6 inner band accent | Plates with 2 px outline shared between rows | Bahnschrift 600, 56, inside a plate |
| **Hatch** | State is line density, not colour | Bar h 24: value part hatched 45 deg, 1.5 line at pitch 4; rest empty with 1 px outline; solid end edge 3 px | Off = empty outline; on = hatched 24 strip on the left + word "On" | Selected row has a hatched 12 strip at left | Outline figure 56, 1.5 stroke, hatched up to value |
| **Keybed** | Physical keys with travel | Groove 6 `#0C0D0F`; fader cap 20x32 `s3` with a 2 px centre line | Cap with 3 px darker lower side; on = stays 2 lower, side 1, top line accent | Long keys, gap 4, press sinks 2 | On a recessed plate, inner 1 px top shade |
| **Beacon** | Maximum legibility; the figure is the control | 48/700 figure, glyphs filled left to right to value%; drag it sideways; `edge` outline shows the rest | Text only 20/700; on = `text1` + check, off = `text2` + empty ring | 56 rows, 18/600, 2 px `text1` frame when selected | 72/700, no decoration |

| Style | body | row | text1 | text2 | text1 on row | body r / control r | gap |
|---|---|---|---|---|---|---|---|
| Glass | `#0E0F14` | white 8% | `#F7F8FA` | `#DADDE3` | see the contrast test | 24 / 14 | 6 |
| Strata | `#101214` | `#1B1E22` | `#F4F5F6` | `#B9BEC5` | 15.3 | 20 / 12 | 2 |
| Vernier | `#0A0B0C` | none | `#EDEFF1` | `#A7ADB5` | 17.1 | 12 / 0 | 0 |
| Ledger | `#ECEFF2` | `#FFFFFF` | `#17191C` | `#4F565F` | 17.6 | 8 / 2 | 0 |
| Enamel | `#14161A` | `#252930` | `#FFFFFF` | `#C3C8D0` | 14.6 | 16 / 8 | -2 (shared line) |
| Hatch | `#0F1113` | none | `#F1F2F4` | `#AEB4BC` | 16.9 | 4 / 0 | 8 |
| Keybed | `#1A1C1F` | `#2A2D32` | `#F6F6F7` | `#C2C6CC` | 12.8 | 18 / 8 | 4 |
| Beacon | `#000000` | none | `#FFFFFF` | `#D0D0D0` | 21.0 | 24 / 0 | 12 |

Ledger state colours: danger `#C9302C`, ok = light Moss, warn = light Amber. The bar has one style; a panel may have another, for that panel only.
## 5. Motion (mass 1)
| Spring | k | c | Use |
|---|---|---|---|
| Bouncy open | 420 | from travel d: p = min(0.03, 8/d), L = ln(1/p), z = L/sqrt(pi^2+L^2), c = 2z*sqrt(420) | Overshoot never passes 8 dip: d 200 c 30.6 (peak 229 ms), d 560 c 33 |
| Calm open | 520 | 45.6 (critical) | 90% at 171 ms, no overshoot |
| Close, both modes | 700 | 52.9 (critical) | about 10% of the height left at 150 ms |
| Quick (press, marker, toggle, reordered neighbours) | 900 | 54 | 90% at 114 ms |
- **Changes in a panel.** Nothing jumps: switches and tiles slide from one state to the other, a list slides to where the wheel sends it, the light of the pointer glides from one control to the next and fades when it leaves. All on the quick spring, for every panel (`ui/motions.rs`).
- **Opening.** The pill itself becomes the panel: its sheet, corners and rim go from one to the other on one spring. The content of the pill leaves in the first quarter, that of the panel comes from 0.45 on, 28 lower than its place. A menu, or a panel narrower than its pill, grows from 0.92 to 1 and fades in.
- **Hiding.** The bar slides out of the screen 2.5 s after its last use and slides back when the pointer touches the edge. It stays while a panel is open. Without the setting it keeps a strip of the screen for itself.
- **Pointer.** The light of the pointer has the shape of the control: a circle for an icon, a capsule for a button and a slider, the radius of the row for a row.
- **Content.** Drawn once at final size; it moves with its sheet, so no empty slab.
- **Closing.** The same way back on the Close spring, without a bounce. Focus returns to the previous window at once, not after the animation.
- **Reversal.** Keep position and velocity, change only the target and the constants. Opacity goes on from its current value. Never restart, never queue. Input is live from frame 1. **Page inside a panel.** Body resizes with Calm; old page out 60 ms, new page in 90 ms with 16 horizontal travel in the direction of navigation. Switch from pill A to B: A closes and B opens together, both bodies may overlap for under 150 ms, B on top.
- **Notification.** Body 360 x 88 (V 344) above the clock pill, same spring; badge counts at the same frame. Stays 6 s, paused by hover or focus; remaining time is a 2 px floor line that shortens. A second one replaces the text (60/90 ms), the body does not bounce again. Full-screen app or do not disturb: badge only. **Windows to icon.** Thumbnail flies to its slot, Close spring, opacity to 0 in the last 30% of travel; reverse for open. **Reduced motion** (Windows "Animation effects" off): no travel, opacity 80 ms.
- **239 Hz.** Frame = 4.18 ms. UI thread at most 1.0 ms per moving frame, GPU 1.0 ms, 0 layout, 0 text layout, 0 allocation. Move only DirectComposition offset, clip, opacity, scale; draw content before frame 0 or in one frame under 3 ms. Springs use the closed form with real elapsed time (never a fixed 1/60), so 60 Hz V and 239 Hz P end together. Stop the loop when speed < 1 dip/s and error < 0.25 dip. At rest: 0 frames.
## 6. Panels
All: title 20/600 top left where listed, optional Back 32 at its left, no logo, no subtitle. Main action (MA) = accent button h 44 at the bottom right. x centred on the pill, clamped to 8 from screen edges. Max height P 720, V 1080, then the list scrolls (scroll thumb 4 wide, 8 on hover). V uses the same width unless noted.
| Panel | W x H | Regions from top to bottom, main action |
|---|---|---|
| Quick settings | 384x456 to 900 | 4 wide tiles of 62 (Wi-Fi, Bluetooth, sound output, power mode): badge 36, name, state; on = accent at 28% and a filled badge. Light and sound sliders 40 with the sign and the value inside; a click on the loudspeaker mutes. 8 small tiles of 68, filled with the accent when on. Foot 36: battery, lock, settings, power. The arrow of a wide tile opens its choices in the same panel, which slides 56 sideways; Back returns. MA: none, direct controls. Under them, a row of 44 for each drive that can be taken away, then the icons of the programs in the background (24 in cells of 40, 2 rows at most). It grows to 900, then scrolls above its foot. The small tiles and their order are chosen in the settings. |
| Start | 740x292 to 504 | Only apps: a grid of 7, cells 100x92, icon 48, the pinned ones first, then two rows of those opened most often; the search finds every app of the PC; field 48 at the bottom. Typing filters the grid, the best hit first and selected; arrows move, Enter opens, a right click pins. Icons are read ahead, so that the grid opens complete |
| Notifications | 400x var | Newest at the bottom, by app; row 56, up to 3 text lines when focused; inline reply 44. MA: Clear all (undo 5 s) |
| Mail | 440x600, 920x600 when reading | Tabs All/Unread 32; rows 64: sender 14/600, subject, time; unread = 8 dot + weight. Right: reading pane 480, plain text 14/22, max 66 characters. MA: Reply. V: pane replaces the list |
| Phone | 400x var | Line: name, battery, signal; actions 3x 44 (send file, clipboard, ring); messages, reply under the message; incoming file progress. MA: Send file. Pairing shows the key at 32 tabular |
| Notes | 840x560 | List 264: field 40, rows 56, notebooks as a menu in the title. Editor 528: title 20/600, text 14/22, status "Saved 14:02". MA: New note. V: same |
| Calendar and day | 760x480 | Left 320: month 7x6 cells 40x40, today accent fill, event = 1 to 3 dashes 6x2. Right 392: day timeline, 48 per hour, now line 2 px accent, tasks under. MA: Add event. V: stacked, 400x880 |
| Clock, timer, alarm | 400x440 | Three text tabs; figure 56; timer: figure is editable in place, presets 1 5 10 25; remaining = ring of 212 that empties around the figure; alarm rows 56 + toggle. MA: Start or Pause |
| Calculator | 322x412 | Figure 32 right, expression 14 over it (104 high); keys 4x5 of 68x48, gap 6; digits `s2`, operators `s1`, equals accent. History by scrolling the display. MA: = |
| Music | 420x276, 420x640 with lyrics | Cover 132 r 8 left, title 20/600 two lines, artist 14; seek row 32 with both times; controls 44 / 56 / 44; output device line. Cover colour is not used on the panel. MA: Play/Pause. Lyrics 20/30, current line `text1`, others `text3` |
| Your day | 360 x content, 480 at most | Greeting 12, date 14/600, time 32 right. Card 68 with the week, today on an accent circle, a dot under a day that holds something; it opens the calendar. Notices, timer, what is left today, then a field that adds a line and says what it understood |
| Processor, memory | 340x396 | Name 14/600 left, time since the start or GB right, sign of the Task Manager. Card 72: ring 44 and percent 20 for the memory; percent 20, processes and the last 24 readings for the processor. Six rows of 38: icon 24 (or the first letter on a tile), name, value `text2`; the end sign shows under the pointer. Ending asks in the row, and a double click does not answer. A program of Windows cannot be ended. Read each second, only while open |
| Graphics card, disks, network | 340 x content | Name 14/600 left; name of the card, free space or kind of connection right, never the name of the network. Cards 72 with the value 20 and the last 24 readings: one for the graphics card, download and upload for the network. Disks: a row of 38 for each fixed drive, used and total, bar 4; a click opens it in Explorer |
| Downloads | 400x var | Row 72: name (middle ellipsis), "414 MB of 1.2 GB, 17 s left"; ring 40 around the icon; pause and cancel 32 right. Finished: Open folder. MA: Pause all |
| Sound | 400x var | Output list (radio rows 44), master slider 56, app rows 56: icon 24, slider, mute; input list with a live level line 4. MA: none |
| Discord call | 360x var | Time 32, members rows 44: speaking = 3 px `ok` bar left + "speaking"; mic, deafen 44 with state words; volume per member on hover or focus. MA: Hang up, `danger` with Ink text |
| Spaces | 520x var | Rows 72: number key, name, icons 20 of its apps, small window map 96x54. MA: Save this layout |
| Session restore | 480x var | Date of the session, rows 44 with checkbox, app, window title, target screen; missing apps listed last with reason. MA: Restore 7 windows (real count) |
| Tiling | 440x320, V 440x432 | 9 layouts 128x72 drawn as real screen ratio (V: 72x128), current windows shown in the zones, its name under each; choosing one applies it, and the two gaps, between and around, follow their sliders. MA: Arrange, then Put back. Drop zone on screen, also where the next window opens: 2 px accent outline + accent 12%. Tabs of a group: a sheet of 32 above it, tabs of 240 at most with icon 16 and title. The active window has the border of Windows in the bright accent |
| Settings | 880x640 | Column of 216 on its own sheet: field, then six pages with a sign. On the right the title, then groups of rows on cards r 16. Row 56: name 14 over one line that says what it does, control at right. Change applies at once, "Undo" 5 s. V: same |
| Look | 400x var | 7 rows 56: name + its own slider drawn live at right (96 wide); accents 8 swatches 32 with names; motion Bouncy / Calm. Panel and bar restyle at once. MA: Keep (Esc reverts) |
| Power | 320x var | Lock, sleep, sign out, restart, shut down: rows 48, sign and words. The battery of each device is a small ring. Restart and shut down ask in the same row: "Shut down" hold 700 ms or Enter twice; unsaved apps are named. MA: none |
| Right-click menu | 260 min, 340 max | Opens from the pointer corner, r 12, Close-speed spring without bounce, 140 ms max. Rows 32, glyph 16, text 13, shortcut `text3`. First group = 4 text+glyph rows, not an icon strip. Delete last, `danger` glyph. Submenu 200 ms delay with a triangle safe area |

Alt+Tab, commits when Alt is released; shown only after 60 ms so a quick tap does not flash; titles always visible, minimized windows marked in words.
| Name | Construction | Size |
|---|---|---|
| **Carousel** (default) | The selected window in the middle, with its icon, title and app on a card under it; the others recede on both sides, smaller and fainter, with their icon. A dark veil over the blurred screen is behind all of them. No overlap. It turns on a spring by the shortest way, also with the wheel; a click on a side brings a window to the middle, a click there goes to it | middle 46% of the width, sides 32% and 16% of it; V 50% |
| **Shelf** | Thumbnails 150 high on one common floor line; the selected one is 190 high; title under the floor | w max 1600, wraps to 2 rows; V 1000 |
| **Index** | Title list 360 left, rows 40; preview 720x450 right | 1112x482; V preview above |
| **Atlas** | Both screens drawn small with windows at their true place; selected in front, others 45% | 900x560 |
| **Pair** | Current and next window at 560 wide side by side, others as icons 32 under | 1160x440; V stacked |
| **Column** | One vertical list, thumbnail 160x90 + title + app | 480 x var, best on V |
| **Glyph** | Icons 48, one line, title of the selection 20/600 | w var x 136 |
## 7. Icons and pointers
- Segoe Fluent Icons for every standard action, 16 (bar, rows), 20 (tiles), one weight, never recoloured at rest. Checked by rendering on this PC: Wi-Fi E701, Bluetooth E702, light E706, night E708, airplane E709, note E70B, add E710, close E711, more E712, settings E713, mail E715, pin E718, call E717, hang up E778, mic E720, search E721, back E72B, refresh E72C, lock E72E, check E73E, delete E74D, mute E74F, sound E767, play E768, pause E769, next E893, previous E892, chevron E76C, calendar E787, power E7E8, headphones E7F6, clock E823, timer E916, download E896, copy E8C8, phone E8EA, calculator E8EF, bell EA8F, windows E7C4, all apps E8A9.
- Drawn by us only for Ledge ideas: launcher, spaces, tiling, session, stem, battery (real level). 16 grid, stroke 1.25, round caps, 1 padding, and one shared rule: every glyph stands on a flat 10-wide base line. Launcher = two unequal blocks on that line, not a grid of four.
- **Pointer set "Plumb".** Arrow 12x19: vertical left edge, 40 degree right edge, cut flat at the bottom, no tail. Body Ink, 1.5 white outline, 1 px shadow; light variant inverted. Hand = same arrow with a 6x2 accent floor. Text = 2 px bar with flat feet 7. Resize = two arrowheads with a gap of 3. Busy = 18x6 level tube whose bubble moves end to end in 1.2 s; working = arrow + tube. Unavailable = arrow + flat bar, not a red circle. 17 Windows roles, `.cur`/`.ani` at 32, 48, 64, 96; hot spot on the exact tip pixel; restored by the guardian.
## 8. Avoid
- Template look: purple-to-blue gradients, glass blur, glowing edges, coloured shadows, everything a round card in a round card, equal 4x3 icon grids, circles behind every icon, sparkles for "smart" functions, emoji.
- Filler: fake dashboards (memory ring next to a to-do), decorative charts, dancing music bars, centred empty-state drawings, slogans. Empty state = one sentence + the action.
- Clichés of the genre: white filled pill sliders, notched meters, dots to choose a style, tilted overlapping windows, icon strip on top of the menu, countdown ring on the close button.
- Craft faults: text under 12, half-pixel lines (snap to device pixels at every scale), icons centred by box instead of by eye, figures that shift width, two filled buttons side by side, state by colour alone, animation that delays input, bounce on menus or on closing.
- Acceptance: test each panel over white, black, orange and busy wallpapers, at 100%, 125% and 150%, with keyboard only, with animations off, and with Windows contrast themes (then system colours replace all tokens).
