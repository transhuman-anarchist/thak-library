// Una riga JSON con la risposta di un comando del ponte (per gli script PowerShell di prova).
// Uso: node tools/info.mjs <comando> ['{"arg":1}']
import { send } from "./ipc.mjs";

const [cmd = "project_info", raw] = process.argv.slice(2);
const { resp } = await send(cmd, raw ? JSON.parse(raw) : {});
console.log(JSON.stringify(resp.ok ? resp.data : { error: resp.error }));
