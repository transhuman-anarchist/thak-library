// D3: il ponte non deve chiamare API di estensioni (SWS, ReaImGui, js_ReaScriptAPI, ecc.).
import fs from "node:fs";

const files = ["bridge/bridge.lua", "bridge/json.lua"];
const forbidden = /\breaper\.(BR_|SNM_|SN_|CF_|NF_|JS_|ImGui_|ULT_|FNG_|XENAKIOS_|Xen_|ReaPack_|ultraschall)/g;
let bad = 0;
for (const f of files) {
  fs.readFileSync(f, "utf8").split(/\r?\n/).forEach((line, i) => {
    for (const m of line.matchAll(forbidden)) {
      console.log(`${f}:${i + 1}: ${m[0]}`);
      bad++;
    }
  });
}
const used = new Set(fs.readFileSync("bridge/bridge.lua", "utf8").match(/\breaper\.\w+/g));
console.log(`API usate dal ponte (${used.size}):`, [...used].sort().join(", "));
console.log(bad ? `FALLITO: ${bad} chiamate a estensioni` : "OK: nessuna chiamata a estensioni");
process.exit(bad ? 1 : 0);
