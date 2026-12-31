# Ledge and Explorer

How Ledge draws the right-click menu of folders and moves windows to their icon, what it loads
where, and how to try it safely. Both features are off until the user turns them on.

**State: this code compiles. Nothing in it has run yet.** Every statement about the behaviour of
Windows marked "to check" must be seen once before anyone relies on it.

## What is loaded where

| Part | Process | Loaded by |
| --- | --- | --- |
| `ledge_hook.dll` | `%WINDIR%\explorer.exe`, on the threads that show a folder | `SetWindowsHookExW(WH_GETMESSAGE)`, one hook per thread |
| Menu entries, shell extensions, drawing | Ledge | - |
| Window animation | Ledge | Nothing enters another program |

Before it hooks a thread, Ledge checks the full path of the process and that it is not elevated.
There is no global hook, no `CreateRemoteThread`, no change to the code of Explorer and no registry
value.

## Right-click menu

1. The hook sees the right button, the menu key or F10 go down inside a folder view. It subclasses
   that view (`SetWindowSubclass`) for this one click.
2. `WM_CONTEXTMENU` arrives. The subclass removes itself, then sends 24 bytes to Ledge with
   `WM_COPYDATA`, and waits 100 ms at most.
3. Ledge checks the size, the version, the age, the class of the view and its process, then answers.
4. If Ledge accepted, Explorer shows nothing. In every other case Explorer shows its own menu.
5. Ledge finds the folder through `IShellWindows`, reads the selection, builds the same
   `IContextMenu` in its own process and draws it.

Explorer also keeps its own menu for Shift+right-click, for the titles of the columns, and when more
than 500 files are selected.

### Choices that were refused

| Way | Why not |
| --- | --- |
| `CreateRemoteThread` | Undocumented for this use, and looks like an attack to security software |
| Replacing functions inside Explorer | Breaks with updates of Windows; a mistake ends Explorer |
| `WH_MOUSE_LL` | Every mouse move of the computer would wait for Ledge, games included |
| `WH_CALLWNDPROC` | Sees `WM_CONTEXTMENU` but cannot stop it |
| Hiding `WM_RBUTTONUP` | The list waits for it to know whether a drag starts |

### How the DLL leaves

- Feature turned off, or Ledge closed normally: the hooks are removed, and each thread gets an empty
  message so that Windows unloads the DLL.
- Ledge killed: Windows removes the hooks. A view that was between the press and the menu keeps the
  DLL in memory, unused, until Explorer restarts. Unloading it would remove code that may run.
- While Explorer holds the DLL, the file cannot be replaced. Turn the feature off before an update.

### When something fails

| Failure | Result |
| --- | --- |
| Ledge is closed or hangs | Menu of Windows, after 100 ms at most |
| The folder cannot be read, or its thread needs more than 1 s to find the selection | Menu of Windows |
| The menu cannot take the keyboard | Menu of Windows |
| Entries need more than 100 ms | First rows are shown; the others are added when they arrive |
| Explorer ends within 60 s of a load or a menu | Counted. The second time, the switch goes back to off |
| A shell extension crashes | **Ledge ends**, not Explorer. The guardian brings the taskbar back |

The count of crashes is kept in memory: it restarts at zero with Ledge. It only watches the Explorer
that owns the desktop, not a separate process for folder windows.

The DLL cannot catch its own panics: the release profile aborts. Its lints therefore refuse
everything that can panic (indexing, plain arithmetic, `unwrap`).

## Windows that move to their icon

Nothing is loaded into other programs.

- **From the bar.** Ledge minimises the window and moves a live picture of it
  (`DwmRegisterThumbnail`) in a window that lets clicks through. The real window stays minimised
  during the whole flight, so a second click only turns the picture back. At the end, Ledge restores
  the window. `DWMWA_TRANSITIONS_FORCEDISABLED` stops the animation of Windows during the flight and
  is always given back.
- **From elsewhere** (title bar, keyboard, the program itself). While the feature is on, Ledge keeps
  the animation of Windows off for the windows on screen that have an icon in the bar, and flies the
  picture itself. A window restored halfway turns the picture back from where it is. The real window
  is then already visible below the picture: Ledge never hides the window of another program.
- **Not reversible halfway:** minimising during a restore that Windows animates (Alt+Tab, a second
  Win+D), because the place of its picture cannot be read.

If Windows refuses the picture or the attribute, the click works without the flight of Ledge.

If Ledge is killed, the animations of Windows (minimise, and probably maximise) may stay off for the
windows that were on screen, until each one closes. A usual exit, or turning the feature off, gives
them back. If Ledge is killed during a flight that started from the bar, that window stays minimised.

### To check

- `DWMWA_TRANSITIONS_FORCEDISABLED` on the window of another program. Microsoft does not document
  it, and a user reports that it fails on Windows 11.
- Whether the picture of a window keeps its content while the window is minimised.
- Whether Windows follows the answer of Ledge or the one of its own taskbar to `HSHELL_GETMINRECT`.
- The size of that answer. Other taskbars write four 16-bit numbers, the header says 32-bit.

## First run

Do it when no game, copy or unsaved work is open. Stop at the first step that fails.

### Prepare

1. Save everything. Close the folder windows that matter.
2. Open Task Manager and leave it open. Its "Run new task" with `explorer.exe` brings the desktop
   back even without a taskbar.
3. Keep a terminal ready with this command, which ends Ledge and so removes every hook:
   `taskkill /im ledge.exe /f`, then **always** `ledge.exe restore` from the folder of Ledge: the first command also stops the
   guardian, so only the second one gives the taskbar and the pointers back
4. Build the whole workspace: `cargo build --release --workspace`. Check that `ledge.exe` and
   `ledge_hook.dll` are in the same folder and that both are 64-bit.
5. Run the tests: `cargo test --workspace`. The ones for these two features load nothing into Explorer.
6. Start Ledge with both features off. In the terminal, `tasklist /m ledge_hook.dll` must list
   nothing.

### Window animation first: it cannot harm Explorer

7. Turn on "Windows that open from their icon". Open Notepad. Click its icon: the window goes to the icon. Click
   again: it comes back.
8. Click twice quickly: the picture turns back halfway without a jump.
9. Minimise with the button of the title bar, then restore before the end: one single animation must
   play, and turn back. Try Win+M and Win+D too, and look at maximising and closing.
10. Repeat with a maximised window, a window on the second screen and a browser playing a video.
11. Turn the feature off. The animation of Windows is back for the same windows.

### Then the menu, on the desktop only

12. Close every folder window. Turn on "Right-click menu". `tasklist /m ledge_hook.dll` must list
    `explorer.exe`, and `ledge.exe` once the feature is on, and nothing else.
13. Before any click, turn it off again. Within a few seconds the list must be empty. This proves the
    way out before the way in.
14. Turn it on. Right-click the empty desktop: menu of Ledge. Press Escape.
15. Shift+right-click: menu of Windows. Right-click, then "Show the Windows menu": the same.
16. Make an empty text file for the test. On it, try Open, Copy, Rename, Properties, then Delete.
17. Try the submenus "New" and "Open with", the menu key and the arrow keys.

### Then folders

18. Open one folder. Repeat steps 14 to 17, then with several files, with two tabs, and on the
    titles of the columns (menu of Windows expected).
19. Drag a file with the right button: the menu of Windows for "Copy here" must still come.
20. End Ledge with the command of step 3 while its menu is open. Right-click: menu of Windows, and
    Explorer still runs.
21. Turn the feature off and look at the Event Viewer (Windows Logs, Application) for errors of
    `explorer.exe`.

### If something goes wrong

- The menu does not come: Shift+right-click still gives the one of Windows. Turn the feature off.
- Explorer does not answer: end Ledge with the command of step 3 first, then restart Explorer from
  Task Manager.
- Explorer keeps crashing: end Ledge, delete `ledge_hook.dll`, start Ledge again. Without the DLL
  the feature cannot load anything.
