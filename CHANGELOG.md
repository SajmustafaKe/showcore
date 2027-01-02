# Changelog

All notable changes to ShowCore. Newest first. Versions are published on the [Releases page](https://github.com/SajmustafaKe/showcore/releases).

## 0.1.9

- Find lyrics online is better: it sends the title and artist separately, tries spelling variants, adds lyrics.ovh as a second source, removes duplicates, ranks by match, tags each result with its language and source, and lists songs already in your library first. New: a built-in pack of six public-domain English hymns, and **Import page text** to pull the words from a web page you name.

## 0.1.8

- Fixed: on a Mac with a Retina screen and an external screen, the audience window could open on the laptop screen and cover the operator window. It now opens on the external screen.

## 0.1.7

- **Help** inside the app: the user guide, the reference and the update notes, searchable, from the **?** button in the top bar, F1 or the ? key. The guide is in English only for now.

## 0.1.6

- The app is now called **ShowCore** (window titles, docs and the app in Applications). Your data, Keychain items, service files and OSC addresses (`/showcore/...`) are unchanged.
- Listen for scripture: a second local engine, **TinyASR** (English only, 34 MB download, shows each sentence after a pause). Whisper stays the default and is the one to use for Swahili.

## 0.1.5

- Fixed: 0.1.4 would not start on a library made by an earlier version ("table show already exists"). If you installed 0.1.4 and it crashes at start-up, install 0.1.5; your songs and services are untouched.

## 0.1.4

- The window opens maximised instead of small.
- Songs: a **Text size** slider for each song, a **Split slide here** button, and per-word text colours (select words, choose a colour, **Colour selection**).

## 0.1.3

- Themes have a **Text size** slider (40% to 100% of the largest size that fits the screen). It applies to songs, Bible passages and anything else shown with that theme.
- Layout now follows FreeShow and TheOpenPresenter: the service running order is the left column, the slides of the chosen item and the library tabs (Bible, Songs, ...) share the wide middle column, and the output stays on the right.
- Drag the lines between columns to resize them; the sizes are remembered. Double-click a line to reset it, or focus it and use the arrow keys.

## 0.1.2

- Check for updates: ShowCore asks GitHub for the newest release when it starts (this can be turned off in Settings > Updates) and shows **Update available** in the bottom bar. Settings > Updates has a **Check for updates** button and a download link.

## 0.1.1

- Release builds for Windows (installer) and Apple Silicon Macs, as well as Intel Macs.
- On Windows, passwords and keys are stored in Windows Credential Manager. Windows is new and untested; please report problems.

## 0.1.0 (first public release)

**Run a service**
- Scripture by reference or by words, with suggestions, a second Bible beneath the first, and 1 to 6 verses per slide. KJV, WEB and a Swahili Bible are included, and you can import your own Zefania-style XML.
- Songs with sections, an optional translation under each section, lyric search, online lookup (lrclib.net) and import from `.txt`, SongSelect `.usr` and OpenLyrics `.xml`.
- A service plan with cue then take, blank screen, undo, stage cue notes, per-item themes, export and import of services.
- Slide shows with a free-position slide editor (undo for deletes, unsaved-changes check) and PowerPoint, PDF and text import (words only).
- Themes with colours, images and video; full or lower-third output; green and transparent backgrounds; alerts, timers, countdowns, on-screen drawing.
- Media tools: pictures, video, sound, YouTube, screen share, worship pads, radio, recorder, audience questions and polls.

**Outputs and control**
- Second-display output, a stage monitor, and a browser source for OBS or vMix.
- OBS scene switching on going live and on blanking.
- Phone remote with a link that stays the same between runs, plus **New address** to replace it. REST, OSC and MIDI control with a drop-down for each pad's action; changes save immediately.
- Planning Center import.

**Assistant and voice**
- An optional AI Assistant that proposes changes you accept one by one, with house notes for your church.
- Listen for Scripture suggests the verse being read; it never shows one by itself.

**Interface**
- English and Kiswahili throughout (the Swahili text needs native review), three layouts, light and dark themes, keyboard operation, and a single-column layout for narrow windows.

**Security**
- OBS, Planning Center, Assistant and speech keys are stored in the macOS Keychain.

**Known limits**
- Tested only on an Intel Mac. The app is unsigned and does not update itself.
- Not yet tested with real MIDI hardware, a live OBS, real Planning Center accounts or VoiceOver.
