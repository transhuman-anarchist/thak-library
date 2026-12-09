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
local T = core.T
local SH = T("Maiusc", "Shift")
local voci = {
  { T("Impostazioni…", "Settings…"), script("Thak Skin - impostazioni.lua") },
  { T("Colori delle tracce…", "Track colours…") .. "\tAlt+" .. SH .. "+C", script("Thak Skin - colori delle tracce.lua") },
  { "" },
  { T("Nuova traccia isolata", "New standalone track") .. "\tAlt+" .. SH .. "+N", script("Thak Skin - nuova traccia isolata.lua") },
  { T("Nuova traccia nella cartella", "New track in the folder") .. "\tAlt+" .. SH .. "+D", script("Thak Skin - nuova traccia nella cartella.lua") },
  { T("Nuova cartella", "New folder") .. "\tAlt+" .. SH .. "+F", script("Thak Skin - nuova cartella.lua") },
  { "" },
  { T("Rinomina la traccia…", "Rename track…"), script("Thak Skin - rinomina.lua") },
  { (dbl_on and "!" or "") .. T("Doppio clic sul nome: rinomina Thak", "Double-click on name: Thak rename"), dbl_toggle },
  { (sel and "" or "#") .. T("Apri Thak sulla traccia", "Open Thak on the track"), script("Thak Skin - apri Thak sulla traccia.lua") },
  { "" },
  { (acceso and "!" or "") .. T("Colori e spazi automatici", "Automatic colours and spacing"), script("Thak Skin - automatico (on-off).lua") },
  { T("Applica ora", "Apply now"), script("Thak Skin - applica ora.lua") },
  { T("Togli tutto", "Remove all"), script("Thak Skin - togli tutto.lua") },
  { "" },
  { T("Tema Thak", "Thak theme"), tema("Thak") },
  { T("Tema Thak Live", "Thak Live theme"), tema("Thak Live") },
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
