-- @description Thak Skin — toglie dal progetto colori, separatori, altezze e segni messi dallo script
-- @version 1.0.0
-- @about Le scelte fatte a mano restano. Annullabile con Ctrl+Z.
--   Se il motore automatico è acceso, rimetterebbe tutto: si spegne prima.

local dir = ({ reaper.get_action_context() })[2]:match("^(.*[\\/])")
local core = dofile(dir .. "thak_skin_core.lua")

if reaper.GetExtState(core.SECTION, "running") == "1" then
  reaper.SetExtState(core.SECTION, "stop", "1", false)
  core.set("auto", "0")
end
reaper.Undo_BeginBlock2(0)
core.reset(0)
reaper.Undo_EndBlock2(0, core.T("Thak Skin: togli colori e spazi automatici",
  "Thak Skin: remove automatic colours and spacing"), -1)
