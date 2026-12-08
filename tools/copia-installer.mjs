// Copia l'installer appena fatto da `tauri build` nella cartella installer\ del progetto, da
// condividere così com'è (contiene anche i modelli vocali). Usato da `npm run installer`.
import { copyFileSync, mkdirSync, readdirSync, statSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
// stessa cartella di compilazione di src-tauri/.cargo/config.toml
const nsis = "C:/Users/Public/tlb/release/bundle/nsis";
const exe = readdirSync(nsis).filter((f) => f.endsWith("-setup.exe")).map((f) => join(nsis, f)).sort((a, b) => statSync(b).mtimeMs - statSync(a).mtimeMs)[0];
if (!exe) throw new Error(`nessun installer in ${nsis}`);
const out = join(root, "installer");
mkdirSync(out, { recursive: true });
const dest = join(out, exe.split(/[\\/]/).pop());
copyFileSync(exe, dest);
console.log(`${dest} (${(statSync(dest).size / 1e6).toFixed(0)} MB)`);
