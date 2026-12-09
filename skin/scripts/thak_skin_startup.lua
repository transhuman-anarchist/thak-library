-- Thak Skin — avvio con REAPER (chiamato dal blocco THAK-SKIN di __startup.lua).
-- Registra gli script "Thak Skin - …" fra le azioni e, se il motore era acceso, lo riaccende.

local dir = THAK_SKIN_DIR
local core = dofile(dir .. "thak_skin_core.lua")

local scripts = {
  "Thak Skin - automatico (on-off).lua",
  "Thak Skin - applica ora.lua",
  "Thak Skin - togli tutto.lua",
  "Thak Skin - impostazioni.lua",
  "Thak Skin - apri Thak sulla traccia.lua",
  "Thak Skin - nuova traccia isolata.lua",
  "Thak Skin - nuova traccia nella cartella.lua",
  "Thak Skin - nuova cartella.lua",
  "Thak Skin - colore dal nome.lua",
  "Thak Skin - menu.lua",
  "Thak Skin - colori delle tracce.lua",
  "Thak Skin - rinomina.lua",
  "Thak Skin - doppio clic sul pannello.lua",
  "Thak Show - prepara.lua",
  "Thak Show - cue al cursore.lua",
}

local ids = {}
for i, name in ipairs(scripts) do
  ids[name] = reaper.AddRemoveReaScript(true, 0, dir .. name, i == #scripts)
end

-- Lingua delle finestre dei JSFX di Thak Show (thak_ui.jsfx-inc, tu_l): gmem[30] di "ThakShow"
-- vale 2 se REAPER è in italiano, 1 se no. I JSFX non sanno leggere la lingua di REAPER da soli.
-- Lo stesso spazio "ThakShow" lo usa il ponte, che parte anche lui da __startup.lua.
if reaper.gmem_attach then
  reaper.gmem_attach("ThakShow")
  reaper.gmem_write(30, core.L.IT and 2 or 1)
end

-- lo stato "running" della sessione precedente non vale più
reaper.SetExtState(core.SECTION, "running", "0", false)
reaper.SetExtState(core.SECTION, "stop", "0", false)

-- Mixer che si allunga (una volta sola: poi decide l'utente dal menu del mixer).
-- Con le righe multiple le strisce andavano a capo su due righe appena c'era spazio, e la zona
-- degli slot FX/mandate restava nera sopra le strisce (richiesta dell'utente, 02/12/2026).
if reaper.GetExtState(core.SECTION, "mixer_v1") ~= "1" then
  for _, cmd in ipairs({ 40371, 40549, 40557 }) do -- righe multiple, slot FX, mandate
    if reaper.GetToggleCommandState(cmd) == 1 then reaper.Main_OnCommand(cmd, 0) end
  end
  reaper.SetExtState(core.SECTION, "mixer_v1", "1", true)
end

-- Doppio clic sul nome della traccia: la finestra "rinomina" di Thak invece del campo bianco di
-- Windows, che il tema non può colorare (richiesta dell'utente, 03/12/2026: "una brutta striscia
-- bianca"). Una volta sola e solo se il doppio clic è ancora quello di REAPER ("1 m"); si spegne
-- dal menu Thak Skin.
if reaper.GetExtState(core.SECTION, "doppio_clic_v1") ~= "1" then
  local id = ids["Thak Skin - doppio clic sul pannello.lua"]
  if id and id ~= 0 and reaper.GetMouseModifier("MM_CTX_TCP_DBLCLK", 0) == "1 m" then
    reaper.SetMouseModifier("MM_CTX_TCP_DBLCLK", 0, "_" .. reaper.ReverseNamedCommandLookup(id))
  end
  reaper.SetExtState(core.SECTION, "doppio_clic_v1", "1", true)
end

-- Tema Thak la prima volta (chi installa l'app vede subito la skin); poi decide l'utente.
if reaper.GetExtState(core.SECTION, "tema_v1") ~= "1" then
  if not (reaper.GetLastColorThemeFile() or ""):match("Thak") then
    reaper.OpenColorThemeFile(reaper.GetResourcePath() .. "/ColorThemes/Thak.ReaperThemeZip")
  end
  reaper.SetExtState(core.SECTION, "tema_v1", "1", true)
end

if core.on("auto") then
  local id = ids["Thak Skin - automatico (on-off).lua"]
  if id and id ~= 0 then reaper.Main_OnCommand(id, 0) end
end
