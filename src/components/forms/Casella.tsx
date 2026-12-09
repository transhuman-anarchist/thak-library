import { useEffect, useMemo, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { facets, filterItems, filterPresets, NO_FILTERS } from "../../lib/filter";
import { coverPluginId, STRUMENTI } from "../../lib/library";
import { useStore } from "../../store";
import { InstrumentIcon } from "../icons";
import { tr } from "../../lib/i18n";

type Tab = "effetti" | "toni";
type Sort = "preferiti" | "nome" | "marca";
const TAB_KEY = "thak.casella.scheda";
const SORT_KEY = "thak.casella.ordine";
const collator = new Intl.Collator("it", { sensitivity: "base", numeric: true });
const SORTS: { sort: Sort; nome: string; soloEffetti?: boolean }[] = [
  { sort: "preferiti", nome: "Preferiti prima" },
  { sort: "nome", nome: "Nome A–Z" },
  { sort: "marca", nome: "Marca", soloEffetti: true },
];

interface Tile {
  tipo: "plugin" | "preset";
  id: number;
  nome: string;
  marca: string;
  sub: string;
  strumento?: string;
  immagine: string | null;
  generica: boolean;
  fav: boolean;
}

function saved<T extends string>(key: string, ok: readonly T[], def: T): T {
  try {
    const v = localStorage.getItem(key) as T | null;
    return v && ok.includes(v) ? v : def;
  } catch {
    return def;
  }
}

function remember(key: string, v: string) {
  try {
    localStorage.setItem(key, v);
  } catch {
    // archivio non disponibile: la scelta non si ricorda, il resto funziona
  }
}

const cap = (s: string) => tr(s.charAt(0).toUpperCase() + s.slice(1));

/**
 * Al posto della casella FX di REAPER: solo effetti e toni, nelle proporzioni della casella. A
 * sinistra ordine e categorie (strumenti per i toni), a destra 4 copertine per riga. Ricerca, schede
 * (Tab per passare dall'una all'altra), frecce e Invio; clic o Invio caricano sulla traccia della
 * casella e la finestra si chiude (Esc la chiude senza caricare: vedi lib/casella.ts).
 */
export function Casella() {
  const lib = useStore((s) => s.lib);
  const items = useStore((s) => s.items);
  const error = useStore((s) => s.bridgeError);
  const loading = useStore((s) => s.loading);
  const [tab, setTabState] = useState<Tab>(() => saved(TAB_KEY, ["effetti", "toni"] as const, "effetti"));
  const [sort, setSortState] = useState<Sort>(() => saved(SORT_KEY, ["preferiti", "nome", "marca"] as const, "preferiti"));
  const [q, setQ] = useState("");
  const [cat, setCat] = useState<string | null>(null);
  const [strumento, setStrumento] = useState<string | null>(null);
  const [cur, setCur] = useState(0);
  const [track, setTrack] = useState<string | null>(null);
  const input = useRef<HTMLInputElement>(null);
  const grid = useRef<HTMLDivElement>(null);

  const setTab = (t: Tab) => {
    setTabState(t);
    setCur(0);
    remember(TAB_KEY, t);
    input.current?.focus();
  };
  const setSort = (v: Sort) => {
    setSortState(v);
    setCur(0);
    remember(SORT_KEY, v);
    input.current?.focus();
  };
  const pickGroup = (c: string | null) => {
    if (tab === "toni") setStrumento(c);
    else setCat(c);
    setCur(0);
    input.current?.focus();
  };

  useEffect(() => {
    useStore.getState().reload();
    const focus = () => {
      input.current?.focus();
      input.current?.select();
    };
    const unOpen = listen<{ track_name: string | null }>("casella-open", (e) => {
      setTrack(e.payload.track_name);
      setQ("");
      setCur(0);
      useStore.setState({ bridgeError: null });
      useStore.getState().reload();
      focus();
      setTimeout(focus, 60); // dopo che la finestra ha preso il fuoco
    });
    const unLib = listen("library-changed", () => useStore.getState().reload());
    return () => {
      unOpen.then((f) => f());
      unLib.then((f) => f());
    };
  }, []);

  const nEffetti = useMemo(() => items.filter((i) => i.p.stato !== "mancante").length, [items]);
  const groups: [string, number][] = useMemo(() => {
    if (tab === "effetti") return facets(items).categorie;
    return STRUMENTI.map((s) => [s, lib.preset.filter((p) => p.strumento === s).length] as [string, number]).filter(([, n]) => n > 0);
  }, [tab, items, lib.preset]);
  const group = tab === "effetti" ? cat : strumento;
  const sortShown = tab === "toni" && sort === "marca" ? "preferiti" : sort;

  const tiles: Tile[] = useMemo(() => {
    let list: Tile[];
    if (tab === "toni") {
      list = filterPresets(lib.preset, { kind: "preset", strumento }, q, NO_FILTERS, lib.tag).map((p) => {
        const cov = coverPluginId(p);
        const cp = cov != null ? lib.plugin.find((x) => x.id === cov) : null;
        const n = p.varianti.length;
        return {
          tipo: "preset",
          id: p.id,
          nome: p.nome,
          marca: "",
          sub: `${cap(p.strumento)}${n > 1 ? ` · ${tr("{n} varianti", { n })}` : ""}`,
          strumento: p.strumento,
          immagine: cp?.immagine ?? null,
          generica: cp?.immagine_generica ?? false,
          fav: p.preferito,
        };
      });
    } else {
      list = filterItems(items, { kind: "tutti" }, q, { ...NO_FILTERS, categoria: cat }, lib.deck)
        .filter((i) => i.p.stato !== "mancante")
        .map((i) => ({
          tipo: "plugin",
          id: i.p.id,
          nome: i.p.nome,
          marca: i.p.marca ?? "",
          sub: `${i.p.marca ?? "—"} · ${i.p.formato}`,
          immagine: i.p.immagine,
          generica: i.p.immagine_generica,
          fav: i.p.preferito,
        }));
    }
    if (sortShown === "nome") return [...list].sort((a, b) => collator.compare(a.nome, b.nome));
    if (sortShown === "marca") return [...list].sort((a, b) => collator.compare(a.marca, b.marca) || collator.compare(a.nome, b.nome));
    return list; // preferiti prima, poi per nome: l'ordine della libreria
  }, [tab, sortShown, q, cat, strumento, items, lib]);

  // la voce scelta resta visibile scorrendo con le frecce
  useEffect(() => {
    grid.current?.querySelector<HTMLElement>(`[data-i="${cur}"]`)?.scrollIntoView({ block: "nearest" });
  }, [cur]);

  const load = (t: Tile | undefined) => {
    if (!t) return;
    const st = useStore.getState();
    if (t.tipo === "plugin") st.loadPlugin(t.id);
    else st.loadPreset(t.id);
  };

  const cols = () => {
    const g = grid.current;
    return g ? Math.max(1, getComputedStyle(g).gridTemplateColumns.split(" ").length) : 1;
  };

  const onKey = (e: React.KeyboardEvent) => {
    const last = tiles.length - 1;
    const move = (d: number) => {
      e.preventDefault();
      setCur((c) => Math.min(Math.max(c + d, 0), Math.max(last, 0)));
    };
    const inSearch = e.target === input.current;
    if (e.key === "Tab" && !e.ctrlKey && !e.altKey) {
      e.preventDefault();
      setTab(tab === "effetti" ? "toni" : "effetti");
    } else if (e.key === "ArrowDown") move(cols());
    else if (e.key === "ArrowUp") move(-cols());
    else if (e.key === "ArrowRight" && (!inSearch || !q)) move(1);
    else if (e.key === "ArrowLeft" && (!inSearch || !q)) move(-1);
    else if (e.key === "Enter") {
      e.preventDefault();
      load(tiles[cur]);
    }
  };

  return (
    <div className="casella" onKeyDown={onKey}>
      <div className="casella-head">
        <div className="edge casella-search">
          <input
            ref={input}
            className="field"
            autoFocus
            placeholder={tab === "effetti" ? tr("Cerca un effetto") : tr("Cerca un tono")}
            value={q}
            onChange={(e) => {
              setQ(e.target.value);
              setCur(0);
            }}
          />
        </div>
        <div className="mono casella-target" title={tr("Traccia di destinazione")}>
          {track ? <>→ <b>{track}</b></> : `→ ${tr("traccia selezionata")}`}
        </div>
      </div>
      <div className="casella-tabs" role="tablist">
        {(["effetti", "toni"] as Tab[]).map((t) => (
          <button key={t} role="tab" aria-selected={tab === t} className="casella-tab" onClick={() => setTab(t)}>
            {t === "effetti" ? tr("Effetti") : tr("Toni")}
            <span className="mono casella-count">{t === "effetti" ? nEffetti : lib.preset.length}</span>
          </button>
        ))}
      </div>
      <div className="casella-body">
        <nav className="casella-side">
          <div className="title ash casella-side-h">{tr("Ordina")}</div>
          {SORTS.filter((x) => !x.soloEffetti || tab === "effetti").map((x) => (
            <button key={x.sort} className="casella-side-row" aria-pressed={sortShown === x.sort} onClick={() => setSort(x.sort)}>
              {tr(x.nome)}
            </button>
          ))}
          <div className="title ash casella-side-h">{tab === "effetti" ? tr("Categorie") : tr("Strumenti")}</div>
          <div className="casella-side-list">
            <button className="casella-side-row" aria-pressed={group == null} onClick={() => pickGroup(null)}>
              <span className="casella-side-name">{tr("Tutti")}</span>
              <span className="mono casella-side-n">{tab === "effetti" ? nEffetti : lib.preset.length}</span>
            </button>
            {groups.map(([c, n]) => (
              <button key={c} className="casella-side-row" aria-pressed={group === c} onClick={() => pickGroup(c)}>
                <span className="casella-side-name">
                  {tab === "toni" && <InstrumentIcon strumento={c} size={11} />} {tab === "toni" ? cap(c) : tr(c)}
                </span>
                <span className="mono casella-side-n">{n}</span>
              </button>
            ))}
          </div>
        </nav>
        <div className="casella-grid" ref={grid} role="listbox">
          {tiles.map((t, i) => (
            <button
              key={`${t.tipo}${t.id}`}
              data-i={i}
              role="option"
              aria-selected={i === cur}
              className={`casella-tile${t.tipo === "preset" ? " preset" : ""}`}
              onMouseEnter={() => setCur(i)}
              onClick={() => load(t)}
            >
              <span className="casella-thumb">
                {t.immagine ? <img src={convertFileSrc(t.immagine)} alt="" loading="lazy" className={t.generica ? "generic" : ""} /> : <span className="casella-noimg">{t.nome}</span>}
                {t.fav && <span className="casella-fav">★</span>}
              </span>
              <span className="casella-name">{t.nome}</span>
              <span className="mono dust casella-sub">
                {t.strumento && <InstrumentIcon strumento={t.strumento} size={10} />} {t.sub.toUpperCase()}
              </span>
            </button>
          ))}
          {!tiles.length && <p className="dust casella-empty">{q.trim() ? tr("Nessun risultato") : tab === "toni" ? tr("Nessun tono salvato") : tr("Nessun effetto")}</p>}
        </div>
      </div>
      <div className="mono casella-foot">
        {error ? <span className="fault">{error}</span> : loading > 0 ? <span>{tr("Caricamento…")}</span> : <span className="dust">{tr("Invio carica · Tab cambia scheda · Esc chiude")}</span>}
      </div>
    </div>
  );
}
