-- Thak Library — ponte con REAPER (bridge.lua)
-- Solo ReaScript Lua di serie: nessuna estensione (niente SWS, ReaImGui, js_ReaScriptAPI).
-- Protocollo: vedi THAK-LIBRARY_descrizione.md §6.2.
--   in\<id>.json   comando scritto dall'app (rinominato da .json.tmp, quindi completo)
--   out\<id>.json  risposta { id, ok, data | error, bridge_ms }
--   heartbeat      { t = epoch s, version, reaper } riscritto ogni secondo
--   fx-titoli      titoli del browser FX nella lingua di REAPER (0.16.0): riga 1 "Browse FX",
--                  riga 2 "Add FX to: " (sezione [fxadd] dei language pack), per la casella dell'app

local BRIDGE_VERSION = "0.23.0"
local HEARTBEAT_EVERY = 1.0 -- secondi

-- ---------------------------------------------------------------- percorsi
-- Avviato da __startup.lua la cartella arriva in THAK_BRIDGE_DIR (get_action_context
-- indicherebbe __startup.lua); avviato a mano da Actions si ricava dal percorso dello script.
local AUTOSTART = type(THAK_BRIDGE_DIR) == "string"
local script_dir = AUTOSTART and THAK_BRIDGE_DIR
  or ((({ reaper.get_action_context() })[2]):match("^(.*[\\/])") or "")
local json = dofile(script_dir .. "json.lua")

local SEP = "\\"
local RES = reaper.GetResourcePath()
local IPC = RES .. SEP .. "thak-library-ipc"
local DIR_IN = IPC .. SEP .. "in"
local DIR_OUT = IPC .. SEP .. "out"
local HEARTBEAT = IPC .. SEP .. "heartbeat"

reaper.RecursiveCreateDirectory(DIR_IN, 0)
reaper.RecursiveCreateDirectory(DIR_OUT, 0)

-- ---------------------------------------------------------------- utilità file
local function read_all(path)
  local f = io.open(path, "rb")
  if not f then return nil end
  local s = f:read("a")
  f:close()
  return s
end

-- Scrive in <path>.tmp e rinomina: chi legge non vede mai un file a metà.
local function write_atomic(path, content)
  local tmp = path .. ".tmp"
  local f, err = io.open(tmp, "wb")
  if not f then return false, err end
  f:write(content)
  f:close()
  os.remove(path) -- su Windows os.rename fallisce se la destinazione esiste
  return os.rename(tmp, path)
end

-- Elenco dei comandi pronti, ordinati per id.
local function pending_commands()
  reaper.EnumerateFiles(DIR_IN, -1) -- invalida la cache della cartella
  local ids = {}
  local i = 0
  while true do
    local name = reaper.EnumerateFiles(DIR_IN, i)
    if not name then break end
    local id = name:match("^(.+)%.json$")
    if id then ids[#ids + 1] = id end
    i = i + 1
  end
  table.sort(ids)
  return ids
end

-- ---------------------------------------------------------------- utilità REAPER
local function track_name(tr)
  local _, name = reaper.GetTrackName(tr)
  return name
end

local function fx_list(tr)
  local out = {}
  for i = 0, reaper.TrackFX_GetCount(tr) - 1 do
    local _, name = reaper.TrackFX_GetFXName(tr, i, "")
    out[#out + 1] = { guid = reaper.TrackFX_GetFXGUID(tr, i), name = name }
  end
  return out
end

local function first_selected_track()
  return reaper.GetSelectedTrack2(0, 0, true) -- true: include il master
end

-- Destinazione `take` (iterazione 9): il take attivo del primo item selezionato, come AudioSuite.
local function selected_take()
  local it = reaper.GetSelectedMediaItem(0, 0)
  if not it then return nil end
  return reaper.GetActiveTake(it), it
end

local function take_fx_list(take)
  local out = {}
  for i = 0, reaper.TakeFX_GetCount(take) - 1 do
    local _, name = reaper.TakeFX_GetFXName(take, i, "")
    out[#out + 1] = { guid = reaper.TakeFX_GetFXGUID(take, i), name = name }
  end
  return out
end

local function take_label(take)
  local _, name = reaper.GetSetMediaItemTakeInfo_String(take, "P_NAME", "", false)
  return name
end

local function require_take()
  local take, it = selected_take()
  if not it then error("nessun item selezionato: il take FX va sull'item selezionato") end
  if not take then error("l'item selezionato non ha un take attivo (item vuoto?)") end
  return take, it
end

-- Risposta comune per un caricamento sul take.
local function take_result(take, it, added, extra)
  local tr = reaper.GetMediaItem_Track(it)
  local _, item_guid = reaper.GetSetMediaItemInfo_String(it, "GUID", "", false)
  local r = {
    target = "take",
    track_guid = reaper.GetTrackGUID(tr),
    track_name = track_name(tr),
    track_created = false,
    item_guid = item_guid,
    take_name = take_label(take),
    fx_guid = added[1].guid,
    added = added,
    fx_count = reaper.TakeFX_GetCount(take),
  }
  for k, v in pairs(extra or {}) do r[k] = v end
  return r
end

local function new_track()
  local idx = reaper.CountTracks(0)
  reaper.InsertTrackAtIndex(idx, true)
  local tr = reaper.GetTrack(0, idx)
  reaper.SetOnlyTrackSelected(tr)
  return tr
end

-- ---------------------------------------------------------------- comandi
local commands = {}
local track_by_guid -- definita più sotto

-- Traccia di destinazione di un caricamento: `track` (dalla 0.10.0) = quella con `track_guid`,
-- `selected` = la prima selezionata (nil se nessuna: il chiamante ne crea una), `new_track` = nil.
local function target_track(target, args)
  if target == "track" then
    local tr = track_by_guid(args.track_guid or "")
    if not tr then error("traccia non trovata: " .. tostring(args.track_guid)) end
    return tr
  end
  if target == "selected" then return first_selected_track() end
  return nil
end
local reload_requested = false

-- Ricarica bridge.lua dalla sua cartella senza passare dall'azione di REAPER (che, con lo script
-- già in esecuzione, aprirebbe il dialogo "ReaScript task control"). La nuova istanza prende il
-- posto di questa al giro successivo del ciclo.
-- `dir` (facoltativo, dalla 0.8.0): ricarica da un'altra cartella. La procedura guidata la usa per
-- passare subito alla copia installata in Scripts\thak-library\.
function commands.reload(args)
  if type(args) == "table" and type(args.dir) == "string" and args.dir ~= "" then
    local d = args.dir
    if not d:match("[\\/]$") then d = d .. "\\" end
    local f = io.open(d .. "bridge.lua", "rb")
    if not f then error("bridge.lua non trovato in " .. d) end
    f:close()
    script_dir = d
  end
  reload_requested = true
  return { from = BRIDGE_VERSION, dir = script_dir }
end

function commands.ping()
  return {
    bridge_version = BRIDGE_VERSION,
    reaper_version = reaper.GetAppVersion(),
    resource_path = RES,
  }
end

function commands.get_selection()
  local tracks = {}
  for i = 0, reaper.CountSelectedTracks2(0, true) - 1 do
    local tr = reaper.GetSelectedTrack2(0, i, true)
    tracks[#tracks + 1] = { guid = reaper.GetTrackGUID(tr), name = track_name(tr) }
  end
  local items = {}
  for i = 0, reaper.CountSelectedMediaItems(0) - 1 do
    local it = reaper.GetSelectedMediaItem(0, i)
    local take = reaper.GetActiveTake(it)
    local _, item_guid = reaper.GetSetMediaItemInfo_String(it, "GUID", "", false)
    local take_guid = nil
    if take then
      local _, g = reaper.GetSetMediaItemTakeInfo_String(take, "GUID", "", false)
      take_guid = g
    end
    items[#items + 1] = {
      guid = item_guid,
      take_guid = take_guid,
      track_guid = reaper.GetTrackGUID(reaper.GetMediaItem_Track(it)),
    }
  end
  return { tracks = tracks, items = items }
end

-- Diagnostica (iterazione 1): elenco del browser FX di REAPER, per confrontarlo con l'indice.
function commands.list_installed_fx()
  local list = {}
  local i = 0
  while true do
    local ok, name, ident = reaper.EnumInstalledFX(i)
    if not ok then break end
    list[#list + 1] = { name = name, ident = ident }
    i = i + 1
  end
  return { count = #list, fx = list }
end

-- Cerca una traccia (master compreso) per GUID: le risposte non usano mai gli indici.
function track_by_guid(guid)
  local master = reaper.GetMasterTrack(0)
  if reaper.GetTrackGUID(master) == guid then return master end
  for i = 0, reaper.CountTracks(0) - 1 do
    local tr = reaper.GetTrack(0, i)
    if reaper.GetTrackGUID(tr) == guid then return tr end
  end
  return nil
end

-- ---------------------------------------------------------------- progetto per il telecomando (iterazione 13)

-- Colore della traccia come "#rrggbb", nil se non ha colore.
local function track_color(tr)
  local c = reaper.GetTrackColor(tr)
  if c == 0 then return nil end
  local r, g, b = reaper.ColorFromNative(c)
  return string.format("#%02x%02x%02x", r, g, b)
end

-- Revisione dell'istantanea: il contatore delle modifiche di REAPER non cambia con la selezione
-- delle tracce né con l'apertura delle finestre degli FX, quindi si aggiungono quelle; muto e solo
-- anche, perché a seconda delle preferenze di REAPER possono restare fuori dall'undo.
local function track_mute(tr) return reaper.GetMediaTrackInfo_Value(tr, "B_MUTE") > 0 end
local function track_solo(tr) return reaper.GetMediaTrackInfo_Value(tr, "I_SOLO") > 0 end

local function project_rev()
  local parts = { tostring(reaper.GetProjectStateChangeCount(0)) }
  local master = reaper.GetMasterTrack(0)
  local function add(tr)
    local s = (reaper.IsTrackSelected(tr) and "s" or "") .. (track_mute(tr) and "m" or "") .. (track_solo(tr) and "o" or "")
    for i = 0, reaper.TrackFX_GetCount(tr) - 1 do
      if reaper.TrackFX_GetOpen(tr, i) then s = s .. i .. "," end
    end
    parts[#parts + 1] = s
  end
  add(master)
  for i = 0, reaper.CountTracks(0) - 1 do add(reaper.GetTrack(0, i)) end
  return table.concat(parts, "|")
end

local function track_entry(tr, n, depth)
  local fx = {}
  for i = 0, reaper.TrackFX_GetCount(tr) - 1 do
    local _, name = reaper.TrackFX_GetFXName(tr, i, "")
    fx[#fx + 1] = {
      guid = reaper.TrackFX_GetFXGUID(tr, i),
      name = name,
      enabled = reaper.TrackFX_GetEnabled(tr, i),
      offline = reaper.TrackFX_GetOffline(tr, i),
      open = reaper.TrackFX_GetOpen(tr, i),
    }
  end
  return {
    n = n, guid = reaper.GetTrackGUID(tr), name = track_name(tr), color = track_color(tr),
    selected = reaper.IsTrackSelected(tr), mute = track_mute(tr), solo = track_solo(tr), depth = depth, fx = fx,
  }
end

-- args: rev? (revisione dell'ultima istantanea ricevuta). Se il progetto non è cambiato risponde
-- { unchanged = true, rev }, altrimenti { rev, project, tracks }. Il master ha n = 0; le altre
-- tracce il numero che mostra REAPER; depth è il livello di cartella (0 = in cima).
function commands.get_project(args)
  local rev = project_rev()
  if type(args) == "table" and args.rev == rev then return { unchanged = true, rev = rev } end
  local tracks = { track_entry(reaper.GetMasterTrack(0), 0, 0) }
  local depth = 0
  for i = 0, reaper.CountTracks(0) - 1 do
    local tr = reaper.GetTrack(0, i)
    tracks[#tracks + 1] = track_entry(tr, i + 1, depth)
    depth = math.max(0, depth + math.floor(reaper.GetMediaTrackInfo_Value(tr, "I_FOLDERDEPTH")))
  end
  local _, path = reaper.EnumProjects(-1)
  return { rev = rev, project = reaper.GetProjectName(0), path = path, tracks = tracks }
end

-- args: track_guid. Seleziona solo quella traccia e la porta in vista nell'arrangiamento.
function commands.select_track(args)
  local tr = track_by_guid(args.track_guid or "")
  if not tr then error("traccia non trovata: " .. tostring(args.track_guid)) end
  reaper.SetOnlyTrackSelected(tr)
  if tr ~= reaper.GetMasterTrack(0) then
    reaper.Main_OnCommand(40913, 0) -- Track: Vertical scroll selected tracks into view
  end
  return { track_guid = reaper.GetTrackGUID(tr), track_name = track_name(tr) }
end

-- Effetto per GUID su una traccia: indice 0-based o nil.
local function fx_index(tr, guid)
  for i = 0, reaper.TrackFX_GetCount(tr) - 1 do
    if reaper.TrackFX_GetFXGUID(tr, i) == guid then return i end
  end
  return nil
end

-- args: track_guid, fx_guid, action =
--   open | close | toggle (finestra flottante: non entra nell'undo, come in REAPER)
--   bypass | enable | toggle_bypass | preset_next | preset_prev | remove (in un blocco di undo)
-- Restituisce lo stato dell'effetto dopo l'azione (removed = true se tolto).
function commands.fx_action(args)
  local tr = track_by_guid(args.track_guid or "")
  if not tr then error("traccia non trovata: " .. tostring(args.track_guid)) end
  local i = fx_index(tr, args.fx_guid or "")
  if not i then error("effetto non trovato sulla traccia (tolto nel frattempo?)") end
  local a = args.action
  local _, name = reaper.TrackFX_GetFXName(tr, i, "")
  if a == "open" or a == "close" or a == "toggle" then
    local open = reaper.TrackFX_GetOpen(tr, i)
    if a == "open" or (a == "toggle" and not open) then reaper.TrackFX_Show(tr, i, 3) else reaper.TrackFX_Show(tr, i, 2) end
  else
    local labels = { bypass = "bypass", enable = "attiva", toggle_bypass = "bypass", preset_next = "preset successivo",
      preset_prev = "preset precedente", remove = "togli" }
    if not labels[a] then error("azione sconosciuta: " .. tostring(a)) end
    reaper.Undo_BeginBlock2(0)
    if a == "bypass" then reaper.TrackFX_SetEnabled(tr, i, false)
    elseif a == "enable" then reaper.TrackFX_SetEnabled(tr, i, true)
    elseif a == "toggle_bypass" then reaper.TrackFX_SetEnabled(tr, i, not reaper.TrackFX_GetEnabled(tr, i))
    elseif a == "preset_next" then reaper.TrackFX_NavigatePresets(tr, i, 1)
    elseif a == "preset_prev" then reaper.TrackFX_NavigatePresets(tr, i, -1)
    elseif a == "remove" then reaper.TrackFX_Show(tr, i, 2); reaper.TrackFX_Delete(tr, i) end
    reaper.Undo_EndBlock2(0, "Thak Library: " .. labels[a] .. " " .. name, -1)
  end
  if a == "remove" then return { removed = true, name = name, track_name = track_name(tr) } end
  local _, preset = reaper.TrackFX_GetPreset(tr, i, "")
  return {
    name = name, track_name = track_name(tr), enabled = reaper.TrackFX_GetEnabled(tr, i),
    open = reaper.TrackFX_GetOpen(tr, i), preset = preset,
  }
end

-- args: track_guid, action = mute | unmute | toggle_mute | solo | unsolo | toggle_solo, oppure
-- unmute_all | unsolo_all (senza traccia: tutte). Passa dalle funzioni delle superfici di controllo,
-- che rispettano le preferenze di REAPER (solo in place o no, gruppi) e aggiornano i pulsanti.
-- Un blocco di undo «Thak Library: …». Restituisce muto e solo della traccia dopo l'azione.
local TRACK_ACTIONS = { mute = "muto", unmute = "togli muto", toggle_mute = "muto", solo = "solo", unsolo = "togli solo",
  toggle_solo = "solo", unmute_all = "togli muto a tutte", unsolo_all = "togli solo a tutte" }
function commands.track_action(args)
  local a = args.action
  if not TRACK_ACTIONS[a] then error("azione sconosciuta: " .. tostring(a)) end
  if a == "unmute_all" or a == "unsolo_all" then
    local n = 0
    reaper.Undo_BeginBlock2(0)
    for i = 0, reaper.CountTracks(0) - 1 do
      local tr = reaper.GetTrack(0, i)
      if a == "unmute_all" and track_mute(tr) then reaper.CSurf_OnMuteChange(tr, 0); n = n + 1 end
      if a == "unsolo_all" and track_solo(tr) then reaper.CSurf_OnSoloChange(tr, 0); n = n + 1 end
    end
    local master = reaper.GetMasterTrack(0)
    if a == "unmute_all" and track_mute(master) then reaper.CSurf_OnMuteChange(master, 0); n = n + 1 end
    reaper.Undo_EndBlock2(0, "Thak Library: " .. TRACK_ACTIONS[a], -1)
    return { count = n }
  end
  local tr = track_by_guid(args.track_guid or "")
  if not tr then error("traccia non trovata: " .. tostring(args.track_guid)) end
  local master = tr == reaper.GetMasterTrack(0)
  if master and (a == "solo" or a == "unsolo" or a == "toggle_solo") then error("il master non va in solo") end
  local name = track_name(tr)
  reaper.Undo_BeginBlock2(0)
  if a == "mute" then reaper.CSurf_OnMuteChange(tr, 1)
  elseif a == "unmute" then reaper.CSurf_OnMuteChange(tr, 0)
  elseif a == "toggle_mute" then reaper.CSurf_OnMuteChange(tr, track_mute(tr) and 0 or 1)
  elseif a == "solo" then reaper.CSurf_OnSoloChange(tr, 1)
  elseif a == "unsolo" then reaper.CSurf_OnSoloChange(tr, 0)
  elseif a == "toggle_solo" then reaper.CSurf_OnSoloChange(tr, track_solo(tr) and 0 or 1) end
  reaper.Undo_EndBlock2(0, "Thak Library: " .. TRACK_ACTIONS[a] .. " " .. name, -1)
  return { track_name = name, mute = track_mute(tr), solo = track_solo(tr) }
end

-- args: track_guid, close? Apre (o chiude) la finestra della catena FX della traccia. Una catena
-- vuota si apre con l'azione di REAPER sulla traccia selezionata, perché TrackFX_Show vuole un FX.
function commands.show_chain(args)
  local tr = track_by_guid(args.track_guid or "")
  if not tr then error("traccia non trovata: " .. tostring(args.track_guid)) end
  local n = reaper.TrackFX_GetCount(tr)
  if args.close then
    for i = 0, n - 1 do reaper.TrackFX_Show(tr, i, 0) end
  elseif n > 0 then
    reaper.TrackFX_Show(tr, 0, 1)
  else
    reaper.SetOnlyTrackSelected(tr)
    reaper.Main_OnCommand(40291, 0) -- Track: View FX chain for current/last touched track
  end
  return { track_name = track_name(tr), fx_count = n }
end

-- args: command_id numerico o nome "_NOME" (descrizione §6.2).
function commands.run_action(args)
  local id = args.command_id
  if type(id) == "string" then
    local n = tonumber(id)
    id = n or reaper.NamedCommandLookup(id)
  end
  if type(id) ~= "number" or id <= 0 then error("azione sconosciuta: " .. tostring(args.command_id)) end
  reaper.Main_OnCommand(math.floor(id), 0)
  return { command_id = id }
end

-- Iterazione 4: elenco delle azioni della sezione Main, con le scorciatoie attive in REAPER
-- (comprese quelle di default, che reaper-kb.ini non contiene). Solo API di serie.
-- Ogni voce: { id, name, named? ("_RS..." per script e azioni custom), keys = { "Ctrl+T", ... } }.
function commands.list_actions(args)
  local section = reaper.SectionFromUniqueID(math.floor(tonumber(args and args.section) or 0))
  if not section then error("sezione sconosciuta: " .. tostring(args and args.section)) end
  local list = {}
  local i = 0
  while true do
    local id, name = reaper.kbd_enumerateActions(section, i)
    if not id or id <= 0 then break end
    local keys = {}
    for k = 0, reaper.CountActionShortcuts(section, id) - 1 do
      local ok, desc = reaper.GetActionShortcutDesc(section, id, k)
      if ok and desc ~= "" then keys[#keys + 1] = desc end
    end
    local named = reaper.ReverseNamedCommandLookup(id)
    list[#list + 1] = { id = id, name = name, named = named and ("_" .. named) or nil, keys = keys }
    i = i + 1
  end
  return { count = #list, actions = list }
end

-- ---------------------------------------------------------------- catene (iterazione 5)

-- Estrae dal chunk della traccia il contenuto del blocco <FXCHAIN> nel formato .RfxChain:
-- le righe degli FX (BYPASS, <VST…>, FXID, WAK…), senza l'intestazione della finestra
-- (WNDRECT, SHOW, LASTSEL, DOCKED) e senza la chiusura del blocco.
local function chain_text(chunk)
  local out, depth, started, inside = {}, 0, false, false
  for line in (chunk .. "\n"):gmatch("(.-)\r?\n") do
    local t = line:match("^%s*(.-)%s*$")
    if not inside then
      if depth == 1 and t == "<FXCHAIN" then inside = true; depth = depth + 1
      elseif t:sub(1, 1) == "<" then depth = depth + 1
      elseif t == ">" then depth = depth - 1 end
    else
      if depth == 2 and t == ">" then break end
      if depth == 2 and not started and t:match("^BYPASS") then started = true end
      if started then out[#out + 1] = line end
      if t:sub(1, 1) == "<" then depth = depth + 1 elseif t == ">" then depth = depth - 1 end
    end
  end
  return table.concat(out, "\n") .. (#out > 0 and "\n" or "")
end

-- La catena FX della traccia selezionata come testo .RfxChain (la scrittura del file la fa l'app,
-- che decide nome e cartella: FXChains\Thak Library\). Errore se non c'è traccia o la catena è vuota.
function commands.get_chain()
  local tr = first_selected_track()
  if not tr then error("nessuna traccia selezionata") end
  local n = reaper.TrackFX_GetCount(tr)
  if n == 0 then error("la traccia selezionata non ha effetti") end
  local ok, chunk = reaper.GetTrackStateChunk(tr, "", false)
  if not ok then error("chunk della traccia non leggibile") end
  local text = chain_text(chunk)
  if text == "" then error("blocco FXCHAIN non trovato nel chunk") end
  return { text = text, fx = fx_list(tr), fx_count = n, track_guid = reaper.GetTrackGUID(tr), track_name = track_name(tr) }
end

-- Catena sul take attivo dell'item selezionato; `replace` toglie prima i take FX.
local function add_chain_take(args, path, mode)
  local take, it = require_take()
  reaper.Undo_BeginBlock2(0)
  reaper.PreventUIRefresh(1)
  local removed = 0
  if mode == "replace" then
    for i = reaper.TakeFX_GetCount(take) - 1, 0, -1 do reaper.TakeFX_Delete(take, i); removed = removed + 1 end
  end
  local before = {}
  for _, f in ipairs(take_fx_list(take)) do before[f.guid] = true end
  local idx = reaper.TakeFX_AddByName(take, path, -1)
  local added = {}
  for _, f in ipairs(take_fx_list(take)) do
    if not before[f.guid] then added[#added + 1] = f end
  end
  reaper.PreventUIRefresh(-1)
  local label = "Thak Library: " .. (mode == "replace" and "sostituisci take FX con " or "take FX ") ..
    (type(args.label) == "string" and args.label or path)
  if idx < 0 or #added == 0 then
    reaper.Undo_EndBlock2(0, label .. " (fallito)", -1)
    if removed > 0 then reaper.Undo_DoUndo2(0) end
    error("la catena '" .. path .. "' non è stata caricata sul take (file mancante o vuoto?)")
  end
  reaper.Undo_EndBlock2(0, label, -1)
  return take_result(take, it, added, { removed = removed })
end

-- args: path (relativo a FXChains, con estensione), mode = append | replace, track_guid? (target = track),
--       target = selected | new_track | track | take, label? (nome per l'undo), track_name? (traccia creata).
-- replace toglie gli FX della traccia e carica la catena, nello stesso blocco di undo.
function commands.add_chain(args)
  local path = args.path
  if type(path) ~= "string" or not path:lower():match("%.rfxchain$") then error("argomento 'path' non valido") end
  local mode = args.mode or "append"
  if mode ~= "append" and mode ~= "replace" then error("mode non supportato: " .. tostring(mode)) end
  local target = args.target or "selected"
  if target == "take" then return add_chain_take(args, path, mode) end

  local tr = target_track(target, args) -- prima del blocco di undo: può fallire
  reaper.Undo_BeginBlock2(0)
  reaper.PreventUIRefresh(1)
  local created = false
  if not tr then
    tr = new_track()
    created = true
    if type(args.track_name) == "string" and args.track_name ~= "" then
      reaper.GetSetMediaTrackInfo_String(tr, "P_NAME", args.track_name, true)
    end
  end
  local removed = 0
  if mode == "replace" then
    for i = reaper.TrackFX_GetCount(tr) - 1, 0, -1 do reaper.TrackFX_Delete(tr, i); removed = removed + 1 end
  end
  local before = {}
  for _, f in ipairs(fx_list(tr)) do before[f.guid] = true end
  local idx = reaper.TrackFX_AddByName(tr, path, false, -1)
  local added = {}
  for _, f in ipairs(fx_list(tr)) do
    if not before[f.guid] then added[#added + 1] = f end
  end
  reaper.PreventUIRefresh(-1)
  local label = "Thak Library: " .. (mode == "replace" and "sostituisci con " or "carica ") ..
    (type(args.label) == "string" and args.label or path)
  if idx < 0 or #added == 0 then
    reaper.Undo_EndBlock2(0, label .. " (fallito)", -1)
    -- annulla subito le modifiche parziali (traccia creata, FX tolti)
    if created or removed > 0 then reaper.Undo_DoUndo2(0) end
    error("la catena '" .. path .. "' non è stata caricata (file mancante o vuoto?)")
  end
  -- segno per la skin Thak (numero della traccia in ottone): nome del preset di tono
  local tone = type(args.label) == "string" and args.label or (path:match("([^/\\]+)%.[Rr][Ff][Xx][Cc]hain$") or path)
  reaper.GetSetMediaTrackInfo_String(tr, "P_EXT:thak_tone", tone, true)
  reaper.Undo_EndBlock2(0, label, -1)
  return {
    track_guid = reaper.GetTrackGUID(tr),
    track_name = track_name(tr),
    track_created = created,
    removed = removed,
    fx_guid = added[1].guid,
    added = added,
    fx_count = reaper.TrackFX_GetCount(tr),
  }
end

-- Diagnostica (iterazione 5): tutti i parametri (normalizzati) degli FX di una traccia.
function commands.fx_params(args)
  local tr = track_by_guid(args.track_guid or "")
  if not tr then error("traccia non trovata: " .. tostring(args.track_guid)) end
  local out = {}
  for i = 0, reaper.TrackFX_GetCount(tr) - 1 do
    local _, name = reaper.TrackFX_GetFXName(tr, i, "")
    local p = {}
    for k = 0, reaper.TrackFX_GetNumParams(tr, i) - 1 do p[#p + 1] = reaper.TrackFX_GetParamNormalized(tr, i, k) end
    out[#out + 1] = { name = name, enabled = reaper.TrackFX_GetEnabled(tr, i), params = p }
  end
  return { fx = out }
end

-- Diagnostica (iterazione 5): imposta parametri, per preparare la catena di prova.
-- args: track_guid, values = { { fx = indice, param = indice, value = normalizzato }, ... }
function commands.set_fx_params(args)
  local tr = track_by_guid(args.track_guid or "")
  if not tr then error("traccia non trovata: " .. tostring(args.track_guid)) end
  reaper.Undo_BeginBlock2(0)
  for _, v in ipairs(args.values or {}) do
    reaper.TrackFX_SetParamNormalized(tr, math.floor(v.fx), math.floor(v.param), v.value)
  end
  reaper.Undo_EndBlock2(0, "Thak Library: parametri di prova", -1)
  return { count = #(args.values or {}) }
end

-- Diagnostica (iterazione 4): stato del progetto, per verificare chi ha ricevuto un tasto.
function commands.project_info()
  local _, path = reaper.EnumProjects(-1)
  local fx = 0
  for i = 0, reaper.CountTracks(0) - 1 do fx = fx + reaper.TrackFX_GetCount(reaper.GetTrack(0, i)) end
  return {
    project = path,
    tracks = reaper.CountTracks(0),
    fx = fx,
    next_undo = reaper.Undo_CanUndo2(0),
    dirty = reaper.IsProjectDirty(0),
  }
end

-- Diagnostica (iterazione 3): esistenza e FX di una traccia, per verificare l'undo.
function commands.inspect_track(args)
  local undo = reaper.Undo_CanUndo2(0)
  local tr = track_by_guid(args.track_guid or "")
  if not tr then return { exists = false, next_undo = undo } end
  return { exists = true, name = track_name(tr), fx = fx_list(tr), next_undo = undo }
end

-- args: fx (chiave), target = selected | new_track | track (con track_guid) | take, position? (0-based; assente = in coda),
--       label? (nome per l'undo), track_name? (nome della traccia se va creata: strumenti).
-- Con target = selected e nessuna traccia selezionata si crea una traccia nuova.
-- Restituisce i GUID di traccia e degli FX aggiunti (una .RfxChain ne può aggiungere più d'uno).
-- FX sul take attivo dell'item selezionato (equivalente REAPER di AudioSuite), con preset facoltativo.
local function add_fx_take(args, fx, preset)
  local take, it = require_take()
  reaper.Undo_BeginBlock2(0)
  reaper.PreventUIRefresh(1)
  local before = {}
  for _, f in ipairs(take_fx_list(take)) do before[f.guid] = true end
  local idx = reaper.TakeFX_AddByName(take, fx, -1)
  local added = {}
  for _, f in ipairs(take_fx_list(take)) do
    if not before[f.guid] then added[#added + 1] = f end
  end
  local label = "Thak Library: take FX " .. (type(args.label) == "string" and args.label or fx)
  local function fail(msg)
    reaper.PreventUIRefresh(-1)
    reaper.Undo_EndBlock2(0, label .. " (fallito)", -1)
    error(msg)
  end
  if idx < 0 or #added == 0 then fail("TakeFX_AddByName non ha caricato '" .. fx .. "' (indice " .. idx .. ")") end
  local preset_name = nil
  if preset then
    if not reaper.TakeFX_SetPreset(take, idx, preset) then
      reaper.TakeFX_Delete(take, idx)
      fail("preset '" .. preset .. "' non trovato per " .. fx)
    end
    local _, pn = reaper.TakeFX_GetPreset(take, idx, "")
    preset_name = pn
  end
  reaper.PreventUIRefresh(-1)
  reaper.Undo_EndBlock2(0, label, -1)
  return take_result(take, it, added, { preset = preset_name })
end

function commands.add_fx(args)
  local fx = args.fx
  if type(fx) ~= "string" or fx == "" then error("argomento 'fx' mancante") end
  local target = args.target or "selected"
  if target ~= "selected" and target ~= "new_track" and target ~= "take" and target ~= "track" then
    error("target non supportato: " .. tostring(target))
  end
  local preset = (type(args.preset) == "string" and args.preset ~= "") and args.preset or nil
  if target == "take" then return add_fx_take(args, fx, preset) end

  local tr = target_track(target, args) -- prima del blocco di undo: può fallire
  reaper.Undo_BeginBlock2(0)
  reaper.PreventUIRefresh(1)

  local created = false
  if not tr then
    tr = new_track()
    created = true
    if type(args.track_name) == "string" and args.track_name ~= "" then
      reaper.GetSetMediaTrackInfo_String(tr, "P_NAME", args.track_name, true)
    end
  end

  local before = {}
  for _, f in ipairs(fx_list(tr)) do before[f.guid] = true end

  local pos = -1 -- -1 = crea sempre, in coda
  if type(args.position) == "number" then pos = -1000 - math.floor(args.position) end
  local t_add = reaper.time_precise()
  local idx = reaper.TrackFX_AddByName(tr, fx, false, pos)
  t_add = (reaper.time_precise() - t_add) * 1000

  local added = {}
  for _, f in ipairs(fx_list(tr)) do
    if not before[f.guid] then added[#added + 1] = f end
  end

  local label = "Thak Library: aggiungi " .. (type(args.label) == "string" and args.label or fx)
  if idx < 0 or #added == 0 then
    reaper.PreventUIRefresh(-1)
    if created then reaper.DeleteTrack(tr) end
    reaper.Undo_EndBlock2(0, label .. " (fallito)", -1)
    error("TrackFX_AddByName non ha caricato '" .. fx .. "' (indice " .. idx .. ")")
  end
  -- variante (iterazione 9): preset per nome, come nel menu dei preset di REAPER, o percorso .vstpreset
  local preset_name = nil
  if preset then
    if not reaper.TrackFX_SetPreset(tr, idx, preset) then
      reaper.TrackFX_Delete(tr, idx)
      if created then reaper.DeleteTrack(tr) end
      reaper.PreventUIRefresh(-1)
      reaper.Undo_EndBlock2(0, label .. " (fallito)", -1)
      error("preset '" .. preset .. "' non trovato per " .. fx)
    end
    local _, pn = reaper.TrackFX_GetPreset(tr, idx, "")
    preset_name = pn
  end
  reaper.PreventUIRefresh(-1)
  local t_undo = reaper.time_precise()
  reaper.Undo_EndBlock2(0, label, -1)
  t_undo = (reaper.time_precise() - t_undo) * 1000

  return {
    target = "track",
    preset = preset_name,
    timing = { add_ms = t_add, undo_ms = t_undo },
    track_guid = reaper.GetTrackGUID(tr),
    track_created = created,
    fx_guid = added[1].guid,
    added = added,
    fx_count = reaper.TrackFX_GetCount(tr),
    track_name = track_name(tr),
  }
end

-- ---------------------------------------------------------------- cattura delle copertine (iterazione 6)
-- Si lavora solo nel progetto dedicato (descrizione §6.5): mai su un progetto dell'utente.
local CAPTURE_TRACK = "THAK LIBRARY CAPTURE"

local function norm_path(p) return (p or ""):gsub("/", "\\"):lower() end

local function project_tabs()
  local tabs, i = {}, 0
  while true do
    local proj, path = reaper.EnumProjects(i)
    if not proj then break end
    tabs[#tabs + 1] = {
      proj = proj, path = path or "", tracks = reaper.CountTracks(proj),
      name = reaper.GetProjectName(proj), dirty = reaper.IsProjectDirty(proj),
    }
    i = i + 1
  end
  return tabs
end

local function in_capture_project(path)
  local _, cur = reaper.EnumProjects(-1)
  -- un percorso vuoto non vale: anche un progetto mai salvato ha percorso vuoto
  return type(path) == "string" and path ~= "" and norm_path(cur) == norm_path(path)
end

local function capture_track()
  for i = 0, reaper.CountTracks(0) - 1 do
    local tr = reaper.GetTrack(0, i)
    if track_name(tr) == CAPTURE_TRACK then return tr end
  end
  local tr = new_track()
  reaper.GetSetMediaTrackInfo_String(tr, "P_NAME", CAPTURE_TRACK, true)
  return tr
end

local function clear_fx(tr)
  for i = reaper.TrackFX_GetCount(tr) - 1, 0, -1 do
    reaper.TrackFX_Show(tr, i, 2) -- chiude la finestra flottante
    reaper.TrackFX_Delete(tr, i)
  end
end

-- HWND come numero: REAPER lo passa come light userdata, e tostring ne stampa l'indirizzo.
local function hwnd_number(h)
  if not h then return nil end
  local hex = tostring(h):match("0x(%x+)") or tostring(h):match(":%s*(%x+)$")
  return hex and tonumber(hex, 16) or nil
end

-- args: path (progetto dedicato). Rifiuta se è aperto un progetto dell'utente: un progetto con un
-- percorso diverso da quello dedicato, o senza percorso ma con delle tracce. Altrimenti apre il
-- progetto dedicato nella scheda corrente (vuota, quindi senza chiedere di salvare).
function commands.capture_open(args)
  local path = args.path
  if type(path) ~= "string" or path == "" then error("argomento 'path' mancante") end
  local tabs = project_tabs()
  for _, t in ipairs(tabs) do
    local mine = norm_path(t.path) == norm_path(path)
    if not mine and (t.path ~= "" or t.tracks > 0) then
      error("progetto dell'utente aperto: " .. (t.name ~= "" and t.name or "senza nome") ..
        " (" .. t.tracks .. " tracce). Salvalo e chiudilo prima della cattura")
    end
  end
  if not in_capture_project(path) then
    reaper.Main_openProject("noprompt:" .. path)
    if not in_capture_project(path) then error("il progetto di cattura non si è aperto: " .. path) end
  end
  return { tabs = #tabs, project = path }
end

-- args: path, fx (chiave). Carica il plugin sulla traccia di cattura (svuotata prima) e ne apre la
-- finestra flottante. Restituisce i GUID e l'HWND della finestra, se REAPER lo espone.
function commands.capture_add(args)
  if not in_capture_project(args.path) then error("non sono nel progetto di cattura") end
  if type(args.fx) ~= "string" or args.fx == "" then error("argomento 'fx' mancante") end
  reaper.Undo_BeginBlock2(0)
  local tr = capture_track()
  clear_fx(tr)
  local idx = reaper.TrackFX_AddByName(tr, args.fx, false, -1)
  if idx < 0 then
    reaper.Undo_EndBlock2(0, "Thak Library: cattura (fallita)", -1)
    error("TrackFX_AddByName non ha caricato '" .. args.fx .. "'")
  end
  reaper.TrackFX_Show(tr, idx, 3)
  local _, name = reaper.TrackFX_GetFXName(tr, idx, "")
  local h = reaper.TrackFX_GetFloatingWindow(tr, idx)
  reaper.Undo_EndBlock2(0, "Thak Library: cattura " .. name, -1)
  return {
    track_guid = reaper.GetTrackGUID(tr), fx_guid = reaper.TrackFX_GetFXGUID(tr, idx),
    fx_name = name, hwnd = hwnd_number(h), hwnd_raw = h and tostring(h) or nil,
  }
end

-- args: path. Chiude le finestre e toglie gli FX dalla traccia di cattura.
function commands.capture_remove(args)
  if not in_capture_project(args.path) then error("non sono nel progetto di cattura") end
  reaper.Undo_BeginBlock2(0)
  clear_fx(capture_track())
  reaper.Undo_EndBlock2(0, "Thak Library: cattura, pulizia", -1)
  return {}
end

-- args: path. Fine del lotto: svuota il progetto dedicato (tutte le tracce: è dell'app, e un
-- plugin o un clic durante la cattura può averne aggiunte) e lo salva, così chiuderlo non chiede
-- di salvare.
function commands.capture_close(args)
  if not in_capture_project(args.path) then return { closed = false } end
  for i = reaper.CountTracks(0) - 1, 0, -1 do
    local tr = reaper.GetTrack(0, i)
    clear_fx(tr)
    reaper.DeleteTrack(tr)
  end
  reaper.Main_SaveProject(0, false)
  return { closed = true }
end

-- ---------------------------------------------------------------- al posto della casella FX
-- args: title (titolo della casella di REAPER: "Browse FX", "Add FX to Master Track",
-- "Add FX to Track 3 \"Basso\""). Trova la traccia a cui REAPER stava per aggiungere l'FX e la
-- rende l'unica selezionata, così i caricamenti di Thak vanno lì. kind: "track" (traccia trovata),
-- "take" (catena FX di un take: l'app lascia la casella di REAPER), "selected" (browser libero).
function commands.fx_target(args)
  local title = type(args.title) == "string" and args.title or ""
  local tr
  if title:find("Master Track", 1, true) then
    tr = reaper.GetMasterTrack(0)
  else
    local n = tonumber(title:match("Add FX to Track (%d+)"))
    if n then tr = reaper.GetTrack(0, n - 1) end
  end
  if not tr and title ~= "Browse FX" then
    -- non è una traccia: se è aperta la catena di un take, la casella resta quella di REAPER.
    -- (Le catene di traccia non servono come ripiego: una catena vuota con la casella aperta
    -- risulta chiusa per TrackFX_GetChainVisible, e si sceglierebbe un'altra traccia.)
    for i = 0, reaper.CountMediaItems(0) - 1 do
      local take = reaper.GetActiveTake(reaper.GetMediaItem(0, i))
      if take and reaper.TakeFX_GetChainVisible(take) ~= -1 then return { kind = "take" } end
    end
  end
  if tr then
    reaper.SetOnlyTrackSelected(tr)
    if tr == reaper.GetMasterTrack(0) then reaper.SetTrackSelected(tr, true) end
    return { kind = "track", track_guid = reaper.GetTrackGUID(tr), track_name = track_name(tr) }
  end
  local sel = first_selected_track()
  return { kind = "selected", track_name = sel and track_name(sel) or nil }
end

-- ---------------------------------------------------------------- console live (0.17.0)
-- Cartella "THAK SHOW" in cima al progetto: tracce dei fari (Thak Luce, Thak Canali) e, per
-- ultima, "Uscita" con Thak Uscita e ReaStream (invio a 127.0.0.1, identificatore "thak").
-- Thak Colpo va sulle tracce della batteria. Le tracce dello show hanno P_EXT:thak_show
-- (cartella, uscita, luce) e l'FX anticipativo spento: devono girare in tempo reale.

local SHOW_TAG = "P_EXT:thak_show"
local timecode_info -- più sotto
-- canali per tipo di Thak Luce, nell'ordine dei suoi profili
local LUCE_CANALI = { [0] = 1, 3, 4, 4, 5, 6, 4, 5, 4, 5, 5, 7, 6 }
-- tipo 13 di Thak Luce, "Libero" (0.21.0): quanti canali al parametro 25, funzione del canale k
-- al 26+k (0 fisso, 1 dimmer, 2-4 RGB, 5 bianco, 6 ambra, 7 UV, 8 strobo), valore fisso al 42+k
local LIBERO, P_QUANTI, P_FUNZ, P_FISSO = 13, 25, 26, 42
local FARO_EXT = "P_EXT:thak_faro"

local function luce_canali(tr, k)
  local typ = math.floor(reaper.TrackFX_GetParam(tr, k, 2) + 0.5)
  if typ == LIBERO then return math.max(1, math.min(16, math.floor(reaper.TrackFX_GetParam(tr, k, P_QUANTI) + 0.5))) end
  return LUCE_CANALI[typ] or 1
end
local STRUMENTI = { "Rullante", "Cassa", "Charleston", "Tom", "Piatti", "Percussioni", "Voce", "Altro" }

local function show_tag(tr, v)
  if v then reaper.GetSetMediaTrackInfo_String(tr, SHOW_TAG, v, true) end
  local _, s = reaper.GetSetMediaTrackInfo_String(tr, SHOW_TAG, "", false)
  return s
end

local function find_fx(tr, needle)
  for k = 0, reaper.TrackFX_GetCount(tr) - 1 do
    local _, n = reaper.TrackFX_GetFXName(tr, k)
    if n:find(needle, 1, true) then return k end
  end
  return -1
end

-- Chiude le finestre flottanti aperte da REAPER all'aggiunta (il rack le apre a richiesta).
local function float_off(tr, k)
  if k and k >= 0 and reaper.TrackFX_GetOpen(tr, k) then reaper.TrackFX_Show(tr, k, 2) end
end

local function show_tracks()
  local t = {}
  for i = 0, reaper.CountTracks(0) - 1 do
    local tr = reaper.GetTrack(0, i)
    local tag = show_tag(tr)
    if tag ~= "" and not t[tag] then t[tag] = tr end
  end
  return t
end

local function realtime(tr)
  local f = math.floor(reaper.GetMediaTrackInfo_Value(tr, "I_PERFFLAGS"))
  if f & 2 == 0 then reaper.SetMediaTrackInfo_Value(tr, "I_PERFFLAGS", f | 2) end
end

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

-- Stato di ReaStream: modo (1 = invio), canali audio (0), acceso, identificatore (32 byte),
-- IP (128 byte). Verificato sul chunk di REAPER 7.82.
local function reastream_state(ident, ip)
  local function pad(s, n) s = s:sub(1, n - 1) return s .. string.rep("\0", n - #s) end
  return base64(string.pack("<i4i4i4", 1, 0, 1) .. pad(ident, 32) .. pad(ip, 128))
end

local function setup_reastream(tr, ident)
  local k = find_fx(tr, "ReaStream")
  if k < 0 then k = reaper.TrackFX_AddByName(tr, "ReaStream", false, -1) end
  if k < 0 then error("ReaStream non trovato tra gli effetti di REAPER") end
  local _, chunk = reaper.GetTrackStateChunk(tr, "", false)
  -- la riga dopo l'intestazione VST è lo stato del plugin
  local new, n = chunk:gsub('(<VST "VST: ReaStream[^\n]*\n[^\n]*\n)[^\n]*\n', "%1" .. reastream_state(ident, "127.0.0.1") .. "\n", 1)
  if n ~= 1 then error("stato di ReaStream non riconosciuto") end
  reaper.SetTrackStateChunk(tr, new, false)
end

local function fx_params(tr, k, vals)
  for p, v in pairs(vals) do reaper.TrackFX_SetParam(tr, k, p, v) end
end

local function light_info(tr)
  local k = find_fx(tr, "Thak Luce")
  local canali
  if k >= 0 then
    canali = luce_canali(tr, k)
  else
    k = find_fx(tr, "Thak Canali")
    if k < 0 then return nil end
    canali = math.floor(reaper.TrackFX_GetParam(tr, k, 2) + 0.5)
  end
  return {
    guid = reaper.GetTrackGUID(tr), nome = track_name(tr),
    universo = math.floor(reaper.TrackFX_GetParam(tr, k, 0) + 0.5),
    indirizzo = math.floor(reaper.TrackFX_GetParam(tr, k, 1) + 0.5),
    canali = canali, tipo = find_fx(tr, "Thak Luce") >= 0 and "luce" or "canali",
  }
end

-- ---- timecode (0.19.0): traccia "Timecode" con Thak Timecode, uscita hardware audio (LTC) e MIDI (MTC, note)

-- Uscita hardware audio della traccia: indice del primo canale, stereo; -1 se non c'è.
local function timecode_route(tr)
  local audio, stereo = -1, false
  if reaper.GetTrackNumSends(tr, 1) > 0 then
    local d = math.floor(reaper.GetTrackSendInfo_Value(tr, 1, 0, "I_DSTCHAN"))
    audio, stereo = d & 1023, d & 1024 == 0
  end
  local m = math.floor(reaper.GetMediaTrackInfo_Value(tr, "I_MIDIHWOUT"))
  return audio, stereo, m < 0 and -1 or (m >> 5) & 31
end

local function midi_out_name(i)
  local ok, n = reaper.GetMIDIOutputName(i, "")
  return ok and n or nil
end

timecode_info = function(tr)
  local audio, stereo, midi = timecode_route(tr)
  local an = audio >= 0 and reaper.GetOutputChannelName(audio) or nil
  if an and stereo then an = an .. " / " .. (reaper.GetOutputChannelName(audio + 1) or "?") end
  return {
    guid = reaper.GetTrackGUID(tr), fx = find_fx(tr, "Thak Timecode") >= 0,
    audio = audio, stereo = stereo, audio_nome = an,
    midi = midi, midi_nome = midi >= 0 and (midi_out_name(midi) or ("uscita " .. (midi + 1) .. " (assente)")) or nil,
  }
end

local function show_status()
  local st = { cartella = false, uscita = false, reastream = false, colpi = {}, luci = {}, audio = reaper.Audio_IsRunning() == 1 }
  for i = 0, reaper.CountTracks(0) - 1 do
    local tr = reaper.GetTrack(0, i)
    local tag = show_tag(tr)
    if tag == "cartella" then st.cartella = true end
    if tag == "uscita" then
      st.uscita_guid = reaper.GetTrackGUID(tr)
      st.uscita = find_fx(tr, "Thak Uscita") >= 0
      st.reastream = find_fx(tr, "ReaStream") >= 0
    end
    local c = find_fx(tr, "Thak Colpo")
    if c >= 0 then
      local s = math.floor(reaper.TrackFX_GetParam(tr, c, 0) + 0.5)
      st.colpi[#st.colpi + 1] = { guid = reaper.GetTrackGUID(tr), nome = track_name(tr), strumento = STRUMENTI[s + 1] or "?" }
    end
    local l = light_info(tr)
    if l then st.luci[#st.luci + 1] = l end
    if tag == "timecode" and not st.timecode then st.timecode = timecode_info(tr) end
  end
  return st
end

function commands.show_status() return show_status() end

-- ---- rack dell'app (0.18.0): valori e parametri dei JSFX Thak, senza undo per i movimenti continui

local THAK_FX = { "Thak Uscita", "Thak Luce", "Thak Canali", "Thak Colpo", "Thak Timecode", "Thak Kit", "Thak Note" }

local function thak_fx(tr)
  for _, n in ipairs(THAK_FX) do
    local k = find_fx(tr, n)
    if k >= 0 then return k, n end
  end
  return -1
end

local function show_track(guid)
  local tr = track_by_guid(guid or "")
  if not tr then error("traccia dello show non trovata (cancellata in REAPER?)") end
  local k, n = thak_fx(tr)
  if k < 0 then error("nessun effetto Thak sulla traccia " .. track_name(tr)) end
  return tr, k, n
end

-- Valori di tutti i JSFX Thak del progetto (una traccia può avere un solo Thak per tipo).
function commands.show_values()
  local list = {}
  for i = 0, reaper.CountTracks(0) - 1 do
    local tr = reaper.GetTrack(0, i)
    for _, n in ipairs(THAK_FX) do
      local k = find_fx(tr, n)
      if k >= 0 then
        local v = {}
        -- in coda REAPER aggiunge Bypass, Wet e Delta: ci si ferma lì
        for p = 0, reaper.TrackFX_GetNumParams(tr, k) - 1 do
          local _, pn = reaper.TrackFX_GetParamName(tr, k, p, "")
          if pn == "Bypass" or pn == "Wet" or pn == "Delta" then break end
          v[#v + 1] = reaper.TrackFX_GetParam(tr, k, p)
        end
        -- parametri che hanno un'automazione con punti (0.20.0): li muove la timeline
        local auto = {}
        for p = 0, #v - 1 do
          local env = reaper.GetFXEnvelope(tr, k, p, false)
          if env and reaper.CountEnvelopePoints(env) > 0 then auto[#auto + 1] = p end
        end
        local scheda
        if n == "Thak Luce" then
          local ok, ext = reaper.GetSetMediaTrackInfo_String(tr, FARO_EXT, "", false)
          if ok and ext ~= "" then scheda = ext end
        end
        list[#list + 1] = {
          guid = reaper.GetTrackGUID(tr), nome = track_name(tr), fx = n, valori = v, auto = auto, scheda = scheda,
          acceso = reaper.TrackFX_GetEnabled(tr, k), aperto = reaper.TrackFX_GetOpen(tr, k),
        }
      end
    end
  end
  return { tracce = list }
end

-- {guid, fx?, set = [[param, valore], ...]}
function commands.show_fx_set(a)
  local tr, k = show_track(a.guid)
  if a.fx then k = find_fx(tr, a.fx) if k < 0 then error(a.fx .. " non trovato") end end
  for _, pv in ipairs(a.set or {}) do reaper.TrackFX_SetParam(tr, k, pv[1], pv[2]) end
  if a.acceso ~= nil then reaper.TrackFX_SetEnabled(tr, k, a.acceso) end
  return {}
end

-- Finestra del JSFX (il grafico di Thak Colpo), aperta o chiusa.
function commands.show_fx_open(a)
  local tr, k = show_track(a.guid)
  if a.fx then k = find_fx(tr, a.fx) end
  reaper.TrackFX_Show(tr, k, reaper.TrackFX_GetOpen(tr, k) and 2 or 3)
  return {}
end

-- Seleziona la traccia in REAPER e la porta in vista.
function commands.show_select(a)
  local tr = show_track(a.guid)
  reaper.SetOnlyTrackSelected(tr)
  reaper.Main_OnCommand(40913, 0)
  return {}
end

-- Toglie un faro (la traccia) o Thak Colpo (solo l'effetto: la traccia è della batteria). Le
-- tracce dei colpi di una base (0.22.0) se ne vanno intere, con le loro note.
function commands.show_remove(a)
  local tr, k, n = show_track(a.guid)
  if a.fx then k = find_fx(tr, a.fx) n = a.fx end
  local label = "Thak Library: togli " .. n .. " da " .. track_name(tr)
  reaper.Undo_BeginBlock2(0)
  local intera = n == "Thak Luce" or n == "Thak Canali" or n == "Thak Timecode" or (n == "Thak Note" and show_tag(tr) == "base")
  if intera then reaper.DeleteTrack(tr) else reaper.TrackFX_Delete(tr, k) end
  reaper.Undo_EndBlock2(0, label, -1)
  return {}
end

local function ensure_show(ident)
  local t = show_tracks()
  local folder, out = t.cartella, t.uscita
  if folder and out then
    realtime(out)
    if find_fx(out, "Thak Uscita") < 0 then float_off(out, reaper.TrackFX_AddByName(out, "JS:Thak/uscita.jsfx", false, -1000)) end
    if find_fx(out, "ReaStream") < 0 then setup_reastream(out, ident) end
    return folder, out
  end
  reaper.InsertTrackAtIndex(0, false)
  folder = reaper.GetTrack(0, 0)
  reaper.GetSetMediaTrackInfo_String(folder, "P_NAME", "THAK SHOW", true)
  reaper.SetMediaTrackInfo_Value(folder, "I_FOLDERDEPTH", 1)
  reaper.SetMediaTrackInfo_Value(folder, "B_MAINSEND", 0) -- nessun audio verso il master
  show_tag(folder, "cartella")
  realtime(folder)
  reaper.InsertTrackAtIndex(1, false)
  out = reaper.GetTrack(0, 1)
  reaper.GetSetMediaTrackInfo_String(out, "P_NAME", "Uscita luci e video", true)
  reaper.SetMediaTrackInfo_Value(out, "I_FOLDERDEPTH", -1)
  show_tag(out, "uscita")
  realtime(out)
  local ku = reaper.TrackFX_AddByName(out, "JS:Thak/uscita.jsfx", false, -1)
  if ku < 0 then
    error("JSFX Thak non trovati in Effects\\Thak: riapri la procedura guidata dell'app")
  end
  float_off(out, ku)
  setup_reastream(out, ident)
  float_off(out, find_fx(out, "ReaStream"))
  return folder, out
end

-- args: ident (identificatore di ReaStream, default "thak")
function commands.show_setup(args)
  reaper.Undo_BeginBlock2(0)
  reaper.PreventUIRefresh(1)
  local ok, err = pcall(ensure_show, args.ident or "thak")
  reaper.PreventUIRefresh(-1)
  reaper.TrackList_AdjustWindows(false)
  reaper.Undo_EndBlock2(0, "Thak: prepara lo show", -1)
  if not ok then error(err) end
  if reaper.Audio_IsRunning() ~= 1 then reaper.Audio_Init() end
  return show_status()
end

-- ---- Thak Show (0.23.0): tutto lo show in un plugin, sulla traccia "THAK SHOW". Il ponte lo tiene
-- collegato all'app (ReaStream dopo il plugin; traccia armata in solo monitoraggio con gli ingressi
-- MIDI, così lavora anche a trasporto fermo) e lo comanda per l'app attraverso la memoria condivisa
-- "ThakShow" (protocollo in testa a show/jsfx/thak_show.jsfx).

local TS = "Thak Show"
local TS_SCENA, TS_MASTER, TS_BUIO, TS_SFUMA = 3, 0, 1, 4
local TS_FARO0 = 60 -- parametro di "Faro 1: attivo"; faro f (0-15): +f*4, poi universo, indirizzo, tipo
local TS_TLIB = 15  -- tipo "Dalla libreria"
local ts_ident = "thak"
local ts_attaccato = false

local function ts_gmem()
  if not ts_attaccato then reaper.gmem_attach("ThakShow") ts_attaccato = true end
end

local function ts_find()
  for i = 0, reaper.CountTracks(0) - 1 do
    local tr = reaper.GetTrack(0, i)
    local k = find_fx(tr, TS)
    if k >= 0 then return tr, k end
  end
end

local function ts_need()
  local tr, k = ts_find()
  if not tr then error("nel progetto non c'è Thak Show: PREPARA lo crea") end
  ts_gmem()
  return tr, k
end

-- ReaStream dopo Thak Show, acceso
local function ts_reastream_ok(tr, k)
  local r = find_fx(tr, "ReaStream")
  return r > k and reaper.TrackFX_GetEnabled(tr, r) and not reaper.TrackFX_GetOffline(tr, r)
end

local function ts_armata(tr)
  return reaper.GetMediaTrackInfo_Value(tr, "I_RECARM") == 1 and reaper.GetMediaTrackInfo_Value(tr, "I_RECMON") >= 1
    and reaper.GetMediaTrackInfo_Value(tr, "I_RECMODE") == 2
end

local function ts_ripara(tr, k)
  local r = find_fx(tr, "ReaStream")
  if r < 0 then
    setup_reastream(tr, ts_ident)
  elseif r < k then
    -- prima del plugin non riceve niente: va in fondo alla catena
    reaper.TrackFX_CopyToTrack(tr, r, tr, reaper.TrackFX_GetCount(tr), true)
  end
  r = find_fx(tr, "ReaStream")
  if r >= 0 then
    reaper.TrackFX_SetOffline(tr, r, false)
    reaper.TrackFX_SetEnabled(tr, r, true)
    float_off(tr, r)
  end
  -- ingresso: se non è già MIDI, tutti gli ingressi MIDI (una batteria elettronica fa colpi)
  if reaper.GetMediaTrackInfo_Value(tr, "I_RECINPUT") < 4096 then reaper.SetMediaTrackInfo_Value(tr, "I_RECINPUT", 4096 + (63 << 5)) end
  if reaper.GetMediaTrackInfo_Value(tr, "I_RECMODE") ~= 2 then reaper.SetMediaTrackInfo_Value(tr, "I_RECMODE", 2) end
  if reaper.GetMediaTrackInfo_Value(tr, "I_RECMON") < 1 then reaper.SetMediaTrackInfo_Value(tr, "I_RECMON", 1) end
  if reaper.GetMediaTrackInfo_Value(tr, "I_RECARM") ~= 1 then reaper.SetMediaTrackInfo_Value(tr, "I_RECARM", 1) end
  if reaper.GetMediaTrackInfo_Value(tr, "B_MAINSEND") ~= 0 then reaper.SetMediaTrackInfo_Value(tr, "B_MAINSEND", 0) end
  realtime(tr)
end

-- Ogni secondo, dal ciclo del ponte: battito per il pannello USCITA, riparazione (da sola o chiesta
-- dal tasto RIPARA), spie. "L'app riceve" lo dice il motore, scrivendo l'ora dell'ultimo pacchetto.
local ts_battito = 0
local function ts_guardia()
  ts_gmem()
  ts_battito = ts_battito + 1
  reaper.gmem_write(17, ts_battito)
  local t = tonumber((read_all(IPC .. SEP .. "show-ricevo") or ""):match("%d+") or "")
  reaper.gmem_write(13, (t and os.time() - t <= 3) and 1 or 0)
  local tr, k = ts_find()
  if not tr then reaper.gmem_write(16, 0) return end
  if reaper.gmem_read(16) > 0 or not ts_reastream_ok(tr, k) or not ts_armata(tr) then
    reaper.PreventUIRefresh(1)
    local ok, err = pcall(ts_ripara, tr, k)
    reaper.PreventUIRefresh(-1)
    if not ok and reaper.gmem_read(16) > 0 then reaper.ShowConsoleMsg("Thak Show: riparazione non riuscita: " .. tostring(err) .. "\n") end
    reaper.gmem_write(16, 0)
  end
  reaper.gmem_write(14, ts_reastream_ok(tr, k) and 1 or 0)
  reaper.gmem_write(15, ts_armata(tr) and 1 or 0)
end

local function ts_testo(base, max)
  local n = math.floor(reaper.gmem_read(base) + 0.5)
  local t = {}
  for i = 1, math.min(n, max) do t[#t + 1] = string.char(math.floor(reaper.gmem_read(base + i)) & 255) end
  return table.concat(t)
end

local function ts_param(tr, k, p) return reaper.TrackFX_GetParam(tr, k, p) end

-- Stato per l'app: scene (nome, tempo, segue, se hanno un cue), fari, comandi principali, collegamento.
function commands.show_ts_stato(a)
  if a and a.ident then ts_ident = a.ident end
  local tr, k = ts_find()
  if not tr then return { presente = false } end
  ts_gmem()
  local nf = math.floor(reaper.gmem_read(37) + 0.5)
  local scene = {}
  for s = 0, 31 do
    local b = 5000 + s * 40
    local nome = ts_testo(b, 32)
    scene[#scene + 1] = { n = s + 1, nome = nome ~= "" and nome or nil, tempo = reaper.gmem_read(b + 33), segue = reaper.gmem_read(b + 34) }
  end
  local fari = {}
  for f = 0, 15 do
    local b = 6400 + f * 10
    local p = TS_FARO0 + f * 4
    fari[#fari + 1] = {
      n = f + 1, attivo = ts_param(tr, k, p) >= 0.5, universo = math.floor(ts_param(tr, k, p + 1) + 0.5),
      indirizzo = math.floor(ts_param(tr, k, p + 2) + 0.5), tipo = math.floor(ts_param(tr, k, p + 3) + 0.5),
      intensita = reaper.gmem_read(b + 4), canali = math.floor(reaper.gmem_read(b + 8) + 0.5),
      colore = { math.floor(reaper.gmem_read(b + 5) + 0.5), math.floor(reaper.gmem_read(b + 6) + 0.5), math.floor(reaper.gmem_read(b + 7) + 0.5) },
    }
  end
  -- cue sulla timeline: i punti dell'automazione della Scena
  local cue = {}
  local env = reaper.GetFXEnvelope(tr, k, TS_SCENA, false)
  if env then
    for i = 0, reaper.CountEnvelopePoints(env) - 1 do
      local _, t, v = reaper.GetEnvelopePoint(env, i)
      cue[#cue + 1] = { t = t, scena = math.floor(v + 0.5) }
    end
  end
  return {
    presente = true, guid = reaper.GetTrackGUID(tr), traccia = track_name(tr), vivo = nf > 0,
    scena = math.floor(ts_param(tr, k, TS_SCENA) + 0.5), master = ts_param(tr, k, TS_MASTER),
    buio = ts_param(tr, k, TS_BUIO) >= 0.5, sfumatura = ts_param(tr, k, TS_SFUMA),
    scene = scene, fari = fari, cue = cue, aperto = reaper.TrackFX_GetOpen(tr, k),
    reastream = ts_reastream_ok(tr, k), armata = ts_armata(tr),
    cursore = (reaper.GetPlayState() & 1) == 1 and reaper.GetPlayPosition() or reaper.GetCursorPosition(),
  }
end

-- {scena?, go? (+1/-1), master?, buio?, sfumatura?}: i comandi del banco, sui parametri (automatizzabili)
function commands.show_ts_set(a)
  local tr, k = ts_need()
  if a.go then
    local s = math.floor(ts_param(tr, k, TS_SCENA) + 0.5)
    reaper.TrackFX_SetParam(tr, k, TS_SCENA, math.max(1, math.min(32, s + (tonumber(a.go) or 1))))
  end
  if a.scena then reaper.TrackFX_SetParam(tr, k, TS_SCENA, math.max(1, math.min(32, math.floor(tonumber(a.scena))))) end
  if a.master then reaper.TrackFX_SetParam(tr, k, TS_MASTER, math.max(0, math.min(100, tonumber(a.master)))) end
  if a.buio ~= nil then reaper.TrackFX_SetParam(tr, k, TS_BUIO, a.buio and 1 or 0) end
  if a.sfumatura then reaper.TrackFX_SetParam(tr, k, TS_SFUMA, math.max(0, math.min(10, tonumber(a.sfumatura)))) end
  return {}
end

-- {modifiche = [[scena, faro, parametro, valore], ...]} (faro 1-16, 17 canali, 18 altro): in coda
-- a quelle che il plugin non ha ancora preso (gmem 20 = quante)
function commands.show_ts_scena(a)
  ts_need()
  local n = math.floor(reaper.gmem_read(20) + 0.5)
  for _, m in ipairs(a.modifiche or {}) do
    if n >= 64 then error("troppe modifiche in coda: il plugin non le prende (audio fermo?)") end
    for j = 1, 4 do reaper.gmem_write(7000 + n * 4 + j - 1, tonumber(m[j]) or 0) end
    n = n + 1
  end
  reaper.gmem_write(20, n)
  if a.nome and a.scena then
    local s = tostring(a.nome):sub(1, 32)
    reaper.gmem_write(461, a.scena); reaper.gmem_write(462, #s)
    for i = 1, #s do reaper.gmem_write(462 + i, s:byte(i)) end
    reaper.gmem_write(460, 1)
    reaper.MarkProjectDirty(0)
  end
  return {}
end

-- {faro (1-16), attivo?, universo?, indirizzo?, tipo?, libreria? = {nome, canali = [{f, v}]}}
-- f: 0 fisso (v), 1 dimmer, 2-4 RGB, 5 bianco, 6 ambra, 7 UV, 8 strobo, 9 pan, 11 tilt
function commands.show_ts_faro(a)
  local tr, k = ts_need()
  local f = math.floor(tonumber(a.faro) or 0) - 1
  if f < 0 or f > 15 then error("faro fuori dai 16") end
  local p = TS_FARO0 + f * 4
  reaper.Undo_BeginBlock2(0)
  if a.libreria then
    local ch = a.libreria.canali or {}
    if #ch == 0 or #ch > 16 then reaper.Undo_EndBlock2(0, "Thak Show: faro", -1) error("da 1 a 16 canali") end
    reaper.gmem_write(401, f + 1); reaper.gmem_write(402, #ch)
    for i = 0, 15 do
      reaper.gmem_write(410 + i, ch[i + 1] and tonumber(ch[i + 1].f) or 0)
      reaper.gmem_write(430 + i, ch[i + 1] and tonumber(ch[i + 1].v) or 0)
    end
    local s = tostring(a.libreria.nome or ""):sub(1, 48)
    reaper.gmem_write(450, #s)
    for i = 1, #s do reaper.gmem_write(450 + i, s:byte(i)) end
    reaper.gmem_write(400, 1)
    reaper.TrackFX_SetParam(tr, k, p + 3, TS_TLIB)
    if a.attivo == nil then a.attivo = true end
  end
  if a.attivo ~= nil then reaper.TrackFX_SetParam(tr, k, p, a.attivo and 1 or 0) end
  if a.universo then reaper.TrackFX_SetParam(tr, k, p + 1, math.max(1, math.min(4, tonumber(a.universo)))) end
  if a.indirizzo then reaper.TrackFX_SetParam(tr, k, p + 2, math.max(1, math.min(512, tonumber(a.indirizzo)))) end
  if a.tipo then reaper.TrackFX_SetParam(tr, k, p + 3, math.max(0, math.min(TS_TLIB, tonumber(a.tipo)))) end
  reaper.Undo_EndBlock2(0, "Thak Show: faro " .. (f + 1), -1)
  return {}
end

-- Cue al cursore (in riproduzione: adesso) con la scena attiva o quella data: punto quadrato
-- sull'automazione della Scena e marker ottone "Luci · 03 Nome" (come l'azione "cue al cursore").
-- {scena?, t?, togli?}: con togli il cue al tempo t se ne va (anche il marker).
function commands.show_ts_cue(a)
  local tr, k = ts_need()
  local pos = tonumber(a.t) or ((reaper.GetPlayState() & 1) == 1 and reaper.GetPlayPosition() or reaper.GetCursorPosition())
  reaper.Undo_BeginBlock2(0)
  local env = reaper.GetFXEnvelope(tr, k, TS_SCENA, true)
  reaper.DeleteEnvelopePointRange(env, pos - 0.0005, pos + 0.0005)
  local _, nm, nr = reaper.CountProjectMarkers(0)
  local marker
  for i = 0, nm + nr - 1 do
    local _, rgn, p, _, n, idx = reaper.EnumProjectMarkers(i)
    if not rgn and math.abs(p - pos) < 0.0005 and n:find("^Luci ·") then marker = idx end
  end
  local label
  if a.togli then
    if marker then reaper.DeleteProjectMarker(0, marker, false) end
    label = "Thak Show: togli il cue"
  else
    local scena = math.floor(tonumber(a.scena) or (ts_param(tr, k, TS_SCENA) + 0.5))
    for i = 0, reaper.CountEnvelopePoints(env) - 1 do
      local _, t, v, sh = reaper.GetEnvelopePoint(env, i)
      if sh ~= 1 then reaper.SetEnvelopePoint(env, i, t, v, 1, 0, false, true) end
    end
    reaper.InsertEnvelopePoint(env, pos, scena, 1, 0, false, true)
    reaper.Envelope_SortPoints(env)
    reaper.GetSetEnvelopeInfo_String(env, "VISIBLE", "1", true)
    reaper.GetSetEnvelopeInfo_String(env, "SHOWLANE", "1", true)
    reaper.GetSetEnvelopeInfo_String(env, "ACTIVE", "1", true)
    local nome = ts_testo(5000 + (scena - 1) * 40, 32)
    if nome == "" then nome = "Scena " .. scena end
    local testo = string.format("Luci · %02d %s", scena, nome)
    local colore = reaper.ColorToNative(201, 164, 92) | 0x1000000
    if marker then reaper.SetProjectMarker3(0, marker, false, pos, 0, testo, colore)
    else reaper.AddProjectMarker2(0, false, pos, 0, testo, -1, colore) end
    label = "Thak Show: cue " .. testo
  end
  reaper.TrackList_AdjustWindows(false)
  reaper.UpdateArrange()
  reaper.Undo_EndBlock2(0, label, -1)
  return {}
end

-- Crea (o ritrova) la traccia THAK SHOW con il plugin e ReaStream, e collega le tracce selezionate
-- agli ingressi liberi (strumento dal nome). {ident?}
local TS_STRUMENTI = {
  { 1, { "kick", "cassa", "bd", "bass drum" } }, { 0, { "snare", "rullante", "sn" } },
  { 2, { "hat", "hh", "charleston", "hi-hat" } }, { 3, { "tom", "floor" } },
  { 4, { "overhead", "oh", "piatti", "crash", "ride", "cymbal" } }, { 6, { "vox", "voce", "voc" } },
}
local function ts_strumento(nome)
  nome = nome:lower()
  for _, r in ipairs(TS_STRUMENTI) do
    for _, w in ipairs(r[2]) do if nome:find(w, 1, true) then return r[1] end end
  end
  return 7
end

function commands.show_ts_prepara(a)
  if a.ident then ts_ident = a.ident end
  reaper.Undo_BeginBlock2(0)
  reaper.PreventUIRefresh(1)
  local ok, err = pcall(function()
    local tr, k = ts_find()
    if not tr then
      for i = 0, reaper.CountTracks(0) - 1 do
        local t = reaper.GetTrack(0, i)
        if track_name(t) == "THAK SHOW" and find_fx(t, "Thak Uscita") < 0 then tr = t break end
      end
      if not tr then
        reaper.InsertTrackAtIndex(0, false)
        tr = reaper.GetTrack(0, 0)
        reaper.GetSetMediaTrackInfo_String(tr, "P_NAME", "THAK SHOW", true)
      end
      k = reaper.TrackFX_AddByName(tr, "JS:Thak/thak_show.jsfx", false, -1000)
      if k < 0 then error("Thak Show non trovato in Effects\\Thak: riapri la procedura guidata dell'app") end
      float_off(tr, k)
    end
    reaper.SetMediaTrackInfo_Value(tr, "I_NCHAN", 8)
    show_tag(tr, "thakshow")
    ts_ripara(tr, k)
    local usati = {}
    for i = 0, reaper.GetTrackNumSends(tr, -1) - 1 do
      usati[math.floor(reaper.GetTrackSendInfo_Value(tr, -1, i, "I_DSTCHAN")) // 2] = true
    end
    for s = 0, reaper.CountSelectedTracks(0) - 1 do
      local src = reaper.GetSelectedTrack(0, s)
      if src ~= tr then
        local libero
        for r = 0, 3 do if not usati[r] then libero = r break end end
        if not libero then break end
        usati[libero] = true
        local snd = reaper.CreateTrackSend(src, tr)
        reaper.SetTrackSendInfo_Value(src, 0, snd, "I_SRCCHAN", 0)
        reaper.SetTrackSendInfo_Value(src, 0, snd, "I_DSTCHAN", libero * 2)
        reaper.TrackFX_SetParam(tr, k, 6 + libero * 10, 1)
        reaper.TrackFX_SetParam(tr, k, 7 + libero * 10, ts_strumento(track_name(src)))
      end
    end
  end)
  reaper.PreventUIRefresh(-1)
  reaper.TrackList_AdjustWindows(false)
  reaper.Undo_EndBlock2(0, "Thak Show: prepara lo show", -1)
  if not ok then error(err) end
  if reaper.Audio_IsRunning() ~= 1 then reaper.Audio_Init() end
  return commands.show_ts_stato({})
end

-- Finestra del plugin: aperta o chiusa; {pagina? (1-6), faro? (1-16)} la apre lì.
function commands.show_ts_apri(a)
  local tr, k = ts_need()
  if a.pagina or a.faro then
    if a.pagina then reaper.gmem_write(36, a.pagina) end
    if a.faro then reaper.gmem_write(35, a.faro) end
    reaper.TrackFX_Show(tr, k, 3)
  else
    reaper.TrackFX_Show(tr, k, reaper.TrackFX_GetOpen(tr, k) and 2 or 3)
  end
  return {}
end

-- Thak Colpo sulle tracce selezionate (in fondo alla catena). args: strumento (0..7)
function commands.show_add_detector(args)
  local n = reaper.CountSelectedTracks(0)
  if n == 0 then error("seleziona in REAPER la traccia del rullante (o dello strumento)") end
  reaper.Undo_BeginBlock2(0)
  local done = {}
  for i = 0, n - 1 do
    local tr = reaper.GetSelectedTrack(0, i)
    local k = find_fx(tr, "Thak Colpo")
    if k < 0 then
      k = reaper.TrackFX_AddByName(tr, "JS:Thak/colpo.jsfx", false, -1)
      float_off(tr, k)
    end
    if k < 0 then
      reaper.Undo_EndBlock2(0, "Thak: riconosci i colpi", -1)
      error("JSFX Thak non trovati in Effects\\Thak")
    end
    reaper.TrackFX_SetParam(tr, k, 0, tonumber(args.strumento) or 0)
    realtime(tr)
    done[#done + 1] = track_name(tr)
  end
  reaper.Undo_EndBlock2(0, "Thak: riconosci i colpi", -1)
  return { tracce = done, stato = show_status() }
end

-- ---- fase 5 (0.22.0): kit allenato, note di batteria, analisi offline delle basi

-- Un JSFX Thak in fondo alla catena delle tracce selezionate (se non c'è già).
local function add_on_selected(file, nome, undo, vuoto)
  local n = reaper.CountSelectedTracks(0)
  if n == 0 then error(vuoto) end
  reaper.Undo_BeginBlock2(0)
  local done = {}
  for i = 0, n - 1 do
    local tr = reaper.GetSelectedTrack(0, i)
    local k = find_fx(tr, nome)
    if k < 0 then
      k = reaper.TrackFX_AddByName(tr, "JS:Thak/" .. file, false, -1)
      float_off(tr, k)
    end
    if k < 0 then
      reaper.Undo_EndBlock2(0, undo, -1)
      error("JSFX Thak non trovati in Effects\\Thak (riapri l'app per installarli)")
    end
    realtime(tr)
    done[#done + 1] = track_name(tr)
  end
  reaper.Undo_EndBlock2(0, undo, -1)
  return done
end

-- Thak Kit sulla traccia della batteria intera (un microfono o il mix).
function commands.show_add_kit()
  return { tracce = add_on_selected("kit.jsfx", "Thak Kit", "Thak: kit allenato", "seleziona in REAPER la traccia della batteria (un microfono o il mix)") }
end

-- Thak Note su una traccia MIDI (batteria elettronica, file MIDI di batteria).
function commands.show_add_note()
  return { tracce = add_on_selected("note.jsfx", "Thak Note", "Thak: colpi dalle note MIDI", "seleziona in REAPER la traccia con le note di batteria") }
end

local function item_by_guid(guid)
  for i = 0, reaper.CountMediaItems(0) - 1 do
    local it = reaper.GetMediaItem(0, i)
    local _, g = reaper.GetSetMediaItemInfo_String(it, "GUID", "", false)
    if g == guid then return it end
  end
end

-- Item audio selezionato (la base): file, tratto del file che suona e dove sta nel progetto.
-- I tempi dei colpi nel file diventano tempi del progetto con pos + (t - offs) / rate.
function commands.show_base_info()
  local it = reaper.GetSelectedMediaItem(0, 0)
  if not it then error("seleziona in REAPER l'item della base") end
  local take = reaper.GetActiveTake(it)
  if not take or reaper.TakeIsMIDI(take) then error("l'item selezionato non è audio") end
  local src = reaper.GetMediaItemTake_Source(take)
  local offs = reaper.GetMediaItemTakeInfo_Value(take, "D_STARTOFFS")
  -- sezione di un file (item tagliato con "sezione" o invertito): il file è quello del genitore
  local parent = reaper.GetMediaSourceParent(src)
  if parent then
    local ok, soffs, _, rev = reaper.PCM_Source_GetSectionInfo(src)
    if rev then error("l'item è invertito: applica prima l'inversione (Item › Applica FX come nuova take)") end
    if ok then offs = offs + soffs end
    src = parent
  end
  local file = reaper.GetMediaSourceFileName(src)
  if file == "" then error("l'item non ha un file audio") end
  local _, nome = reaper.GetSetMediaItemTakeInfo_String(take, "P_NAME", "", false)
  local _, g = reaper.GetSetMediaItemInfo_String(it, "GUID", "", false)
  local tr = reaper.GetMediaItem_Track(it)
  return {
    guid = g, nome = nome, traccia = track_name(tr), file = file,
    pos = reaper.GetMediaItemInfo_Value(it, "D_POSITION"),
    len = reaper.GetMediaItemInfo_Value(it, "D_LENGTH"),
    offs = offs, rate = reaper.GetMediaItemTakeInfo_Value(take, "D_PLAYRATE"),
    stretch = reaper.GetTakeNumStretchMarkers(take) > 0,
  }
end

local BASE_EXT = "P_EXT:thak_base"

-- Note dei colpi di una base in una traccia sotto la sua, con Thak Note. Una traccia per base:
-- una nuova analisi della stessa base ne sostituisce le note.
-- a = {item, nome, pos, fine, note = [[t progetto, nota, velocity], ...]}
function commands.show_base_scrivi(a)
  local it = item_by_guid(a.item or "")
  if not it then error("item della base non trovato (cancellato in REAPER?)") end
  local pos, fine = tonumber(a.pos), tonumber(a.fine)
  if not pos or not fine or fine <= pos then error("tratto della base non valido") end
  reaper.Undo_BeginBlock2(0)
  reaper.PreventUIRefresh(1)
  local ok, res = pcall(function()
    local tr
    for i = 0, reaper.CountTracks(0) - 1 do
      local t = reaper.GetTrack(0, i)
      local _, g = reaper.GetSetMediaTrackInfo_String(t, BASE_EXT, "", false)
      if g == a.item then tr = t break end
    end
    if not tr then
      local base = reaper.GetMediaItem_Track(it)
      local idx = math.floor(reaper.GetMediaTrackInfo_Value(base, "IP_TRACKNUMBER"))
      reaper.InsertTrackAtIndex(idx, true)
      tr = reaper.GetTrack(0, idx)
      reaper.GetSetMediaTrackInfo_String(tr, BASE_EXT, a.item, true)
      show_tag(tr, "base")
      reaper.GetSetMediaTrackInfo_String(tr, "P_NAME", "Colpi: " .. (a.nome ~= "" and a.nome or "base"), true)
    end
    if find_fx(tr, "Thak Note") < 0 then
      local k = reaper.TrackFX_AddByName(tr, "JS:Thak/note.jsfx", false, -1)
      if k < 0 then error("JSFX Thak non trovati in Effects\\Thak (riapri l'app per installarli)") end
      float_off(tr, k)
    end
    realtime(tr)
    for i = reaper.CountTrackMediaItems(tr) - 1, 0, -1 do
      reaper.DeleteTrackMediaItem(tr, reaper.GetTrackMediaItem(tr, i))
    end
    local item = reaper.CreateNewMIDIItemInProj(tr, pos, fine, false)
    local take = reaper.GetActiveTake(item)
    reaper.GetSetMediaItemTakeInfo_String(take, "P_NAME", "colpi della base", true)
    local n = 0
    for _, nt in ipairs(a.note or {}) do
      local t, nota, vel = tonumber(nt[1]), math.floor(tonumber(nt[2]) or 0), math.floor(tonumber(nt[3]) or 0)
      if t and t >= pos and t < fine and nota >= 0 and nota < 128 and vel > 0 then
        local p0 = reaper.MIDI_GetPPQPosFromProjTime(take, t)
        local p1 = reaper.MIDI_GetPPQPosFromProjTime(take, math.min(fine, t + 0.05))
        reaper.MIDI_InsertNote(take, false, false, p0, math.max(p0 + 1, p1), 9, nota, math.min(127, vel), true)
        n = n + 1
      end
    end
    reaper.MIDI_Sort(take)
    return { traccia = reaper.GetTrackGUID(tr), note = n }
  end)
  reaper.PreventUIRefresh(-1)
  reaper.UpdateArrange()
  reaper.Undo_EndBlock2(0, "Thak: colpi della base", -1)
  if not ok then error(res) end
  return res
end

-- Una traccia faro nella cartella. args: nome, jsfx ("luce" | "canali"), tipo (profilo di Luce),
-- canali (per Canali), universo e indirizzo (0 = primo libero), reagisce, effetto
function commands.show_add_light(args)
  reaper.Undo_BeginBlock2(0)
  reaper.PreventUIRefresh(1)
  local ok, res = pcall(function()
    local _, out = ensure_show("thak")
    local libero = args.jsfx ~= "canali" and type(args.libero) == "table" and args.libero or nil
    if libero and (#libero < 1 or #libero > 16) then error("un faro libero ha da 1 a 16 canali") end
    local canali = args.jsfx == "canali" and math.max(1, math.min(16, tonumber(args.canali) or 8))
      or libero and #libero
      or (LUCE_CANALI[tonumber(args.tipo) or 1] or 3)
    local uni, addr = tonumber(args.universo) or 0, tonumber(args.indirizzo) or 0
    if uni < 1 or addr < 1 then
      -- primo indirizzo libero dopo i fari che ci sono
      local fine = { 0, 0, 0, 0 }
      for _, l in ipairs(show_status().luci) do
        local u = math.max(1, math.min(4, l.universo))
        fine[u] = math.max(fine[u], l.indirizzo + l.canali - 1)
      end
      uni = uni >= 1 and uni or 1
      while uni <= 4 and fine[uni] + canali > 512 do uni = uni + 1 end
      if uni > 4 then error("i 4 universi sono pieni") end
      addr = fine[uni] + 1
    end
    local idx = math.floor(reaper.GetMediaTrackInfo_Value(out, "IP_TRACKNUMBER")) - 1
    reaper.InsertTrackAtIndex(idx, true)
    local tr = reaper.GetTrack(0, idx)
    reaper.SetMediaTrackInfo_Value(tr, "I_FOLDERDEPTH", 0)
    local nome = (args.nome and args.nome ~= "") and args.nome or ("Faro " .. addr)
    reaper.GetSetMediaTrackInfo_String(tr, "P_NAME", nome, true)
    show_tag(tr, "luce")
    realtime(tr)
    local k = reaper.TrackFX_AddByName(tr, args.jsfx == "canali" and "JS:Thak/canali.jsfx" or "JS:Thak/luce.jsfx", false, -1)
    if k < 0 then error("JSFX Thak non trovati in Effects\\Thak") end
    float_off(tr, k)
    if args.jsfx == "canali" then
      fx_params(tr, k, { [0] = uni, [1] = addr, [2] = canali })
    else
      fx_params(tr, k, { [0] = uni, [1] = addr, [2] = libero and LIBERO or tonumber(args.tipo) or 1 })
      if libero then
        reaper.TrackFX_SetParam(tr, k, P_QUANTI, #libero)
        for i, c in ipairs(libero) do
          reaper.TrackFX_SetParam(tr, k, P_FUNZ + i - 1, math.max(0, math.min(8, math.floor(tonumber(c.f) or 0))))
          reaper.TrackFX_SetParam(tr, k, P_FISSO + i - 1, math.max(0, math.min(255, math.floor(tonumber(c.v) or 0))))
        end
      end
      -- scheda del faro (marca, modello, modo, nomi dei canali), per il rack
      if type(args.scheda) == "table" then reaper.GetSetMediaTrackInfo_String(tr, FARO_EXT, json.encode(args.scheda), true) end
      if args.reagisce then reaper.TrackFX_SetParam(tr, k, 11, tonumber(args.reagisce)) end
      if args.effetto then reaper.TrackFX_SetParam(tr, k, 12, tonumber(args.effetto)) end
    end
    return { guid = reaper.GetTrackGUID(tr), nome = nome, universo = uni, indirizzo = addr, canali = canali }
  end)
  reaper.PreventUIRefresh(-1)
  reaper.TrackList_AdjustWindows(false)
  reaper.Undo_EndBlock2(0, "Thak: aggiungi un faro", -1)
  if not ok then error(res) end
  return res
end

-- Uscite audio (canali della scheda) e MIDI di REAPER, per l'instradamento del timecode.
function commands.show_devices()
  local audio, midi = {}, {}
  for i = 0, reaper.GetNumAudioOutputs() - 1 do
    audio[#audio + 1] = { indice = i, nome = reaper.GetOutputChannelName(i) or ("Uscita " .. (i + 1)) }
  end
  for i = 0, reaper.GetMaxMidiOutputs() - 1 do
    local n = midi_out_name(i)
    if n then midi[#midi + 1] = { indice = i, nome = n } end
  end
  return { audio = audio, midi = midi }
end

-- a: audio (primo canale, -1 = nessuna), stereo, midi (uscita, -1 = nessuna)
local function set_timecode_route(tr, a)
  for i = reaper.GetTrackNumSends(tr, 1) - 1, 0, -1 do reaper.RemoveTrackSend(tr, 1, i) end
  local audio = math.floor(tonumber(a.audio) or -1)
  if audio >= 0 then
    local k = reaper.CreateTrackSend(tr, nil)
    -- canale 1 della traccia (mono) o 1/2, verso il canale scelto o la coppia che parte da lì
    reaper.SetTrackSendInfo_Value(tr, 1, k, "I_SRCCHAN", a.stereo and 0 or 1024)
    reaper.SetTrackSendInfo_Value(tr, 1, k, "I_DSTCHAN", a.stereo and audio or (audio | 1024))
  end
  local midi = math.floor(tonumber(a.midi) or -1)
  reaper.SetMediaTrackInfo_Value(tr, "I_MIDIHWOUT", midi >= 0 and (midi << 5) or -1)
end

-- Parametri di Thak Timecode dal progetto: fotogrammi al secondo e partenza (Project settings).
local function timecode_from_project(tr, k)
  local rate, df = reaper.TimeMap_curFrameRate(0)
  local mode = rate < 24.5 and 0 or rate < 27 and 1 or rate < 29.99 and (df and 2 or 3) or 4
  local nb = ({ [0] = 24, 25, 30, 30, 30 })[mode]
  local off = math.max(0, reaper.GetProjectTimeOffset(0, false))
  local secs = math.floor(off)
  fx_params(tr, k, {
    [0] = mode, [4] = (secs // 3600) % 24, [5] = (secs // 60) % 60, [6] = secs % 60,
    [7] = math.min(nb - 1, math.floor((off - secs) * nb + 0.5)),
  })
end

-- Traccia Timecode nella cartella dello show (o quella che c'è). args come set_timecode_route.
function commands.show_add_timecode(args)
  reaper.Undo_BeginBlock2(0)
  reaper.PreventUIRefresh(1)
  local ok, res = pcall(function()
    local _, out = ensure_show("thak")
    local tr = show_tracks().timecode
    if not tr then
      local idx = math.floor(reaper.GetMediaTrackInfo_Value(out, "IP_TRACKNUMBER")) - 1
      reaper.InsertTrackAtIndex(idx, true)
      tr = reaper.GetTrack(0, idx)
      reaper.SetMediaTrackInfo_Value(tr, "I_FOLDERDEPTH", 0)
      reaper.GetSetMediaTrackInfo_String(tr, "P_NAME", "Timecode", true)
      show_tag(tr, "timecode")
    end
    reaper.SetMediaTrackInfo_Value(tr, "B_MAINSEND", 0) -- il codice non va mai al master
    realtime(tr)
    local k = find_fx(tr, "Thak Timecode")
    if k < 0 then
      k = reaper.TrackFX_AddByName(tr, "JS:Thak/timecode.jsfx", false, -1)
      if k < 0 then error("JSFX Thak non trovati in Effects\\Thak: riapri la procedura guidata dell'app") end
      float_off(tr, k)
      timecode_from_project(tr, k)
    end
    set_timecode_route(tr, args)
    return timecode_info(tr)
  end)
  reaper.PreventUIRefresh(-1)
  reaper.TrackList_AdjustWindows(false)
  reaper.Undo_EndBlock2(0, "Thak: timecode", -1)
  if not ok then error(res) end
  return res
end

function commands.show_timecode_route(args)
  local tr = show_tracks().timecode
  if not tr then error("nessuna traccia Timecode nel progetto") end
  reaper.Undo_BeginBlock2(0)
  set_timecode_route(tr, args)
  reaper.Undo_EndBlock2(0, "Thak: uscite del timecode", -1)
  return timecode_info(tr)
end

-- Marker e regioni. args: rev (se è ancora quello, risponde solo { rev, same = true })
function commands.show_markers(args)
  local rev = reaper.GetProjectStateChangeCount(0)
  if tonumber(args.rev) == rev then return { rev = rev, same = true } end
  local list = {}
  local i = 0
  while true do
    local ret, isrgn, pos, rgnend, name = reaper.EnumProjectMarkers3(0, i)
    if ret == 0 then break end
    list[#list + 1] = { pos = pos, ["end"] = isrgn and rgnend or pos, nome = name or "", regione = isrgn }
    i = i + 1
  end
  return { rev = rev, marker = list }
end

-- Marker (o regione sulla selezione di tempo) col nome di una scena. args: nome, regione
function commands.show_add_marker(args)
  local nome = tostring(args.nome or "")
  if nome == "" then error("manca il nome") end
  local pos = (reaper.GetPlayState() & 1 == 1) and reaper.GetPlayPosition() or reaper.GetCursorPosition()
  reaper.Undo_BeginBlock2(0)
  local idx
  if args.regione then
    local s, e = reaper.GetSet_LoopTimeRange(false, false, 0, 0, false)
    if e <= s then
      reaper.Undo_EndBlock2(0, "Thak: segna la scena", -1)
      error("per una regione fai prima una selezione di tempo")
    end
    idx = reaper.AddProjectMarker2(0, true, s, e, nome, -1, 0)
  else
    idx = reaper.AddProjectMarker2(0, false, pos, 0, nome, -1, 0)
  end
  reaper.Undo_EndBlock2(0, "Thak: segna la scena", -1)
  return { indice = idx, pos = pos }
end

-- ---- luci sulla timeline (0.20.0): l'aspetto dei fari fissato come automazione dei JSFX.
-- Un "cue" è un punto di automazione di un faro; un punto lineare seguito da un altro entro
-- SFUMA_MAX secondi è una sfumatura (cue da t a fine). I punti hanno forma quadrata: tengono il
-- valore fino al cue successivo.
local EPS = 0.0005
local SFUMA_MAX = 8
local SQUARE, LINEAR = 1, 0

local function show_now()
  return (reaper.GetPlayState() & 1 == 1) and reaper.GetPlayPosition() or reaper.GetCursorPosition()
end

local function env_value(env, t)
  local _, v = reaper.Envelope_Evaluate(env, t, 48000, 1)
  return v
end

-- Fari del progetto: { tr, k, fx } per ogni traccia con Thak Luce o Thak Canali.
local function light_tracks()
  local out = {}
  for i = 0, reaper.CountTracks(0) - 1 do
    local tr = reaper.GetTrack(0, i)
    for _, n in ipairs({ "Thak Luce", "Thak Canali" }) do
      local k = find_fx(tr, n)
      if k >= 0 then out[#out + 1] = { tr = tr, k = k, fx = n } end
    end
  end
  return out
end

-- Automazioni (con punti) del JSFX k sulla traccia: { [p] = env }.
local function fx_envs(tr, k)
  local out = {}
  for p = 0, reaper.TrackFX_GetNumParams(tr, k) - 1 do
    local env = reaper.GetFXEnvelope(tr, k, p, false)
    if env and reaper.CountEnvelopePoints(env) > 0 then out[p] = env end
  end
  return out
end

-- Cue di un'automazione: { {t, fine?}, ... }.
local function env_cues(env)
  local out = {}
  local n = reaper.CountEnvelopePoints(env)
  local i = 0
  while i < n do
    local _, t, _, shape = reaper.GetEnvelopePoint(env, i)
    local fine
    if shape == LINEAR and i + 1 < n then
      local _, t2 = reaper.GetEnvelopePoint(env, i + 1)
      if t2 - t <= SFUMA_MAX then fine = t2; i = i + 1 end
    end
    out[#out + 1] = { t = t, fine = fine }
    i = i + 1
  end
  return out
end

-- Il punto a 0 (quello che REAPER crea o lascia da solo, lineare) tiene il valore fino al primo cue.
local function square_start(env)
  for i = 0, reaper.CountEnvelopePoints(env) - 1 do
    local _, t, v, sh = reaper.GetEnvelopePoint(env, i)
    if t > EPS then break end
    if sh ~= SQUARE then reaper.SetEnvelopePoint(env, i, t, v, SQUARE, 0, false, true) end
  end
end

-- Dove fissare: cursore (o posizione in riproduzione), selezione di tempo o regione sotto il cursore.
local function fix_range(dove)
  local pos = show_now()
  if dove == "selezione" then
    local s, e = reaper.GetSet_LoopTimeRange(false, false, 0, 0, false)
    if e - s < 0.01 then error("nessuna selezione di tempo in REAPER") end
    return s, e
  elseif dove == "regione" then
    local _, rgn = reaper.GetLastMarkerAndCurRegion(0, pos)
    if rgn < 0 then error("il cursore non è dentro una regione") end
    local _, _, s, e = reaper.EnumProjectMarkers3(0, rgn)
    return s, e
  end
  return pos, nil
end

-- args: dove ("cursore" | "selezione" | "regione"), sfumatura (s), luci = [{guid, fx,
-- params = [[p, valore, prima?, discreto?], ...]}]. "prima" è il valore prima del ritocco: fa da
-- punto iniziale di un'automazione nuova. Un parametro discreto (menu) cambia di colpo anche con
-- la sfumatura.
function commands.show_fix(a)
  local t0, t1 = fix_range(a.dove or "cursore")
  local fade = math.max(0, tonumber(a.sfumatura) or 0)
  if t1 then fade = math.min(fade, (t1 - t0) / 2) end
  local punti, toccati = 0, 0
  reaper.Undo_BeginBlock2(0)
  local ok, err = pcall(function()
    for _, l in ipairs(a.luci or {}) do
      local tr = track_by_guid(l.guid or "")
      if not tr then error("faro non trovato (cancellato in REAPER?)") end
      local k = find_fx(tr, l.fx or "Thak Luce")
      if k < 0 then error((l.fx or "Thak Luce") .. " non trovato su " .. track_name(tr)) end
      for _, pv in ipairs(l.params or {}) do
        local p, v, prima, discreto = pv[1], pv[2], pv[3], pv[4]
        local env = reaper.GetFXEnvelope(tr, k, p, false)
        local nuova = not env or reaper.CountEnvelopePoints(env) == 0
        if not env then env = reaper.GetFXEnvelope(tr, k, p, true) end
        if nuova then
          -- REAPER crea il primo punto a 0 col valore attuale: diventa il valore di prima
          -- (un'automazione rimasta vuota invece non ne ha: lo si aggiunge)
          if reaper.CountEnvelopePoints(env) == 0 then
            reaper.InsertEnvelopePoint(env, 0, prima or v, SQUARE, 0, false, true)
          else
            reaper.SetEnvelopePoint(env, 0, 0, prima or v, SQUARE, 0, false, true)
          end
          reaper.Envelope_SortPoints(env)
        end
        square_start(env)
        local f = discreto and 0 or fade
        local old = env_value(env, math.max(0, t0 - EPS))
        local back = t1 and env_value(env, t1 + EPS)
        local same = math.abs(env_value(env, t0 + f + EPS) - v) < 1e-6
        if not (same and not t1 and not nuova) then
          reaper.DeleteEnvelopePointRange(env, t0 - EPS, (t1 or (t0 + f)) + EPS)
          if f > 0 then
            reaper.InsertEnvelopePoint(env, t0, old, LINEAR, 0, false, true)
            reaper.InsertEnvelopePoint(env, t0 + f, v, SQUARE, 0, false, true)
            punti = punti + 2
          else
            reaper.InsertEnvelopePoint(env, t0, v, SQUARE, 0, false, true)
            punti = punti + 1
          end
          if t1 and math.abs(back - v) > 1e-6 then
            reaper.InsertEnvelopePoint(env, t1, back, SQUARE, 0, false, true)
            punti = punti + 1
          end
          reaper.Envelope_SortPoints(env)
          toccati = toccati + 1
        end
      end
    end
  end)
  reaper.TrackList_AdjustWindows(false)
  reaper.UpdateArrange()
  reaper.Undo_EndBlock2(0, "Thak: fissa le luci sulla timeline", -1)
  if not ok then error(err, 0) end
  return { t0 = t0, t1 = t1, punti = punti, parametri = toccati }
end

-- Timeline delle luci: durata, cursore, selezione, marker e cue (raccolti per tempo, con i fari).
function commands.show_timeline()
  local by = {}
  for _, l in ipairs(light_tracks()) do
    local guid = reaper.GetTrackGUID(l.tr)
    for _, env in pairs(fx_envs(l.tr, l.k)) do
      for _, c in ipairs(env_cues(env)) do
        local key = math.floor(c.t * 1000 + 0.5)
        local e = by[key]
        if not e then e = { t = c.t, fari = {}, set = {} }; by[key] = e end
        if c.fine and (not e.fine or c.fine > e.fine) then e.fine = c.fine end
        if not e.set[guid] then e.set[guid] = true; e.fari[#e.fari + 1] = guid end
      end
    end
  end
  local cue = {}
  for _, e in pairs(by) do cue[#cue + 1] = { t = e.t, fine = e.fine, fari = e.fari } end
  table.sort(cue, function(x, y) return x.t < y.t end)
  local s, e = reaper.GetSet_LoopTimeRange(false, false, 0, 0, false)
  local marker = {}
  local i = 0
  while true do
    local ret, isrgn, pos, rgnend, name = reaper.EnumProjectMarkers3(0, i)
    if ret == 0 then break end
    marker[#marker + 1] = { pos = pos, ["end"] = isrgn and rgnend or pos, nome = name or "", regione = isrgn }
    i = i + 1
  end
  return {
    lunghezza = reaper.GetProjectLength(0), cursore = reaper.GetCursorPosition(), ora = show_now(),
    play = reaper.GetPlayState() & 1 == 1, selezione = (e - s >= 0.01) and { s, e } or nil,
    cue = cue, marker = marker,
  }
end

-- Toglie un cue: i punti dei fari (o solo di args.guid) da t a fine. args: t, fine?, guid?
function commands.show_cue_remove(a)
  local t = tonumber(a.t) or error("manca t")
  local fine = tonumber(a.fine) or t
  local n = 0
  reaper.Undo_BeginBlock2(0)
  for _, l in ipairs(light_tracks()) do
    if not a.guid or reaper.GetTrackGUID(l.tr) == a.guid then
      for _, env in pairs(fx_envs(l.tr, l.k)) do
        local before = reaper.CountEnvelopePoints(env)
        reaper.DeleteEnvelopePointRange(env, t - EPS, fine + EPS)
        n = n + before - reaper.CountEnvelopePoints(env)
        square_start(env)
      end
    end
  end
  reaper.UpdateArrange()
  reaper.Undo_EndBlock2(0, "Thak: togli un cue delle luci", -1)
  return { punti = n }
end

-- Porta il cursore (e la riproduzione) a t.
function commands.show_goto(a)
  reaper.SetEditCurPos(tonumber(a.t) or 0, true, true)
  return {}
end

-- ---------------------------------------------------------------- ciclo
local function respond(id, resp)
  resp.id = id
  local ok, err = write_atomic(DIR_OUT .. SEP .. id .. ".json", json.encode(resp))
  if not ok then reaper.ShowConsoleMsg("Thak Library: risposta non scritta (" .. tostring(err) .. ")\n") end
end

local function handle(id)
  local path = DIR_IN .. SEP .. id .. ".json"
  local raw = read_all(path)
  os.remove(path)
  if not raw then return end -- già preso da un'altra istanza: non rispondere

  local t0 = reaper.time_precise()
  local okp, msg = pcall(json.decode, raw)
  if not okp or type(msg) ~= "table" then
    return respond(id, { ok = false, error = "JSON non valido: " .. tostring(msg) })
  end
  local fn = commands[msg.cmd]
  if not fn then return respond(id, { ok = false, error = "comando sconosciuto: " .. tostring(msg.cmd) }) end

  local okc, result = pcall(fn, msg.args or {})
  local ms = (reaper.time_precise() - t0) * 1000
  if okc then
    respond(id, { ok = true, data = result, bridge_ms = ms })
  else
    respond(id, { ok = false, error = tostring(result):gsub("^.-:%d+: ", ""), bridge_ms = ms })
  end
end

local last_beat = 0
local ts_errore = false
local function heartbeat(stopped)
  write_atomic(HEARTBEAT, json.encode({
    t = os.time(), version = BRIDGE_VERSION, reaper = reaper.GetAppVersion(), stopped = stopped or nil,
  }))
end

-- Titoli del browser FX tradotti dal language pack in uso (uguali all'inglese se non ce n'è uno).
if reaper.LocalizeString then
  write_atomic(IPC .. SEP .. "fx-titoli", reaper.LocalizeString("Browse FX", "fxadd", 0) .. "\n"
    .. reaper.LocalizeString("Add FX to: ", "fxadd", 0) .. "\n")
end

-- Una sola istanza: l'ultima avviata vince, le precedenti si fermano al giro successivo.
local INSTANCE = string.format("%d-%.6f", os.time(), reaper.time_precise())
reaper.SetExtState("ThakLibrary", "bridge_instance", INSTANCE, false)

local function loop()
  if reaper.GetExtState("ThakLibrary", "bridge_instance") ~= INSTANCE then return end
  for _, id in ipairs(pending_commands()) do handle(id) end
  if reload_requested then
    THAK_BRIDGE_DIR = script_dir
    local ok, err = pcall(dofile, script_dir .. "bridge.lua")
    if ok then return end -- la nuova istanza ha già preso il posto
    reload_requested = false
    reaper.ShowConsoleMsg("Thak Library: ricarica del ponte fallita: " .. tostring(err) .. "\n")
  end
  local now = reaper.time_precise()
  if now - last_beat >= HEARTBEAT_EVERY then
    heartbeat()
    local ok, err = pcall(ts_guardia)
    if not ok and not ts_errore then ts_errore = true reaper.ShowConsoleMsg("Thak Show: " .. tostring(err) .. "\n") end
    last_beat = now
  end
  reaper.defer(loop)
end

reaper.atexit(function()
  -- se un'istanza più nuova ha preso il posto, non segnare il ponte come fermato
  if reaper.GetExtState("ThakLibrary", "bridge_instance") == INSTANCE then heartbeat(true) end
end)
if not AUTOSTART then
  reaper.ShowConsoleMsg("Thak Library: ponte avviato (" .. BRIDGE_VERSION .. ") su " .. IPC .. "\n")
end

-- All'avvio di REAPER apre anche Thak Library (dalla 0.14.0). Il percorso lo scrive l'app a ogni
-- avvio in thak-library-ipc\app-path; se l'utente ha tolto "Apri con REAPER" il file non c'è.
-- Una volta per sessione: le ricariche del ponte non riaprono l'app. Se è già aperta, la nuova
-- copia mostra la finestra di quella e si chiude (istanza unica).
if AUTOSTART and not THAK_APP_LAUNCHED then
  THAK_APP_LAUNCHED = true
  local exe = (read_all(IPC .. SEP .. "app-path") or ""):match("^%s*(.-)%s*$")
  if exe ~= "" and reaper.file_exists(exe) then
    reaper.ExecProcess('"' .. exe .. '" --da-reaper', -1)
  end
end
loop()
