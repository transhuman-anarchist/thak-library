// Scarica il modello italiano piccolo di Vosk (Apache 2.0, ~50 MB) e lo riconfeziona in .tar.gz,
// il formato che vosk-browser vuole. Il telecomando lo serve al telefono per il controllo vocale.
// Uso: node tools/modello-voce.mjs   (una volta sola; il file non va in git)
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const NOME = "vosk-model-small-it-0.22";
const URL = `https://alphacephei.com/vosk/models/${NOME}.zip`;
const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const out = join(root, "src-tauri", "resources", "voce", "modello-it.tar.gz");

const outParole = join(root, "src-tauri", "resources", "voce", "parole.txt");

// Vocabolario del modello: la tabella dei simboli di OpenFst dentro graph/Gr.fst ("words.txt").
// Il telefono lo usa per costruire la grammatica: solo frasi fatte di parole che il modello conosce.
function estraiParole(grFst, dest) {
  const buf = readFileSync(grFst);
  let o = buf.indexOf(Buffer.from("words.txt"));
  if (o < 0) throw new Error("vocabolario non trovato in Gr.fst");
  o += "words.txt".length + 8; // nome della tabella, poi available_key
  const size = Number(buf.readBigInt64LE(o)); o += 8;
  const parole = [];
  for (let i = 0; i < size; i++) {
    const n = buf.readInt32LE(o); o += 4;
    const w = buf.toString("utf8", o, o + n); o += n + 8; // simbolo, poi la sua chiave
    if (/^[a-zàèéìíòóùú']+$/.test(w)) parole.push(w);
  }
  writeFileSync(dest, parole.join("\n"));
  console.log(`vocabolario: ${dest} (${parole.length} parole)`);
}

if (existsSync(out) && existsSync(outParole) && !process.argv.includes("--forza")) {
  console.log(`già presente: ${out} (${(statSync(out).size / 1e6).toFixed(1)} MB); --forza per riscaricarlo`);
  process.exit(0);
}
const tmp = mkdtempSync(join(tmpdir(), "thak-voce-"));
try {
  console.log(`scarico ${URL}`);
  const r = await fetch(URL);
  if (!r.ok) throw new Error(`download: HTTP ${r.status}`);
  writeFileSync(join(tmp, "m.zip"), Buffer.from(await r.arrayBuffer()));
  execFileSync("tar", ["-xf", "m.zip"], { cwd: tmp }); // bsdtar di Windows legge anche lo zip
  mkdirSync(dirname(out), { recursive: true });
  execFileSync("tar", ["-czf", out, NOME], { cwd: tmp });
  console.log(`pronto: ${out} (${(statSync(out).size / 1e6).toFixed(1)} MB)`);
  estraiParole(join(tmp, NOME, "graph", "Gr.fst"), outParole);
} finally {
  rmSync(tmp, { recursive: true, force: true });
}
