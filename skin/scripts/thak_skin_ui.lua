-- Thak Skin — pezzi comuni delle finestre (stile Thak, campo di testo, tastiera, fuoco).
-- Uso: local ui = dofile(dir .. "thak_skin_ui.lua")
--
-- Le finestre sono immediate (gfx): ogni giro si ridisegna tutto. Ogni elemento che si può
-- usare chiama ui.focusable(id, x, y, w, h): così Tab / Maiusc+Tab passano da uno all'altro,
-- Invio o Spazio lo attivano e l'anello del fuoco si vede. Il campo di testo sostituisce il
-- dialogo di Windows (GetUserInputs), bianco e fuori tema.

local ui = {}

-- lingua dei testi (italiano se REAPER è in italiano, altrimenti inglese)
local L = dofile((debug.getinfo(1, "S").source:match("^@?(.*[\\/])") or "") .. "thak_skin_lang.lua")
ui.T = L.T

-- ------------------------------------------------------------------ colori (THAK-LIBRARY_design.md §2)
ui.C = {
  void = "#080506", hull = "#110A0B", plate = "#1B0F11", plateHi = "#24131A", line = "#301719", lineHi = "#5E2026",
  bone = "#F0E6DC", ash = "#B8A399", dust = "#9A817A", signal = "#E3122D", signalHi = "#FF4152", nebula = "#C9A45C",
  field = "#0D0809", focus = "#E6BA62",
}
local C = ui.C

function ui.hex2rgb(h)
  h = h:gsub("#", "")
  return tonumber(h:sub(1, 2), 16), tonumber(h:sub(3, 4), 16), tonumber(h:sub(5, 6), 16)
end

function ui.col(h, a)
  local r, g, b = ui.hex2rgb(h)
  gfx.set(r / 255, g / 255, b / 255, a or 1)
end
local col = ui.col

-- 1 titolo, 2 etichette grandi, 3 testo, 4 testo piccolo, 5 pulsanti, 6 campo di testo,
-- 7 nomi in maiuscolo (come le targhette della skin)
-- Nomi GDI dei font di Thak (quelli installati da skin/tools/install.py): "Big Shoulders Display Thin"
-- in grassetto = Display 700, "Big Shoulders Text Thin Medium" = Text 500. Senza i font: Segoe UI.
local DISPLAY, TEXT, TEXT_B = "Big Shoulders Display Thin", "Big Shoulders Text Thin Medium", "Big Shoulders Text Thin"
local function setf(i, face, size, flags, fallback, fsize)
  gfx.setfont(i, face, size, flags)
  if gfx.getfont and select(2, gfx.getfont()) ~= face then gfx.setfont(i, fallback, fsize, flags) end
end
function ui.fonts(scale)
  local s = scale or 1
  local function z(n) return math.floor(n * s + 0.5) end
  -- titolo: Grenze Gotisch se c'è; altrimenti il Display di Thak, in maiuscolo (ui.title)
  gfx.setfont(1, "Grenze Gotisch", z(32), string.byte("b"))
  ui.gothic = not gfx.getfont or select(2, gfx.getfont()) == "Grenze Gotisch"
  if not ui.gothic then setf(1, DISPLAY, z(36), string.byte("b"), "Segoe UI", z(24)) end
  -- nomi: il Text in grassetto (il Display in minuscolo prende alcune lettere da un altro font)
  setf(2, TEXT_B, z(28), string.byte("b"), "Segoe UI", z(19))
  setf(3, TEXT, z(23), 0, "Segoe UI", z(15))
  setf(4, TEXT, z(21), 0, "Segoe UI", z(13))
  setf(5, DISPLAY, z(21), string.byte("b"), "Segoe UI", z(14))
  setf(6, TEXT_B, z(31), string.byte("b"), "Segoe UI", z(19))
  setf(7, DISPLAY, z(27), string.byte("b"), "Segoe UI", z(18))
end

-- rettangolo con il taglio Thak: in alto a sinistra e in basso a destra
function ui.cut_rect(x, y, w, h, c, fill)
  local pts = { x + c, y, x + w, y, x + w, y + h - c, x + w - c, y + h, x, y + h, x, y + c }
  if fill then
    gfx.rect(x + c, y, w - c, h - c, 1)
    gfx.rect(x, y + c, w - c, h - c, 1)
    gfx.triangle(x, y + c, x + c, y, x + c, y + c)
    gfx.triangle(x + w - c, y + h, x + w, y + h - c, x + w - c, y + h - c)
  else
    for i = 1, #pts, 2 do
      local j = (i + 1) % #pts + 1
      gfx.line(pts[i], pts[i + 1], pts[j], pts[j + 1])
    end
  end
end
local cut_rect = ui.cut_rect

-- colore schiarito (t > 0) o scurito (t < 0), a tinta piena
function ui.shade(h, t)
  local r, g, b = ui.hex2rgb(h)
  local function f(v) if t >= 0 then return v + (255 - v) * t end return v * (1 + t) end
  return string.format("#%02X%02X%02X", math.floor(f(r) + 0.5), math.floor(f(g) + 0.5), math.floor(f(b) + 0.5))
end

-- Targhetta in rilievo come i pulsanti della skin: ombra netta sotto, faccia in due fasce
-- piene (alta più chiara, bassa più scura: nessun gradiente), filo di luce in alto, filo scuro
-- in basso, telaio. state: nil riposo, "hover", "down" (premuta: scende di 1 px, senza ombra).
function ui.plate3d(x, y, w, h, c, face, rim, state)
  local down = state == "down"
  if down then y = y + 1 else
    col("#000000", 0.85); cut_rect(x + 1, y + 3, w, h, c, true)        -- ombra
  end
  local hi = state == "hover" and 0.10 or 0
  col(ui.shade(face, down and -0.25 or (-0.18 + hi))); cut_rect(x, y, w, h, c, true) -- fascia bassa
  local th = math.floor(h * 0.48)
  col(ui.shade(face, down and -0.12 or (0.06 + hi)))                  -- fascia alta
  gfx.rect(x + c, y, w - c, th, 1); gfx.rect(x, y + c, w, th - c, 1)
  gfx.triangle(x, y + c, x + c, y, x + c, y + c)
  if not down then
    col("#FFFFFF", 0.22); gfx.line(x + c + 1, y + 1, x + w - 2, y + 1)  -- filo di luce
    col("#FFFFFF", 0.10); gfx.line(x + 1, y + c + 1, x + 1, y + h - 2)
  end
  col("#000000", 0.55); gfx.line(x + 1, y + h - 2, x + w - c - 1, y + h - 2) -- filo scuro
  col(rim); cut_rect(x, y, w, h, c, false)
  return y
end

-- titolo della finestra nello stile di Thak
function ui.title(s, x, y)
  ui.text(ui.gothic and s or s:upper(), x, y, 1, C.bone)
end

function ui.text(s, x, y, font, c, a)
  gfx.setfont(font); col(c, a); gfx.x, gfx.y = x, y; gfx.drawstr(s)
end
function ui.tw(s, font) gfx.setfont(font); return (gfx.measurestr(s)) end

-- ------------------------------------------------------------------ tasti
-- gfx.getchar: codici di REAPER per i tasti speciali ('left' = 0x6C656674 ecc.)
local function k4(s) local n = 0; for i = 1, #s do n = n * 256 + s:byte(i) end; return n end
ui.K = {
  enter = 13, esc = 27, tab = 9, back = 8, space = 32,
  left = k4("left"), right = k4("rght"), up = k4("up"), down = k4("down"),
  home = k4("home"), ["end"] = k4("end"), del = k4("del"), pgup = k4("pgup"), pgdn = k4("pgdn"),
  f2 = k4("f2"),
}
local K = ui.K

function ui.shift() return gfx.mouse_cap & 8 == 8 end
function ui.ctrl() return gfx.mouse_cap & 4 == 4 end

-- ------------------------------------------------------------------ giro della finestra
-- ui.frame_begin() all'inizio di ogni disegno, ui.frame_end() alla fine.
ui.clicked, ui.dbl, ui.hover_any = false, false, false
ui.key = 0          -- tasto di questo giro (0 se nessuno o se l'ha preso il campo di testo)
local mouse_was_down, last_click = false, 0
local order, focus_id, focus_rect = {}, nil, nil
local front_n, front_mode = 0, false
local prompt = nil  -- finestra di inserimento aperta (vedi ui.prompt_open)
ui.keyboard = false -- vero dopo il primo Tab: da lì si disegna l'anello del fuoco

function ui.frame_begin(ch)
  local down = gfx.mouse_cap & 1 == 1
  ui.clicked = down and not mouse_was_down
  ui.dbl = false
  if ui.clicked then
    local t = reaper.time_precise()
    ui.dbl = t - last_click < 0.35
    last_click = t
    ui.keyboard = false
  end
  mouse_was_down = down
  ui.key = ch or 0
  ui.hover_any = false
  order = {}
  front_n, front_mode = 0, false
  focus_rect = nil
  ui.activated = nil
end

-- il clic che ha chiuso un menu o un dialogo non vale qui
function ui.swallow_click() mouse_was_down = true; ui.clicked = false end

function ui.hit(x, y, w, h)
  if ui.blocked then return false end
  return gfx.mouse_x >= x and gfx.mouse_x < x + w and gfx.mouse_y >= y and gfx.mouse_y < y + h
end

-- registra un elemento che si può raggiungere con Tab; ritorna vero se va attivato da tastiera
-- ui.front(true): gli elementi registrati da qui vengono prima nell'ordine di Tab (es. l'intestazione,
-- disegnata dopo la lista perché le stia sopra)
function ui.front(on) front_mode = on end

function ui.focusable(id, x, y, w, h)
  if front_mode then front_n = front_n + 1; table.insert(order, front_n, id)
  else order[#order + 1] = id end
  if id == focus_id then
    focus_rect = { x, y, w, h }
    if ui.key == K.enter or ui.key == K.space then ui.key = 0; return true end
  end
  return false
end

function ui.focused(id) return focus_id == id end
function ui.set_focus(id) focus_id = id end
function ui.focus_rect() return focus_rect end

function ui.frame_end()
  -- Tab / Maiusc+Tab, frecce su e giù: il fuoco passa all'elemento dopo o prima
  local step = 0
  if ui.key == K.tab then step = ui.shift() and -1 or 1
  elseif ui.key == K.down then step = 1
  elseif ui.key == K.up then step = -1 end
  if step ~= 0 and #order > 0 then
    ui.keyboard = true
    local idx = 0
    for i, id in ipairs(order) do if id == focus_id then idx = i end end
    if idx == 0 then idx = step > 0 and 1 or #order
    else idx = (idx - 1 + step) % #order + 1 end
    focus_id = order[idx]
    ui.key = 0
  end
  if focus_rect and ui.keyboard and not prompt then
    local x, y, w, h = table.unpack(focus_rect)
    col(C.focus); cut_rect(x - 3, y - 3, w + 6, h + 6, 6, false)
    cut_rect(x - 4, y - 4, w + 8, h + 8, 7, false)
  end
  gfx.setcursor(ui.hover_any and 32649 or 32512)
end

-- ------------------------------------------------------------------ pulsante
-- kind: "primary" (cremisi pieno) | "active" (scelto) | nil (piastra)
function ui.button(id, label, x, y, w, kind, hitfn, h)
  h = h or 32
  local hov = (hitfn or ui.hit)(x, y, w, h)
  if hov then ui.hover_any = true end
  local key = ui.focusable(id, x, y, w, h)
  local foc = ui.focused(id) and ui.keyboard
  local state = (hov and gfx.mouse_cap & 1 == 1) and "down" or ((hov or foc) and "hover" or nil)
  if kind then
    y = ui.plate3d(x, y, w, h, 6, kind == "active" and C.lineHi or C.signal, kind == "active" and C.lineHi or C.signalHi, state)
  else
    y = ui.plate3d(x, y, w, h, 6, "#2A171B", (hov or foc) and C.lineHi or C.line, state)
  end
  local s = label:upper()
  gfx.setfont(5); local sw, sh = gfx.measurestr(s)
  col(kind and C.bone or ((hov or foc) and C.bone or C.ash))
  gfx.x, gfx.y = x + (w - sw) / 2, y + (h - sh) / 2; gfx.drawstr(s)
  return (hov and ui.clicked) or key
end

-- ------------------------------------------------------------------ campo di testo
-- Un campo è una tabella: ui.field_new("testo") -> { chars = {...}, cur = n, all = true }
-- Le lettere sono UTF-8 (nomi con accenti): si lavora per carattere, non per byte.
local function split_utf8(s)
  local t = {}
  for _, c in utf8.codes(s or "") do t[#t + 1] = utf8.char(c) end
  return t
end

function ui.field_new(s)
  local f = { chars = split_utf8(s), all = true }
  f.cur = #f.chars
  return f
end

function ui.field_text(f) return table.concat(f.chars) end

local function clip_get()
  if reaper.CF_GetClipboard then return reaper.CF_GetClipboard() end
  return nil
end

-- Gestisce un tasto; ritorna "ok", "annulla", "tab", "shifttab" o nil.
function ui.field_key(f, ch)
  if ch == 0 then return nil end
  local n = #f.chars
  local function del_all() f.chars = {}; f.cur = 0; f.all = false end
  if ch == K.enter then return "ok" end
  if ch == K.esc then return "annulla" end
  if ch == K.tab then return ui.shift() and "shifttab" or "tab" end
  if ch == 1 then f.all = true; f.cur = n; return nil end                -- Ctrl+A
  if ch == 3 then                                                          -- Ctrl+C
    if reaper.CF_SetClipboard then reaper.CF_SetClipboard(ui.field_text(f)) end
    return nil
  end
  if ch == 22 then                                                         -- Ctrl+V
    local s = clip_get()
    if s then
      if f.all then del_all() end
      for _, c in ipairs(split_utf8(s:gsub("[\r\n\t]", " "))) do table.insert(f.chars, f.cur + 1, c); f.cur = f.cur + 1 end
    end
    return nil
  end
  if ch == K.back then
    if f.all then del_all()
    elseif ui.ctrl() then                                                  -- Ctrl+Backspace: parola
      while f.cur > 0 and f.chars[f.cur] == " " do table.remove(f.chars, f.cur); f.cur = f.cur - 1 end
      while f.cur > 0 and f.chars[f.cur] ~= " " do table.remove(f.chars, f.cur); f.cur = f.cur - 1 end
    elseif f.cur > 0 then table.remove(f.chars, f.cur); f.cur = f.cur - 1 end
    return nil
  end
  if ch == K.del then
    if f.all then del_all() elseif f.cur < n then table.remove(f.chars, f.cur + 1) end
    return nil
  end
  if ch == K.left then
    if f.all then f.cur = 0 elseif f.cur > 0 then f.cur = f.cur - 1 end
    f.all = false; return nil
  end
  if ch == K.right then
    if f.all then f.cur = n elseif f.cur < n then f.cur = f.cur + 1 end
    f.all = false; return nil
  end
  if ch == K.home then f.cur = 0; f.all = false; return nil end
  if ch == K["end"] then f.cur = n; f.all = false; return nil end
  -- carattere: ASCII, oppure 'u'<<24 + codice Unicode
  local cp
  if ch >= 32 and ch < 127 then cp = ch
  elseif ch >= 0x75000000 and ch < 0x76000000 then cp = ch - 0x75000000
  elseif ch >= 160 and ch < 256 then cp = ch end
  if cp and cp >= 32 then
    if f.all then del_all() end
    table.insert(f.chars, f.cur + 1, utf8.char(cp)); f.cur = f.cur + 1
  end
  return nil
end

-- Disegna il campo; clic per mettere il cursore, doppio clic per selezionare tutto.
function ui.field_draw(f, x, y, w, h, placeholder)
  h = h or 44
  local hov = ui.hit(x, y, w, h)
  if hov then ui.hover_any = true end
  col(C.field); cut_rect(x, y, w, h, 8, true)
  col(C.signal); cut_rect(x, y, w, h, 8, false)
  col(C.signal, 0.35); cut_rect(x - 1, y - 1, w + 2, h + 2, 9, false)
  gfx.setfont(6)
  local s = ui.field_text(f)
  local _, th = gfx.measurestr("Hg")
  local tx, ty = x + 14, y + (h - th) / 2
  -- scorrimento orizzontale: il cursore resta sempre visibile
  local before = table.concat(f.chars, "", 1, f.cur)
  local cx = gfx.measurestr(before)
  local inner = w - 28
  f.off = f.off or 0
  if cx - f.off > inner then f.off = cx - inner end
  if cx - f.off < 0 then f.off = cx end
  if hov and ui.clicked then
    if ui.dbl then f.all = true; f.cur = #f.chars
    else
      f.all = false
      local mx = gfx.mouse_x - tx + f.off
      local best, bd = 0, math.abs(mx)
      for i = 1, #f.chars do
        local d = math.abs(gfx.measurestr(table.concat(f.chars, "", 1, i)) - mx)
        if d < bd then best, bd = i, d end
      end
      f.cur = best
    end
  end
  -- testo (tagliato ai bordi: si disegna in un buffer fuori schermo)
  gfx.setimgdim(7, -1, -1); gfx.setimgdim(7, math.floor(inner + 2), math.floor(th + 4))
  local dest = gfx.dest; gfx.dest = 7
  col(C.field); gfx.rect(0, 0, inner + 2, th + 4, 1)
  gfx.setfont(6)
  if s == "" and placeholder then
    col(C.dust); gfx.x, gfx.y = 0, 1; gfx.drawstr(placeholder)
  else
    if f.all and s ~= "" then
      col(C.lineHi); gfx.rect(-f.off, 0, gfx.measurestr(s) + 2, th + 3, 1)
    end
    col(C.bone); gfx.x, gfx.y = -f.off, 1; gfx.drawstr(s)
    -- cursore che lampeggia
    if not f.all and (reaper.time_precise() % 1) < 0.6 then
      col(C.signalHi); gfx.rect(cx - f.off, 0, 2, th + 3, 1)
    end
  end
  gfx.dest = dest
  gfx.blit(7, 1, 0, 0, 0, inner + 2, th + 4, tx, ty - 1, inner + 2, th + 4)
end

-- ------------------------------------------------------------------ finestra di dialogo dentro la finestra
-- ui.prompt_open{ title = "...", label = "...", value = "...", hint = "...", on_ok = function(v) end }
-- Mentre è aperta prende tutti i tasti e i clic; ui.prompt_draw() va chiamata a fine disegno.
function ui.prompt_open(p)
  prompt = p
  prompt.field = ui.field_new(p.value or "")
end
function ui.prompt_active() return prompt ~= nil end

function ui.prompt_draw()
  if not prompt then return end
  local W, H = gfx.w, gfx.h
  col(C.void, 0.82); gfx.rect(0, 0, W, H, 1)
  local w = math.min(560, W - 40)
  local h = 214
  local x, y = math.floor((W - w) / 2), math.floor((H - h) / 2)
  col(C.hull); cut_rect(x, y, w, h, 14, true)
  col(C.lineHi); cut_rect(x, y, w, h, 14, false)
  col(C.signal); gfx.rect(x + 14, y, w - 14, 3, 1)
  ui.text(prompt.title, x + 24, y + 18, 2, C.bone)
  if prompt.label then ui.text(prompt.label:upper(), x + 24, y + 52, 4, C.ash) end
  local res = ui.field_key(prompt.field, ui.key)
  ui.key = 0
  ui.field_draw(prompt.field, x + 24, y + 74, w - 48, 46, prompt.placeholder)
  ui.text(prompt.hint or L.T("Invio per confermare · Esc per annullare", "Enter to confirm · Esc to cancel"), x + 24, y + 130, 4, C.dust)
  local bw = 120
  local ok = ui.button("__prompt_ok", L.T("Conferma", "Confirm"), x + w - 24 - bw, y + h - 52, bw, "primary")
  local no = ui.button("__prompt_no", L.T("Annulla", "Cancel"), x + w - 24 - bw * 2 - 10, y + h - 52, bw)
  if ok then res = "ok" elseif no then res = "annulla" end
  -- clic fuori: non chiude (si perderebbe quello scritto); i clic sotto non arrivano
  if res == "ok" then
    local p = prompt; prompt = nil
    local v = ui.field_text(p.field):match("^%s*(.-)%s*$")
    if p.on_ok then p.on_ok(v) end
  elseif res == "annulla" then
    prompt = nil
  end
end

-- Durante un prompt i widget sotto non devono reagire: si chiama prima di disegnarli.
function ui.block_input_if_prompt()
  if prompt then
    ui.prompt_key = ui.key
    ui.key = 0
    ui.prompt_clicked = ui.clicked
    ui.clicked = false
    ui.blocked = true
    return true
  end
  return false
end
function ui.restore_input_for_prompt()
  ui.blocked = false
  if prompt then
    ui.key = ui.prompt_key or 0
    ui.clicked = ui.prompt_clicked or false
  end
end

return ui
