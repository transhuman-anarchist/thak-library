import { forwardRef } from "react";
import { facets, NO_FILTERS, type Filters } from "../lib/filter";
import { FORMATI } from "../lib/library";
import { useStore, type View } from "../store";
import { StarIcon, UiIcon } from "./icons";
import { tr } from "../lib/i18n";

const VIEWS = [
  { id: "griglia", label: "Griglia" },
  { id: "scaffali", label: "Scaffali" },
  { id: "mappatura", label: "Mappatura" },
] as const;

/** Barra della libreria: ricerca, viste e filtri. Salute, Live e i comandi di servizio stanno nella barra laterale. */
export const Toolbar = forwardRef<HTMLInputElement, { shown: number }>(function Toolbar({ shown }, searchRef) {
  const { query, filters, view, items, lib, set } = useStore();
  const f = facets(items);
  const upd = (p: Partial<Filters>) => set({ filters: { ...filters, ...p } });
  const at = VIEWS.findIndex((v) => v.id === view);
  const active =
    filters.formati.length > 0 || filters.categoria != null || filters.marca != null || filters.tag != null || filters.soloPreferiti;

  return (
    <div className="toolbar">
      <div className="tb-row">
        <div className="edge search">
          <label className="search-in">
            <UiIcon name="cerca" />
            <input
              ref={searchRef}
              className="field"
              placeholder={tr("Cerca")}
              aria-label={tr("Cerca nome, marca, categoria, tag")}
              value={query}
              onChange={(e) => set({ query: e.target.value })}
              onKeyDown={(e) => e.key === "Escape" && set({ query: "" })}
            />
            <button className="kbd" title={tr("Palette dei comandi")} onClick={() => useStore.setState({ paletteOpen: true })}>
              Ctrl K
            </button>
          </label>
        </div>
        <span className="meta" key={shown}>{shown}</span>
        <span className="spacer" />
        <div className="seg" role="tablist" style={{ "--at": at, "--n": VIEWS.length } as React.CSSProperties}>
          {at >= 0 && <span className="seg-mark" aria-hidden />}
          {VIEWS.map((v) => (
            <button key={v.id} role="tab" aria-selected={view === v.id} onClick={() => set({ view: v.id as View })}>
              <UiIcon name={v.id} />
              {tr(v.label)}
            </button>
          ))}
        </div>
      </div>
      <div className="tb-row filters">
        {FORMATI.map((fm) => (
          <button
            key={fm}
            className="chip"
            aria-pressed={filters.formati.includes(fm)}
            onClick={() => upd({ formati: filters.formati.includes(fm) ? filters.formati.filter((x) => x !== fm) : [...filters.formati, fm] })}
          >
            {fm}
          </button>
        ))}
        <span className="tb-sep" />
        <div className="edge sel">
          <select className="field" aria-label={tr("Categoria")} value={filters.categoria ?? ""} onChange={(e) => upd({ categoria: e.target.value || null })}>
            <option value="">{tr("Categoria")}</option>
            {f.categorie.map(([c]) => <option key={c} value={c}>{c}</option>)}
          </select>
        </div>
        <div className="edge sel">
          <select className="field" aria-label={tr("Marca")} value={filters.marca ?? ""} onChange={(e) => upd({ marca: e.target.value || null })}>
            <option value="">{tr("Marca")}</option>
            {f.marche.map(([m]) => <option key={m} value={m}>{m}</option>)}
          </select>
        </div>
        {lib.tag.length > 0 && (
          <div className="edge sel">
            <select className="field" aria-label="Tag" value={filters.tag ?? ""} onChange={(e) => upd({ tag: e.target.value ? Number(e.target.value) : null })}>
              <option value="">Tag</option>
              {lib.tag.map((t) => <option key={t.id} value={t.id}>{t.nome}</option>)}
            </select>
          </div>
        )}
        <button className="chip" aria-pressed={filters.soloPreferiti} title={tr("Solo preferiti")} onClick={() => upd({ soloPreferiti: !filters.soloPreferiti })}>
          <StarIcon size={12} filled={filters.soloPreferiti} />
        </button>
        {active && (
          <button
            className="chip clear"
            onClick={() => set({ filters: NO_FILTERS })}
          >
            {tr("Azzera")}
          </button>
        )}
      </div>
    </div>
  );
});
