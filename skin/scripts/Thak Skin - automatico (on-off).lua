-- @description Thak Skin — colori, separatori e altezze automatici (acceso/spento)
-- @version 1.0.0
-- @about
--   Resta acceso in background: quando il progetto cambia (tracce nuove, nomi, cartelle)
--   ricolora e risistema le tracce secondo le impostazioni di "Thak Skin - impostazioni".
--   Lanciato di nuovo si spegne. Su una barra degli strumenti il pulsante resta acceso.
--   Le modifiche automatiche non creano voci di undo (non riempiono la cronologia);
--   "Thak Skin - applica ora" fa la stessa cosa in un blocco annullabile.

local dir = ({ reaper.get_action_context() })[2]:match("^(.*[\\/])")
local core = dofile(dir .. "thak_skin_core.lua")

local _, _, section, cmd = reaper.get_action_context()
local INTERVAL = 0.4 -- secondi tra un controllo e l'altro

-- un'altra istanza già accesa? Allora questa la spegne.
if reaper.GetExtState(core.SECTION, "running") == "1" and reaper.GetExtState(core.SECTION, "stop") ~= "1" then
  local last = tonumber(reaper.GetExtState(core.SECTION, "beat")) or 0
  if reaper.time_precise() - last < 2 then
    reaper.SetExtState(core.SECTION, "stop", "1", false)
    core.set("auto", "0")
    return
  end
end

reaper.SetExtState(core.SECTION, "stop", "0", false)
reaper.SetExtState(core.SECTION, "running", "1", false)
core.set("auto", "1")
reaper.SetToggleCommandState(section, cmd, 1)
reaper.RefreshToolbar2(section, cmd)

local last_state, last_proj, last_check = -1, nil, 0
local last_settings = ""

local function settings_sig()
  local t = {}
  for k in pairs(core.DEFAULTS) do t[#t + 1] = k .. "=" .. core.get(k) end
  table.sort(t)
  return table.concat(t, ";")
end

local function loop()
  if reaper.GetExtState(core.SECTION, "stop") == "1" then return end
  local now = reaper.time_precise()
  reaper.SetExtState(core.SECTION, "beat", tostring(now), false)
  if now - last_check >= INTERVAL then
    last_check = now
    local proj = reaper.EnumProjects(-1)
    local state = reaper.GetProjectStateChangeCount(proj)
    local sig = settings_sig()
    if state ~= last_state or proj ~= last_proj or sig ~= last_settings or
       reaper.GetExtState(core.SECTION, "kick") == "1" then
      reaper.SetExtState(core.SECTION, "kick", "0", false)
      if sig ~= last_settings then core.reload_plugins() end
      core.apply(proj)
      core.apply_marks(proj)
      last_state = reaper.GetProjectStateChangeCount(proj) -- le nostre modifiche non contano
      last_proj, last_settings = proj, sig
    end
  end
  reaper.defer(loop)
end

reaper.atexit(function()
  reaper.SetExtState(core.SECTION, "running", "0", false)
  reaper.SetToggleCommandState(section, cmd, 0)
  reaper.RefreshToolbar2(section, cmd)
end)

loop()
