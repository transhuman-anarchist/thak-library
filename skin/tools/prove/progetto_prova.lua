-- Thak Skin — progetto di prova (da lanciare in REAPER, non salvare).
-- Uso: "C:\Program Files\REAPER (x64)\reaper.exe" skin\tools\prove\progetto_prova.lua
--      (con REAPER già aperto lo esegue nell'istanza aperta; con -new prima apre un progetto vuoto)
-- Crea cartelle, sottocartelle, tracce isolate, item audio e MIDI, un segno di preset di tono,
-- carica il tema Thak e applica i colori e gli spazi automatici.
-- L'audio di prova si genera con: python skin/tools/prove/genera_wav.py  (scrive prova.wav qui accanto)

local here = ({ reaper.get_action_context() })[2]:match("^(.*[\\/])")
local res = reaper.GetResourcePath()
local wav = here .. "prova.wav"

reaper.OpenColorThemeFile(res .. "/ColorThemes/Thak.ReaperThemeZip")

local spec = {
  { "Drums", 1 }, { "Kick", 0 }, { "Snare", 0 }, { "OH L", 0 }, { "Room", -1 },
  { "Bass DI", 0 },
  { "Guitars", 1 }, { "Gtr Rhythm L", 0 }, { "Gtr Rhythm R", 0 }, { "Lead", 1 }, { "Gtr Solo", 0 }, { "Gtr Solo dbl", -2 },
  { "Vocals", 1 }, { "Lead Vox", 0 }, { "BV 1", 0 }, { "BV 2", -1 },
  { "Synth Pad", 0 }, { "Reverb Bus", 0 }, { "Click", 0 }, { "Traccia senza nome", 0 },
}
local base = reaper.CountTracks(0)
reaper.PreventUIRefresh(1)
for i, s in ipairs(spec) do
  reaper.InsertTrackAtIndex(base + i - 1, true)
  local tr = reaper.GetTrack(0, base + i - 1)
  reaper.GetSetMediaTrackInfo_String(tr, "P_NAME", s[1], true)
  reaper.SetMediaTrackInfo_Value(tr, "I_FOLDERDEPTH", s[2])
end
local f = io.open(wav, "rb")
if f then
  f:close()
  for _, idx in ipairs({ 1, 2, 5, 7, 13 }) do
    reaper.SetOnlyTrackSelected(reaper.GetTrack(0, base + idx))
    reaper.SetEditCurPos(idx % 3 * 2, false, false)
    reaper.InsertMedia(wav, 0)
  end
end
local it = reaper.CreateNewMIDIItemInProj(reaper.GetTrack(0, base + 16), 1, 7)
local tk = reaper.GetActiveTake(it)
for n = 0, 11 do reaper.MIDI_InsertNote(tk, false, false, n * 960, n * 960 + 700, 0, 48 + (n * 5) % 24, 100, true) end
reaper.MIDI_Sort(tk)
-- segno Thak: preset di tono sulla chitarra ritmica L (numero in ottone)
reaper.GetSetMediaTrackInfo_String(reaper.GetTrack(0, base + 7), "P_EXT:thak_tone", "Prova", true)
reaper.PreventUIRefresh(-1)

local core = dofile(res .. "/Scripts/thak-skin/thak_skin_core.lua")
core.apply(0)
core.apply_marks(0)
reaper.TrackList_AdjustWindows(false)
reaper.UpdateArrange()
