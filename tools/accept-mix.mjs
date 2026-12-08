// Accettazione di muto e solo nel ponte (REAPER aperto, ponte ≥ 0.11.0).
// Lavora solo su una traccia temporanea "THAK TEST" in fondo al progetto, poi annulla i propri passi
// con l'undo di REAPER finché tracce ed effetti tornano come prima (fermandosi su un passo non suo)
// e rimette la selezione. Non salva.
// Uso: node tools/accept-mix.mjs
import { send } from "./ipc.mjs";

let ok = 0, ko = 0;
const check = (nome, cond, extra = "") => {
  if (cond) { ok++; console.log("ok  ", nome); } else { ko++; console.log("NO  ", nome, extra); }
};
const call = async (cmd, args = {}) => (await send(cmd, args, { timeoutMs: 15000 })).resp;
const data = async (cmd, args) => {
  const r = await call(cmd, args);
  if (!r.ok) throw new Error(`${cmd}: ${r.error}`);
  return r.data;
};
const UNDO = 40029;

const start = await data("project_info");
const p0 = await data("get_project");
const selPrima = p0.tracks.filter((t) => t.selected).map((t) => t.guid);
const soloPrima = p0.tracks.filter((t) => t.solo).map((t) => t.guid);
const mutePrima = p0.tracks.filter((t) => t.mute).map((t) => t.guid);
console.log(`progetto: «${start.project}» · ${start.tracks} tracce · undo: ${start.next_undo ?? "(niente)"} · solo ${soloPrima.length} · muto ${mutePrima.length}`);
check("get_project ha mute e solo", p0.tracks.every((t) => typeof t.mute === "boolean" && typeof t.solo === "boolean"));
const traccia = async (guid) => (await data("get_project")).tracks.find((t) => t.guid === guid);

try {
  const a = await data("add_fx", { fx: "VST: ReaEQ (Cockos)", target: "new_track", track_name: "THAK TEST", label: "ReaEQ (prova)" });
  const T = a.track_guid;
  await data("fx_action", { track_guid: T, fx_guid: a.fx_guid, action: "close" });

  const r0 = (await data("get_project")).rev;
  const m = await data("track_action", { track_guid: T, action: "mute" });
  check("mute", m.mute === true && (await traccia(T)).mute === true, JSON.stringify(m));
  check("il muto cambia la revisione", (await data("get_project", { rev: r0 })).unchanged !== true);
  check("muto nell'undo", ((await data("project_info")).next_undo || "").startsWith("Thak Library: muto"));
  const tm = await data("track_action", { track_guid: T, action: "toggle_mute" });
  check("toggle_mute lo toglie", tm.mute === false);
  await data("track_action", { track_guid: T, action: "toggle_mute" });
  await data("run_action", { command_id: UNDO });
  check("Ctrl+Z annulla l'ultimo muto", (await traccia(T)).mute === false);
  await data("track_action", { track_guid: T, action: "mute" });
  const um = await data("track_action", { track_guid: T, action: "unmute" });
  check("unmute", um.mute === false);

  const s = await data("track_action", { track_guid: T, action: "solo" });
  check("solo", s.solo === true && (await traccia(T)).solo === true, JSON.stringify(s));
  const us = await data("track_action", { track_guid: T, action: "toggle_solo" });
  check("toggle_solo lo toglie", us.solo === false);
  await data("track_action", { track_guid: T, action: "solo" });
  await data("track_action", { track_guid: T, action: "mute" });
  const all = await data("track_action", { action: "unsolo_all" });
  check("unsolo_all", all.count >= 1 && !(await traccia(T)).solo);
  const allm = await data("track_action", { action: "unmute_all" });
  check("unmute_all", allm.count >= 1 && !(await traccia(T)).mute);

  const master = p0.tracks.find((t) => t.n === 0).guid;
  const ms = await call("track_action", { track_guid: master, action: "solo" });
  check("master in solo: errore", !ms.ok && /master/.test(ms.error), ms.error);
  const bad = await call("track_action", { track_guid: T, action: "esplodi" });
  check("azione sconosciuta: errore", !bad.ok && /azione sconosciuta/.test(bad.error));
  const nt = await call("track_action", { track_guid: "{0}", action: "mute" });
  check("traccia inesistente: errore", !nt.ok && /non trovata/.test(nt.error));
} catch (e) {
  ko++;
  console.log("ERRORE", e.message);
} finally {
  for (let i = 0; i < 80; i++) {
    const pi = await data("project_info");
    const g = await data("get_project");
    if (pi.tracks === start.tracks && pi.fx === start.fx && !g.tracks.some((x) => x.name === "THAK TEST")) break;
    const n = pi.next_undo || "";
    if (!n.startsWith("Thak Library") && !n.includes("THAK TEST")) { console.log(`STOP: il prossimo undo non è della prova («${n}»)`); break; }
    await data("run_action", { command_id: UNDO });
  }
  if (selPrima[0]) await data("select_track", { track_guid: selPrima[0] });
  const fine = await data("project_info");
  const p1 = await data("get_project");
  check("pulizia: tracce ed effetti come prima", fine.tracks === start.tracks && fine.fx === start.fx, JSON.stringify(fine));
  check("pulizia: nessuna traccia THAK TEST", !p1.tracks.some((t) => t.name === "THAK TEST"));
  check("pulizia: solo e muto come prima",
    JSON.stringify(p1.tracks.filter((t) => t.solo).map((t) => t.guid)) === JSON.stringify(soloPrima) &&
    JSON.stringify(p1.tracks.filter((t) => t.mute).map((t) => t.guid)) === JSON.stringify(mutePrima));
  console.log(`fine: undo: ${fine.next_undo ?? "(niente)"}\n\n${ok} ok, ${ko} sbagliati`);
  process.exit(ko ? 1 : 0);
}
