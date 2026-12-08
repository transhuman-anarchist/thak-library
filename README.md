# Thak Library

A plugin library for REAPER on Windows. Thak Library sits next to REAPER, indexes every VST, VST3,
CLAP and JSFX you have, uses each plugin's own window as its cover, and loads it on the selected
track with a click or a key. Free and open source, MIT licence.

**Download and overview:** https://thaklibrary.netlify.app
· *Italiano: [README.it.md](README.it.md)*

## Features

- **Library**: VST2, VST3, CLAP, JSFX, REAPER stock effects and saved presets, read from REAPER's
  own caches. Search, filters by brand, category and format, decks, shelves, favourites.
- **Covers**: each plugin's window is captured automatically and used as its card.
- **Loading**: on the selected track (end of chain) or on the selected item as take FX. Every load
  is one undo step in REAPER.
- **Keys and MIDI**: any plugin, tone preset or REAPER action on a key or a MIDI note, with
  conflict warnings read from `reaper-kb.ini` and MIDI learn.
- **Four shapes**: full window, Sidecar (docked column), Mini (under the cursor), Ring (hold a key).
- **Tone presets**: effect chains saved as standard `.RfxChain` files, with instrument, tags and variants.
- **Live mode**: a bank of 16 presets from MIDI notes, CC or Program Change, full-screen display,
  double-hit protection.
- **Remote**: phone remote over the local network or the PC's own hotspot, installable as a PWA,
  with offline voice control (Whisper on the PC via Vulkan, or Vosk on the phone).
- **FX box**: replaces REAPER's "Add FX" browser (hold Shift for REAPER's own).
- **Library health**: duplicates, recoverable space, plugins REAPER can't load, plugins missing from projects.
- **Thak skin** for REAPER (`skin/`) and **Thak Show** (`show/`), a live console: drum-hit detection,
  DMX over Art-Net, sACN or Enttec USB Pro, OSC, scenes on a projector, LTC/MTC timecode, cues.

## How it talks to REAPER

No REAPER extensions. A Lua script (`bridge/bridge.lua`) runs inside REAPER in a `defer` loop and
exchanges JSON files with the app through a folder (`%APPDATA%\REAPER\thak-library-ipc\`): the app
writes `in\<id>.json` with an atomic rename, the script answers in `out\<id>.json`, and a heartbeat
file says whether REAPER is alive. Every command that changes the project is wrapped in an undo block.

The app never writes `reaper.ini` or your projects. It writes only in its own folders, in
`FXChains\Thak Library\`, and, after asking in the setup wizard, the startup script, the skin and
the Thak JSFX. The uninstaller removes what it added.

## Repository layout

| Path | Contents |
|---|---|
| `src/` | Frontend: React, Vite, TypeScript, Zustand |
| `src-tauri/` | Backend: Rust, Tauri 2 (SQLite index, global keys, window capture, MIDI, LAN server, voice) |
| `bridge/` | The ReaScript bridge and `json.lua` |
| `skin/` | Thak skin for REAPER: theme generator (Python), Lua scripts |
| `show/` | Thak Show JSFX and their images |
| `tools/` | Node and PowerShell scripts to test the bridge and prepare a build machine |
| `site/` | The website (static, deployed on Netlify) |

## Building

Windows 10/11 64-bit. Once, from PowerShell in the project folder:

```
powershell -ExecutionPolicy Bypass -File tools\prepara.ps1
```

It installs, with winget, Visual Studio Build Tools (C++), Rust, Node.js, CMake, Ninja, LLVM and the
Vulkan SDK, then runs `npm install` and downloads the voice models (~625 MB, outside git). Open a new
terminal afterwards. Then:

```
npm run tauri dev     # development
npm run typecheck     # tsc --noEmit
npm test              # frontend tests (vitest)
cargo test            # backend tests, from src-tauri/
npm run skin          # build the REAPER skin (Python)
npm run installer     # NSIS installer, copied to installer\
```

Build notes: the Cargo target folder is `C:\Users\Public\tlb` (see `src-tauri/.cargo/config.toml`)
because whisper.cpp creates very deep paths and some tools fail on an apostrophe in the profile path.

To run the bridge by hand during development: in REAPER, Actions › Load ReaScript, pick
`bridge/bridge.lua` and run it.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Code comments and the user interface are in Italian.

## Support

Thak Library is free. If it helps you, you can support it with a voluntary contribution:
https://ko-fi.com/thakthak

## Licence

MIT, see [LICENSE](LICENSE). Third-party components: [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

REAPER is a trademark of Cockos Incorporated. Thak Library is an independent project, not affiliated
with or endorsed by Cockos.
