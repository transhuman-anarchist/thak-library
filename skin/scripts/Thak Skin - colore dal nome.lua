-- @description Thak Skin — colore della traccia selezionata (apre "colori delle tracce")
-- @version 2.0.0
-- @about Dal 03/12/2026 apre la finestra "Thak Skin - colori delle tracce": la traccia selezionata
--   è in cima e "Usa per questa traccia" su un gruppo le dà quel colore. Resta per Alt+Maiusc+C.

local dir = ({ reaper.get_action_context() })[2]:match("^(.*[\\/])")
local id = reaper.AddRemoveReaScript(true, 0, dir .. "Thak Skin - colori delle tracce.lua", true)
if id ~= 0 then reaper.Main_OnCommand(id, 0) end
