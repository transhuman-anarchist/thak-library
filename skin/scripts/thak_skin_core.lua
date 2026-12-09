-- Thak Skin — motore dei colori e degli spazi automatici.
-- Libreria caricata dagli script "Thak Skin - …". Usa solo l'API di REAPER 7.
--
-- Cosa fa (ogni funzione si accende e si spegne dal pannello):
--   colori per cartella   ogni cartella in cima prende un colore della palette, le figlie
--                         lo ereditano e si scuriscono a ogni livello, con un lieve gradiente
--   colori per nome       regole su parole del nome (kick, basso, gtr, vox, …)
--   separatori            un separatore sopra ogni cartella in cima, sopra la traccia isolata che segue
--                         una cartella e sopra ogni traccia nuova fuori dalle cartelle (mai sulla prima)
--   altezze               cartelle più alte, figlie compatte; se le tracce sono tante si stringe
--   segni Thak            numero della traccia in ottone se c'è un preset di tono di Thak,
--                         in fuoco se c'è un plugin mancante (layout "Thak ◆" del tema)
--
-- Rispetta le scelte a mano: se un colore, un'altezza o un separatore non sono più quelli messi
-- dallo script, lo script non li tocca più su quella traccia (P_EXT:thak_*).

local M = {}

-- lingua dei testi (italiano se REAPER è in italiano, altrimenti inglese)
local L = dofile((debug.getinfo(1, "S").source:match("^@?(.*[\\/])") or "") .. "thak_skin_lang.lua")
M.L, M.T = L, L.T

M.SECTION = "ThakSkin"
M.VERSION = "1.1.0"

-- ------------------------------------------------------------------ palette (skin/palette.json)
M.CATEGORIE = {
  -- nome, colore, parole (Lua pattern minuscoli, cercati come parola intera o prefisso)
  { id = "batteria",    col = "#B3121F", words = { "kick", "kik", "cassa", "bd", "snare", "sn", "rullante", "tom", "hh", "hat", "hihat", "charleston", "oh", "overhead", "over", "room", "ride", "crash", "piatti", "cymbal", "drum", "drums", "batteria", "kit" } },
  { id = "percussioni", col = "#8E1A2A", words = { "perc", "percussion", "shaker", "tamb", "conga", "bongo", "clap", "snap", "cowbell", "cajon" } },
  { id = "basso",       col = "#7A3B1C", words = { "bass", "basso", "bs", "sub", "808", "di bass", "contrabbasso" } },
  { id = "chitarre",    col = "#C9A45C", words = { "gtr", "guitar", "guit", "chitarra", "chit", "acoustic", "acustica", "rhythm", "ritmica", "lead gtr", "solista", "riff" } },
  { id = "tastiere",    col = "#9C7A3C", words = { "piano", "pno", "keys", "key", "tastiera", "organ", "organo", "rhodes", "wurli", "epiano", "ep", "clav" } },
  { id = "synth",       col = "#7B3F8C", words = { "synth", "syn", "pad", "arp", "pluck", "synth lead", "seq", "moog", "juno", "drone" } },
  { id = "voci",        col = "#D8CFC4", words = { "vox", "vocal", "vocals", "voc", "voce", "voci", "lead vox", "canto", "rap", "growl", "scream", "harsh" } },
  { id = "cori",        col = "#A89A90", words = { "bvs", "bv", "backing", "cori", "coro", "choir", "harm", "harmony", "dbl", "double" } },
  { id = "fiati",       col = "#C2702A", words = { "brass", "horn", "horns", "sax", "tromba", "trumpet", "trombone", "flute", "flauto", "fiati", "clarinet" } },
  { id = "archi",       col = "#8A5A44", words = { "strings", "string", "str", "archi", "violin", "violino", "viola", "cello", "violoncello", "orchestra", "orch" } },
  { id = "fx",          col = "#4F7F86", words = { "fx", "sfx", "reverb", "verb", "delay", "dly", "riser", "impact", "noise", "foley", "ambience", "amb" } },
  { id = "bus",         col = "#5E6B78", words = { "bus", "buss", "group", "gruppo", "aux", "send", "return", "ret", "parallel", "parallelo", "sum", "master", "submix", "stem" } },
  { id = "riferimenti", col = "#55504C", words = { "ref", "reference", "riferimento", "mix ref", "guide", "guida", "scratch" } },
  { id = "click",       col = "#3C3436", words = { "click", "clic", "metro", "metronome", "metronomo", "cue", "count", "tempo map" } },
}

-- Nomi in italiano dei gruppi, come li mostra la finestra "Colori delle tracce" (l'utente li
-- può cambiare: ExtState "nome_<id>").
M.NOMI = L.IT and {
  batteria = "Batteria", percussioni = "Percussioni", basso = "Basso", chitarre = "Chitarre",
  tastiere = "Tastiere", synth = "Synth", voci = "Voci", cori = "Cori", fiati = "Fiati",
  archi = "Archi", fx = "Effetti", bus = "Bus e gruppi", riferimenti = "Riferimenti", click = "Click",
} or {
  batteria = "Drums", percussioni = "Percussion", basso = "Bass", chitarre = "Guitars",
  tastiere = "Keys", synth = "Synth", voci = "Vocals", cori = "Backing vocals", fiati = "Brass and winds",
  archi = "Strings", fx = "Effects", bus = "Buses and groups", riferimenti = "References", click = "Click",
}

-- Colori fra cui scegliere nella finestra: metalli e sangue, come la palette (mai arcobaleno).
M.TAVOLOZZA = {
  "#E3122D", "#B3121F", "#8E1A2A", "#5A0510", "#C2702A", "#7A3B1C", "#8A5A44", "#C9A45C",
  "#9C7A3C", "#D8CFC4", "#A89A90", "#7B3F8C", "#4F7F86", "#5E6B78", "#55504C", "#3C3436",
}

M.CARTELLE = { "#B3121F", "#C9A45C", "#7A3B1C", "#7B3F8C", "#4F7F86", "#8E1A2A", "#9C7A3C", "#5E6B78" }
M.VOID = "#080506"
M.BONE = "#F0E6DC"

-- ------------------------------------------------------------------ impostazioni
M.DEFAULTS = {
  auto = "1",             -- motore in background acceso
  col_cartelle = "1",
  col_nomi = "1",
  nomi_su_figlie = "0",   -- 1: la regola del nome vince anche sulle figlie di una cartella
  scurisci = "16",        -- % di scurimento per livello di cartella
  gradiente = "8",        -- % di variazione tra sorelle (0 = nessuna)
  escludi = "",           -- parole separate da virgola: tracce che lo script non colora
  separatori = "1",
  altezze = "1",
  h_cartella = "56",
  h_figlia = "40",
  h_compatta = "28",
  soglia_compatta = "24", -- con più tracce visibili di così le figlie diventano compatte
  segni = "1",
}

function M.get(key)
  local v = reaper.GetExtState(M.SECTION, key)
  if v == nil or v == "" then return M.DEFAULTS[key] end
  return v
end

function M.set(key, value)
  reaper.SetExtState(M.SECTION, key, tostring(value), true)
end

function M.on(key) return M.get(key) == "1" end
function M.num(key) return tonumber(M.get(key)) or tonumber(M.DEFAULTS[key]) or 0 end

-- ------------------------------------------------------------------ colori
local function hex2rgb(h)
  h = h:gsub("#", "")
  return tonumber(h:sub(1, 2), 16), tonumber(h:sub(3, 4), 16), tonumber(h:sub(5, 6), 16)
end
M.hex2rgb = hex2rgb

local function mix(a, b, t)
  local r1, g1, b1 = hex2rgb(a)
  local r2, g2, b2 = hex2rgb(b)
  local function m(x, y) return math.floor(x + (y - x) * t + 0.5) end
  return string.format("#%02X%02X%02X", m(r1, r2), m(g1, g2), m(b1, b2))
end
M.mix = mix

local function native(h)
  local r, g, b = hex2rgb(h)
  return reaper.ColorToNative(r, g, b) | 0x1000000
end

-- ------------------------------------------------------------------ regole dei nomi
local function normalize(name)
  name = (name or ""):lower()
  name = name:gsub("[_%-%.%(%)%[%]/]", " ")
  return " " .. name .. " "
end

local function word_in(name_n, w)
  -- parola intera, anche al plurale o seguita da cifre (guitars, kick1, gtr2, vox03)
  local esc = w:gsub("([%^%$%(%)%%%.%[%]%*%+%-%?])", "%%%1")
  return name_n:find("[^%w]" .. esc .. "s?%d*[^%w]") ~= nil
end

-- ------------------------------------------------------------------ gruppi (categorie modificabili)
-- I gruppi sono quelli della palette, con nome, colore e parole che l'utente può cambiare, più i
-- gruppi creati da lui ("gruppi_extra": id separati da virgola). Un gruppo della palette tolto
-- resta nascosto ("nascosto_<id>" = 1). La lista si rilegge solo quando "gruppi_rev" cambia.
local function xs(k) return reaper.GetExtState(M.SECTION, k) or "" end
local cache_rev, cache_gruppi

function M.gruppi()
  local rev = xs("gruppi_rev")
  if cache_gruppi and cache_rev == rev then return cache_gruppi end
  local out = {}
  for _, c in ipairs(M.CATEGORIE) do
    if xs("nascosto_" .. c.id) ~= "1" then
      out[#out + 1] = { id = c.id, words = c.words, col = xs("colore_" .. c.id) ~= "" and xs("colore_" .. c.id) or c.col,
        nome = xs("nome_" .. c.id) ~= "" and xs("nome_" .. c.id) or M.NOMI[c.id] or c.id, palette = c }
    end
  end
  for id in xs("gruppi_extra"):gmatch("[^,]+") do
    out[#out + 1] = { id = id, words = {}, col = xs("colore_" .. id) ~= "" and xs("colore_" .. id) or "#5E6B78",
      nome = xs("nome_" .. id) ~= "" and xs("nome_" .. id) or id }
  end
  cache_rev, cache_gruppi = rev, out
  return out
end

-- dopo ogni modifica ai gruppi: la cache si rifà e il motore riapplica subito
function M.gruppi_cambiati()
  reaper.SetExtState(M.SECTION, "gruppi_rev", tostring(reaper.time_precise()), true)
  reaper.SetExtState(M.SECTION, "kick", "1", false)
end

function M.set_nome_gruppo(g, nome) reaper.SetExtState(M.SECTION, "nome_" .. g.id, nome, true); M.gruppi_cambiati() end
function M.set_colore_gruppo(g, hex) reaper.SetExtState(M.SECTION, "colore_" .. g.id, hex, true); M.gruppi_cambiati() end

function M.nuovo_gruppo(nome, hex)
  local id = "g" .. math.floor(reaper.time_precise() * 1000) % 100000000
  local extra = xs("gruppi_extra")
  reaper.SetExtState(M.SECTION, "gruppi_extra", extra == "" and id or (extra .. "," .. id), true)
  reaper.SetExtState(M.SECTION, "nome_" .. id, nome, true)
  reaper.SetExtState(M.SECTION, "colore_" .. id, hex, true)
  reaper.SetExtState(M.SECTION, "parole_" .. id, "-", true)
  M.gruppi_cambiati()
  return id
end

function M.togli_gruppo(g)
  if g.palette then
    reaper.SetExtState(M.SECTION, "nascosto_" .. g.id, "1", true)
  else
    local ids = {}
    for id in xs("gruppi_extra"):gmatch("[^,]+") do if id ~= g.id then ids[#ids + 1] = id end end
    reaper.SetExtState(M.SECTION, "gruppi_extra", table.concat(ids, ","), true)
    for _, k in ipairs({ "nome_", "colore_", "parole_" }) do reaper.DeleteExtState(M.SECTION, k .. g.id, true) end
  end
  M.gruppi_cambiati()
end

-- tutto come la palette: nomi, colori, parole, gruppi nascosti e creati, nomi scelti
function M.ripristina_gruppi()
  for _, c in ipairs(M.CATEGORIE) do
    for _, k in ipairs({ "nome_", "colore_", "parole_", "nascosto_" }) do reaper.DeleteExtState(M.SECTION, k .. c.id, true) end
  end
  for id in xs("gruppi_extra"):gmatch("[^,]+") do
    for _, k in ipairs({ "nome_", "colore_", "parole_" }) do reaper.DeleteExtState(M.SECTION, k .. id, true) end
  end
  reaper.DeleteExtState(M.SECTION, "gruppi_extra", true)
  reaper.DeleteExtState(M.SECTION, "nomi_scelti", true)
  M.gruppi_cambiati()
end

-- Parole di una categoria: quelle scelte dall'utente (ExtState "parole_<id>", separate da
-- virgola) o, se non le ha mai cambiate, quelle della palette.
function M.parole(c)
  local v = reaper.GetExtState(M.SECTION, "parole_" .. c.id)
  if v == nil or v == "" then return c.words end
  if v == "-" then return {} end -- svuotata apposta: nessuna parola
  local out = {}
  for w in v:gmatch("[^,]+") do
    w = w:match("^%s*(.-)%s*$"):lower()
    if w ~= "" then out[#out + 1] = w end
  end
  return out
end

function M.set_parole(c, list)
  local v = table.concat(list, ", ")
  if v == table.concat(c.words, ", ") then v = "" end -- uguali a quelle della palette
  if v == "" and #list == 0 then v = "-" end
  reaper.SetExtState(M.SECTION, "parole_" .. c.id, v, true)
  M.gruppi_cambiati()
end

-- Il nome di una traccia come parola da aggiungere a una regola: minuscolo, senza numeri in
-- fondo ("Kick 2" -> "kick", "Mario Voce_03" -> "mario voce").
function M.parola_del_nome(name)
  local n = normalize(name):gsub("%d+%s*$", ""):match("^%s*(.-)%s*$")
  return n
end

-- Nomi scelti dall'utente con "Thak Skin - colore dal nome": "parola=id|parola=id", dove id è
-- una categoria o "nessuno". Vincono sulle regole e anche dentro le cartelle.
local function nomi_scelti()
  local out = {}
  for coppia in (reaper.GetExtState(M.SECTION, "nomi_scelti") or ""):gmatch("[^|]+") do
    local w, id = coppia:match("^(.-)=(.+)$")
    if w and w ~= "" then out[w] = id end
  end
  return out
end

-- id nil: si torna alle regole normali per quella parola
function M.scegli_nome(parola, id)
  parola = parola:gsub("[|=]", " ")
  local t = nomi_scelti()
  t[parola] = id
  local list = {}
  for w, v in pairs(t) do list[#list + 1] = w .. "=" .. v end
  table.sort(list)
  reaper.SetExtState(M.SECTION, "nomi_scelti", table.concat(list, "|"), true)
  M.gruppi_cambiati()
end

-- tutti i nomi scelti, in ordine: { { parola, id }, … }
function M.nomi_scelti()
  local list = {}
  for w, id in pairs(nomi_scelti()) do list[#list + 1] = { w, id } end
  table.sort(list, function(a, b) return a[1] < b[1] end)
  return list
end

function M.categoria_per_id(id)
  for _, c in ipairs(M.gruppi()) do if c.id == id then return c end end
  return nil
end

-- Categoria del nome e se viene da un nome scelto (che vale anche dentro le cartelle).
-- A parità vince la parola scelta più lunga ("lead gtr" prima di "gtr").
function M.categoria(name)
  local n = normalize(name)
  local best, best_len
  for w, id in pairs(nomi_scelti()) do
    if word_in(n, w) and (not best_len or #w > best_len) then best, best_len = id, #w end
  end
  if best then
    if best == "nessuno" then return nil, true end
    local c = M.categoria_per_id(best)
    if c then return c, true end
  end
  for _, c in ipairs(M.gruppi()) do
    for _, w in ipairs(M.parole(c)) do
      if word_in(n, w) then return c end
    end
  end
  return nil
end

local function escluso(name)
  local list = M.get("escludi")
  if list == "" then return false end
  local n = normalize(name)
  for w in list:gmatch("[^,]+") do
    w = w:match("^%s*(.-)%s*$"):lower()
    if w ~= "" and word_in(n, w) then return true end
  end
  return false
end

-- ------------------------------------------------------------------ stato per traccia (P_EXT)
local function ext_get(tr, k)
  local ok, v = reaper.GetSetMediaTrackInfo_String(tr, "P_EXT:thak_" .. k, "", false)
  return ok and v ~= "" and v or nil
end

local function ext_set(tr, k, v)
  reaper.GetSetMediaTrackInfo_String(tr, "P_EXT:thak_" .. k, v and tostring(v) or "", true)
end
M.ext_get, M.ext_set = ext_get, ext_set

-- Imposta un valore solo se l'utente non l'ha cambiato a mano dall'ultima volta.
-- current: valore attuale; last: quello messo dallo script; want: quello voluto.
local function owned(current, last, untouched)
  if last == nil then return untouched end
  return tostring(current) == last
end

local function file_exists(p)
  local f = io.open(p, "rb")
  if f then f:close() return true end
  return false
end

-- ------------------------------------------------------------------ calcolo del piano
-- Ritorna, per ogni traccia, cosa vorrebbe lo script.
function M.plan(proj)
  proj = proj or 0
  local n = reaper.CountTracks(proj)
  local out = {}
  local stack = {}          -- cartelle aperte: { color, depth, children = count }
  local top_folder_i = 0
  local visible = 0
  local prev_depth = 0      -- profondità della traccia precedente (per i separatori)
  local scur = M.num("scurisci") / 100
  local grad = M.num("gradiente") / 100
  local use_fold, use_names = M.on("col_cartelle"), M.on("col_nomi")
  local names_children = M.on("nomi_su_figlie")

  -- prima passata: quante sorelle ha ogni traccia (per il gradiente)
  local sib_count, sib_index = {}, {}
  do
    local counters, parents = {}, {}
    local depth = 0
    for i = 0, n - 1 do
      local tr = reaper.GetTrack(proj, i)
      local key = parents[depth] or "root"
      counters[key] = (counters[key] or 0) + 1
      sib_index[i] = counters[key]
      sib_count[i] = key
      local fd = reaper.GetMediaTrackInfo_Value(tr, "I_FOLDERDEPTH")
      if fd == 1 then depth = depth + 1; parents[depth] = "t" .. i
      elseif fd < 0 then
        for _ = 1, -fd do parents[depth] = nil; depth = math.max(0, depth - 1) end
      end
    end
    for i = 0, n - 1 do sib_count[i] = counters[sib_count[i]] end
  end

  for i = 0, n - 1 do
    local tr = reaper.GetTrack(proj, i)
    local _, name = reaper.GetTrackName(tr)
    local fd = reaper.GetMediaTrackInfo_Value(tr, "I_FOLDERDEPTH")
    local depth = #stack
    local parent = stack[depth]
    local is_folder = fd == 1
    local cat, scelto = M.categoria(name)
    local p = { tr = tr, name = name, depth = depth, folder = is_folder, cat = cat }

    if reaper.IsTrackVisible(tr, false) then visible = visible + 1 end

    -- colore
    if not escluso(name) then
      local base
      if scelto and cat then
        base = cat.col -- nome scelto a mano: vince anche dentro una cartella
      elseif parent and use_fold and not (names_children and use_names and cat) then
        local k = math.min(0.75, scur)
        base = mix(parent.color, M.VOID, k)
        if grad > 0 and sib_count[i] > 1 then
          local t = (sib_index[i] - 1) / (sib_count[i] - 1)       -- 0..1
          local shift = (0.5 - t) * 2 * grad                      -- +grad .. -grad
          base = shift > 0 and mix(base, M.BONE, shift * 0.6) or mix(base, M.VOID, -shift)
        end
      elseif use_names and cat then
        base = cat.col
      elseif is_folder and use_fold and depth == 0 then
        top_folder_i = top_folder_i + 1
        base = M.CARTELLE[(top_folder_i - 1) % #M.CARTELLE + 1]
      end
      if is_folder and depth == 0 and base and use_names and cat then
        top_folder_i = top_folder_i + 1 -- la cartella ha un nome riconosciuto: conta lo stesso
      end
      p.color = base
    end


    -- separatore: sopra ogni cartella in cima e sopra ogni traccia isolata che segue la fine
    -- di una cartella (es. "Bass DI" dopo la cartella della batteria); mai sulla prima traccia.
    -- Tracce isolate una dopo l'altra restano attaccate: sono un gruppo.
    -- Tracce nuove (richiesta dell'utente, 03/12/2026: "ogni traccia aggiunta mettesse direttamente
    -- uno spacer"): fuori dalle cartelle hanno sempre il loro separatore sopra (vedi M.segna_nuove).
    local nuova = ext_get(tr, "nuova") == "1"
    p.spacer = (i > 0 and depth == 0 and (is_folder or prev_depth > 0 or nuova)) and 1 or 0
    prev_depth = depth

    out[#out + 1] = p

    if is_folder then
      stack[#stack + 1] = { color = p.color or (parent and parent.color) or M.CARTELLE[1] }
    elseif fd < 0 then
      for _ = 1, -fd do stack[#stack] = nil end
    end
  end

  -- altezze
  local compact = visible > M.num("soglia_compatta")
  for _, p in ipairs(out) do
    if p.folder then p.height = M.num("h_cartella")
    elseif p.depth > 0 then p.height = compact and M.num("h_compatta") or M.num("h_figlia")
    end
  end
  return out
end

-- ------------------------------------------------------------------ applicazione
-- ------------------------------------------------------------------ tracce nuove
-- Una traccia che il motore non aveva mai visto in un progetto già visto è "nuova" (P_EXT:thak_nuova).
-- La prima volta che il motore vede un progetto segna tutte le tracce come viste e basta: le tracce
-- che c'erano già non cambiano.
function M.segna_nuove(proj)
  local _, visto = reaper.GetProjExtState(proj, M.SECTION, "visto")
  for i = 0, reaper.CountTracks(proj) - 1 do
    local tr = reaper.GetTrack(proj, i)
    if not ext_get(tr, "visto") then
      ext_set(tr, "visto", 1)
      if visto == "1" then ext_set(tr, "nuova", 1) end
    end
  end
  if visto ~= "1" then reaper.SetProjExtState(proj, M.SECTION, "visto", "1") end
end

-- Ritorna il numero di modifiche fatte.
function M.apply(proj)
  proj = proj or 0
  M.segna_nuove(proj)
  local changes = 0
  local heights_changed = false
  local do_spacers, do_heights = M.on("separatori"), M.on("altezze")
  local have_spacer = true -- I_SPACER esiste da REAPER 7.0

  reaper.PreventUIRefresh(1)
  for _, p in ipairs(M.plan(proj)) do
    local tr = p.tr

    -- colore
    local cur = math.floor(reaper.GetMediaTrackInfo_Value(tr, "I_CUSTOMCOLOR"))
    local last = ext_get(tr, "col")
    if p.color then
      local want = native(p.color)
      -- senza il bit 0x1000000 la traccia non ha colore (REAPER può lasciarci un valore qualsiasi)
      local uncolored = cur & 0x1000000 == 0
      if owned(cur, last, uncolored) and cur ~= want then
        reaper.SetMediaTrackInfo_Value(tr, "I_CUSTOMCOLOR", want)
        ext_set(tr, "col", want)
        changes = changes + 1
      elseif last == nil and cur == want then
        ext_set(tr, "col", want)
      end
    elseif last and tostring(cur) == last then
      -- la regola non vale più (nome cambiato, esclusa): si toglie il colore messo dallo script
      reaper.SetMediaTrackInfo_Value(tr, "I_CUSTOMCOLOR", 0)
      ext_set(tr, "col", nil)
      changes = changes + 1
    end

    -- icone: tolte su richiesta dell'utente (02/12/2026). Si puliscono quelle messe dalla
    -- versione 1.0.0 dello script; le icone scelte a mano restano.
    local last_icon = ext_get(tr, "icon")
    if last_icon then
      local _, icon = reaper.GetSetMediaTrackInfo_String(tr, "P_ICON", "", false)
      if icon == last_icon then
        reaper.GetSetMediaTrackInfo_String(tr, "P_ICON", "", true)
        changes = changes + 1
      end
      ext_set(tr, "icon", nil)
    end

    -- separatore
    if do_spacers and have_spacer then
      local sp = math.floor(reaper.GetMediaTrackInfo_Value(tr, "I_SPACER"))
      local last_sp = ext_get(tr, "sp")
      if owned(sp, last_sp, sp == 0) and sp ~= p.spacer then
        reaper.SetMediaTrackInfo_Value(tr, "I_SPACER", p.spacer)
        ext_set(tr, "sp", p.spacer == 1 and 1 or nil)
        if p.spacer == 0 then ext_set(tr, "sp", nil) end
        changes = changes + 1
        heights_changed = true
      end
    end

    -- altezza
    if do_heights and p.height then
      local h = math.floor(reaper.GetMediaTrackInfo_Value(tr, "I_HEIGHTOVERRIDE"))
      local last_h = ext_get(tr, "h")
      if owned(h, last_h, h == 0) and h ~= p.height then
        reaper.SetMediaTrackInfo_Value(tr, "I_HEIGHTOVERRIDE", p.height)
        ext_set(tr, "h", p.height)
        changes = changes + 1
        heights_changed = true
      end
    end
  end
  reaper.PreventUIRefresh(-1)
  if heights_changed then reaper.TrackList_AdjustWindows(false) end
  if changes > 0 then reaper.UpdateArrange() end
  return changes
end

-- Toglie tutto ciò che ha messo lo script (colori, icone, separatori, altezze, layout).
function M.reset(proj)
  proj = proj or 0
  reaper.PreventUIRefresh(1)
  for i = 0, reaper.CountTracks(proj) - 1 do
    local tr = reaper.GetTrack(proj, i)
    local function undo(k, getter, clear)
      local last = ext_get(tr, k)
      if last and tostring(getter()) == last then clear() end
      ext_set(tr, k, nil)
    end
    undo("col", function() return math.floor(reaper.GetMediaTrackInfo_Value(tr, "I_CUSTOMCOLOR")) end,
      function() reaper.SetMediaTrackInfo_Value(tr, "I_CUSTOMCOLOR", 0) end)
    undo("icon", function() return select(2, reaper.GetSetMediaTrackInfo_String(tr, "P_ICON", "", false)) end,
      function() reaper.GetSetMediaTrackInfo_String(tr, "P_ICON", "", true) end)
    undo("sp", function() return math.floor(reaper.GetMediaTrackInfo_Value(tr, "I_SPACER")) end,
      function() reaper.SetMediaTrackInfo_Value(tr, "I_SPACER", 0) end)
    undo("h", function() return math.floor(reaper.GetMediaTrackInfo_Value(tr, "I_HEIGHTOVERRIDE")) end,
      function() reaper.SetMediaTrackInfo_Value(tr, "I_HEIGHTOVERRIDE", 0) end)
    undo("lay", function() return select(2, reaper.GetSetMediaTrackInfo_String(tr, "P_TCP_LAYOUT", "", false)) end,
      function() reaper.GetSetMediaTrackInfo_String(tr, "P_TCP_LAYOUT", "", true) end)
  end
  reaper.PreventUIRefresh(-1)
  reaper.TrackList_AdjustWindows(false)
  reaper.UpdateArrange()
end

-- ------------------------------------------------------------------ segni Thak (layout "Thak ◆")
-- Un preset di tono di Thak lascia P_EXT:thak_tone sulla traccia (ponte 0.15.0).
-- Un plugin mancante si riconosce perché REAPER lo carica offline senza poterlo aprire.
M.LAYOUT_TONO = "Thak tono"
M.LAYOUT_MANCA = "Thak mancante"

-- Plugin conosciuti da REAPER: chiavi della cache reaper-vstplugins64.ini (nomi dei file,
-- con i punti al posto degli spazi e dei trattini come li scrive REAPER).
local known_plugins
local function load_known()
  known_plugins = {}
  local f = io.open(reaper.GetResourcePath() .. "\\reaper-vstplugins64.ini", "r")
  if not f then return end
  for line in f:lines() do
    local k = line:match("^([^=%[]+)=")
    if k then known_plugins[k:lower()] = true end
  end
  f:close()
end

-- Un plugin che REAPER non trova resta nella catena, offline, con un file che la cache
-- non conosce più. (Un plugin messo offline a mano ha il file nella cache: non conta.)
local function track_has_missing(tr)
  if not known_plugins then load_known() end
  for fx = 0, reaper.TrackFX_GetCount(tr) - 1 do
    if reaper.TrackFX_GetOffline(tr, fx) then
      local ok, ident = reaper.TrackFX_GetNamedConfigParm(tr, fx, "fx_ident")
      if not ok or ident == "" then return true end
      local file = (ident:match("([^/\\]+)$") or ident):gsub("<.*$", ""):gsub("{.*$", "")
      local key = file:lower():gsub("[ %-]", "_")
      local is_vst = key:find("%.dll$") or key:find("%.vst3$") or key:find("%.clap$")
      if is_vst and not known_plugins[key] and not known_plugins[file:lower()] then return true end
    end
  end
  return false
end

-- Da chiamare quando la cache dei plugin può essere cambiata (nuova scansione).
function M.reload_plugins() known_plugins = nil end

function M.apply_marks(proj)
  if not M.on("segni") then return 0 end
  proj = proj or 0
  local changes = 0
  for i = 0, reaper.CountTracks(proj) - 1 do
    local tr = reaper.GetTrack(proj, i)
    local want = ""
    if track_has_missing(tr) then want = M.LAYOUT_MANCA
    elseif ext_get(tr, "tone") then want = M.LAYOUT_TONO end
    local _, cur = reaper.GetSetMediaTrackInfo_String(tr, "P_TCP_LAYOUT", "", false)
    local last = ext_get(tr, "lay")
    if owned(cur, last, cur == "") and cur ~= want then
      reaper.GetSetMediaTrackInfo_String(tr, "P_TCP_LAYOUT", want, true)
      ext_set(tr, "lay", want ~= "" and want or nil)
      changes = changes + 1
    end
  end
  return changes
end

return M
