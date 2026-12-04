# Lintel

A dynamic-island style notch for **Windows 10/11** and **macOS 14+**, written in Rust with Tauri 2.

Lintel turns the top-center of your screen into a live hub: a small black notch that widens
to show what is happening right now, and opens into a panel with your media, coding agents,
timers, downloads, a file shelf, calendar, clipboard, notes, quick toggles and system stats.

The name, the icon and the design are original to this project. Nothing is copied from any
existing notch app.

```
┌──────────────────────────┐      idle      a small black pill
└──────────────────────────┘
┌────────────────────────────────────────────────────────┐
│ ♪ Nocturne in Amber   ⣿⣷⣶⣿⣷   ⇩ 42%  │      live      the most important things, side by side
└────────────────────────────────────────────────────────┘
┌────────────────────────────────────────────────────────┐
│ Lintel                        tabs · Home Media Agents… │
│                                                        │      expanded    hover or click, Esc closes
└────────────────────────────────────────────────────────┘
```

## Status: step 1 of 9 — the shell

This repository is being built in the order in the brief. **Only step 1 exists so far**, and
it is deliberately honest about that: every module is registered, listed and controllable,
but each one reports "not built yet" until its step lands.

| Step | Area | State |
| --- | --- | --- |
| 1 | Notch window, three sizes, panel + tabs, tray, settings file, global shortcut, module framework, `--demo` | **done** |
| 2 | Media (now playing, meter, seeking, lyrics later) | planned |
| 3 | Coding agents (`lintel scan`, watchers, notifications) | planned |
| 4 | Timers, System | planned |
| 5 | Downloads, Shelf | planned |
| 6 | Calendar | planned |
| 7 | Clipboard, Scratchpad, Quick toggles | planned |
| 8 | Lyrics, audio visualiser polish, precise-mode hooks | planned |
| 9 | Packaging (NSIS + dmg) and this README | planned |

What the shell already does:

- A top-center window that is always on top, transparent, with no taskbar or Dock icon.
- Three sizes with spring transitions: **idle** (pill or fully hidden), **live** (wider, with one
  or two activities), **expanded** (a 5-tab panel below the notch).
- Idle/live are driven by the activity engine; the panel opens on hover after a delay, on click,
  or on scroll-down, and closes on pointer-leave after a delay, on Esc, or from the shortcut.
  Because the notch window never takes focus, Esc is claimed as a global shortcut only while the
  panel is open and released again as soon as it closes.
- A configurable live-activity priority order with rotation when several things are happening.
- `--demo` fakes a rotating set of activities so the shell can be judged without any integration.
- Tray (Windows) / menu bar (macOS) icon: show/hide, settings, pause all features, quit.
- A global shortcut (`Ctrl+Alt+Space`, `Cmd+Option+Space`) that toggles the panel.
- `settings.json` in the OS config directory, a settings window generated from a Rust schema
  (one page per module, General, Live activity, Permissions, About), and start-at-login.

## Build

Requirements: Rust (stable), [Bun](https://bun.sh) (or npm), and the platform toolchain.

### Windows 10/11

```powershell
# Rust + the MSVC linker (link.exe) and the Windows SDK are required
winget install Rustlang.Rustup
winget install Microsoft.VisualStudio.2022.BuildTools --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"

bun install
bun run dev          # terminal 1: Vite on 127.0.0.1:1420
cargo run --manifest-path src-tauri/Cargo.toml -- --demo   # terminal 2
```

### macOS 14+

```bash
xcode-select --install
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

bun install
bun run dev
cargo run --manifest-path src-tauri/Cargo.toml -- --demo
```

### Installers (step 9)

```bash
bun install
bun run tauri build        # Windows: NSIS installer · macOS: .dmg
```

Outputs land in `src-tauri/target/release/bundle/` (Windows:
`bundle/nsis/Lintel_0.1.0_x64-setup.exe`). The **Installers** workflow builds the same files on
GitHub and keeps them as artifacts (Actions → Installers → Run workflow). They are unsigned, so
Windows Smart App Control or SmartScreen will warn about them.

### Command line

```bash
lintel --demo              # run the GUI with simulated live activities
lintel scan                # print coding-agent sessions (arrives in step 3)
lintel hook <event>        # receive one Claude Code hook (arrives in step 8)
lintel uninstall-hooks     # remove the hooks Lintel added (arrives in step 8)
```

## Feature and OS support

| Feature | Windows 10/11 | macOS 14+ | State |
| --- | --- | --- | --- |
| Notch window, sizes, panel, tabs | yes — simulated notch, `WS_EX_TOOLWINDOW` + `WS_EX_NOACTIVATE` | yes — wraps the camera notch via `safeAreaInsets` / `auxiliaryTopLeftArea`; level above the menu bar | done |
| Tray / menu bar icon | yes | yes | done |
| Global shortcut | yes | yes | done |
| Settings window + JSON settings | yes | yes | done |
| Live activity priority + rotation | yes | yes | done |
| `--demo` activities | yes | yes | done |
| Media / now playing | SMTC (`windows` crate) | MediaRemote bridge, AppleScript fallback for Music/Spotify | step 2 |
| Coding agents | transcripts + `notify` | transcripts + `notify` | step 3 |
| Timers | yes | yes | step 4 |
| System stats | `sysinfo` | `sysinfo` | step 4 |
| Downloads | folder watcher | folder watcher | step 5 |
| Shelf | drag in/out | drag in/out | step 5 |
| Calendar | ICS/webcal only | ICS/webcal + EventKit | step 6 |
| Clipboard history (off by default) | yes | yes | step 7 |
| Scratchpad | yes | yes | step 7 |
| Quick toggles | dark mode, mute, DND, lock, keep awake, camera | same, DND/lock via Accessibility | step 7 |
| Lyrics (LRCLIB, opt-in) | yes | yes | step 8 |
| Audio visualiser | WASAPI loopback | simulated (no cheap public API) | step 8 |
| Precise-mode agent hooks | yes | yes | step 8 |

Not in version 1, by design: mirroring other apps' notifications, replacing the OS
volume/brightness popups.

## What is verified, and where

Built and checked on **Windows 11** only. The macOS code paths are written against the real
APIs but have not been executed on a Mac from this machine; treat them as unverified until
they are tried. The two things that matter there are the window level
(`NSStatusWindowLevel` + 1, `objc2`) and notch detection (`NSScreen.safeAreaInsets`).

Because Windows Smart App Control on that machine refuses locally compiled binaries, the checks
that need to run code live in CI (`.github/workflows/ci.yml`), on both supported targets:

| Job | What it runs |
| --- | --- |
| Frontend | `bun install`, `tsc --noEmit`, `vite build` |
| Format | `cargo fmt --all --check` |
| Rust (Windows + macOS) | `cargo clippy --all-targets -- -D warnings`, `cargo test` |

Anything that only fails at runtime (the tray, the notch geometry, animation timings) is still
only verifiable by running the app on a machine without Smart App Control.

## Architecture

```
src-tauri/src/
  main.rs           argument dispatch, then the GUI
  app.rs            setup, tray, global shortcut, settings window
  runtime.rs        state, window layout per screen, tick loop, snapshots
  commands.rs       the only surface the frontend can call
  activity.rs       live activities, priority order, rotation, demo generator
  settings.rs       settings model, atomic JSON persistence, settings schema
  modules/          one file per module behind the Module trait
  platform/         windows.rs, macos.rs (window level, ex-not styles, login item)
src/                notch and settings frontends (plain TypeScript + CSS)
```

Every module is a `Module` with `start`, `stop`, `state`, `handle_action` and `live_activity`.
All state, watching and OS calls live in Rust; the frontend renders snapshots pushed over a
Tauri event and sends user intent back as commands.

Performance targets for later steps: under 1% CPU idle, under 120 MB RAM, modules poll only
while visible or live. In step 1 the tick loop wakes ten times a second to rebuild a snapshot,
and skips emitting when nothing changed.

## Privacy

No telemetry, no accounts. The only network calls the finished app will make are the ones you
turn on (LRCLIB lyrics and your own ICS calendar URLs). Coding-agent data is read-only.

## Uninstall

Windows:

- Uninstall **Lintel** from Settings → Apps (or run the NSIS uninstaller in the install folder).
- Delete `%APPDATA%\Lintel\settings.json` (and the `%APPDATA%\Lintel` folder).
- If start-at-login was on, remove the `Lintel` value under
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (the uninstaller does this too).

macOS:

- Quit Lintel, then move **Lintel.app** from `/Applications` to the Bin.
- Delete `~/Library/Application Support/Lintel/settings.json`.
- Delete `~/Library/LaunchAgents/app.lintel.notch.plist` if start-at-login was on.

Nothing else is created in step 1: no services, no kernel extensions, no system-wide settings.
Later steps will add their own stores here (shelf items, clipboard history, notes) and this
section will list them.

## Troubleshooting

**Windows says "An Application Control policy has blocked this file" when running a build.**
That is Windows Smart App Control refusing an unsigned binary that it has not seen before,
which includes everything you compile locally. Either turn Smart App Control off
(Windows Security → App & browser control → Smart App Control) or build on a machine without
it. Signed release builds are not affected.

## Licence

MIT. See [LICENSE](LICENSE).
