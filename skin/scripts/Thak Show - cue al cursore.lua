-- @description Thak Show — fissa la scena attiva sulla timeline (cue)
-- @version 1.0.0
--
-- Al cursore (in riproduzione: adesso) mette un punto quadrato nell'automazione del parametro
-- "Scena" di Thak Show, con la scena scelta nel plugin, e un marker ottone "Luci · <nome>".
-- Un cue già lì viene sostituito. La corsia si mostra da sola. Annullabile con Ctrl+Z.

local PARAM_SCENA = 3   -- slider4 di thak_show.jsfx
local L = dofile(({ reaper.get_action_context() })[2]:match("^(.*[\\/])") .. "thak_skin_lang.lua")
local T = L.T

local function trova_show()
  for i = 0, reaper.CountTracks(0) - 1 do
    local tr = reaper.GetTrack(0, i)
    for k = 0, reaper.TrackFX_GetCount(tr) - 1 do
      local _, n = reaper.TrackFX_GetFXName(tr, k)
      if n:find("Thak Show", 1, true) then return tr, k end
    end
  end
end

local tr, fx = trova_show()
if not tr then
  reaper.MB(T("Nel progetto non c'è Thak Show. Prima: azione «Thak Show - prepara».",
    "There is no Thak Show in this project. First run the action «Thak Show - prepara»."), "Thak Show", 0)
  return
end
local pos = (reaper.GetPlayState() & 1) == 1 and reaper.GetPlayPosition() or reaper.GetCursorPosition()
local scena = math.floor(reaper.TrackFX_GetParam(tr, fx, PARAM_SCENA) + 0.5)

-- nome della scena: il plugin lo pubblica nella memoria condivisa (gmem 38 scena, 39 lunghezza, 40.. lettere)
reaper.gmem_attach("ThakShow")
local nome = T("Scena ", "Scene ") .. scena
if math.floor(reaper.gmem_read(38) + 0.5) == scena then
  local t = {}
  for i = 0, math.floor(reaper.gmem_read(39)) - 1 do t[#t + 1] = string.char(math.floor(reaper.gmem_read(40 + i))) end
  if #t > 0 then nome = table.concat(t) end
end

reaper.Undo_BeginBlock2(0)
local env = reaper.GetFXEnvelope(tr, fx, PARAM_SCENA, true)
-- i punti di un parametro di JSFX sono nel suo valore vero (la scena, 1-32), non normalizzati.
-- Una corsia nuova nasce con un punto a 0 (lineare) col valore di adesso: diventa quadrato anche lui.
for i = 0, reaper.CountEnvelopePoints(env) - 1 do
  local _, t, v, sh = reaper.GetEnvelopePoint(env, i)
  if sh ~= 1 then reaper.SetEnvelopePoint(env, i, t, v, 1, 0, false, true) end
end
reaper.DeleteEnvelopePointRange(env, pos - 0.0005, pos + 0.0005)
reaper.InsertEnvelopePoint(env, pos, scena, 1, 0, false, true)   -- 1 = quadrato: tiene fino al cue dopo
reaper.Envelope_SortPoints(env)
reaper.GetSetEnvelopeInfo_String(env, "VISIBLE", "1", true)
reaper.GetSetEnvelopeInfo_String(env, "SHOWLANE", "1", true)
reaper.GetSetEnvelopeInfo_String(env, "ACTIVE", "1", true)

-- marker in ottone col nome della scena (uno già lì si rinomina). Il prefisso «Luci ·» resta in
-- italiano in ogni lingua: il ponte (bridge.lua) ritrova i cue da lì.
local testo = string.format("Luci · %02d %s", scena, nome)
local colore = reaper.ColorToNative(201, 164, 92) | 0x1000000
local fatto = false
local _, nm, nr = reaper.CountProjectMarkers(0)
for i = 0, nm + nr - 1 do
  local _, rgn, p, _, n, idx = reaper.EnumProjectMarkers(i)
  if not rgn and math.abs(p - pos) < 0.0005 and (n:find("^Luci ·") or n:find("^Lights ·")) then
    reaper.SetProjectMarker3(0, idx, false, p, 0, testo, colore)
    fatto = true
  end
end
if not fatto then reaper.AddProjectMarker2(0, false, pos, 0, testo, -1, colore) end
reaper.TrackList_AdjustWindows(false)
reaper.UpdateArrange()
reaper.Undo_EndBlock2(0, "Thak Show: cue " .. testo, -1)
