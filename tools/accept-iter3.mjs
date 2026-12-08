// Accettazione dell'iterazione 3: 20 caricamenti di fila su tracce diverse senza errori,
// ognuno annullabile con un solo Ctrl+Z (azione 40029, Edit: Undo).
// Va eseguito su un progetto VUOTO di prova: crea 20 tracce e poi le annulla tutte.
import { send } from "./ipc.mjs";

const KEYS = [
  "VST2: ReaEQ (Cockos)", "VST2: ReaComp (Cockos)", "VST2: ReaDelay (Cockos)", "VST2: ReaVerbate (Cockos)",
  "VST2: ReaGate (Cockos)", "VST2: ReaLimit (Cockos)", "VST2: ReaXcomp (Cockos)", "VST2: ReaPitch (Cockos)",
  "JS: utility/chanmix2", "JS: utility/channel_mapper", "JS: loser/3BandEQ", "JS: loser/Saturation",
  "JS: delay/delay", "JS: dynamics/general_dynamics", "JS: filters/resonantlowpass", "JS: analysis/gfxanalyzer",
  "VST3: Dragonfly Room Reverb (Michael Willis)", "VST2: Dragonfly Plate Reverb (Michael Willis)",
  "VST2: ReaSynth (Cockos)", "VST2: ReaFir (FFT EQ+Dynamics Processor) (Cockos)",
];
const fail = (m) => { console.error("FALLITO:", m); process.exit(1); };
const call = async (cmd, args) => {
  const { resp, ms } = await send(cmd, args, { timeoutMs: 30000 });
  if (!resp.ok) fail(`${cmd} ${JSON.stringify(args)}: ${resp.error}`);
  return { data: resp.data, ms };
};

const loads = [];
for (const [i, fx] of KEYS.entries()) {
  const label = `prova ${i + 1}`;
  const { data, ms } = await call("add_fx", { fx, target: "new_track", label, track_name: label });
  const check = await call("inspect_track", { track_guid: data.track_guid });
  if (check.data.next_undo !== `Thak Library: aggiungi ${label}`) fail(`voce di undo inattesa: ${check.data.next_undo}`);
  loads.push({ fx, track: data.track_guid, name: data.added[0].name });
  console.log(`${String(i + 1).padStart(2)} OK ${ms.toFixed(0).padStart(5)} ms  ${data.added[0].name}`);
}
const tracks = new Set(loads.map((l) => l.track));
if (tracks.size !== 20) fail(`tracce diverse attese 20, trovate ${tracks.size}`);

// Annulla uno alla volta: deve sparire esattamente l'ultima traccia rimasta, le precedenti restano.
for (let i = loads.length - 1; i >= 0; i--) {
  await call("run_action", { command_id: 40029 });
  const gone = await call("inspect_track", { track_guid: loads[i].track });
  if (gone.data.exists) fail(`dopo un Ctrl+Z la traccia ${i + 1} esiste ancora`);
  if (i > 0) {
    const prev = await call("inspect_track", { track_guid: loads[i - 1].track });
    if (!prev.data.exists || prev.data.fx.length !== 1) fail(`il Ctrl+Z ${20 - i} ha toccato anche la traccia ${i}`);
  }
}
console.log("20 caricamenti su 20 tracce diverse, nessun errore; 20 Ctrl+Z, ognuno ha annullato esattamente un caricamento.");
