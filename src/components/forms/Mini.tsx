import { useEffect, useMemo, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { filterItems, filterPresets, NO_FILTERS, normalize } from "../../lib/filter";
import { formsApi, type Voce } from "../../lib/forms";
import { coverPluginId } from "../../lib/library";
import { useStore } from "../../store";
import { InstrumentIcon } from "../icons";
import { tr } from "../../lib/i18n";

/**
 * Mini (design §6): compare sotto il cursore con il campo di ricerca e gli ultimi 9 caricamenti
 * numerati. Con il campo vuoto un numero carica; frecce e Invio scelgono; Esc o un clic fuori
 * chiudono. Dopo il caricamento la finestra sparisce e il fuoco torna a REAPER.
 */
export function Mini() {
  const lib = useStore((s) => s.lib);
  const items = useStore((s) => s.items);
  const [q, setQ] = useState("");
  const [recent, setRecent] = useState<Voce[]>([]);
  const [cur, setCur] = useState(0);
  const [err, setErr] = useState<string | null>(null);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const st = useStore.getState();
    st.reload();
    formsApi.recent().then(setRecent).catch(() => {});
    const unOpen = listen("form-open", () => {
      setQ("");
      setCur(0);
      setErr(null);
      useStore.getState().reload();
      formsApi.recent().then(setRecent).catch(() => {});
      setTimeout(() => input.current?.focus(), 0);
    });
    const unLib = listen("library-changed", () => useStore.getState().reload());
    // clic fuori: la finestra perde il fuoco e si chiude
    const unBlur = getCurrentWebviewWindow().onFocusChanged(({ payload: focused }) => {
      if (!focused) formsApi.hide("mini");
    });
    return () => {
      unOpen.then((f) => f());
      unLib.then((f) => f());
      unBlur.then((f) => f());
    };
  }, []);

  // risultati: senza ricerca gli ultimi caricamenti, altrimenti i primi 9 della libreria
  const list: Voce[] = useMemo(() => {
    if (!q.trim()) return recent.slice(0, 9);
    const presets = filterPresets(lib.preset, { kind: "preset", strumento: null }, q, NO_FILTERS, lib.tag).map((p): Voce => {
      const cov = coverPluginId(p);
      const cp = cov != null ? lib.plugin.find((x) => x.id === cov) : null;
      return { tipo: "preset", id: p.id, nome: p.nome, immagine: cp?.immagine ?? null, generica: cp?.immagine_generica ?? false };
    });
    const plugins = filterItems(items, { kind: "tutti" }, q, NO_FILTERS, lib.deck).map((i): Voce => ({
      tipo: "plugin",
      id: i.p.id,
      nome: i.p.nome,
      immagine: i.p.immagine,
      generica: i.p.immagine_generica,
    }));
    // prima chi ha la ricerca nel nome (all'inizio, poi dentro), poi il resto (tag, catena, marca)
    const nq = normalize(q.trim());
    const rank = (v: Voce) => {
      const n = normalize(v.nome);
      return n.startsWith(nq) ? 0 : n.includes(nq) ? 1 : 2;
    };
    return [...presets, ...plugins]
      .map((v, i) => ({ v, i, r: rank(v) }))
      .sort((a, b) => a.r - b.r || a.i - b.i)
      .slice(0, 9)
      .map((x) => x.v);
  }, [q, recent, items, lib]);

  const pick = async (v: Voce | undefined) => {
    if (!v) return;
    try {
      await formsApi.miniPick(v.tipo, v.id);
    } catch (e) {
      setErr(String(e));
    }
  };

  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      formsApi.hide("mini");
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      setCur((c) => Math.min(c + 1, list.length - 1));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setCur((c) => Math.max(c - 1, 0));
    } else if (e.key === "Enter") {
      e.preventDefault();
      pick(list[cur]);
    } else if (!q && /^[1-9]$/.test(e.key) && !e.ctrlKey && !e.altKey) {
      e.preventDefault(); // con il campo vuoto i numeri caricano, non si scrivono
      pick(list[Number(e.key) - 1]);
    }
  };

  const sub = (v: Voce) => {
    if (v.tipo === "preset") return lib.preset.find((p) => p.id === v.id)?.strumento ?? "";
    const p = lib.plugin.find((x) => x.id === v.id);
    return p ? `${p.marca ?? "—"} · ${p.formato}` : "";
  };

  return (
    <div className="mini" onKeyDown={onKey}>
      <div className="edge mini-search">
        <input ref={input} className="field" autoFocus placeholder={tr("Cerca e premi Invio · 1–9 per gli ultimi")} value={q} onChange={(e) => { setQ(e.target.value); setCur(0); }} />
      </div>
      <div className="title ash mini-head">{q.trim() ? tr("Risultati") : tr("Ultimi caricamenti")}</div>
      <div className="mini-list" role="listbox">
        {list.map((v, i) => (
          <button key={`${v.tipo}${v.id}`} role="option" aria-selected={i === cur} className={`mini-row${v.tipo === "preset" ? " preset" : ""}`} onMouseEnter={() => setCur(i)} onClick={() => pick(v)}>
            <span className="mono mini-num">{q.trim() ? "" : i + 1}</span>
            <span className="mini-thumb">{v.immagine ? <img src={convertFileSrc(v.immagine)} alt="" className={v.generica ? "generic" : ""} /> : null}</span>
            <span className="mini-name">{v.nome}</span>
            <span className="mono dust mini-sub">
              {v.tipo === "preset" && <InstrumentIcon strumento={sub(v)} size={10} />} {(v.tipo === "preset" && sub(v) ? tr(sub(v)[0].toUpperCase() + sub(v).slice(1)) : sub(v)).toUpperCase()}
            </span>
          </button>
        ))}
        {!list.length && <p className="dust mini-empty">{q.trim() ? tr("Nessun risultato") : tr("Ancora nessun caricamento")}</p>}
      </div>
      {err && <div className="mono fault mini-err">{err}</div>}
    </div>
  );
}
