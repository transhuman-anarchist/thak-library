-- Thak Skin — tracce nuove al posto giusto, senza rompere le cartelle.
--
-- Come REAPER tiene le cartelle: ogni traccia ha I_FOLDERDEPTH
--    1  apre una cartella (le tracce che seguono sono dentro)
--    0  traccia normale
--   -n  ultima traccia: chiude n cartelle (es. -2 chiude la sottocartella e la cartella)
-- La profondità di una traccia è quante cartelle sono aperte sopra di lei.
--
-- insert_at(P, D): mette una traccia nuova subito dopo la traccia di indice P, a profondità D,
-- e ricalcola le chiusure: P chiude fino a D, la nuova chiude ciò che chiudeva P.

local T = {}

-- lingua dei testi (italiano se REAPER è in italiano, altrimenti inglese): T.tr("Traccia", "Track")
local L = dofile((debug.getinfo(1, "S").source:match("^@?(.*[\\/])") or "") .. "thak_skin_lang.lua")
T.tr = L.T

local function fd(i) return math.floor(reaper.GetMediaTrackInfo_Value(reaper.GetTrack(0, i), "I_FOLDERDEPTH")) end
local function set_fd(i, v) reaper.SetMediaTrackInfo_Value(reaper.GetTrack(0, i), "I_FOLDERDEPTH", v) end

-- profondità (prima della traccia) di ogni traccia
function T.depths()
  local d, cur = {}, 0
  for i = 0, reaper.CountTracks(0) - 1 do
    d[i] = cur
    cur = math.max(0, cur + fd(i))
  end
  return d, cur
end

-- ultima traccia del ramo che parte da i (i stessa se non è una cartella)
function T.subtree_end(i, d)
  local n = reaper.CountTracks(0)
  local j = i
  while j + 1 < n and d[j + 1] > d[i] do j = j + 1 end
  return j
end

-- ultima traccia del blocco in cima che contiene i
function T.top_block_end(i, d)
  local top = i
  while top > 0 and d[top] > 0 do top = top - 1 end
  return T.subtree_end(top, d)
end

function T.insert_at(P, D)
  local d = T.depths()
  local after = P >= 0 and (d[P] + fd(P)) or 0   -- profondità dopo P
  if after < 0 then after = 0 end
  reaper.InsertTrackAtIndex(P + 1, true)
  local N = P + 1
  if P >= 0 then
    if fd(P) ~= 1 then set_fd(P, D - d[P]) end     -- P chiude fino a D
  end
  set_fd(N, math.min(0, after - D))               -- la nuova chiude ciò che chiudeva P
  return reaper.GetTrack(0, N), N
end

function T.first_selected_index()
  local tr = reaper.GetSelectedTrack(0, 0)
  if not tr then return nil end
  return math.floor(reaper.GetMediaTrackInfo_Value(tr, "IP_TRACKNUMBER")) - 1
end

-- seleziona la traccia e apre la rinomina
function T.focus_rename(tr, name)
  if name then reaper.GetSetMediaTrackInfo_String(tr, "P_NAME", name, true) end
  reaper.SetOnlyTrackSelected(tr)
  reaper.Main_OnCommand(40914, 0) -- Track: Set first selected track as last touched track
  reaper.TrackList_AdjustWindows(false)
  reaper.Main_OnCommand(40913, 0) -- Track: Vertical scroll selected tracks into view
  reaper.Main_OnCommand(40696, 0) -- Track: Rename last touched track
end

-- Traccia isolata: in cima, dopo il blocco (cartella intera) della traccia selezionata,
-- o in fondo al progetto se non c'è selezione.
function T.new_isolated()
  local n = reaper.CountTracks(0)
  local s = T.first_selected_index()
  local d = T.depths()
  local P = s and T.top_block_end(s, d) or (n - 1)
  return T.insert_at(P, 0)
end

-- Traccia nella cartella:
--   selezionata una cartella  -> in fondo alla cartella
--   selezionata una traccia dentro una cartella -> subito dopo di lei, nella stessa cartella
--   selezionata una traccia isolata -> la traccia diventa una cartella e la nuova ci va dentro
function T.new_in_folder()
  local s = T.first_selected_index()
  if not s then return nil end
  local d = T.depths()
  if fd(s) == 1 then
    return T.insert_at(T.subtree_end(s, d), d[s] + 1)
  elseif d[s] > 0 then
    return T.insert_at(s, d[s])
  else
    local after = d[s] + fd(s)
    set_fd(s, 1)
    reaper.InsertTrackAtIndex(s + 1, true)
    set_fd(s + 1, math.min(0, after - (d[s] + 1)))
    return reaper.GetTrack(0, s + 1), s + 1
  end
end

-- Cartella nuova in cima con una traccia dentro.
function T.new_folder()
  local folder, i = T.new_isolated()
  local after = fd(i) -- chiusure che la cartella ha ereditato (sempre 0 in cima)
  set_fd(i, 1)
  reaper.InsertTrackAtIndex(i + 1, true)
  set_fd(i + 1, math.min(0, after - 1))
  return folder, reaper.GetTrack(0, i + 1)
end

return T
