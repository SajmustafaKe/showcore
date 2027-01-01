# Reference

## Keyboard

| Key | Does |
|---|---|
| Space, Right arrow | Next (Take when a cue is waiting) |
| Left arrow | Previous slide |
| C | Blank the screen |
| Esc | Cancel the cue, or close a dialog |
| F1, ? | Open Help (the user guide, inside the app) |
| Cmd/Ctrl+K | Go to the Bible search box |
| Cmd/Ctrl+Z | Undo the last service change (in the slide editor: undo the last delete) |
| Tab, Enter (in Bible search) | Accept the suggested reference, then cue or show it |

Keys are ignored while you are typing in a box.

## Action names

One short vocabulary is used by the phone remote, REST, OSC and MIDI:

| Action | Meaning |
|---|---|
| `next`, `prev`, `clear`, `undo` | The usual buttons |
| `item:N` | Go to service item N (counting from 1) |
| `slide:N` | Go to slide N of the live item |
| `obs:Scene name` | Switch the OBS scene |

## Links

All need the secret from the phone remote link (`t=`). Replace `HOST` and `TOKEN` with your own.

| Link | Use |
|---|---|
| `http://HOST:8731/?t=TOKEN` | The phone remote |
| `http://HOST:8731/obs?t=TOKEN` | The output picture for an OBS or vMix browser source, no controls |
| `http://HOST:8731/stage?t=TOKEN` | The stage monitor in a browser |
| `POST /api/cmd?c=next&t=TOKEN` | Run an action. Use `c=prev`, `clear`, `undo`, `item:3`, `slide:2` or `obs:Scene%20name`. Only POST works, so a link in a browser cannot press a button. |
| `GET /api/state?t=TOKEN`, `/api/frame`, `/api/stage` | What is live now, as JSON |
| `http://HOST:8731/ask?a=AUDIENCE` | The page phones use to ask questions and vote. Has its own secret and cannot control slides. |

The port is 8731 when it is free; otherwise another is chosen and shown in the link.

## Files

| Where | Holds |
|---|---|
| `~/Library/Application Support/dev.showcore.app/showcore.db` | Songs, services, themes, Bibles you imported |
| `…/media` | Files you added |
| `…/*.json` | Small settings files (no passwords or keys) |
| macOS Keychain, service `dev.showcore.app` | OBS password, Planning Center secret, Assistant key, speech key, the phone remote's link secrets |

To remove a saved secret, open **Keychain Access** and search for `dev.showcore.app`.

## Troubleshooting

| Problem | What to do |
|---|---|
| "ShowCore is damaged" or "cannot be opened" | The app is not signed. Run `xattr -dr com.apple.quarantine /Applications/ShowCore.app`, or right-click the app and choose **Open**. |
| macOS asks for a Keychain password | Choose **Always Allow**. It can ask again after an update. |
| The projector shows nothing | Press **Open / refresh outputs**. The right column should say ON AIR or Screen blank, not No output open. |
| Text is wrong on screen | Press **Blank screen** (C), then fix it. |
| The phone cannot open the remote | Same Wi-Fi? Some guest networks block devices from each other. Check the computer's firewall allows ShowCore. |
| A phone link stopped working | Someone pressed **New address**, or the remote was never started. Start it and use the new link. |
| OBS will not connect | Enable the WebSocket server in OBS (version 33.0.2 or later), then check address, port and password. |
| MIDI device missing | Press **Refresh** in Outside controls, and make sure no other program holds the device. |
| Assistant says not connected | Open Settings > Assistant, check the key, and press **Test connection**. |
| Screen share is blank | macOS: System Settings > Privacy & Security > Screen Recording, allow ShowCore, restart it. |
| An imported PowerPoint has no pictures | Import keeps words only. Export the slides as images and use **Slideshow from images…**. |

## Known limits

- Built for macOS. Other systems are not tested.
- Not yet tested with real MIDI hardware, a live OBS, real Planning Center accounts or VoiceOver. Reports are welcome.
- The Swahili interface is a first translation and needs review by native speakers.
