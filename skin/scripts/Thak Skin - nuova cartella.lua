-- @description Thak Skin — cartella nuova in cima, con una traccia dentro
-- @version 1.0.0

local dir = ({ reaper.get_action_context() })[2]:match("^(.*[\\/])")
local T = dofile(dir .. "thak_skin_tracks.lua")

reaper.Undo_BeginBlock2(0)
reaper.PreventUIRefresh(1)
local tr = T.new_folder()
reaper.PreventUIRefresh(-1)
reaper.Undo_EndBlock2(0, T.tr("Thak Skin: nuova cartella", "Thak Skin: new folder"), -1)
if tr then T.focus_rename(tr, T.tr("Cartella", "Folder")) end
