-- @description Thak Skin — pannello delle impostazioni (colori, spazi, segni, tema)
-- @version 1.0.0
-- @about Finestra in stile Thak: nero bruciato, cremisi, tagli a 45°. Agganciabile al docker.

local dir = ({ reaper.get_action_context() })[2]:match("^(.*[\\/])")
local core = dofile(dir .. "thak_skin_core.lua")

-- ------------------------------------------------------------------ stile
local ui = dofile(dir .. "thak_skin_ui.lua")
local C, col, cut_rect, text = ui.C, ui.col, ui.cut_rect, ui.text
local T = core.T

-- Font propri (più piccoli di quelli di ui.fonts: qui la finestra è fitta), con i nomi GDI giusti.
local function fonts()
  gfx.setfont(1, "Grenze Gotisch", 30, string.byte("b"))
  if gfx.getfont and select(2, gfx.getfont()) ~= "Grenze Gotisch" then gfx.setfont(1, "Georgia", 26, string.byte("b")) end
  gfx.setfont(2, "Big Shoulders Display Thin", 17, string.byte("b"))
  gfx.setfont(3, "Big Shoulders Text Thin Medium", 16)
  gfx.setfont(4, "Big Shoulders Text Thin Medium", 13)
end

-- ------------------------------------------------------------------ interazione
local mouse_was_down = false
local clicked = false
local hover_any = false

local hit = ui.hit

local function toggle(key, label, x, y, w)
  local on = core.on(key)
  local h = 26
  local hov = hit(x, y, w, h)
  if hov then hover_any = true end
  if hov and clicked then core.set(key, on and "0" or "1"); on = not on; reaper.SetExtState(core.SECTION, "kick", "1", false) end
  -- LED quadrato
  col(on and C.signal or C.plate); gfx.rect(x, y + 6, 14, 14, 1)
  col(hov and C.lineHi or C.line); gfx.rect(x, y + 6, 14, 14, 0)
  if on then col(C.signalHi, 0.6); gfx.rect(x + 4, y + 10, 6, 6, 1) end
  text(label, x + 24, y + 5, 3, on and C.bone or C.ash)
  return y + h + 4
end

local function slider(key, label, x, y, w, min, max, unit)
  local v = core.num(key)
  local h = 34
  text(label:upper(), x, y, 4, C.ash)
  local vs = tostring(v) .. (unit or "")
  gfx.setfont(3); local tw = gfx.measurestr(vs)
  text(vs, x + w - tw, y - 2, 3, C.bone)
  local by, bh = y + 20, 6
  local hov = hit(x, by - 6, w, bh + 12)
  if hov then hover_any = true end
  col(C.plate); gfx.rect(x, by, w, bh, 1)
  local t = (v - min) / (max - min)
  col(C.signal); gfx.rect(x, by, math.floor(w * t), bh, 1)
  col(C.bone); gfx.rect(x + math.floor(w * t) - 2, by - 4, 4, bh + 8, 1)
  if hov and gfx.mouse_cap & 1 == 1 then
    local nv = math.floor(min + (max - min) * math.max(0, math.min(1, (gfx.mouse_x - x) / w)) + 0.5)
    if nv ~= v then core.set(key, nv) end
  end
  return y + h + 6
end

local function button(label, x, y, w, primary, active)
  local h = 30
  local hov = hit(x, y, w, h)
  if hov then hover_any = true end
  if primary or active then
    col(hov and C.signalHi or C.signal); cut_rect(x, y, w, h, 5, true)
  else
    col(hov and C.lineHi or C.line); cut_rect(x, y, w, h, 5, false)
  end
  gfx.setfont(2); local tw = gfx.measurestr(label:upper())
  col((primary or active) and C.bone or (hov and C.bone or C.ash))
  gfx.x, gfx.y = x + (w - tw) / 2, y + 7; gfx.drawstr(label:upper())
  return hov and clicked
end

local function section(label, x, y, w)
  text(label, x, y, 1, C.bone)
  -- lama: linea che sfuma ai lati
  local ly = y + 34
  for i = 0, w do
    local a = 1 - math.abs((i / w) * 2 - 1)
    col(C.signal, a * 0.8); gfx.line(x + i, ly, x + i, ly)
  end
  return ly + 10
end

-- ------------------------------------------------------------------ azioni
local function script_cmd(name)
  local path = dir .. name
  local id = reaper.AddRemoveReaScript(true, 0, path, true)
  return id
end

local function engine_running()
  local last = tonumber(reaper.GetExtState(core.SECTION, "beat")) or 0
  return reaper.GetExtState(core.SECTION, "running") == "1" and reaper.time_precise() - last < 2
end

local function edit_exclusions()
  local ok, v = reaper.GetUserInputs(T("Thak Skin — parole escluse", "Thak Skin — excluded words"), 1,
    T("Parole separate da virgola:", "Comma-separated words:") .. ",extrawidth=320", core.get("escludi"))
  if ok then core.set("escludi", v) end
end

local function theme_path(name)
  return reaper.GetResourcePath() .. "\\ColorThemes\\" .. name .. ".ReaperThemeZip"
end

-- ------------------------------------------------------------------ disegno
local W, H = 720, 740
gfx.init("Thak Skin", W, H, tonumber(reaper.GetExtState(core.SECTION, "dock")) or 0)
fonts()

local function draw()
  W, H = gfx.w, gfx.h
  col(C.void); gfx.rect(0, 0, W, H, 1)
  -- bagliore di fornace in alto
  for i = 0, 90 do col(C.signal, 0.0025 * (90 - i)); gfx.rect(0, i, W, 1, 1) end

  hover_any = false
  local pad = 24
  local colw = math.floor((W - pad * 3) / 2)
  local x1, x2 = pad, pad * 2 + colw

  -- intestazione
  text("thak skin", pad, 14, 1, C.bone)
  local running = engine_running()
  local status = running and T("MOTORE · ACCESO", "ENGINE · ON") or T("MOTORE · SPENTO", "ENGINE · OFF")
  gfx.setfont(4); local sw = gfx.measurestr(status)
  col(running and C.signal or C.dust); gfx.circle(W - pad - sw - 12, 30, 4, 1)
  text(status, W - pad - sw, 23, 4, running and C.signal or C.dust)

  -- colonna 1: colori
  local y = section(T("colori", "colours"), x1, 62, colw)
  y = toggle("col_cartelle", T("Colore per cartella", "Colour by folder"), x1, y, colw)
  y = toggle("col_nomi", T("Colore dal nome", "Colour from name"), x1, y, colw)
  y = toggle("nomi_su_figlie", T("Il nome vince anche nelle cartelle", "Name wins inside folders too"), x1, y, colw)
  y = slider("scurisci", T("Scurimento per livello", "Darkening per level"), x1, y + 4, colw, 0, 50, "%")
  y = slider("gradiente", T("Gradiente tra sorelle", "Gradient between siblings"), x1, y, colw, 0, 30, "%")
  local ex = core.get("escludi")
  if button(ex == "" and T("Parole escluse…", "Excluded words…") or (T("Escluse: ", "Excluded: ") .. ex):sub(1, 32), x1, y, colw) then edit_exclusions() end
  y = y + 44

  -- palette: clic su un colore per cambiare le sue parole
  text(T("GRUPPI · CLIC PER CAMBIARE NOMI, COLORI E PAROLE", "GROUPS · CLICK TO CHANGE NAMES, COLOURS AND WORDS"), x1, y, 4, C.ash); y = y + 18
  local sw2 = math.floor(colw / 7)
  for i, c in ipairs(core.gruppi()) do
    local cx = x1 + ((i - 1) % 7) * sw2
    local cy = y + math.floor((i - 1) / 7) * 34
    col(c.col); gfx.rect(cx, cy, sw2 - 4, 14, 1)
    text(c.nome:sub(1, 8), cx, cy + 16, 4, C.dust)
    if hit(cx, cy, sw2 - 4, 30) then
      hover_any = true
      gfx.setfont(4); col(C.ash)
      gfx.x, gfx.y = x1, y + 74; gfx.drawstr((c.nome .. ": " .. table.concat(core.parole(c), ", ")):sub(1, 70))
      if clicked then reaper.Main_OnCommand(script_cmd("Thak Skin - colori delle tracce.lua"), 0) end
    end
  end
  if button(T("Colori delle tracce…", "Track colours…"), x1, y + 96, colw, true) then
    reaper.Main_OnCommand(script_cmd("Thak Skin - colori delle tracce.lua"), 0)
  end

  -- colonna 2: spazio
  y = section(T("spazio", "spacing"), x2, 62, colw)
  y = toggle("separatori", T("Separatore tra i gruppi", "Separator between groups"), x2, y, colw)
  y = toggle("altezze", T("Altezze automatiche", "Automatic heights"), x2, y, colw)
  y = slider("h_cartella", T("Altezza cartella", "Folder height"), x2, y + 4, colw, 24, 120, " px")
  y = slider("h_figlia", T("Altezza figlia", "Child height"), x2, y, colw, 20, 100, " px")
  y = slider("h_compatta", T("Altezza compatta", "Compact height"), x2, y, colw, 18, 60, " px")
  y = slider("soglia_compatta", T("Compatta oltre", "Compact above"), x2, y, colw, 8, 80, T(" tracce", " tracks"))

  y = section(T("segni thak", "thak marks"), x2, y + 4, colw)
  y = toggle("segni", T("Numero in ottone (tono) e in fuoco (mancante)", "Number in brass (tone) and fire (missing)"), x2, y, colw)

  -- tracce nuove al posto giusto (le stesse azioni si possono mettere su un tasto)
  y = section(T("tracce", "tracks"), x2, y + 4, colw)
  local b3 = math.floor((colw - 16) / 3)
  if button(T("Isolata", "Standalone"), x2, y, b3) then
    reaper.Main_OnCommand(script_cmd("Thak Skin - nuova traccia isolata.lua"), 0)
  end
  if button(T("In cartella", "In folder"), x2 + b3 + 8, y, b3) then
    reaper.Main_OnCommand(script_cmd("Thak Skin - nuova traccia nella cartella.lua"), 0)
  end
  if button(T("Cartella", "Folder"), x2 + (b3 + 8) * 2, y, b3) then
    reaper.Main_OnCommand(script_cmd("Thak Skin - nuova cartella.lua"), 0)
  end

  -- piede: azioni
  local by = H - 92
  col(C.line); gfx.line(pad, by - 14, W - pad, by - 14)
  local bw = math.floor((W - pad * 2 - 3 * 12) / 4)
  if button(running and T("Spegni motore", "Stop engine") or T("Accendi motore", "Start engine"), pad, by, bw, false, running) then
    reaper.Main_OnCommand(script_cmd("Thak Skin - automatico (on-off).lua"), 0)
  end
  if button(T("Applica ora", "Apply now"), pad + (bw + 12), by, bw, true) then
    reaper.Main_OnCommand(script_cmd("Thak Skin - applica ora.lua"), 0)
  end
  if button(T("Togli tutto", "Remove all"), pad + (bw + 12) * 2, by, bw) then
    reaper.Main_OnCommand(script_cmd("Thak Skin - togli tutto.lua"), 0)
  end
  if button(T("Aggancia", "Dock"), pad + (bw + 12) * 3, by, bw) then
    local d = gfx.dock(-1)
    gfx.dock(d & 1 == 1 and 0 or 1)
  end
  local ty = by + 40
  local tw2 = math.floor((W - pad * 2 - 12) / 2)
  if button(T("Tema Thak", "Thak theme"), pad, ty, tw2) then reaper.OpenColorThemeFile(theme_path("Thak")) end
  if button(T("Tema Thak Live", "Thak Live theme"), pad + tw2 + 12, ty, tw2) then reaper.OpenColorThemeFile(theme_path("Thak Live")) end

  gfx.setcursor(hover_any and 32649 or 32512)
end

local function loop()
  local down = gfx.mouse_cap & 1 == 1
  clicked = down and not mouse_was_down
  draw()
  mouse_was_down = down
  gfx.update()
  local ch = gfx.getchar()
  if ch == 27 or ch < 0 then
    reaper.SetExtState(core.SECTION, "dock", tostring(gfx.dock(-1)), true)
    gfx.quit()
    return
  end
  reaper.defer(loop)
end

loop()
