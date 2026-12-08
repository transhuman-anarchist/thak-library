-- @description Thak Skin — menu con tutti i comandi della skin (per un pulsante o un tasto)
-- @version 1.0.0
-- @about Un menu sotto il mouse: impostazioni, colore dal nome, tracce nuove, motore, temi.

local dir = ({ reaper.get_action_context() })[2]:match("^(.*[\\/])")
local core = dofile(dir .. "thak_skin_core.lua")

local function script(name)
  return function()
    local id = reaper.AddRemoveReaScript(true, 0, dir .. name, true)
    if id ~= 0 then reaper.Main_OnCommand(id, 0) end
  end
end

local function tema(name)
  return function()
    reaper.OpenColorThemeFile(reaper.GetResourcePath() .. "\\ColorThemes\\" .. name .. ".ReaperThemeZip")
  end
end

local function motore_acceso()
  local last = tonumber(reaper.GetExtState(core.SECTION, "beat")) or 0
  return reaper.GetExtState(core.SECTION, "running") == "1" and reaper.time_precise() - last < 2
end

local sel = reaper.GetSelectedTrack(0, 0) ~= nil

-- doppio clic sul nome della traccia: rinomina Thak (acceso) o il campo di REAPER ("1 m")
local DBL = dir .. "Thak Skin - doppio clic sul pannello.lua"
local function dbl_id() return "_" .. reaper.ReverseNamedCommandLookup(reaper.AddRemoveReaScript(true, 0, DBL, true)) end
local dbl_on = reaper.GetMouseModifier("MM_CTX_TCP_DBLCLK", 0) == dbl_id()
local function dbl_toggle()
  reaper.SetMouseModifier("MM_CTX_TCP_DBLCLK", 0, dbl_on and "1 m" or dbl_id())
end
local acceso = motore_acceso()

-- testo, azione; "" = separatore, "#" davanti = spenta, "!" davanti = spuntata
local voci = {
  { "Impostazioni…", script("Thak Skin - impostazioni.lua") },
  { "Colori delle tracce…\tAlt+Maiusc+C", script("Thak Skin - colori delle tracce.lua") },
  { "" },
  { "Nuova traccia isolata\tAlt+Maiusc+N", script("Thak Skin - nuova traccia isolata.lua") },
  { "Nuova traccia nella cartella\tAlt+Maiusc+D", script("Thak Skin - nuova traccia nella cartella.lua") },
  { "Nuova cartella\tAlt+Maiusc+F", script("Thak Skin - nuova cartella.lua") },
  { "" },
  { "Rinomina la traccia…", script("Thak Skin - rinomina.lua") },
  { (dbl_on and "!" or "") .. "Doppio clic sul nome: rinomina Thak", dbl_toggle },
  { (sel and "" or "#") .. "Apri Thak sulla traccia", script("Thak Skin - apri Thak sulla traccia.lua") },
  { "" },
  { (acceso and "!" or "") .. "Colori e spazi automatici", script("Thak Skin - automatico (on-off).lua") },
  { "Applica ora", script("Thak Skin - applica ora.lua") },
  { "Togli tutto", script("Thak Skin - togli tutto.lua") },
  { "" },
  { "Tema Thak", tema("Thak") },
  { "Tema Thak Live", tema("Thak Live") },
}

-- gfx.showmenu conta le voci (anche spente), non i separatori
local testi, azioni = {}, {}
for _, v in ipairs(voci) do
  testi[#testi + 1] = v[1]
  if v[1] ~= "" then azioni[#azioni + 1] = v[2] end
end

local x, y = reaper.GetMousePosition()
gfx.init("Thak Skin", 0, 0, 0, x, y)
gfx.x, gfx.y = gfx.mouse_x, gfx.mouse_y
local n = gfx.showmenu(table.concat(testi, "|"))
gfx.quit()

if n > 0 and azioni[n] then azioni[n]() end
