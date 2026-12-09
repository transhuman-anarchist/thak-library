-- @description Thak Skin — applica ora colori, separatori e altezze (annullabile)
-- @version 1.0.0

local dir = ({ reaper.get_action_context() })[2]:match("^(.*[\\/])")
local core = dofile(dir .. "thak_skin_core.lua")

reaper.Undo_BeginBlock2(0)
local n = core.apply(0) + core.apply_marks(0)
reaper.Undo_EndBlock2(0, core.T("Thak Skin: colori e spazi (" .. n .. " modifiche)",
  "Thak Skin: colours and spacing (" .. n .. " changes)"), -1)
