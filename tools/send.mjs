// Uso: node tools/send.mjs <comando> ['{"arg":"valore"}']
//      node tools/send.mjs heartbeat
import { send, heartbeat } from "./ipc.mjs";

const [cmd, rawArgs] = process.argv.slice(2);
if (!cmd) {
  console.error("uso: node tools/send.mjs <comando> [json-argomenti] | heartbeat");
  process.exit(2);
}
if (cmd === "heartbeat") {
  console.log(JSON.stringify(heartbeat(), null, 2));
} else {
  const { resp, ms } = await send(cmd, rawArgs ? JSON.parse(rawArgs) : {});
  console.log(JSON.stringify(resp, null, 2));
  console.log(`andata e ritorno: ${ms.toFixed(1)} ms`);
  process.exit(resp.ok ? 0 : 1);
}
