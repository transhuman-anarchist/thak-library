// Prepara la copia pubblica del codice (repository open source) in una cartella a parte.
// Uso: node tools/esporta-pubblico.mjs <cartella di destinazione>
// Copia solo i file tracciati da git, senza i documenti di lavoro e le skill di Claude,
// mette il README pubblico (inglese) e quello italiano ripulito dai rimandi interni.
import { execFileSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

const dest = process.argv[2];
if (!dest) {
  console.error("uso: node tools/esporta-pubblico.mjs <cartella>");
  process.exit(1);
}

const ESCLUSI = [
  /^THAK-LIBRARY_/, // specifica, design e iterazioni: note di lavoro
  /^\.claude\//, // skill e impostazioni di Claude
  /^pubblico\//, // i file pubblici si mettono a parte, sotto
  /^README\.md$/, // diventa README.it.md
];

const files = execFileSync("git", ["ls-files", "-z"], { encoding: "utf8" }).split("\0").filter(Boolean);

if (existsSync(dest)) {
  // si svuota tutto tranne .git, così la cartella può già essere il repository pubblico
  for (const f of readdirSync(dest)) if (f !== ".git") rmSync(join(dest, f), { recursive: true, force: true });
} else mkdirSync(dest, { recursive: true });

let n = 0;
for (const f of files) {
  if (ESCLUSI.some((re) => re.test(f))) continue;
  mkdirSync(dirname(join(dest, f)), { recursive: true });
  cpSync(f, join(dest, f));
  n++;
}

for (const f of readdirSync("pubblico")) cpSync(join("pubblico", f), join(dest, f));

// README italiano: lo stesso di qui, senza i rimandi ai documenti che restano privati
let it = readFileSync("README.md", "utf8");
it = it
  .replace(/^Specifica: .*\r?\n\r?\n/m, "")
  .replace(/ Stato, problemi aperti e handoff in `THAK-LIBRARY_iterazioni\.md`\./, "")
  .replace(/^Tutte le funzioni della specifica sono fatte, più/m, "Libreria, caricamento, tasti e MIDI, preset di tono, modalità live, salute della libreria, più")
  .replace(/^\| `\.claude\/skills\/reaper-theme\/`.*\r?\n/m, "")
  .replace(/^(# Thak Library\r?\n)/, "$1\n*English: [README.md](README.md)* · Sito: https://thaklibrary.netlify.app\n");
writeFileSync(join(dest, "README.it.md"), it);

const skin = join(dest, "skin", "README.md");
writeFileSync(skin, readFileSync(skin, "utf8").replace(/^Regole, fatti verificati .*\r?\n/m, ""));

console.log(`${n} file copiati in ${dest}`);
