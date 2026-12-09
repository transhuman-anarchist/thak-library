import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { bridgeSend } from "../bridge";
import { formsApi } from "../lib/forms";
import { casellaApi } from "../lib/casella";
import { healthApi } from "../lib/health";
import { formatCombo, keysApi } from "../lib/keys";
import { api } from "../lib/library";
import { liveApi } from "../lib/live";
import { KIND_LABEL, pushRecent, rankPalette, type PaletteEntry } from "../lib/palette";
import { backupName, setupApi } from "../lib/setup";
import { save } from "@tauri-apps/plugin-dialog";
import { useStore } from "../store";
import { lang, setLang, tr } from "../lib/i18n";

const RECENT_KEY = "thak.palette.recent";

function readRecent(): string[] {
  try {
    const v = JSON.parse(localStorage.getItem(RECENT_KEY) ?? "[]");
    return Array.isArray(v) ? v.filter((x) => typeof x === "string") : [];
  } catch {
    return [];
  }
}

function writeRecent(r: string[]) {
  try {
    localStorage.setItem(RECENT_KEY, JSON.stringify(r));
  } catch {
    // archivio del browser non disponibile: i recenti non si ricordano, la palette funziona lo stesso
  }
}

/** Modificatori di Invio: Alt = sull'item selezionato (take), Maiusc = tono con la modalità opposta alle impostazioni. */
interface Mods {
  alt: boolean;
  shift: boolean;
}

interface Entry extends PaletteEntry {
  run: (m: Mods) => unknown;
  /** Tasto mappato, per il badge. */
  combo?: string;
}

/** Comandi dell'app: tutto ciò che non ha un pulsante sempre visibile o un tasto (P9). */
function appCommands(): Entry[] {
  const st = () => useStore.getState();
  const c = (id: string, label: string, run: () => unknown, detail = "", keywords = ""): Entry => ({ id: `app:${id}`, kind: "app", label: tr(label), detail: tr(detail), keywords: `${keywords} ${label}`, run });
  return [
    c("lingua", lang() === "it" ? "Interfaccia in inglese (English)" : "Interfaccia in italiano (Italiano)", () => setLang(lang() === "it" ? "en" : "it"), "impostazioni", "lingua language english italiano inglese"),
    c("schermo-live", "Apri lo schermo live", () => liveApi.open(), "schermo intero", "modalità live concerto palco"),
    c("vista-live", "Vista Live (banco dei preset)", () => st().set({ view: "live" }), "vista", "banco modalità live note program change"),
    c("vista-griglia", "Vista Griglia", () => st().set({ view: "griglia" }), "vista"),
    c("vista-scaffali", "Vista Scaffali", () => st().set({ view: "scaffali" }), "vista", "categorie"),
    c("vista-mappatura", "Vista Mappatura (tasti e MIDI)", () => st().set({ view: "mappatura" }), "vista", "tastiera scorciatoie"),
    c("vista-salute", "Vista Salute della libreria", () => st().set({ view: "salute" }), "vista", "duplicati progetti mancanti"),
    c("salute-ora", "Controlla la salute ora", () => st().run(() => healthApi.check()), "salute", "duplicati spazio"),
    c("rescan", "Riscansiona la libreria", () => st().run(api.rescan), "indice", "aggiorna plugin"),
    c("salva-tono", "Salva tono dalla traccia selezionata…", () => st().set({ dialog: { kind: "salva" } }), "preset di tono", "catena"),
    c("importa-toni", "Importa catene FX come preset…", () => st().set({ dialog: { kind: "importa" } }), "preset di tono", "rfxchain fxchains"),
    c("copertine", "Copertine (cattura delle GUI)…", () => useStore.setState({ coversOpen: true }), "immagini", "cattura screenshot"),
    c("telecomando", "Telecomando dal telefono…", () => useStore.setState({ remoteOpen: true }), "LAN", "qr wifi"),
    c("preferiti", "Solo preferiti: attiva o togli", () => st().set({ filters: { ...st().filters, soloPreferiti: !st().filters.soloPreferiti } }), "filtro", "stella"),
    c("filtri-via", "Togli tutti i filtri e la ricerca", () => st().set({ filters: { ...st().filters, formati: [], categoria: null, marca: null, tag: null, soloPreferiti: false }, query: "" }), "filtro"),
    c("sidecar", "Apri o chiudi il Sidecar", () => formsApi.open("sidecar"), "forma"),
    c("mini", "Apri la Mini", () => formsApi.open("mini"), "forma", "ultimi caricamenti"),
    c("apri-con-reaper", "Apri Thak quando si apre REAPER: attiva o togli", async () => {
      const on = await invoke<boolean>("open_with_reaper_set", { on: !(await invoke<boolean>("open_with_reaper_status")) });
      useStore.setState({ lastAction: { nome: on ? tr("apertura con REAPER attiva") : tr("apertura con REAPER tolta"), ms: 0 } });
    }, "impostazioni", "avvio automatico startup reaper"),
    c("casella-fx", "Thak al posto della casella FX di REAPER: attiva o togli", async () => {
      const on = await casellaApi.set(!(await casellaApi.status()));
      useStore.setState({ lastAction: { nome: on ? tr("casella FX di REAPER sostituita da Thak (Maiusc per quella di REAPER)") : tr("casella FX di REAPER di nuovo quella di REAPER"), ms: 0 } });
    }, "REAPER", "browser add fx sostituisci aggiungi"),
    c("azioni", "Rileggi azioni e scorciatoie da REAPER", () => st().refreshReaper(), "REAPER", "conflitti"),
    c("procedura", "Procedura guidata (cartella di REAPER, avvio automatico)…", () => useStore.setState({ setupOpen: true }), "impostazioni", "collegamento ponte startup installa"),
    c("backup", "Backup del database adesso", async () => {
      const p = await setupApi.backupNow();
      useStore.setState({ lastAction: { nome: tr("backup in {p}", { p }), ms: 0 } });
    }, "impostazioni", "salva esporta db"),
    c("esporta-db", "Esporta il database…", async () => {
      const p = await save({ title: tr("Esporta il database di Thak Library"), defaultPath: backupName(), filters: [{ name: tr("Database SQLite"), extensions: ["db"] }] });
      if (!p) return;
      await setupApi.backup(p);
      useStore.setState({ lastAction: { nome: tr("database esportato in {p}", { p }), ms: 0 } });
    }, "impostazioni", "backup db"),
    c("avvio-windows", "Avvio con Windows: attiva o togli", async () => {
      const on = await setupApi.autostart(!(await setupApi.status()).avvio_windows);
      useStore.setState({ lastAction: { nome: on ? tr("avvio con Windows attivo") : tr("avvio con Windows tolto"), ms: 0 } });
    }, "impostazioni", "login barra di sistema"),
  ];
}

/** Palette dei comandi (P9): Ctrl+K dentro l'app. */
export function Palette() {
  const open = useStore((s) => s.paletteOpen);
  const lib = useStore((s) => s.lib);
  const actions = useStore((s) => s.actions);
  const keymap = useStore((s) => s.keymap);
  const [q, setQ] = useState("");
  const [sel, setSel] = useState(0);
  const [recent, setRecent] = useState<string[]>(readRecent);
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    setQ("");
    setSel(0);
    setTimeout(() => input.current?.focus(), 0);
    // senza REAPER collegato si usano le azioni dell'ultima lettura salvata
    if (useStore.getState().actions.length === 0) keysApi.actions(false).then((a) => a?.length && useStore.setState({ actions: a })).catch(() => {});
  }, [open]);

  const entries = useMemo<Entry[]>(() => {
    if (!open) return [];
    const st = () => useStore.getState();
    // Maiusc carica un tono con la modalità opposta a quella delle impostazioni
    const other = () => (st().toneMode === "replace" ? "append" : "replace");
    const comboOf = (tipo: string, ref: string) => keymap.find((m) => m.tipo === tipo && m.ref === ref)?.codice;
    const out: Entry[] = appCommands();
    for (const p of lib.plugin) {
      out.push({
        id: `plugin:${p.id}`,
        kind: "plugin",
        label: p.nome,
        detail: `${p.marca ?? ""} · ${p.formato}${p.stato === "mancante" ? ` · ${tr("MANCANTE")}` : ""}`,
        keywords: p.categoria ?? "",
        fav: p.preferito,
        combo: comboOf("plugin", String(p.id)),
        run: (m) => st().loadPlugin(p.id, m.alt ? "take" : "track"),
      });
    }
    for (const v of lib.varianti) {
      const p = lib.plugin.find((x) => x.id === v.plugin_id);
      out.push({ id: `variante_plugin:${v.id}`, kind: "variante_plugin", label: `${p?.nome ?? "plugin"} · ${v.nome}`, detail: v.preset, run: (m) => st().loadVariant(v.id, m.alt ? "take" : "track") });
    }
    for (const pr of lib.preset) {
      out.push({
        id: `preset:${pr.id}`,
        kind: "preset",
        label: pr.nome,
        detail: `${tr(pr.strumento[0].toUpperCase() + pr.strumento.slice(1))} · ${pr.varianti.length} VAR`,
        keywords: pr.note,
        fav: pr.preferito,
        combo: comboOf("preset", String(pr.id)),
        run: (m) => st().loadPreset(pr.id, null, m.shift ? other() : undefined, false, m.alt ? "take" : "track"),
      });
      if (pr.varianti.length > 1) {
        for (const v of pr.varianti) {
          out.push({ id: `variante:${v.id}`, kind: "variante", label: `${pr.nome} · ${v.nome}`, detail: pr.strumento, run: (m) => st().loadPreset(pr.id, v.id, m.shift ? other() : undefined, false, m.alt ? "take" : "track") });
        }
      }
    }
    for (const a of actions) {
      const cmd = a.named ?? a.id;
      out.push({
        id: `azione:${cmd}`,
        kind: "azione",
        label: a.name,
        detail: String(cmd),
        run: async () => {
          const t0 = performance.now();
          const r = await bridgeSend("run_action", { command_id: cmd });
          if (!r.resp.ok) throw new Error(r.resp.error ?? tr("errore del ponte"));
          useStore.setState({ lastAction: { nome: a.name, ms: performance.now() - t0 }, bridgeError: null });
        },
      });
    }
    return out;
  }, [open, lib, actions, keymap]);

  const shown = useMemo(() => rankPalette(entries, q, recent, 60), [entries, q, recent]);

  useEffect(() => {
    list.current?.querySelector(`[data-i="${sel}"]`)?.scrollIntoView({ block: "nearest" });
  }, [sel]);

  if (!open) return null;
  const close = () => useStore.setState({ paletteOpen: false });
  const pick = (e: Entry | undefined, m: Mods) => {
    if (!e) return;
    close();
    const r = pushRecent(recent, e.id);
    setRecent(r);
    writeRecent(r);
    Promise.resolve()
      .then(() => e.run(m))
      .catch((err) => useStore.setState({ bridgeError: String(err) }));
  };

  return (
    <div className="modal-back palette-back" onMouseDown={close}>
      <div className="modal palette" role="dialog" aria-label={tr("Palette dei comandi")} onMouseDown={(e) => e.stopPropagation()}>
        <div className="modal-in palette-in">
          <div className="edge">
            <input
              ref={input}
              className="field palette-field"
              placeholder={tr("Plugin, tono, azione di REAPER o comando dell'app")}
              value={q}
              onChange={(e) => { setQ(e.target.value); setSel(0); }}
              onKeyDown={(e) => {
                if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); close(); }
                else if (e.key === "ArrowDown") { e.preventDefault(); setSel((s) => Math.min(s + 1, shown.length - 1)); }
                else if (e.key === "ArrowUp") { e.preventDefault(); setSel((s) => Math.max(s - 1, 0)); }
                else if (e.key === "PageDown") { e.preventDefault(); setSel((s) => Math.min(s + 10, shown.length - 1)); }
                else if (e.key === "PageUp") { e.preventDefault(); setSel((s) => Math.max(s - 10, 0)); }
                else if (e.key === "Enter") { e.preventDefault(); pick(shown[sel], { alt: e.altKey, shift: e.shiftKey }); }
              }}
            />
          </div>
          <div className="palette-list" ref={list} role="listbox">
            {shown.length === 0 && <p className="dust palette-empty">{q ? tr("Nessun risultato") : tr("Scrivi per cercare")}</p>}
            {shown.map((e, i) => (
              <button
                key={e.id}
                data-i={i}
                role="option"
                aria-selected={i === sel}
                className={`palette-row${e.kind === "preset" || e.kind === "variante" ? " tone" : ""}`}
                onMouseMove={() => i !== sel && setSel(i)}
                onClick={(ev) => pick(e, { alt: ev.altKey, shift: ev.shiftKey })}
              >
                <span className="mono palette-kind">{tr(KIND_LABEL[e.kind])}</span>
                <span className="palette-label">{e.fav ? "★ " : ""}{e.label}</span>
                <span className="mono dust palette-detail">{e.detail}</span>
                {e.combo && <span className="mono palette-combo">{formatCombo(e.combo)}</span>}
              </button>
            ))}
          </div>
          <div className="mono dust palette-foot">
            {tr("↑↓ SCEGLI · INVIO ESEGUE · ALT+INVIO SULL'ITEM · MAIUSC+INVIO {m} · ESC CHIUDE", { m: useStore.getState().toneMode === "replace" ? tr("AGGIUNGE IL TONO IN CODA") : tr("SOSTITUISCE LA CATENA") })}
            {actions.length === 0 && ` · ${tr("AZIONI DI REAPER: COLLEGA REAPER")}`}
          </div>
        </div>
      </div>
    </div>
  );
}
