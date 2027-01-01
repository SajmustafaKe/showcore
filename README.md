# showcore

A church presentation tool written in Rust (Tauri 2, Svelte 5). Scripture, songs and a service plan on one screen, with English and Swahili as first-class languages. Built to cover what a small church needs from FreeShow, TheOpenPresenter and Bible Song Pro in one app.

![The operator window with a song live](docs/screenshots/operator-live.png)

*The operator window: service order in the middle, the slides of the selected item below it, the live output on the right. Red means on air.*

## What it does

- **Scripture**: type a reference or words from a verse, with several Bibles installed (KJV, WEB and Swahili ship with the app). Live Scripture can listen and show the verse being read.
- **Songs**: library with sections, a translation shown under the original, and lyrics pasted in and tidied into slides.
- **Service plan**: songs, passages, media and slide decks in order; import from Planning Center.
- **Slide editor**: free text boxes, pictures and backgrounds, with undo and an unsaved-changes check.
- **Output**: full screen or lower third on a second display, a stage monitor, and a browser page for OBS or vMix. Alerts, countdowns and on-screen drawing.
- **Control from outside**: phone remote, REST link (Stream Deck, Companion), OSC and MIDI. Pads and keys are bound to Next, Previous, Clear, Undo, item, slide or OBS scene.
- **OBS**: switch scenes through OBS WebSocket when you go live.
- **AI Assistant** (optional): a chat in the library that proposes changes, such as building a service from a request or tidying lyrics. You accept or reject each one. It uses a cloud model with a key you supply.
- Secrets (OBS password, Planning Center secret, Assistant and voice keys) are stored in the macOS Keychain.

## Documentation

- [User guide](docs/user-guide.md): every screen, step by step
- [Reference](docs/reference.md): keys, links, files, troubleshooting
- [Getting updates](docs/updating.md) and the [Releases page](https://github.com/SajmustafaKe/showcore/releases); what changed is in the [changelog](CHANGELOG.md)

## Install

Easiest: download the Mac `.dmg` (Apple Silicon or Intel) or the Windows installer (new, untested) from the [latest release](https://github.com/SajmustafaKe/showcore/releases/latest), drag showcore to Applications, and see [Getting updates](docs/updating.md) for the first-launch steps. To build from source instead:

It is developed and tested on macOS (Intel, macOS 26). Apple Silicon builds and Windows installers are made by the release workflow but not yet tested by hand.

You need [Rust](https://rustup.rs) (1.98 or newer), [Node.js](https://nodejs.org) (a recent version; 26 was used) and the Xcode command line tools.

```bash
git clone https://github.com/SajmustafaKe/showcore.git
cd showcore
npm install
(cd ui && npm install)
export CXXFLAGS="-D_LIBCPP_DISABLE_AVAILABILITY"   # needed on recent macOS
npx tauri build
```

The app is at `target/release/bundle/macos/showcore.app`. Copy it to `/Applications`. The build is unsigned, so macOS may block the first launch: run `xattr -dr com.apple.quarantine /Applications/showcore.app`, or right-click the app and choose Open. macOS may also ask for Keychain access, so choose Always Allow.

To work on it, run `npx tauri dev`. Checks: `cargo fmt`, `cargo clippy --workspace --all-targets`, `cargo test --workspace`, `npm run check` in `ui/`, and `npm run e2e` in `ui/` (browser tests of the real UI against a stubbed backend; first run needs `npx playwright install chromium`).

## First run

1. Open **Settings** to pick the language (English or Swahili) and the Bible.
2. Press **Open / refresh outputs** to put the output on the second display.
3. Add songs and passages to the service, then press **Next** (or Space) to go live.
4. Optional: start the **Phone remote** in the side panel; OBS setup is in [`obs/README.md`](obs/README.md). For the AI Assistant, open its tab in the library and enter a key.

Your data (songs, services, themes, settings) is in `~/Library/Application Support/dev.showcore.app` and survives updates.

## Layout

| Path | What |
|---|---|
| `crates/model`, `engine`, `protocol`, `scripture`, `store` | Service model, live state machine, commands, reference parsing, SQLite library |
| `src-tauri` | The app: windows, outputs, remote server, OBS, MIDI/OSC, Assistant, Keychain |
| `ui` | Svelte UI: `operator`, `output`, `stage` |
| `data/bibles` | Bundled Bibles |

## Known limits

Not yet tested on real hardware or services: MIDI devices, a live OBS, real Planning Center accounts, VoiceOver, the phone remote on a phone. PPTX and PDF import reads text only. The Swahili interface text is a first translation and needs review by a native speaker.

## Licence

Code: [MIT](LICENSE). The Swahili Bible (`data/bibles/SWH.xml`) is CC BY-SA 4.0 (Door43 World Missions Community); see `data/bibles/SWH.LICENSE.txt`. WEB and KJV are public domain. The optional TinyASR speech engine is [Apache-2.0](https://github.com/dkaraush/tinyasr) (Telegram); its models are downloaded on request, were trained on YODAS v3 (CC BY 3.0) and use Silero VAD (MIT).
