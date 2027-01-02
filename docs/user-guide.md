# ShowCore user guide

For the person who runs the screen on Sunday, and for whoever prepares the service during the week. No technical knowledge is needed except in the last two sections.

Contents: [1. The window](#1-the-window) · [2. Before the service](#2-before-the-service) · [3. Running the service](#3-running-the-service) · [4. Scripture](#4-scripture) · [5. Songs](#5-songs) · [6. The service plan](#6-the-service-plan) · [7. Slide shows and the slide editor](#7-slide-shows-and-the-slide-editor) · [8. Themes and the look of the screen](#8-themes-and-the-look-of-the-screen) · [9. Media tools](#9-media-tools) · [10. Screens, stage monitor, OBS and vMix](#10-screens-stage-monitor-obs-and-vmix) · [11. Controlling from a phone, pad or Stream Deck](#11-controlling-from-a-phone-pad-or-stream-deck) · [12. Planning Center](#12-planning-center) · [13. The Assistant](#13-the-assistant) · [14. Listen for Scripture](#14-listen-for-scripture) · [15. Your data and privacy](#15-your-data-and-privacy)

See also [Reference](reference.md) (shortcuts, links, files, troubleshooting) and [Updating](updating.md).

---

## 1. The window

![The operator window](screenshots/operator-live.png)

The operator window has three columns and a bar along the bottom.

| Where | What it holds |
|---|---|
| **Left: the service** | The running order. Click an item to cue it, drag to reorder, **...** for its options. |
| **Middle: slides and library** | At the top, the slides of the item you chose (click one to jump to it). Below, the library tabs: **Bible**, **Songs**, **Services**, **Themes**, **Media**, **Assistant**. Everything you can add to a service. |
| **Right: the output** | A small preview of what the audience sees, the on-air indicator, and quick controls: Annotate, Full or Lower third, Alert, Listen for Scripture, Stage message, Timer, OBS. |
| **Bottom bar** | **Blank screen**, **Prev**, **Next** (or **Take**), what comes next, and the keyboard hints. |
| **Top bar** | The service name, **Undo**, the Bible version, **Open / refresh outputs**, **Stage monitor**, the Assistant, **Help** (or press F1), **Settings**. |

Three colours always mean the same thing:

- **Red** is on air: the audience sees it now.
- **Green** is cued: ready, not yet shown.
- **Blue** is selected: you are looking at it, nothing changed on screen.

Colour is never the only signal. On-air and cued items also carry the words **LIVE** and **CUED**.

## 2. Before the service

Do these once, then only when something changes.

1. **Language.** Settings (gear icon) > Language: English or Kiswahili. The whole interface changes.
2. **Layout and theme.** Settings > Layout offers three arrangements (A Cards, B Command bar, C Island) and a light or dark theme. Dark is easier in a dim hall.
3. **Open the outputs.** Connect the projector, then press **Open / refresh outputs**. The output opens full screen on the second display. If there is only one display you get a window you can move.
4. **Check what the audience sees.** The right column shows the same picture. The label above it says **ON AIR**, **Screen blank**, or **No output open**; if the last one is showing, the projector is not connected to ShowCore yet. Press **Open output**.
5. **Choose how things go live.** Settings > Going live > *Cue before going live*. When it is on, clicking an item or pressing Enter only **cues** it (green); **Next** or **Take** sends it. When it is off, a click sends it straight away. For a volunteer who is new, keep it on.

## 3. Running the service

The main loop is: pick, cue, take.

1. Click an item in the service (a song, a passage, a slide show). The slides appear below it.
2. If cueing is on, the item is **CUED**. Nothing has changed on screen.
3. Press **Next** (it says **Take** while something is cued) or Space. The cued slide goes to the screen and turns red.
4. Press **Next** again for each following slide. When a song finishes, **Next** moves on to the next item. At the very last slide, it stops.
5. **Prev** goes back one slide. **Blank screen** (or the C key) clears the screen to the background. Press **Next** to bring text back.
6. **Undo** (top bar, or Cmd/Ctrl+Z) takes back the last change to the *service* (an item added, removed or moved). It does not change what is on screen.

You can click any slide in the slides panel at the top of the middle column to jump straight to it. The live slide stays in view when a long psalm scrolls.

Keys, when you are not typing in a box:

| Key | Does |
|---|---|
| Space or Right arrow | Next, or Take |
| Left arrow | Previous |
| C | Blank the screen |
| Esc | Cancel the cue |
| Cmd/Ctrl+K | Jump to the Bible search box |
| Cmd/Ctrl+Z | Undo the last service change |

If the audience screen shows something wrong: press **Blank screen** first, think second.

## 4. Scripture

Open the **Bible** tab and click the box (or press Cmd/Ctrl+K).

- **By reference.** Type `john 3:16`, `jn 3`, `1 cor 13:4-7`, or a Swahili name such as `yohana 3:16`. A grey suggestion appears; press **Tab** to accept the completion and **Enter** to cue (or show) it. Short forms and common spellings work.
- **By words.** Type words from a verse ("for God so loved") and pick from the results.
- **Verses per slide.** Settings > Verses per slide (1 to 6) decides how a chapter is cut up.
- **Two languages at once.** Settings > Text > *Second Bible* shows another version beneath the first, for example English with Swahili.
- **Options.** Short book names (Gen 1:1), hide the Bible version in the reference, and song text in capitals are in Settings > Text.
- **Change the version.** The Bible selector in the top bar switches the main version.
- **Adding your own Bible.** The Bible tab has **Import a Bible…**. Choose a Zefania-style XML file and name it after the version, for example `NKJV.xml`. Check the licence of any Bible you import: copyrighted versions (NKJV, NLT, NASB) are for you to obtain legally.

KJV, WEB and a Swahili Bible are included.

## 5. Songs

Open the **Songs** tab.

- **Search** by title or by any words in the lyrics.
- **Click a song** to add it to the service and cue it. The small buttons on a row add it without cueing, edit it, or delete it. Delete asks twice ("Really delete?").
- **New song** (+) opens the editor. Give a title and an optional artist, then type the lyrics. A line in square brackets starts a section: `[Verse 1]`, `[Chorus]`. A blank line starts a new slide. A lone `[Chorus]` repeats that section where you put it. The **Add a section header** helper inserts the headers for you.
- **Split slide here.** Put the cursor where a slide should break and press **Split slide here**. It adds the blank line for you.
- **Word colours.** Select some words in the lyrics, pick a colour, and press **Colour selection**. The words get a mark like `{#ff0000}Hallelujah{/}`, which shows in the colour on every screen. **Clear colour** removes it from the selection. Colour first, then split slides; a colour does not carry from one line to the next.
- **Text size for one song.** The **Text size** slider at the bottom of the editor (40% to 100%) sizes this song only, on top of its theme's text size.
- **Translation.** The editor has a second box, *Translation (optional, same sections)*. Use the same headers; the translation shows beneath each line group on screen. Settings > Text > *Hide song translation* turns it off for the audience.
- **Find lyrics online.** In the editor, type the title (and the artist if you know it) and press **Find lyrics online**. The list shows, best match first: songs **in your library**, a small built-in pack of public-domain hymns, and matches from lrclib.net and lyrics.ovh. Each line says the artist, the language (Swahili or English, guessed from the words) and where it came from; when the app is in Kiswahili, Swahili results come first. Press **Use** to put the words in the box. Tips: fill in the artist, try the Swahili and English titles separately, and try a line from the chorus. Many East African songs are not on these sites; for those, paste the words yourself once and the song is in your library from then on.
- **Import page text.** Paste the address of a web page that has the lyrics and press **Import page text**; press **Use** on the result. ShowCore fetches that one page, as a browser would, and keeps its plain text. It cannot tell the song from the menus around it, so delete what is not the song, then add `[Verse 1]` headers and blank lines. Check the site's terms.
- **Licence.** Lyrics from any source may be copyrighted. Check your church's licence (for example CCLI, or the local copyright society) before projecting them; ShowCore does not do that for you.
- **Import songs…** reads `.txt` files (SongSelect or plain; plain files use the file name as the title), SongSelect `.usr` and OpenLyrics `.xml`.

## 6. The service plan

The **Services** tab keeps your saved services.

- The open service is the running order in the left column. Add things from the library tabs. The **...** button on an item opens its options: a **theme** just for that item, **Edit slides** (slide shows), **Note**, **↑ / ↓** to reorder, and **✕** to remove it (press it twice: it asks "Remove?" first).
- **Rename**, **Export open service…** (a file you can send to another computer), **Import service…**, and **Copy open service as…** are in the Services tab. **New empty** starts a blank service.
- **Cue note.** **Note** in an item's options adds a line for the stage monitor, for example "Drummer only". A small dot marks items that have one.
- **Stage message.** A line you type in the right column appears on the stage monitor only, for the worship team.

A new service starts empty. Services are saved as you work.

## 7. Slide shows and the slide editor

For announcements, a welcome slide, an offering slide, or a sermon outline.

1. **Media** tab > **Slide shows** > **New slide show**. Or **Import PowerPoint, PDF or text…** to start from a file. Importing keeps the words only; to keep pictures, export the slides as images from PowerPoint and use **Slideshow from images…**.
2. In the editor, slides are listed on the left. Type text in the box on the right, choose a background colour, or add a picture.
3. **Position text freely** turns the text into boxes you drag on the preview. Drag a box to move it, drag its corner to resize it. Arrow keys nudge a selected box; Alt+arrows resize it. Delete removes a box.
4. **Add slide**, **Move up**, **Move down** and **Delete slide** are under the list.
5. **Save to library** keeps the show so you can reuse it in any service. **Apply** adds or updates it in the open service.
6. Closing with unsaved changes asks first: **Keep editing** or **Discard**. Deleting a slide or box can be undone straight away with **Undo** or Cmd/Ctrl+Z, until you make another edit.

## 8. Themes and the look of the screen

The **Themes** tab holds named looks: font, text size (a slider; 100% is the largest size that fits), text colour, background (a colour, an image, or a video) and how much to dim a picture so text stays readable.

- **New theme** opens the form; **Use** makes a theme the active one; **Edit** and **Delete** change or remove it.
- **Annotate** (right column) lets you draw on the preview; the strokes appear on every output until you clear them.
- **Lower third** (a strip along the bottom, for live-streamed or video-layered services) and **Full** are in the right column.
- Behind the text you can choose the theme background, a plain colour, **green** (for chroma key), or **transparent** (for OBS and vMix).
- Pick a high-contrast text colour. A bright photograph with white text needs **Dim image/video**.

## 9. Media tools

The **Media** tab holds the extras.

- **Add pictures, video or sound…** puts a file in the service.
- **YouTube or web address**, and **Screen share** (needs the macOS Screen Recording permission; some sites refuse to be shown inside another page).
- **Worship pads**: soft ambient pads you can start under a prayer or song. The volume slider is on the row.
- **Radio**: add the stream address of a station you have the right to play.
- **Recorder**: record from the microphone, with a list of recordings.
- **Phones**: starts a page that phones on the same Wi-Fi can open to send questions and vote.
  - **Questions**: read them, **Show** one on screen, or **Remove** it.
  - **Poll**: type a question and 2 to 8 options (one per line), **Start poll**, **Show poll** to put the results on screen, **Close voting**, **End poll**.

## 10. Screens, stage monitor, OBS and vMix

- **Output.** The audience screen. **Open / refresh outputs** after plugging in or unplugging a display.
- **Stage monitor.** A separate window for the worship team showing the current and next slide, the timer, the stage message and cue notes. Open it from the top bar, and drag it to the second screen or an old tablet's browser.
- **Browser source for OBS or vMix.** Start the phone remote (see below). It shows two links. The second one, ending in `/obs?t=…`, is the picture without any controls. In OBS add a *Browser* source with that URL (any size). Set the background to **transparent** (section 8) to place text over video.
- **OBS scenes.** In OBS, turn on *Tools > WebSocket Server Settings > Enable WebSocket server* (OBS 33.0.2 or later). In ShowCore Settings > **OBS Studio**: address, port, password if you set one, then **Connect and load scenes**. You can choose a scene for *When something goes live* and *When the screen is blanked*, so the stream cuts to the right camera on its own, or choose *Leave OBS alone*. A scene can also be switched from a button or pad (section 11).
- **OBS dock and hotkeys.** The first link also works as an OBS custom browser dock (View > Docks > Custom Browser Docks). A Lua script for hotkeys is in the repository's `obs` folder.

## 11. Controlling from a phone, pad or Stream Deck

Start in the right column: **Phone remote** > **Start phone remote**.

- It shows a link and a QR code. Open it on a phone on the **same Wi-Fi** to get Next, Prev, Clear and the service list.
- **The link keeps working between runs.** If it leaks or an old phone should lose access, press **New address**. The old links stop working at once.
- Anyone with the link can control your slides. Share it only with your team. The audience page for questions uses a different link that cannot control the service.

**Outside controls** (Settings > Outside controls) handle OSC and MIDI. Every setting there saves as you change it.

- **OSC.** Set a port (0 is off) and optionally *Accept from other devices on the network*. Send `/showcore/next`, `/showcore/prev`, `/showcore/clear`, `/showcore/undo`, `/showcore/item 3`, `/showcore/slide 2` or `/showcore/obs "Scene"`.
- **MIDI.** Choose the device, press **Add a button (then press it)**, and press a pad or key. It is added with the action **Next**. Change the action with the drop-down:

  | Action | Effect |
  |---|---|
  | Next, Previous, Clear, Undo | Same as the buttons |
  | Go live with item | Jump to service item *N* (counting from 1) |
  | Show slide | Jump to slide *N* of the live item |
  | Switch OBS scene | Change the OBS scene by name |

- **Stream Deck, Companion and scripts.** Use a web request (POST) to the link shown under *Link*, for example `…/api/cmd?c=next&t=…`. The REST commands use the same names, listed in the [Reference](reference.md).

## 12. Planning Center

If your church plans in Planning Center Services:

1. At api.planningcenteronline.com/oauth/applications make a Personal Access Token. It gives an Application ID and a Secret.
2. In ShowCore Settings > **Planning Center**, paste both and press **Connect and load plans**.
3. Pick the plan, the service type, and **Import as a new service**. Songs arrive with the lyrics of the arrangement used in the plan.

Limits: the plan's repeated chorus order is not applied, and media and attachments are not imported. Only the first 100 items and 15 future and 15 past plans are read.

## 13. The Assistant

The sixth library tab is a chat helper. You type or paste something, it **proposes** changes, and you accept or reject each one. Nothing changes until you accept.

**Set up** (once): Settings > **Assistant**.
1. Choose a provider: NVIDIA (the free developer API), Anthropic (Claude), or OpenAI or any compatible service.
2. Paste your key. The key is kept in the macOS Keychain on this computer.
3. Choose a model (the list appears after the key is saved) and press **Test connection**.
4. *House notes* is where you tell it how your church works, for example "Our offering slide is titled Sadaka. Announcements come after the second song."

**Use** it from the Assistant tab:

- "Build a service: opening prayer, Amazing Grace, John 3:16, offering, closing song." It proposes the items.
- Paste lyrics and it tidies them into a new song with sections, or translates them into Swahili with the same headers.
- "What is on screen?" Questions get answers, not changes.
- "Next slide", "go to the chorus", "blank the screen" become live actions. A live action is labelled in plain words and has a red **Show now** button. If the live slide changes before you accept, it turns stale ("Out of date. Ask again.") so an old suggestion cannot fire by accident.
- It can match a line it just heard (from Listen for Scripture) to a song in your library.
- **Accept** applies one proposal, **Accept all** applies them in order and stops at the first problem. Items it cannot do are listed as **Not suggested**. **Clear chat** starts fresh. **Show text** reveals the model's raw reply if something looks wrong.

Be aware: what you type, plus the names of your songs and service items, goes to the provider you chose. Pasted lyrics and sermon text go too. Use a provider you are comfortable with. It never invents lyrics for songs it does not have; it asks you to paste them.

## 14. Listen for Scripture

In the right column, **Listen for Scripture** listens to the speaker and **suggests** the verse being read. It never puts it on screen itself: a button shows the reference and you press **Cue** (or **Show**).

- The **local engine** runs on your computer after a one-time **Download speech model (142 MB)**. Nothing leaves the computer.
- **TinyASR** (choose it under Settings, Speech engine) is a smaller local engine: a one-time 34 MB download, **English only**. It shows each sentence after the speaker pauses. Keep whisper for Swahili services.
- A **cloud engine** (Deepgram) is more accurate with accents but sends the audio to that service. Its key is kept in the Keychain.

## 15. Updates, your data and privacy

- **Updates.** When ShowCore starts it asks GitHub which release is newest. If there is a newer one, **Update available: 0.x.y** appears in the bottom bar; click it to open the download page. Settings > **Updates** has **Check for updates** and a switch to stop the check at start-up. Nothing is downloaded or installed for you: see [Updating](updating.md). If the computer is offline the check just does nothing.

- Songs, services, themes and settings are in `~/Library/Application Support/dev.showcore.app`. Updating the app keeps them. To back up, copy that folder.
- Passwords and keys (OBS, Planning Center, Assistant, speech) are stored in the macOS Keychain, not in the settings files. The first time you open a newer version, macOS may ask to allow access: choose **Always Allow**.
- The phone remote and the audience page work on your own network only. ShowCore does not send usage data anywhere. The update check is a plain request to GitHub, which sees the computer's address like any web visit.
- The Assistant and the cloud speech engine are the only parts that send text or audio outside your network, and only when you turn them on.
