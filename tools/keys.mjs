// Valida chiave_reaper: prova TrackFX_AddByName con chiavi di ogni formato sulla traccia selezionata.
// Uso: node tools/keys.mjs [chiave ...]   (senza argomenti usa l'elenco predefinito)
import { send } from "./ipc.mjs";

const DEFAULT = [
  "VST: Dragonfly Room Reverb (Michael Willis)",
  "VST3: Dragonfly Room Reverb (Michael Willis)",
  "VST3: Pro-Q 4 (FabFilter)",
  "JS: Channel Mapper-Downmixer (Cockos)",
  "JS: utility/chanmix2",
  "VST: ReaEQ (Cockos)",
  "ReaEQ",
  "CLAP: Surge XT Effects (Surge Synth Team)",
  "VST3: Plugin Inesistente (Nessuno)",
];
const keys = process.argv.length > 2 ? process.argv.slice(2) : DEFAULT;

for (const fx of keys) {
  const { resp, ms } = await send("add_fx", { fx, target: "selected" });
  const what = resp.ok
    ? `OK  -> ${resp.data.added.map((a) => a.name).join(" | ")}  [${resp.data.fx_guid}]`
    : `NO  -> ${resp.error}`;
  console.log(`${fx.padEnd(48)} ${ms.toFixed(0).padStart(4)} ms  ${what}`);
}
