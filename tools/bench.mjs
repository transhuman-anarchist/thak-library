// Misura R2: N caricamenti in sequenza sulla traccia selezionata.
// Uso: node tools/bench.mjs [N=50] [chiave="VST: ReaEQ (Cockos)"]
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { send } from "./ipc.mjs";

const N = Number(process.argv[2] ?? 50);
const FX = process.argv[3] ?? "VST: ReaEQ (Cockos)";

const pct = (sorted, p) => sorted[Math.min(sorted.length - 1, Math.ceil((p / 100) * sorted.length) - 1)];
const stats = (xs) => {
  const s = [...xs].sort((a, b) => a - b);
  return {
    n: s.length,
    min: s[0],
    median: pct(s, 50),
    p95: pct(s, 95),
    max: s[s.length - 1],
    mean: s.reduce((a, b) => a + b, 0) / s.length,
  };
};
const fmt = (o) => Object.fromEntries(Object.entries(o).map(([k, v]) => [k, k === "n" ? v : +v.toFixed(1)]));

const rtt = [];
const inReaper = [];
const errors = [];
const addMs = [];
const undoMs = [];
let track = null;
for (let i = 0; i < N; i++) {
  const { resp, ms } = await send("add_fx", { fx: FX, target: "selected" });
  if (!resp.ok) { errors.push(resp.error); continue; }
  track ??= resp.data.track_guid;
  rtt.push(ms);
  inReaper.push(resp.bridge_ms);
  if (resp.data.timing) { addMs.push(resp.data.timing.add_ms); undoMs.push(resp.data.timing.undo_ms); }
  await new Promise((r) => setTimeout(r, 50 + Math.random() * 50)); // tempi d'arrivo non allineati al ciclo defer
}

const result = {
  quando: new Date().toISOString(),
  fx: FX,
  traccia: track,
  andata_ritorno_ms: fmt(stats(rtt)),
  esecuzione_in_reaper_ms: fmt(stats(inReaper)),
  ...(addMs.length && { addbyname_ms: fmt(stats(addMs)), undo_endblock_ms: fmt(stats(undoMs)) }),
  errori: errors,
};
console.log(JSON.stringify(result, null, 2));
const dir = path.join(path.dirname(fileURLToPath(import.meta.url)), "results");
fs.mkdirSync(dir, { recursive: true });
fs.writeFileSync(path.join(dir, `bench-${Date.now()}.json`), JSON.stringify({ ...result, campioni_ms: rtt }, null, 2));
