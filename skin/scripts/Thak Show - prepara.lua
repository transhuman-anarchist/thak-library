-- @description Thak Show — prepara la traccia dello show e collega le tracce selezionate
-- @version 1.0.0
--
-- Crea (o ritrova) in cima al progetto la traccia "THAK SHOW" con il plugin Thak Show e ReaStream
-- verso l'app (invio, "thak", 127.0.0.1). La traccia ha 8 canali, non va al master ed è armata in
-- solo monitoraggio con tutti gli ingressi MIDI: così il plugin lavora anche a trasporto fermo
-- (luci tra una canzone e l'altra) e una batteria elettronica collegata fa colpi.
-- Le tracce selezionate vanno agli ingressi liberi (1·2, 3·4, 5·6, 7·8) e l'ingresso si accende
-- con lo strumento indovinato dal nome (cassa, rullante, charleston, tom, piatti).
-- Tutto annullabile con Ctrl+Z.

local NOME = "THAK SHOW"
local L = dofile(({ reaper.get_action_context() })[2]:match("^(.*[\\/])") .. "thak_skin_lang.lua")

local function trova_show()
  for i = 0, reaper.CountTracks(0) - 1 do
    local tr = reaper.GetTrack(0, i)
    for k = 0, reaper.TrackFX_GetCount(tr) - 1 do
      local _, n = reaper.TrackFX_GetFXName(tr, k)
      if n:find("Thak Show", 1, true) then return tr, k end
    end
  end
  for i = 0, reaper.CountTracks(0) - 1 do
    local tr = reaper.GetTrack(0, i)
    local _, n = reaper.GetTrackName(tr)
    if n == NOME then return tr, -1 end
  end
end

-- stato di ReaStream (come bridge/bridge.lua): modo 1 = invio, 0 canali audio, acceso, identificatore, IP
local B64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
local function base64(s)
  return ((s:gsub(".", function(c)
    local b, n = "", c:byte()
    for i = 8, 1, -1 do b = b .. ((n % 2 ^ i - n % 2 ^ (i - 1) > 0) and "1" or "0") end
    return b
  end) .. "0000"):gsub("%d%d%d?%d?%d?%d?", function(x)
    if #x < 6 then return "" end
    local c = 0
    for i = 1, 6 do c = c + (x:sub(i, i) == "1" and 2 ^ (6 - i) or 0) end
    return B64:sub(c + 1, c + 1)
  end) .. ({ "", "==", "=" })[#s % 3 + 1])
end
local function reastream(tr)
  for k = 0, reaper.TrackFX_GetCount(tr) - 1 do
    local _, n = reaper.TrackFX_GetFXName(tr, k)
    if n:find("ReaStream", 1, true) then return end
  end
  if reaper.TrackFX_AddByName(tr, "ReaStream", false, -1) < 0 then return end
  local function pad(s, n) s = s:sub(1, n - 1) return s .. string.rep("\0", n - #s) end
  local st = base64(string.pack("<i4i4i4", 1, 0, 1) .. pad("thak", 32) .. pad("127.0.0.1", 128))
  local _, chunk = reaper.GetTrackStateChunk(tr, "", false)
  local new, n = chunk:gsub('(<VST "VST: ReaStream[^\n]*\n[^\n]*\n)[^\n]*\n', "%1" .. st .. "\n", 1)
  if n == 1 then reaper.SetTrackStateChunk(tr, new, false) end
end

-- strumento dal nome della traccia (indici di Thak Show: 0 rullante ... 7 altro)
local function strumento(nome)
  nome = nome:lower()
  local regole = {
    { 1, { "kick", "cassa", "bd", "bass drum" } }, { 0, { "snare", "rullante", "sn" } },
    { 2, { "hat", "hh", "charleston", "hi-hat" } }, { 3, { "tom", "floor" } },
    { 4, { "overhead", "oh", "piatti", "crash", "ride", "cymbal" } }, { 6, { "vox", "voce", "voc" } },
  }
  for _, r in ipairs(regole) do
    for _, w in ipairs(r[2]) do if nome:find(w, 1, true) then return r[1] end end
  end
  return 7
end

-- lingua delle finestre dei JSFX (vedi thak_skin_startup.lua): 2 italiano, 1 inglese
reaper.gmem_attach("ThakShow")
reaper.gmem_write(30, L.IT and 2 or 1)

reaper.Undo_BeginBlock2(0)
reaper.PreventUIRefresh(1)
local show, fx = trova_show()
if not show then
  reaper.InsertTrackAtIndex(0, false)
  show = reaper.GetTrack(0, 0)
  reaper.GetSetMediaTrackInfo_String(show, "P_NAME", NOME, true)
end
if fx == nil or fx < 0 then fx = reaper.TrackFX_AddByName(show, "JS:Thak/thak_show.jsfx", false, -1000) end
reastream(show)
reaper.SetMediaTrackInfo_Value(show, "I_NCHAN", 8)
reaper.SetMediaTrackInfo_Value(show, "B_MAINSEND", 0)
reaper.SetMediaTrackInfo_Value(show, "I_RECINPUT", 4096 + (63 << 5)) -- tutti gli ingressi MIDI
reaper.SetMediaTrackInfo_Value(show, "I_RECMODE", 2)                 -- niente registrazione
reaper.SetMediaTrackInfo_Value(show, "I_RECMON", 1)
reaper.SetMediaTrackInfo_Value(show, "I_RECARM", 1)
local pf = math.floor(reaper.GetMediaTrackInfo_Value(show, "I_PERFFLAGS"))
if pf & 2 == 0 then reaper.SetMediaTrackInfo_Value(show, "I_PERFFLAGS", pf | 2) end -- niente anticipo

-- ingressi già usati dalle mandate che arrivano
local usati = {}
for i = 0, reaper.GetTrackNumSends(show, -1) - 1 do
  usati[math.floor(reaper.GetTrackSendInfo_Value(show, -1, i, "I_DSTCHAN")) // 2] = true
end
if fx >= 0 then
  for s = 0, reaper.CountSelectedTracks(0) - 1 do
    local tr = reaper.GetSelectedTrack(0, s)
    if tr ~= show then
      local libero
      for r = 0, 3 do if not usati[r] then libero = r break end end
      if not libero then break end
      usati[libero] = true
      local k = reaper.CreateTrackSend(tr, show)
      reaper.SetTrackSendInfo_Value(tr, 0, k, "I_SRCCHAN", 0)
      reaper.SetTrackSendInfo_Value(tr, 0, k, "I_DSTCHAN", libero * 2)
      local _, nome = reaper.GetTrackName(tr)
      -- parametri dell'ingresso r: slider 40 + r*10 + k = parametro 6 + r*10 + k
      reaper.TrackFX_SetParam(show, fx, 6 + libero * 10, 1)
      reaper.TrackFX_SetParam(show, fx, 7 + libero * 10, strumento(nome))
    end
  end
  reaper.TrackFX_Show(show, fx, 3)
end
reaper.PreventUIRefresh(-1)
reaper.TrackList_AdjustWindows(false)
reaper.Undo_EndBlock2(0, L.T("Thak Show: prepara lo show", "Thak Show: prepare the show"), -1)
