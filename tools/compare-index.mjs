// Accettazione dell'iterazione 1: confronta l'indice (cache .ini) con il browser FX di REAPER
// (reaper.EnumInstalledFX, tramite il comando diagnostico list_installed_fx del ponte).
// Uso: node tools/compare-index.mjs <index.json prodotto da: cargo run --example index_dump>
import fs from "node:fs";
import { send } from "./ipc.mjs";

const dump = JSON.parse(fs.readFileSync(process.argv[2], "utf8"));
const { resp } = await send("list_installed_fx", {}, { timeoutMs: 20000 });
if (!resp.ok) throw new Error(resp.error);
const installed = resp.data.fx;

// Tipo dal prefisso del nome di REAPER: "VST:", "VSTi:", "VST3:", "VST3i:", "JS:", "CLAP:", "CLAPi:", ...
const typeOf = (name) => {
  const p = name.slice(0, name.indexOf(":"));
  if (p.startsWith("VST3")) return "VST3";
  if (p.startsWith("VST")) return "VST2";
  if (p.startsWith("CLAP")) return "CLAP";
  if (p.startsWith("JS")) return "JSFX";
  return p || "?";
};
// Nella cache REAPER scrive i nomi dei file con i caratteri non alfanumerici sostituiti da "_"
const baseFile = (s) =>
  s.replace(/\\/g, "/").split("/").pop().split("<")[0].toLowerCase().replace(/[^a-z0-9.]/g, "_");
// Identità di confronto: tipo + file (VST/CLAP) o percorso (JSFX) + nome mostrato
const reaperId = (fx) => {
  const t = typeOf(fx.name);
  const display = fx.name.slice(fx.name.indexOf(":") + 1).trim();
  return t === "JSFX" ? `${t}|${fx.ident.replace(/\\/g, "/")}` : `${t}|${baseFile(fx.ident)}|${display}`;
};
const indexId = (e) => {
  const t = { Vst2: "VST2", Vst3: "VST3", Clap: "CLAP", Js: "JSFX" }[e.format];
  if (t === "JSFX") return `${t}|${e.file}`;
  const display = e.key.includes(": ") ? e.key.slice(e.key.indexOf(": ") + 2) : `${e.name}${e.vendor ? ` (${e.vendor})` : ""}`;
  return `${t}|${baseFile(e.file)}|${display}`;
};

const count = (xs, f) => xs.reduce((m, x) => ((m[f(x)] = (m[f(x)] ?? 0) + 1), m), {});
const r = new Set(installed.map(reaperId));
const i = new Set(dump.entries.map(indexId));
const onlyReaper = [...r].filter((x) => !i.has(x)).sort();
const onlyIndex = [...i].filter((x) => !r.has(x)).sort();

console.log("Browser FX di REAPER:", installed.length, count(installed, (f) => typeOf(f.name)));
console.log("Indice Thak Library: ", dump.entries.length, count(dump.entries, (e) => e.format));
console.log(`Solo in REAPER (${onlyReaper.length}):`, onlyReaper.slice(0, 40));
console.log(`Solo nell'indice (${onlyIndex.length}):`, onlyIndex.slice(0, 40));
console.log("Esempi di ident di REAPER:", installed.filter((_, k) => k % 60 === 0).map((f) => `${f.name} => ${f.ident}`));
