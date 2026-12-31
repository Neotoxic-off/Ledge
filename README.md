# Ledge

A personal Windows 11 bar, written in Rust. It replaces the taskbar with floating pills, and gives the taskbar back
whenever it stops, even after a crash.

Ledge is under construction: see [the feature list](docs/ROADMAP.md).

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
