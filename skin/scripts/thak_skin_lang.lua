-- Thak Skin — lingua dei testi: italiano se REAPER è in italiano, altrimenti inglese.
-- Uso: local L = dofile(dir .. "thak_skin_lang.lua"); L.T("Annulla", "Cancel")
--
-- Si guarda il language pack scelto in REAPER (Preferenze › Generale › Lingua): la voce
-- `langpack` di reaper.ini. Un nome che contiene "ital" (o che inizia con "it") vale italiano.
-- Si può forzare con l'ExtState persistente ThakSkin/lang = "it" o "en".

local L = {}

local function langpack()
  if reaper.get_config_var_string then
    local ok, v = reaper.get_config_var_string("langpack")
    if ok and v and v ~= "" then return v end
  end
  local ini = reaper.get_ini_file and reaper.get_ini_file()
  local f = ini and io.open(ini, "r")
  if not f then return "" end
  local v = ""
  for line in f:lines() do
    local m = line:match("^langpack=(.*)$")
    if m then v = m; break end
  end
  f:close()
  return v
end

local function detect()
  local force = reaper.GetExtState("ThakSkin", "lang")
  if force == "it" or force == "en" then return force end
  local lp = langpack():lower():gsub("^.*[\\/]", "")
  if lp:find("ital", 1, true) or lp:match("^it[%._%- ]") then return "it" end
  return "en"
end

L.code = detect()
L.IT = L.code == "it"

--- Il testo nella lingua di REAPER: il primo in italiano, il secondo in inglese.
function L.T(it, en)
  if L.IT or en == nil then return it end
  return en
end

return L
