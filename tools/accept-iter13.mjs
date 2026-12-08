// Accettazione dell'iterazione 13 nel ponte (REAPER aperto, ponte ≥ 0.10.0).
// Lavora solo su una traccia temporanea "THAK TEST" in fondo al progetto, poi annulla i propri
// passi con l'undo di REAPER finché tracce ed effetti tornano come prima, e rimette la selezione.
// Non salva. Attenzione: se REAPER crea passi di undo anche per le finestre degli FX (preferenza
// dell'utente), anche quelli sono della prova: nominano la traccia THAK TEST.
// Uso: node tools/accept-iter13.mjs
import { send } from "./ipc.mjs";

let ok = 0, ko = 0;
const check = (nome, cond, extra = "") => {
  if (cond) { ok++; console.log("ok  ", nome); } else { ko++; console.log("NO  ", nome, extra); }
};
const call = async (cmd, args = {}) => {
  const { resp, ms } = await send(cmd, args, { timeoutMs: 15000 });
  return { ...resp, ms };
};
const data = async (cmd, args) => {
  const r = await call(cmd, args);
  if (!r.ok) throw new Error(`${cmd}: ${r.error}`);
  return r.data;
};
const UNDO = 40029; // Edit: Undo
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const start = await data("project_info");
const p0 = await data("get_project");
const selPrima = p0.tracks.filter((t) => t.selected).map((t) => t.guid);
console.log(`progetto: ${start.project} · ${start.tracks} tracce · dirty ${start.dirty} · undo: ${start.next_undo ?? "(niente)"}`);
const traccia = async (guid) => (await data("get_project")).tracks.find((t) => t.guid === guid);

try {
  // 1. traccia di prova con ReaEQ (passo di undo 1)
  const a = await data("add_fx", { fx: "VST: ReaEQ (Cockos)", target: "new_track", track_name: "THAK TEST", label: "ReaEQ (prova)" });
  const T = a.track_guid, EQ = a.fx_guid;
  check("traccia di prova creata", a.track_created && a.track_name === "THAK TEST");

  // 2. select_track: torna sulla traccia selezionata prima (o sul master), la prova resta deselezionata
  const altra = selPrima[0] || p0.tracks[0].guid;
  const s = await data("select_track", { track_guid: altra });
  let t = await traccia(T);
  check("select_track seleziona un'altra traccia", !t.selected && (await traccia(altra)).selected, JSON.stringify(s));
  const pi = await data("project_info");
  check("la selezione non crea passi di undo", pi.next_undo === "Thak Library: aggiungi ReaEQ (prova)", pi.next_undo);

  // 3. add_fx su una traccia scelta, NON selezionata (passo 2)
  const b = await data("add_fx", { fx: "VST: ReaComp (Cockos)", target: "track", track_guid: T, label: "ReaComp (prova)" });
  t = await traccia(T);
  check("add_fx target=track: su THAK TEST non selezionata", b.track_guid === T && !b.track_created && t.fx.length === 2 && !t.selected);
  const COMP = b.fx_guid;

  // 4. GUID inesistente: errore senza lasciare l'undo aperto né tracce nuove
  const bad = await call("add_fx", { fx: "VST: ReaEQ (Cockos)", target: "track", track_guid: "{00000000-0000-0000-0000-000000000000}" });
  const pb = await data("project_info");
  check("traccia inesistente: errore pulito", !bad.ok && /traccia non trovata/.test(bad.error) && pb.tracks === start.tracks + 1 && pb.next_undo === "Thak Library: aggiungi ReaComp (prova)", `${bad.error} · ${pb.next_undo}`);

  // 5. bypass e Ctrl+Z (passo 3, poi annullato)
  const by = await data("fx_action", { track_guid: T, fx_guid: EQ, action: "toggle_bypass" });
  check("toggle_bypass: ReaEQ in bypass", by.enabled === false && (await traccia(T)).fx[0].enabled === false);
  check("bypass nell'undo", (await data("project_info")).next_undo === "Thak Library: bypass ReaEQ (Cockos)" || (await data("project_info")).next_undo?.startsWith("Thak Library: bypass"));
  await data("run_action", { command_id: UNDO });
  check("Ctrl+Z annulla il bypass", (await traccia(T)).fx[0].enabled === true);

  // 6. bypass / enable espliciti (passi 3 e 4)
  await data("fx_action", { track_guid: T, fx_guid: COMP, action: "bypass" });
  const en = await data("fx_action", { track_guid: T, fx_guid: COMP, action: "enable" });
  check("bypass poi enable", en.enabled === true);

  // 7. finestra flottante: apri, stato "open" nell'istantanea, chiudi (fuori dall'undo)
  const undoPrima = (await data("project_info")).next_undo;
  const op = await data("fx_action", { track_guid: T, fx_guid: EQ, action: "open" });
  await sleep(300);
  check("open: finestra aperta", op.open === true && (await traccia(T)).fx[0].open === true);
  const cl = await data("fx_action", { track_guid: T, fx_guid: EQ, action: "toggle" });
  check("toggle: finestra chiusa", cl.open === false);
  // REAPER può creare da sé passi «Open/Close FX…» (preferenza dell'utente): il ponte non ne aggiunge di suoi
  const nu = (await data("project_info")).next_undo || "";
  check("il ponte non mette le finestre nell'undo", nu === undoPrima || !nu.startsWith("Thak Library"), nu);

  // 8. revisione: invariato se nulla cambia, cambiata dopo un'apertura. ReaComp può essersi aperto
  // da solo all'aggiunta (preferenza di REAPER): lo si chiude prima di leggere la revisione
  await data("fx_action", { track_guid: T, fx_guid: COMP, action: "close" });
  await sleep(200);
  const r1 = await data("get_project");
  const r2 = await data("get_project", { rev: r1.rev });
  check("get_project: invariato con la stessa revisione", r2.unchanged === true && r2.tracks === undefined);
  const o2 = await data("fx_action", { track_guid: T, fx_guid: COMP, action: "open" });
  await sleep(300);
  const r3 = await data("get_project", { rev: r1.rev });
  check("get_project: finestra aperta → revisione nuova", !r3.unchanged && r3.rev !== r1.rev, `open=${o2.open} r1=${r1.rev.slice(-30)} r3=${r3.rev.slice(-30)}`);
  await data("fx_action", { track_guid: T, fx_guid: COMP, action: "close" });

  // 9. preset successivo / precedente (passi 5 e 6)
  const pn = await data("fx_action", { track_guid: T, fx_guid: EQ, action: "preset_next" });
  const pp = await data("fx_action", { track_guid: T, fx_guid: EQ, action: "preset_prev" });
  console.log(`      preset di ReaEQ: avanti «${pn.preset}», indietro «${pp.preset}»`);
  check("preset_next / preset_prev rispondono", typeof pn.preset === "string" && typeof pp.preset === "string");

  // 10. catena FX: apri e chiudi
  const ch = await data("show_chain", { track_guid: T });
  check("show_chain apre la catena", ch.fx_count === 2 && ch.track_name === "THAK TEST");
  await sleep(300);
  await data("show_chain", { track_guid: T, close: true });

  // 11. togli e Ctrl+Z (passo 7, poi annullato)
  const rm = await data("fx_action", { track_guid: T, fx_guid: COMP, action: "remove" });
  check("remove: ReaComp tolto", rm.removed === true && (await traccia(T)).fx.length === 1);
  await data("run_action", { command_id: UNDO });
  check("Ctrl+Z riporta ReaComp", (await traccia(T)).fx.length === 2);

  // 12. errori
  const e1 = await call("fx_action", { track_guid: T, fx_guid: "{nessuno}", action: "open" });
  check("effetto inesistente: errore", !e1.ok && /effetto non trovato/.test(e1.error));
  const e2 = await call("fx_action", { track_guid: T, fx_guid: EQ, action: "esplodi" });
  check("azione sconosciuta: errore", !e2.ok && /azione sconosciuta/.test(e2.error));
} catch (e) {
  ko++;
  console.log("ERRORE", e.message);
} finally {
  // annulla i passi della prova, uno alla volta, finché tracce ed effetti tornano come prima;
  // ci si ferma su un passo che non è della prova
  for (let i = 0; i < 60; i++) {
    const pi = await data("project_info");
    const g = await data("get_project");
    if (pi.tracks === start.tracks && pi.fx === start.fx && !g.tracks.some((x) => x.name === "THAK TEST")) break;
    const n = pi.next_undo || "";
    if (!n.startsWith("Thak Library") && !n.includes("THAK TEST")) { console.log(`STOP: il prossimo undo non è della prova («${n}»)`); break; }
    await data("run_action", { command_id: UNDO });
  }
  for (const [i, g] of selPrima.entries()) {
    if (i === 0) await data("select_track", { track_guid: g });
  }
  const fine = await data("project_info");
  const p1 = await data("get_project");
  const selDopo = p1.tracks.filter((t) => t.selected).map((t) => t.guid);
  check("pulizia: tracce ed effetti come prima", fine.tracks === start.tracks && fine.fx === start.fx, JSON.stringify(fine));
  check("pulizia: nessuna traccia THAK TEST", !p1.tracks.some((t) => t.name === "THAK TEST"));
  check("pulizia: selezione come prima", JSON.stringify(selDopo) === JSON.stringify(selPrima.slice(0, 1)), JSON.stringify(selDopo));
  console.log(`fine: dirty ${fine.dirty} · undo: ${fine.next_undo ?? "(niente)"}`);
  console.log(`\n${ok} ok, ${ko} sbagliati`);
  process.exit(ko ? 1 : 0);
}
