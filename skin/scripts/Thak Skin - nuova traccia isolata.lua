-- @description Thak Skin — traccia isolata in cima, dopo la cartella della traccia selezionata (o in fondo)
-- @version 1.0.0

local dir = ({ reaper.get_action_context() })[2]:match("^(.*[\\/])")
local T = dofile(dir .. "thak_skin_tracks.lua")

reaper.Undo_BeginBlock2(0)
reaper.PreventUIRefresh(1)
local tr = T.new_isolated()
reaper.PreventUIRefresh(-1)
reaper.Undo_EndBlock2(0, T.tr("Thak Skin: nuova traccia isolata", "Thak Skin: new standalone track"), -1)
if tr then T.focus_rename(tr, T.tr("Traccia", "Track")) end
