// Client di prova del ponte: fa la parte dell'app (scrive in\, legge out\).
// Usato solo per i test dell'iterazione 0.
import fs from "node:fs";
import path from "node:path";
import { performance } from "node:perf_hooks";

export const IPC = process.env.THAK_IPC ?? path.join(process.env.APPDATA, "REAPER", "thak-library-ipc");
const DIR_IN = path.join(IPC, "in");
const DIR_OUT = path.join(IPC, "out");

let seq = 0;
const newId = () => `${Date.now()}-${process.pid}-${String(seq++).padStart(6, "0")}`;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

export function heartbeat() {
  try {
    const hb = JSON.parse(fs.readFileSync(path.join(IPC, "heartbeat"), "utf8"));
    return { ...hb, age_s: Date.now() / 1000 - hb.t };
  } catch {
    return null;
  }
}

// Invia un comando e attende la risposta. Restituisce { resp, ms } dove ms è il
// tempo andata e ritorno misurato qui (dalla scrittura del comando alla risposta letta).
export async function send(cmd, args = {}, { timeoutMs = 5000 } = {}) {
  fs.mkdirSync(DIR_IN, { recursive: true });
  const id = newId();
  const final = path.join(DIR_IN, `${id}.json`);
  const out = path.join(DIR_OUT, `${id}.json`);
  const t0 = performance.now();
  fs.writeFileSync(final + ".tmp", JSON.stringify({ id, cmd, args }));
  fs.renameSync(final + ".tmp", final);
  while (performance.now() - t0 < timeoutMs) {
    if (fs.existsSync(out)) {
      const raw = fs.readFileSync(out, "utf8");
      const ms = performance.now() - t0;
      fs.rmSync(out, { force: true });
      return { resp: JSON.parse(raw), ms };
    }
    await sleep(1);
  }
  fs.rmSync(final, { force: true });
  throw new Error(`timeout: nessuna risposta a '${cmd}' in ${timeoutMs} ms (ponte avviato?)`);
}
