-- @description Thak Skin — traccia nella cartella della selezionata (in fondo se è una cartella; se è isolata diventa una cartella)
-- @version 1.0.0

local dir = ({ reaper.get_action_context() })[2]:match("^(.*[\\/])")
local T = dofile(dir .. "thak_skin_tracks.lua")

if reaper.CountSelectedTracks(0) == 0 then
  reaper.MB(T.tr("Seleziona prima una traccia: la nuova andrà nella sua cartella.",
    "Select a track first: the new one goes into its folder."), "Thak Skin", 0)
  return
end
reaper.Undo_BeginBlock2(0)
reaper.PreventUIRefresh(1)
local tr = T.new_in_folder()
reaper.PreventUIRefresh(-1)
reaper.Undo_EndBlock2(0, T.tr("Thak Skin: nuova traccia nella cartella", "Thak Skin: new track in the folder"), -1)
if tr then T.focus_rename(tr, T.tr("Traccia", "Track")) end
