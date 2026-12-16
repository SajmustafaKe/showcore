-- showcore for OBS: Next / Previous / Blank hotkeys that press the buttons of showcore's phone remote.
-- OBS: Tools > Scripts > + > pick this file, paste the remote link (showcore Settings > Phone remote) into
-- "Remote link", then bind keys in Settings > Hotkeys ("showcore: Next slide", ...).
-- The link carries a new token each time the remote is started, so paste it again after a restart.
-- shortcut: shells out to curl (macOS, Windows 10+ and Linux have it); OBS Lua has no HTTP client.

obs = obslua
local link = ""

local function press(command)
  local base, token = link:match("^(https?://[^/]+)/%?t=(%w+)")
  if not base then
    obs.script_log(obs.LOG_WARNING, "showcore: paste the remote link first")
    return
  end
  local url = string.format("%s/api/cmd?c=%s&t=%s", base, command, token)
  -- The token is hex and the host comes from the pattern above, so nothing here can break out of the quotes.
  os.execute(string.format('curl -s -m 3 -X POST "%s" >/dev/null 2>&1', url))
end

local keys = {
  { id = "showcore.next", label = "showcore: Next slide", command = "next" },
  { id = "showcore.prev", label = "showcore: Previous slide", command = "prev" },
  { id = "showcore.clear", label = "showcore: Blank screen", command = "clear" },
}
local handles = {}

function script_description()
  return "Hotkeys for showcore (church presentation): next, previous and blank, sent to its phone remote."
end

function script_properties()
  local props = obs.obs_properties_create()
  obs.obs_properties_add_text(props, "link", "Remote link", obs.OBS_TEXT_DEFAULT)
  return props
end

function script_update(settings)
  link = obs.obs_data_get_string(settings, "link")
end

function script_load(settings)
  for _, key in ipairs(keys) do
    local id = obs.obs_hotkey_register_frontend(key.id, key.label, function(pressed)
      if pressed then press(key.command) end
    end)
    local saved = obs.obs_data_get_array(settings, key.id)
    obs.obs_hotkey_load(id, saved)
    obs.obs_data_array_release(saved)
    handles[key.id] = id
  end
end

function script_save(settings)
  for _, key in ipairs(keys) do
    local saved = obs.obs_hotkey_save(handles[key.id])
    obs.obs_data_set_array(settings, key.id, saved)
    obs.obs_data_array_release(saved)
  end
end
