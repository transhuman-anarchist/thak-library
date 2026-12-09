import { useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { filterItems, filterPresets, NO_FILTERS, type Scope } from "../../lib/filter";
import { formsApi } from "../../lib/forms";
import type { KeyFired } from "../../lib/keys";
import { useStore } from "../../store";
import { Card, PresetCard } from "../Card";
import { Monogram } from "../icons";
import { tr } from "../../lib/i18n";

/**
 * Sidecar (design §6): colonna larga 320, alta quanto lo schermo, sempre in primo piano sul
 * bordo destro. Carte in colonne da 3; un clic carica e la Sidecar resta aperta. Si apre senza
 * togliere il fuoco a REAPER.
 */
export function Sidecar() {
  const { items, lib, loaded } = useStore();
  const [q, setQ] = useState("");
  const [scope, setScope] = useState<string>("preferiti");

  useEffect(() => {
    const st = useStore.getState();
    st.reload();
    st.loadKeys();
    const unOpen = listen("form-open", () => useStore.getState().reload());
    const unLib = listen("library-changed", () => useStore.getState().reload());
    const unIdx = listen("index-updated", () => useStore.getState().reload());
    const unKey = listen<KeyFired>("key-fired", (e) => useStore.getState().onKeyFired(e.payload));
    return () => {
      for (const u of [unOpen, unLib, unIdx, unKey]) u.then((f) => f());
    };
  }, []);

  const sc: Scope = useMemo(() => {
    if (scope === "tutti") return { kind: "tutti" };
    if (scope === "preset") return { kind: "preset", strumento: null };
    if (scope.startsWith("deck:")) return { kind: "deck", id: Number(scope.slice(5)) };
    return { kind: "preferiti" };
  }, [scope]);
  const shown = useMemo(() => filterItems(items, sc, q, NO_FILTERS, lib.deck), [items, sc, q, lib.deck]);
  const presets = useMemo(() => filterPresets(lib.preset, sc, q, NO_FILTERS, lib.tag), [lib.preset, sc, q, lib.tag]);

  return (
    <div className="sidecar">
      <div className="sc-head">
        <span className="sc-mark"><Monogram size={20} spines={false} /></span>
        <span className="title">Sidecar</span>
        <span className="spacer" />
        <button className="icon-btn" title={tr("Chiudi (o premi di nuovo il tasto della Sidecar)")} onClick={() => formsApi.hide("sidecar")}>×</button>
      </div>
      <div className="sc-tools">
        <div className="edge"><input className="field" placeholder={tr("Cerca")} value={q} onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => e.key === "Escape" && setQ("")} /></div>
        <div className="edge sel">
          <select className="field" value={scope} onChange={(e) => setScope(e.target.value)}>
            <option value="preferiti">{tr("Preferiti")}</option>
            <option value="tutti">{tr("Tutti i plugin")}</option>
            <option value="preset">{tr("Preset di tono")}</option>
            {lib.deck.map((d) => <option key={d.id} value={`deck:${d.id}`}>Deck · {d.nome}</option>)}
          </select>
        </div>
      </div>
      <div className="sc-grid">
        {presets.map((pr) => <PresetCard key={`p${pr.id}`} pr={pr} />)}
        {shown.map((i) => <Card key={i.p.id} p={i.p} />)}
        {loaded && !shown.length && !presets.length && (
          <p className="dust sc-empty">{scope === "preferiti" ? tr("Nessun preferito: segna le carte con la stella") : tr("Nessuna carta")}</p>
        )}
      </div>
    </div>
  );
}
