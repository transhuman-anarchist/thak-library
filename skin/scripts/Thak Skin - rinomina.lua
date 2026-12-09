-- @description Thak Skin — rinomina la traccia in una finestra in stile Thak
-- @version 1.0.0
-- @about
--   Al posto del campo bianco di Windows che REAPER apre sopra il nome (non si può colorare dal
--   tema: è un controllo di sistema). La traccia è quella sotto il mouse, altrimenti l'ultima
--   toccata o la prima selezionata. Mentre scrivi vedi il gruppo di colore che il nome prenderà.
--   Invio conferma, Esc annulla, Tab conferma e passa alla traccia dopo (Maiusc+Tab: quella prima).

local dir = ({ reaper.get_action_context() })[2]:match("^(.*[\\/])")
local core = dofile(dir .. "thak_skin_core.lua")
local ui = dofile(dir .. "thak_skin_ui.lua")
local C, col, cut_rect, text = ui.C, ui.col, ui.cut_rect, ui.text
local T = core.T

-- ------------------------------------------------------------------ traccia
local mx, my = reaper.GetMousePosition()
local tr = reaper.GetTrackFromPoint(mx, my)
if not tr then tr = reaper.GetLastTouchedTrack() end
if not tr then tr = reaper.GetSelectedTrack(0, 0) end
if not tr then
  reaper.MB(T("Seleziona una traccia da rinominare.", "Select a track to rename."), "Thak Skin", 0)
  return
end

local field, info

local function load(t)
  tr = t
  local _, name = reaper.GetSetMediaTrackInfo_String(tr, "P_NAME", "", false)
  field = ui.field_new(name)
  info = {
    num = math.floor(reaper.GetMediaTrackInfo_Value(tr, "IP_TRACKNUMBER")),
    folder = reaper.GetMediaTrackInfo_Value(tr, "I_FOLDERDEPTH") == 1,
  }
end
load(tr)

local function track_hex(t)
  local c = math.floor(reaper.GetMediaTrackInfo_Value(t, "I_CUSTOMCOLOR"))
  if c & 0x1000000 == 0 then return nil end
  local r, g, b = reaper.ColorFromNative(c & 0xFFFFFF)
  return string.format("#%02X%02X%02X", r, g, b)
end

local function commit()
  local _, old = reaper.GetSetMediaTrackInfo_String(tr, "P_NAME", "", false)
  local new = ui.field_text(field):match("^%s*(.-)%s*$")
  if new == old then return end
  reaper.Undo_BeginBlock()
  reaper.GetSetMediaTrackInfo_String(tr, "P_NAME", new, true)
  reaper.Undo_EndBlock(T("Rinomina traccia ", "Rename track ") .. info.num, 1) -- 1 = impostazioni della traccia
  -- il motore automatico ricolora da solo; se è spento, il colore resta quello di prima
end

-- traccia visibile dopo / prima (salta quelle nascoste nell'arrangiamento)
local function neighbour(step)
  local n = reaper.CountTracks(0)
  local i = info.num - 1 + step
  while i >= 0 and i < n do
    local t = reaper.GetTrack(0, i)
    if reaper.IsTrackVisible(t, false) then return t end
    i = i + step
  end
  return nil
end

-- ------------------------------------------------------------------ finestra
local W, H = 560, 250
local wx = math.max(0, mx - 60)
local wy = math.max(0, my - 40)
local TITLE = "Thak Skin - rinomina" -- solo ASCII: serve a ritrovare la finestra (BR_Win32_FindWindowEx)
gfx.init(TITLE, W, H, 0, wx, wy)
ui.fonts()

-- Col doppio clic sul nome REAPER apre comunque il suo campo bianco, sotto questa finestra
-- (richiesta dell'utente, 03/12/2026: "mi rimane comunque quella cosa bianca sotto"). Esc mandato
-- da uno script non lo chiude (REAPER legge i tasti prima); togliergli il fuoco sì, e REAPER lascia
-- il nome com'era. Poi il fuoco torna qui. Serve SWS (BR_Win32_*); senza, il campo resta.
local started = reaper.time_precise()
local function chiudi_campo_reaper()
  if not reaper.BR_Win32_FindWindowEx then return end
  local main = reaper.BR_Win32_HwndToString(reaper.GetMainHwnd())
  local tcp = reaper.BR_Win32_FindWindowEx(main, "0", "REAPERTCPDisplay", "", true, false)
  if not tcp then return end
  local ed = reaper.BR_Win32_FindWindowEx(reaper.BR_Win32_HwndToString(tcp), "0", "Edit", "", true, false)
  if ed and reaper.BR_Win32_IsWindowVisible(ed) then
    reaper.BR_Win32_SetFocus(tcp)
    local me = reaper.BR_Win32_FindWindowEx("0", "0", "", TITLE, false, true)
    if me then
      reaper.BR_Win32_SetForegroundWindow(me)
      reaper.BR_Win32_SetFocus(me)
    end
  end
end

local function draw()
  local w, h = gfx.w, gfx.h
  local pad = 24
  col(C.void); gfx.rect(0, 0, w, h, 1)
  for i = 0, 60 do col(C.signal, 0.003 * (60 - i)); gfx.rect(0, i, w, 1, 1) end
  col(C.signal); gfx.rect(0, 0, w, 3, 1)

  -- intestazione: colore, numero, tipo
  local hex = track_hex(tr)
  col(hex or C.hull); cut_rect(pad, 20, 30, 30, 6, true)
  if not hex then col(C.lineHi); cut_rect(pad, 20, 30, 30, 6, false) end
  text(info.folder and T("RINOMINA CARTELLA ", "RENAME FOLDER ") .. info.num
    or T("RINOMINA TRACCIA ", "RENAME TRACK ") .. info.num, pad + 44, 14, 2, C.bone)
  local g = core.categoria(ui.field_text(field))
  local stato = g and (T("colore: ", "colour: ") .. g.nome) or T("nessun gruppo di colore", "no colour group")
  text(stato, pad + 44, 44, 4, g and C.nebula or C.dust)
  if g then col(g.col); cut_rect(pad + 44 + ui.tw(stato, 4) + 10, 49, 12, 12, 3, true) end

  -- campo
  local res = ui.field_key(field, ui.key)
  ui.key = 0
  ui.field_draw(field, pad, 80, w - pad * 2, 52, T("Nome della traccia", "Track name"))

  -- tasti
  text(T("Invio conferma  ·  Esc annulla  ·  Tab traccia dopo  ·  Maiusc+Tab traccia prima",
    "Enter confirms  ·  Esc cancels  ·  Tab next track  ·  Shift+Tab previous track"), pad, 144, 4, C.ash)

  local bw = 130
  if ui.button("ok", T("Conferma", "Confirm"), w - pad - bw, h - 56, bw, "primary") then res = "ok" end
  if ui.button("no", T("Annulla", "Cancel"), w - pad - bw * 2 - 10, h - 56, bw) then res = "annulla" end
  if ui.button("next", T("Traccia dopo ›", "Next track ›"), pad, h - 56, 150) then res = "tab" end
  return res
end

local function loop()
  local ch = gfx.getchar()
  if ch < 0 then return end -- finestra chiusa con la X: come Esc
  if reaper.time_precise() - started < 1.5 then chiudi_campo_reaper() end
  ui.frame_begin(ch)
  local res = draw()
  ui.frame_end()
  gfx.update()
  if res == "ok" then commit(); gfx.quit(); return end
  if res == "annulla" then gfx.quit(); return end
  if res == "tab" or res == "shifttab" then
    commit()
    local t = neighbour(res == "tab" and 1 or -1)
    if t then
      reaper.SetOnlyTrackSelected(t)
      reaper.SetMixerScroll(t)
      reaper.Main_OnCommand(40913, 0) -- scorre l'arrangiamento fino alla traccia selezionata
      load(t)
    else
      gfx.quit(); return
    end
  end
  reaper.defer(loop)
end

reaper.defer(loop)
