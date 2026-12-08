# Third-party notices

Thak Library is released under the MIT licence (see `LICENSE`). It includes or downloads the
following third-party work, each under its own licence.

## Bundled in the source

| Component | Where | Licence |
|---|---|---|
| json.lua, by rxi | `bridge/json.lua` | MIT |
| Grenze Gotisch, The Grenze Gotisch Project Authors | app, skin and site fonts | SIL Open Font License 1.1 |
| New Rocker, Pablo Impallari, Brenda Gallo, Rodrigo Fuenzalida | app and site fonts | SIL Open Font License 1.1 |
| Texturina, The Texturina Project Authors | app and site fonts | SIL Open Font License 1.1 |
| Big Shoulders Display / Text, The Big Shoulders Project Authors | app, skin and site fonts | SIL Open Font License 1.1 |

The app takes the fonts from the `@fontsource` packages; the skin build (`skin/tools/fonts.py`)
copies them with their licence. The full licence text is in `site/fonts/OFL.txt`.

## Bundled in the installer (downloaded at build time, not in git)

| Component | Source | Licence |
|---|---|---|
| Vosk small Italian model (`vosk-model-small-it-0.22`) | alphacephei.com/vosk/models | Apache 2.0 |
| Whisper large-v3-turbo weights, ggml format | huggingface.co/ggerganov/whisper.cpp | MIT (OpenAI Whisper) |
| Silero VAD v5.1.2, ggml format | huggingface.co/ggml-org/whisper-vad | MIT |

## Libraries

Rust crates (see `src-tauri/Cargo.lock`) and npm packages (see `package-lock.json`) are used
unmodified, under MIT, Apache 2.0, BSD, ISC, Zlib, Unicode-3.0 or the Unlicense, with these exceptions:

- **MPL-2.0**, used unmodified: `symphonia` (audio decoding), `serialport`, `cssparser`,
  `selectors`, `dtoa-short`, `option-ext`. Their source is available on crates.io.
- `whisper-rs` (Unlicense) wraps **whisper.cpp** (MIT).
- `vosk-browser` (Apache 2.0) wraps **Vosk** (Apache 2.0).

## Trademarks

REAPER is a trademark of Cockos Incorporated. Windows is a trademark of Microsoft Corporation.
VST is a trademark of Steinberg Media Technologies GmbH. Thak Library is an independent project,
not affiliated with or endorsed by any of them.
