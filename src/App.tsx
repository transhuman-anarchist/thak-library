import { useEffect, useMemo, useRef } from "react";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { AssignDialog } from "./components/AssignDialog";
import { Capture } from "./components/Capture";
import { ContextMenu } from "./components/ContextMenu";
import { Grid } from "./components/Grid";
import { Health } from "./components/Health";
import { MidiAssignDialog } from "./components/Midi";
import { RemoteDialog } from "./components/Remote";
import { KeyboardView } from "./components/KeyboardView";
import { ShowConsole } from "./components/Show";
import { Palette } from "./components/Palette";
import { SetupDialog } from "./components/Setup";
import { setupApi } from "./lib/setup";
import { RadialOrnament } from "./components/icons";
import { Shelves } from "./components/Shelves";
import { Sidebar } from "./components/Sidebar";
import { SupportReminder } from "./components/Support";
import { ToneDialogs } from "./components/ToneDialogs";
import { Toolbar } from "./components/Toolbar";
import { filterItems, filterPresets } from "./lib/filter";
import { comboFromEvent, keysApi, mappingLabel, type KeyFired, type Mapping } from "./lib/keys";
import { api } from "./lib/library";
import { useStore } from "./store";
import { tr } from "./lib/i18n";

/** Attende che il backend risponda ai comandi ("state not managed" durante l'avvio). */
async function backendReady() {
  for (let i = 0; i < 100; i++) {
    try {
      await invoke("hotkeys_status");
      return;
    } catch (e) {
      if (!String(e).includes("not managed")) return;
      await new Promise((r) => setTimeout(r, 100));
    }
  }
}

function Empty() {
  const run = useStore((s) => s.run);
  return (
    <div className="empty">
      <RadialOrnament />
      <p>{tr("Nessun plugin indicizzato")}</p>
      <div className="edge"><button className="btn" onClick={() => run(api.rescan)}>{tr("Scansiona")}</button></div>
    </div>
  );
}

export default function App() {
  const s = useStore();
  const search = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const st = useStore.getState();
    // la finestra può partire prima che il backend abbia registrato il suo stato: si aspetta che
    // risponda (fino a 10 s), poi si carica tutto
    backendReady().then(() => {
      st.reload();
      st.refreshStatus();
      st.loadKeys();
      // al primo avvio (o finché non la si completa o salta) si apre la procedura guidata
      setupApi.status().then((i) => !i.completata && useStore.setState({ setupOpen: true })).catch(() => {});
    });
    // alla prima connessione con REAPER si rileggono azioni e scorciatoie (conflitti)
    let readActions = false;
    const t = setInterval(async () => {
      const s = useStore.getState();
      await s.refreshStatus();
      if (!readActions && useStore.getState().status?.connected) {
        readActions = true;
        s.refreshReaper();
      }
    }, 1000);
    const un = listen("index-updated", () => {
      useStore.getState().reload();
      useStore.getState().loadKeys(); // reaper-kb.ini può essere cambiato
    });
    const unKey = listen<KeyFired>("key-fired", (e) => useStore.getState().onKeyFired(e.payload));
    // avviso immediato: i preset con plugin pesanti impiegano secondi a caricarsi
    const unStart = listen<{ mapping: Mapping }>("load-started", (e) => {
      const st = useStore.getState();
      useStore.setState({ pendingLoad: mappingLabel(e.payload.mapping, st.lib), bridgeError: null });
    });
    const keys = (e: KeyboardEvent) => {
      const st = useStore.getState();
      if (e.ctrlKey && !e.altKey && !e.shiftKey && e.code === "KeyK") {
        e.preventDefault(); // P9: palette dei comandi
        useStore.setState({ paletteOpen: !st.paletteOpen, menu: null });
      } else if (e.key === "Escape" && (st.view === "salute" || st.view === "live") && !st.menu && !st.dialog && !document.querySelector(".modal-back") && !(e.target as HTMLElement).closest?.("input, textarea, select")) {
        st.set({ view: "griglia" }); // Esc da Salute o Live torna alla libreria
      } else if (st.paletteOpen || st.setupOpen) {
        // la palette gestisce i suoi tasti nel campo di ricerca
      } else if (e.ctrlKey && e.key.toLowerCase() === "f") {
        e.preventDefault();
        search.current?.focus();
        search.current?.select();
      } else if (e.ctrlKey && e.key.toLowerCase() === "d" && st.selected != null) {
        e.preventDefault(); // §6.8: Ctrl+D attiva o toglie la stella
        st.toggleFavorite(st.selected);
      } else if (import.meta.env.DEV && e.ctrlKey && e.shiftKey && e.key.toLowerCase() === "s") {
        e.preventDefault();
        st.toggleStress();
      } else if (st.view !== "mappatura" && !st.assigning && !st.midiAssigning && !st.menu && !st.dialog && !(e.target as HTMLElement).closest("input, textarea, select")) {
        // tasto mappato con Thak Library in primo piano: le scorciatoie globali sono spente qui
        const c = comboFromEvent(e);
        if (c && st.keymap.some((m) => m.codice === c) && !e.repeat) {
          e.preventDefault();
          keysApi.trigger(c).catch((err) => useStore.setState({ bridgeError: String(err) }));
        }
      }
    };
    window.addEventListener("keydown", keys);
    return () => {
      clearInterval(t);
      un.then((f) => f());
      unKey.then((f) => f());
      unStart.then((f) => f());
      window.removeEventListener("keydown", keys);
    };
  }, []);

  const { shown, presets } = useMemo(() => {
    const shown = filterItems(s.items, s.scope, s.query, s.filters, s.lib.deck);
    const presets = filterPresets(s.lib.preset, s.scope, s.query, s.filters, s.lib.tag);
    return { shown, presets };
  }, [s.items, s.lib.preset, s.lib.tag, s.scope, s.query, s.filters, s.lib.deck]);

  const empty = s.loaded && s.items.length === 0;
  const other = s.view === "salute" || s.view === "live"; // viste con la loro intestazione, senza ricerca e filtri
  return (
    <div className="app">
      <Sidebar />
      <main className="main">
        {!other && <Toolbar ref={search} shown={shown.length + presets.length} />}
        {/* nuova chiave a ogni cambio di vista o di ambito: il contenuto entra con una breve transizione */}
        <div className="view" key={other || s.view === "mappatura" ? s.view : `${s.view}:${JSON.stringify(s.scope)}`}>
          {s.view === "salute" ? <Health /> : s.view === "live" ? <ShowConsole /> : empty ? <Empty /> : s.view === "mappatura" ? <KeyboardView items={shown} presets={presets} /> : s.view === "griglia" || s.scope.kind === "preset" ? <Grid items={shown} presets={presets} addTone={s.scope.kind === "preset" && !s.query} /> : <Shelves items={shown} />}
        </div>
      </main>
      <ContextMenu />
      <ToneDialogs />
      <AssignDialog />
      <Capture />
      <RemoteDialog />
      <MidiAssignDialog />
      <Palette />
      <SetupDialog />
      <SupportReminder />
      {(s.bridgeError || s.error) && (
        <div className="banner" role="alert">
          <span style={{ flex: 1 }}>{s.bridgeError ?? s.error}</span>
          <button className="btn" onClick={() => useStore.setState({ bridgeError: null, error: null })}>{tr("Chiudi")}</button>
        </div>
      )}
      {s.pendingLoad && !s.bridgeError && <div className="toast" key={`p${s.pendingLoad}`}>{tr("CARICAMENTO")} · {s.pendingLoad}…</div>}
      {s.lastAction && !s.bridgeError && !s.pendingLoad && (
        <div className="toast" key={`a${s.lastAction.nome}${s.lastAction.ms}`}>{tr("AZIONE")} · {s.lastAction.nome} · {s.lastAction.ms.toFixed(0)} ms</div>
      )}
      {s.lastLoad && !s.lastAction && !s.bridgeError && !s.pendingLoad && (
        <div className="toast" key={`l${s.lastLoad.nome}${s.lastLoad.ms}`}>
          {s.loading > 0 ? `${tr("CARICAMENTO")}… · ` : ""}
          {s.lastLoad.nome} → {s.lastLoad.target === "take"
            ? tr("take {take} (traccia {traccia})", { take: s.lastLoad.take_name ?? "", traccia: s.lastLoad.track_name })
            : `${s.lastLoad.track_created ? tr("traccia nuova") : tr("traccia")} ${s.lastLoad.track_name}`} · {s.lastLoad.ms.toFixed(0)} ms
        </div>
      )}
      {s.stress && <div className="mono" style={{ position: "fixed", right: 12, bottom: 8, color: "var(--warn)" }}>{tr("PROVA DI CARICO · +2000 CARTE FINTE")}</div>}
    </div>
  );
}
