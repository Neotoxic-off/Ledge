# Ledge

One dark bar in place of the Windows 11 taskbar, written in Rust and drawn with Direct2D. It holds your apps, the
tools you reach for every day and the state of the PC, and it hides when you do not use it. The Windows taskbar comes
back whenever Ledge stops, even after a crash.

## What it does

- **Apps**: pinned and open apps with live previews, their volume under the wheel, and Start: the pinned and most used apps, a search for the others.
- **Tools in the bar**: notes, calendar, your day, timer, calculator, mail, spaces and more. You choose which, and
  their order.
- **Windows**: a carousel for Alt+Tab, automatic tiling in a spiral, a border around the active window, spaces that open
  a set of apps at their place.
- **System**: sound, quick settings, notifications, downloads, music, login codes ready to paste.
- **Looks**: eight styles, eight accents, animations that are bouncy, calm or off.

See [the feature list](docs/ROADMAP.md) for what is done and what is not. Ledge is under construction.

## Before you run it

Ledge needs Windows 11 on a 64-bit Intel or AMD processor. It is a personal project, and its program is not signed:
Windows may warn you. While it runs, it hides the taskbar and listens to the shortcuts you give it. The right-click
menu loads a small library into Explorer, and is off until you turn it on. No system file is changed.

## Use

```
cargo build --release --workspace        # the program, and the library for the right-click menu beside it
target/release/ledge.exe                 # start
target/release/ledge.exe restore         # stop, and give the Windows taskbar back
target/release/ledge.exe uninstall       # leave Windows as it was, and ask what to keep
```

## Check

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo nextest run --workspace
cargo deny check
powershell -File tests/taskbar.ps1       # on the real desktop, about 15 seconds
```

## Release

Set the version in `Cargo.toml`, then push the matching tag, such as `v0.2.0`. GitHub builds the program and publishes
the release that Ledge offers as an update.

## Documents

[Architecture](docs/ARCHITECTURE.md) · [Design](docs/DESIGN.md) · [Features](docs/ROADMAP.md) ·
[First start inside Explorer](docs/EXPLORER.md)

## Licence

Ledge is free software under the [GNU General Public License, version 3](LICENSE). Each release comes with the licences
of the libraries it is built with.
