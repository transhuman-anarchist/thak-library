-- @description Thak Skin — doppio clic sul pannello della traccia
-- @version 1.0.0
-- @about
--   Legato al doppio clic nel pannello delle tracce (Mouse modifiers › Track control panel ›
--   double click) da "Thak Skin - menu". Sul nome apre "Thak Skin - rinomina" (al posto del campo
--   bianco di Windows); altrove fa quello che REAPER fa di suo: seleziona gli item della traccia.

local dir = ({ reaper.get_action_context() })[2]:match("^(.*[\\/])")

local x, y = reaper.GetMousePosition()
local tr, info = reaper.GetThingFromPoint(x, y)

if tr and info and info:match("^tcp%.label") then
  dofile(dir .. "Thak Skin - rinomina.lua")
  return
end

-- comportamento di REAPER: selezionare tutti gli item della traccia sotto il mouse
tr = tr or reaper.GetTrackFromPoint(x, y)
if tr then
  reaper.Undo_BeginBlock()
  reaper.SetOnlyTrackSelected(tr)
  reaper.Main_OnCommand(40289, 0) -- deseleziona tutti gli item
  reaper.Main_OnCommand(40421, 0) -- seleziona tutti gli item della traccia
  local L = dofile(dir .. "thak_skin_lang.lua")
  reaper.Undo_EndBlock(L.T("Seleziona gli item della traccia", "Select items on track"), -1)
end
