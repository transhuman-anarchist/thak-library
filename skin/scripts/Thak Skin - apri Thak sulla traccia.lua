-- @description Thak Skin — apre la casella di Thak sulla traccia sotto il mouse (o sulla selezionata)
-- @version 1.0.0
-- @about
--   Seleziona la traccia sotto il mouse e apre il browser FX di REAPER: Thak Library
--   (iterazione 15) lo sostituisce con la sua casella nello stesso punto.
--   Da mettere su un tasto, o nelle Mouse modifiers del pannello traccia (doppio clic).

local tr = reaper.BR_TrackAtMouseCursor and select(1, reaper.BR_TrackAtMouseCursor()) or nil
if not tr then
  local x, y = reaper.GetMousePosition()
  tr = reaper.GetTrackFromPoint(x, y)
end
if tr then reaper.SetOnlyTrackSelected(tr) end
if reaper.CountSelectedTracks(0) == 0 then return end
reaper.Main_OnCommand(40271, 0) -- View: Show FX browser window (Thak lo intercetta)
