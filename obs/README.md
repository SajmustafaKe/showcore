# showcore in OBS

Start **Phone remote** in showcore (Settings). It prints a link such as `http://192.168.1.20:8731/?t=…`.

- **Picture:** Sources > + > Browser, URL = the link with `/?t=` changed to `/obs?t=` (same token), any size.
  Theme images and videos are drawn; "Off" behind the text makes it transparent.
- **Dock:** View > Docks > Custom Browser Docks, paste the link as is. The phone remote page (cue, take,
  next, prev, blank, jump to an item) docks inside OBS.
- **Hotkeys:** Tools > Scripts > +, choose `showcore.lua`, paste the link into "Remote link", then bind keys
  under Settings > Hotkeys ("showcore: Next slide" and so on).

The token changes every time the remote starts: paste the new link into the dock and the script.
