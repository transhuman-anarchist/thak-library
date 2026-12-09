-- @description Thak Skin — colori delle tracce: gruppi, nomi e parole in una finestra
-- @version 1.3.0
-- @about
--   Ogni gruppo è una scheda: il suo colore, il suo nome (lo scegli tu) e le parole che una
--   traccia deve avere nel nome per prenderlo. Clic sul colore per cambiarlo, sul nome per
--   rinominarlo, sulla × di una parola per toglierla, su "+ parola" per aggiungerne.
--   Con una traccia selezionata, "Usa per questa traccia" le dà il gruppo con un clic.
--   Tutto si fa anche da tastiera: Tab / frecce per spostarsi, Invio o Spazio per usare,
--   Esc per chiudere. I nomi si scrivono in un riquadro
--   dentro la finestra (1.1.0: prima si apriva il dialogo bianco di Windows).

local dir = ({ reaper.get_action_context() })[2]:match("^(.*[\\/])")
local core = dofile(dir .. "thak_skin_core.lua")
local ui = dofile(dir .. "thak_skin_ui.lua")
local C, col, cut_rect, text, tw = ui.C, ui.col, ui.cut_rect, ui.text, ui.tw
local K = ui.K
local T = core.T

-- ------------------------------------------------------------------ stato
local scroll, content_h = 0, 0
local picker = nil              -- id del gruppo con la tavolozza aperta
local HEAD_H, FOOT_H = 168, 52
local want_visible = nil        -- {y, h} del fuoco: la lista scorre per mostrarlo
local status_msg, status_t = nil, 0

local function say(s) status_msg, status_t = s, reaper.time_precise() end

-- nella lista conta solo la parte visibile (sopra e sotto ci sono intestazione e piede)
local function hit_list(x, y, w, h)
  return gfx.mouse_y >= HEAD_H and gfx.mouse_y < gfx.h - FOOT_H and ui.hit(x, y, w, h)
end

-- elemento della lista raggiungibile da tastiera: se ha il fuoco, la lista scorre fin lì
local function list_focusable(id, x, y, w, h)
  local act = ui.focusable(id, x, y, w, h)
  if ui.focused(id) and ui.keyboard then want_visible = { y, h } end
  return act
end

local function split_words(v)
  local list = {}
  for w in (v or ""):gmatch("[^,]+") do
    w = w:match("^%s*(.-)%s*$"):lower()
    if w ~= "" then list[#list + 1] = w end
  end
  return list
end

-- ------------------------------------------------------------------ traccia selezionata
local function sel_track()
  local tr = reaper.GetSelectedTrack(0, 0)
  if not tr then return nil end
  local _, name = reaper.GetSetMediaTrackInfo_String(tr, "P_NAME", "", false)
  local c = math.floor(reaper.GetMediaTrackInfo_Value(tr, "I_CUSTOMCOLOR"))
  local hex
  if c & 0x1000000 ~= 0 then
    local r, g, b = reaper.ColorFromNative(c & 0xFFFFFF)
    hex = string.format("#%02X%02X%02X", r, g, b)
  end
  return { tr = tr, name = name, hex = hex, parola = core.parola_del_nome(name), gruppo = core.categoria(name),
           num = math.floor(reaper.GetMediaTrackInfo_Value(tr, "IP_TRACKNUMBER")) }
end

-- Il colore lo decide di nuovo il motore: se la traccia aveva un colore messo a mano, si toglie.
local function riapplica(tr)
  reaper.Undo_BeginBlock()
  if tr then
    reaper.SetMediaTrackInfo_Value(tr, "I_CUSTOMCOLOR", 0)
    core.ext_set(tr, "col", nil)
  end
  core.apply(0)
  reaper.Undo_EndBlock(T("Thak Skin: colori delle tracce", "Thak Skin: track colours"), -1)
end

local function rinomina(t, after)
  ui.prompt_open {
    title = T("Rinomina la traccia ", "Rename track ") .. t.num, label = T("Nome della traccia", "Track name"), value = t.name,
    placeholder = T("Nome della traccia", "Track name"),
    on_ok = function(v)
      reaper.GetSetMediaTrackInfo_String(t.tr, "P_NAME", v, true)
      riapplica(t.tr)
      say(T("Traccia rinominata: ", "Track renamed: ") .. (v ~= "" and v or T("(senza nome)", "(no name)")))
      if after then after(v) end
    end,
  }
end

local function usa_gruppo(t, g)
  local function assegna(tt)
    if not tt or tt.parola == "" then return end
    core.scegli_nome(tt.parola, g and g.id or "nessuno")
    riapplica(tt.tr)
    say("«" .. tt.name .. T("» ora è nel gruppo ", "» is now in group ") .. (g and g.nome or T("nessuno", "none")))
  end
  if t.parola == "" then
    rinomina(t, function() assegna(sel_track()) end) -- senza nome non c'è una parola da ricordare
  else
    assegna(t)
  end
end

-- ------------------------------------------------------------------ finestra
local W, H = 900, 800
gfx.init("Thak Skin — colori delle tracce", W, H, tonumber(reaper.GetExtState(core.SECTION, "dock_colori")) or 0)
ui.fonts()

-- Una parola come testo (non più un bottoncino): al passaggio del mouse o col fuoco diventa
-- cremisi e mostra la × che la toglie. Ritorna larghezza, vero se va tolta.
local function word(id, label, x, y)
  local lw = tw(label, 3)
  local w, h = lw + 6 + tw("×", 3), 30 -- con la × (si vede solo al passaggio)
  local hov = hit_list(x - 4, y, w + 8, h)
  local foc = ui.focused(id) and ui.keyboard
  local act = list_focusable(id, x - 4, y, w + 8, h)
  if hov or foc then
    ui.hover_any = ui.hover_any or hov
    col(C.plateHi); gfx.rect(x - 4, y + 2, w + 8, h - 4, 1)
    text(label, x, y + 2, 3, C.signalHi)
    local xhov = hov and gfx.mouse_x >= x + lw
    text("×", x + lw + 6, y + 2, 3, xhov and C.bone or C.signal)
    return lw, (xhov and ui.clicked) or act or (foc and ui.key == K.del), true
  end
  text(label, x, y + 2, 3, C.bone)
  return lw, false
end

local GAP = 30 -- spazio fra le parole (col puntino in mezzo, o la × al passaggio)

-- separatore fra le parole
local function dot(x, y) col(C.dust); gfx.rect(x, y + 16, 3, 3, 1) end

-- targhetta piccola in stile skin (come "+ parola"): contorno, lettere Display maiuscole
local function ghost(id, label, x, y)
  local s = label:upper()
  local w, h = tw(s, 5) + 24, 28
  local hov = hit_list(x, y, w, h)
  local foc = ui.focused(id) and ui.keyboard
  if hov then ui.hover_any = true end
  local act = list_focusable(id, x, y, w, h)
  y = ui.plate3d(x, y, w, h, 5, "#22131A", (hov or foc) and C.signal or C.lineHi,
    (hov and gfx.mouse_cap & 1 == 1) and "down" or ((hov or foc) and "hover" or nil))
  local _, sh = gfx.measurestr(s)
  text(s, x + 12, y + (h - sh) / 2, 5, (hov or foc) and C.bone or C.ash)
  return w, (hov and ui.clicked) or act
end

-- Un gruppo è una riga come una traccia della skin: filo di colore a sinistra, numero in ottone,
-- nome in maiuscolo, parole sotto. Il gruppo della traccia selezionata si accende in cremisi.
local function card(g, idx, x, y, w, t)
  local words = core.parole(g)
  local left = x + 62
  local max_x = x + w - 18
  -- disposizione delle parole (a capo quando non ci stanno)
  local pos, cx, cy = {}, left, y + 50
  for i, wd in ipairs(words) do
    local cw = tw(wd, 3)
    if cx + cw > max_x and cx > left then cx = left; cy = cy + 32 end
    pos[i] = { cx, cy }
    cx = cx + cw + GAP
  end
  local add_w = tw(T("+ PAROLA", "+ WORD"), 5) + 24
  if cx + add_w > max_x then cx = left; cy = cy + 32 end
  local add_pos = { cx, cy + 1 }
  local h = cy + 30 + 14 - y
  if picker == g.id then h = h + 50 end

  local assegnata = t and t.gruppo and t.gruppo.id == g.id
  -- pannello in rilievo: due fasce piene e ben separate (intestazione / parole)
  col("#000000", 0.8); cut_rect(x + 2, y + 4, w, h, 10, true)
  col(assegnata and "#1E0B0E" or C.hull); cut_rect(x, y, w, h, 10, true)
  col(assegnata and "#2A0F14" or C.plate); gfx.rect(x + 10, y, w - 10, 44, 1); gfx.rect(x, y + 10, w, 34, 1)
  gfx.triangle(x, y + 10, x + 10, y, x + 10, y + 10)
  col("#000000", 0.6); gfx.line(x + 1, y + 44, x + w - 2, y + 44)
  col("#FFFFFF", 0.06); gfx.line(x + 1, y + 45, x + w - 2, y + 45)
  col("#FFFFFF", 0.16); gfx.line(x + 11, y + 1, x + w - 2, y + 1)
  col(assegnata and C.signal or C.line); cut_rect(x, y, w, h, 10, false)
  col(g.col); gfx.rect(x + 1, y + 10, 5, h - 20, 1) -- filo del colore, come le tracce

  -- colore (clic o Invio: tavolozza)
  local sx, sy = x + 20, y + 14
  local sid = g.id .. ":colore"
  local shov = hit_list(sx, sy, 28, 28)
  local sfoc = ui.focused(sid) and ui.keyboard
  if shov then ui.hover_any = true end
  local sact = list_focusable(sid, sx, sy, 28, 28)
  ui.plate3d(sx, sy, 28, 28, 6, g.col, (shov or sfoc) and C.bone or "#000000",
    (shov and gfx.mouse_cap & 1 == 1) and "down" or ((shov or sfoc) and "hover" or nil))
  text(string.format("%02d", idx), sx + 3, sy + 32, 4, C.nebula)
  if (shov and ui.clicked) or sact then picker = picker == g.id and nil or g.id end

  -- nome (clic o Invio: rinomina il gruppo)
  local nid = g.id .. ":nome"
  local nome = g.nome:upper()
  local nw = tw(nome, 7)
  local nhov = hit_list(left - 4, y + 10, nw + 8, 34)
  local nfoc = ui.focused(nid) and ui.keyboard
  if nhov then ui.hover_any = true end
  local nact = list_focusable(nid, left - 4, y + 10, nw + 8, 34)
  text(nome, left, y + 12, 7, (nhov or nfoc) and C.signalHi or C.bone)
  if nhov or nfoc then text(T("rinomina", "rename"), left + nw + 14, y + 18, 4, C.ash) end
  if (nhov and ui.clicked) or nact then
    ui.prompt_open {
      title = T("Nome del gruppo", "Group name"), label = T("Come si chiama questo gruppo", "What this group is called"), value = g.nome,
      on_ok = function(v) if v ~= "" then core.set_nome_gruppo(g, v); say(T("Gruppo rinominato: ", "Group renamed: ") .. v) end end,
    }
  end

  -- a destra: usa per la traccia selezionata (acceso = è il suo gruppo), togli il gruppo
  local bx = x + w - 18 - 30
  if t then
    local label = assegnata and T("Gruppo della traccia", "Track's group") or T("Usa per la traccia", "Use for the track")
    local uw = tw(label:upper(), 5) + 28
    if ui.button(g.id .. ":usa", label, bx - uw - 8, y + 12, uw, assegnata and "primary" or nil, hit_list, 30)
      and not assegnata then
      usa_gruppo(t, g)
    end
    if ui.focused(g.id .. ":usa") and ui.keyboard then want_visible = { y, 44 } end
  end
  local xid = g.id .. ":togli"
  local xhov = hit_list(bx, y + 12, 30, 30)
  local xfoc = ui.focused(xid) and ui.keyboard
  if xhov then ui.hover_any = true end
  local xact = list_focusable(xid, bx, y + 12, 30, 30)
  ui.plate3d(bx, y + 12, 30, 30, 6, "#2A171B", (xhov or xfoc) and C.signal or C.line,
    (xhov and gfx.mouse_cap & 1 == 1) and "down" or ((xhov or xfoc) and "hover" or nil))
  gfx.setfont(3); local xw, xh = gfx.measurestr("×")
  text("×", bx + (30 - xw) / 2, y + 12 + (30 - xh) / 2, 3, (xhov or xfoc) and C.signalHi or C.ash)
  if (xhov and ui.clicked) or xact then
    if reaper.MB(T("Togliere il gruppo «", "Remove the group «") .. g.nome .. T("»? Le tracce con quelle parole non prenderanno più il suo colore.", "»? Tracks with those words will no longer take its colour."),
      "Thak Skin", 4) == 6 then
      core.togli_gruppo(g); riapplica(); say(T("Gruppo tolto: ", "Group removed: ") .. g.nome)
    end
    ui.swallow_click()
  end

  -- parole
  for i, wd in ipairs(words) do
    local ww, del, open = word(g.id .. ":parola:" .. wd, wd, pos[i][1], pos[i][2])
    local nx = pos[i + 1] or (i == #words and add_pos) or nil
    if nx and nx[2] == pos[i][2] and not open then dot(pos[i][1] + ww + math.floor(GAP / 2) - 1, pos[i][2]) end
    if del then
      local list = {}
      for j, x2 in ipairs(words) do if j ~= i then list[#list + 1] = x2 end end
      core.set_parole(g, list); riapplica(); say(T("Parola tolta: ", "Word removed: ") .. wd)
    end
  end
  if #words == 0 then text(T("nessuna parola", "no words"), left, add_pos[2] + 1, 3, C.dust) end
  local _, add = ghost(g.id .. ":aggiungi", T("+ parola", "+ word"), #words == 0 and left + tw(T("nessuna parola", "no words"), 3) + 18 or add_pos[1], add_pos[2])
  if add then
    ui.prompt_open {
      title = T("Parole per «", "Words for «") .. g.nome .. "»", label = T("Anche più di una, separate da virgola", "One or more, comma-separated"),
      placeholder = T("es. kick, cassa, bd", "e.g. kick, bd, bass drum"),
      on_ok = function(v)
        if v == "" then return end
        local list = {}
        for _, x2 in ipairs(words) do list[#list + 1] = x2 end
        for _, x2 in ipairs(split_words(v)) do list[#list + 1] = x2 end
        core.set_parole(g, list); riapplica(); say(T("Parole aggiunte a ", "Words added to ") .. g.nome)
      end,
    }
  end

  -- tavolozza aperta
  if picker == g.id then
    local py = cy + 30 + 12
    for i, hex in ipairs(core.TAVOLOZZA) do
      local px = left + (i - 1) * 34
      local pid = g.id .. ":tinta:" .. i
      local ph = hit_list(px, py, 28, 28)
      local pf = ui.focused(pid) and ui.keyboard
      if ph then ui.hover_any = true end
      local pact = list_focusable(pid, px, py, 28, 28)
      ui.plate3d(px, py, 28, 28, 6, hex, "#000000", ph and gfx.mouse_cap & 1 == 1 and "down" or ((ph or pf) and "hover" or nil))
      if hex:upper() == g.col:upper() then col(C.bone); cut_rect(px - 3, py - 3, 34, 34, 7, false)
      elseif ph or pf then col(C.ash); cut_rect(px - 3, py - 3, 34, 34, 7, false) end
      if (ph and ui.clicked) or pact then
        core.set_colore_gruppo(g, hex); picker = nil; riapplica(); say(T("Nuovo colore per ", "New colour for ") .. g.nome)
        ui.set_focus(sid)
      end
    end
  end
  return h
end

local function draw()
  W, H = gfx.w, gfx.h
  local pad = 26
  local t = sel_track()
  local gruppi = core.gruppi()
  want_visible = nil

  col(C.void); gfx.rect(0, 0, W, H, 1)
  ui.block_input_if_prompt()

  -- ---------------------------------------------------------- lista (sotto, poi coperta da testa e piede)
  local y = HEAD_H + 10 - scroll
  for i, g in ipairs(gruppi) do
    y = y + card(g, i, pad, y, W - pad * 2, t) + 8
  end
  if ui.button("nuovo", T("+ Nuovo gruppo", "+ New group"), pad, y + 4, 220, "primary", hit_list, 36) then
    ui.prompt_open {
      title = T("Nuovo gruppo", "New group"), label = T("Nome del gruppo", "Group name"), placeholder = T("es. Fiati", "e.g. Brass"),
      on_ok = function(nome)
        if nome == "" then return end
        local id = core.nuovo_gruppo(nome, core.TAVOLOZZA[(#gruppi % #core.TAVOLOZZA) + 1])
        riapplica()
        ui.prompt_open {
          title = T("Parole per «", "Words for «") .. nome .. "»", label = T("Parole nel nome delle tracce, separate da virgola", "Words in track names, comma-separated"),
          value = nome:lower(),
          on_ok = function(parole)
            if parole ~= "" then core.set_parole(core.categoria_per_id(id), split_words(parole)) end
            riapplica(); say(T("Gruppo creato: ", "Group created: ") .. nome)
          end,
        }
      end,
    }
  end
  if ui.focused("nuovo") and ui.keyboard then want_visible = { y + 4, 36 } end
  y = y + 58

  -- nomi scelti traccia per traccia
  local scelti = core.nomi_scelti()
  if #scelti > 0 then
    text(T("NOMI SCELTI PER UNA TRACCIA", "NAMES CHOSEN FOR A TRACK"), pad, y + 6, 5, C.ash)
    y = y + 34
    local cx = pad
    for _, s in ipairs(scelti) do
      local g = core.categoria_per_id(s[2])
      local label = s[1] .. "  →  " .. (s[2] == "nessuno" and T("nessun colore", "no colour") or (g and g.nome or s[2]))
      local cw = tw(label, 3)
      if cx + cw > W - pad then cx = pad; y = y + 32 end
      local _, del = word("scelto:" .. s[1], label, cx, y)
      if del then core.scegli_nome(s[1], nil); riapplica(); say(T("Tolto il nome scelto: ", "Chosen name removed: ") .. s[1]) end
      cx = cx + cw + GAP
    end
    y = y + 40
  end
  content_h = y + scroll - HEAD_H + 10

  -- ---------------------------------------------------------- intestazione (prima nell'ordine di Tab)
  ui.front(true)
  col(C.void); gfx.rect(0, 0, W, HEAD_H, 1)
  col(C.hull); gfx.rect(0, 0, W, 78, 1)                      -- fascia del titolo, piena
  col("#000000", 0.7); gfx.line(0, 78, W, 78)
  col("#FFFFFF", 0.06); gfx.line(0, 79, W, 79)
  col(C.signal); gfx.rect(0, 0, W, 3, 1)
  ui.title(T("colori delle tracce", "track colours"), pad, 12)
  text(T("Una traccia prende il colore del primo gruppo che trova nel suo nome.", "A track takes the colour of the first group found in its name."), pad, 54, 3, C.ash)
  if ui.button("ripristina", T("Ripristina", "Reset"), W - pad - 140, 18, 140) then
    if reaper.MB(T("Rimettere nomi, colori e parole come all'inizio? Si perdono anche i gruppi nuovi e i nomi scelti.", "Restore names, colours and words to the defaults? New groups and chosen names are lost too."),
      "Thak Skin", 4) == 6 then
      core.ripristina_gruppi(); riapplica(); say(T("Gruppi ripristinati", "Groups restored"))
    end
    ui.swallow_click()
  end

  -- traccia selezionata: una riga come nel pannello delle tracce (filo di colore, numero in ottone)
  local ty = 88
  ui.plate3d(pad, ty, W - pad * 2, 62, 10, C.plate, t and C.lineHi or C.line)
  col(t and C.lineHi or C.line); cut_rect(pad, ty, W - pad * 2, 62, 10, false)
  if t then
    col(t.hex or C.line); gfx.rect(pad + 1, ty + 10, 5, 42, 1)
    text(T("TRACCIA ", "TRACK ") .. t.num, pad + 20, ty + 7, 5, C.nebula)
    text(t.name ~= "" and t.name or T("(senza nome)", "(no name)"), pad + 20, ty + 26, 2, t.name ~= "" and C.bone or C.ash)
    local bw = 140
    local rx = W - pad - 14 - bw
    local stato = t.gruppo and t.gruppo.nome:upper() or T("NESSUN GRUPPO", "NO GROUP")
    local sw = tw(stato, 7)
    local gx = rx - sw - 22
    text(stato, gx, ty + 16, 7, t.gruppo and C.bone or C.dust)
    if t.gruppo then col(t.gruppo.col); cut_rect(gx - 26, ty + 22, 16, 16, 4, true) end
    if ui.button("rinomina_traccia", T("Rinomina", "Rename"), rx, ty + 15, bw, nil, nil, 32) or (ui.key == K.f2) then
      ui.key = 0; rinomina(t)
    end
  else
    text(T("Seleziona una traccia in REAPER: qui potrai darle un gruppo con un clic.", "Select a track in REAPER: here you can give it a group with one click."), pad + 20, ty + 18, 3, C.ash)
  end

  ui.front(false)

  -- ---------------------------------------------------------- piede
  local fy = H - FOOT_H
  col(C.hull); gfx.rect(0, fy, W, FOOT_H, 1)
  col("#FFFFFF", 0.08); gfx.line(0, fy, W, fy)
  col("#000000", 0.7); gfx.line(0, fy - 1, W, fy - 1)
  local msg = T("Tab o frecce: spostati  ·  Invio: usa  ·  Canc: togli una parola  ·  Esc: chiudi", "Tab or arrows: move  ·  Enter: use  ·  Del: remove a word  ·  Esc: close")
  local mcol = C.ash
  if status_msg and reaper.time_precise() - status_t < 4 then msg, mcol = status_msg, C.nebula end
  text(msg, pad, fy + 15, 4, mcol)
  local dw = 120
  if ui.button("dock", gfx.dock(-1) & 1 == 1 and T("Sgancia", "Undock") or T("Aggancia", "Dock"), W - pad - dw, fy + 9, dw) then
    local d = gfx.dock(-1); gfx.dock(d & 1 == 1 and 0 or 1)
  end

  -- barra di scorrimento
  local view = H - FOOT_H - HEAD_H
  if content_h > view then
    local bh = math.max(30, view * view / content_h)
    local by = HEAD_H + (view - bh) * (scroll / (content_h - view))
    col(C.lineHi, 0.9); gfx.rect(W - 9, by, 5, bh, 1)
  end

  ui.restore_input_for_prompt()
  ui.prompt_draw()
end

local function loop()
  local ch = gfx.getchar()
  if ch < 0 or (ch == K.esc and not ui.prompt_active()) then
    reaper.SetExtState(core.SECTION, "dock_colori", tostring(gfx.dock(-1)), true)
    gfx.quit()
    return
  end
  ui.frame_begin(ch)
  if gfx.mouse_wheel ~= 0 then
    scroll = scroll - gfx.mouse_wheel / 2
    gfx.mouse_wheel = 0
  end
  if not ui.prompt_active() then
    if ch == K.pgdn then scroll = scroll + (gfx.h - HEAD_H - FOOT_H) * 0.8; ui.key = 0 end
    if ch == K.pgup then scroll = scroll - (gfx.h - HEAD_H - FOOT_H) * 0.8; ui.key = 0 end
  end
  draw()
  ui.frame_end()
  -- il fuoco da tastiera resta in vista: la lista scorre fin lì (dal giro dopo)
  local view = gfx.h - FOOT_H - HEAD_H
  if want_visible then
    local fy, fh = want_visible[1], want_visible[2]
    if fy < HEAD_H + 8 then scroll = scroll - (HEAD_H + 8 - fy)
    elseif fy + fh > gfx.h - FOOT_H - 8 then scroll = scroll + (fy + fh - (gfx.h - FOOT_H - 8)) end
  end
  scroll = math.max(0, math.min(scroll, math.max(0, content_h - view)))
  gfx.update()
  reaper.defer(loop)
end

loop()
