// Scarica i modelli del riconoscimento vocale sul PC (whisper.cpp, MIT): Whisper large-v3-turbo
// quantizzato a 5 bit (~575 MB) e il rilevatore di voce Silero (VAD, ~1 MB). Il telecomando manda
// l'audio del telefono al PC e la trascrizione la fa l'app (src-tauri/src/voce.rs).
// Uso: node tools/modello-whisper.mjs   (una volta sola; i file non vanno in git)
import { createWriteStream, existsSync, mkdirSync, renameSync, statSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { Readable } from "node:stream";
import { pipeline } from "node:stream/promises";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const dir = join(root, "src-tauri", "resources", "voce");
const FILE = [
  ["whisper.bin", "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin", 500e6],
  ["vad.bin", "https://huggingface.co/ggml-org/whisper-vad/resolve/main/ggml-silero-v5.1.2.bin", 500e3],
];

mkdirSync(dir, { recursive: true });
for (const [nome, url, minimo] of FILE) {
  const dest = join(dir, nome);
  if (existsSync(dest) && statSync(dest).size >= minimo) { console.log(`${nome}: già presente`); continue; }
  console.log(`${nome}: scarico ${url}`);
  const r = await fetch(url, { redirect: "follow" });
  if (!r.ok) throw new Error(`${nome}: HTTP ${r.status}`);
  const tot = Number(r.headers.get("content-length")) || 0;
  let n = 0, ultimo = 0;
  const conta = new TransformStream({ transform(c, ctl) { n += c.length; if (tot && n - ultimo > 50e6) { ultimo = n; console.log(`  ${Math.round((100 * n) / tot)}%`); } ctl.enqueue(c); } });
  await pipeline(Readable.fromWeb(r.body.pipeThrough(conta)), createWriteStream(dest + ".tmp"));
  if (n < minimo) throw new Error(`${nome}: file troppo piccolo (${n} byte)`);
  renameSync(dest + ".tmp", dest);
  console.log(`${nome}: ${(n / 1e6).toFixed(1)} MB`);
}
