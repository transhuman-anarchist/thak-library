import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { statusLabel } from "../bridge";
import { attention, healthApi } from "../lib/health";
import { facets, SENZA_CATEGORIA, type Scope } from "../lib/filter";
import { api } from "../lib/library";
import { useStore, type View } from "../store";
import { PLUGIN_MIME } from "./Card";
import { InstrumentIcon, Monogram, PinIcon, PlusIcon, StarIcon, UiIcon, type UiIconName } from "./icons";
import { STRUMENTI } from "../lib/library";
import { openSupport } from "./Support";
import { tr } from "../lib/i18n";

const same = (a: Scope, b: Scope) => JSON.stringify(a) === JSON.stringify(b);
const DECK_MIME = "application/x-thak-deck";

function Item({ scope, label, count, icon }: { scope: Scope; label: string; count?: number; icon?: React.ReactNode }) {
  const current = useStore((s) => same(s.scope, scope) && s.view !== "salute" && s.view !== "live");
  const set = useStore((s) => s.set);
  return (
    <button className="side-item" aria-current={current} onClick={() => set({ scope })}>
      {icon}
      <span className="label">{label}</span>
      {count != null && <span className="count">{count}</span>}
    </button>
  );
}

function Decks() {
  const { lib, scope, set, run } = useStore();
  const [creating, setCreating] = useState(false);
  const [editing, setEditing] = useState<number | null>(null);
  const [dropOn, setDropOn] = useState<number | null>(null);
  const [dragging, setDragging] = useState<number | null>(null);

  const commit = (fn: () => Promise<unknown>) => run(fn);
  const reorder = (from: number, to: number) => {
    const ids = lib.deck.map((d) => d.id).filter((id) => id !== from);
    ids.splice(ids.indexOf(to), 0, from);
    commit(() => api.deckReorder(ids));
  };

  return (
    <div className="side-sec">
      <div className="side-sec-head">
        <span className="title">Deck</span>
        <button className="icon-btn" title={tr("Nuovo deck")} onClick={() => setCreating(true)}>
          <PlusIcon />
        </button>
      </div>
      {lib.deck.map((d) => {
        const current = scope.kind === "deck" && scope.id === d.id;
        return (
          <div
            key={d.id}
            className={`side-item${dropOn === d.id ? " drop" : ""}${dragging === d.id ? " dragging" : ""}`}
            aria-current={current}
            role="button"
            draggable={editing !== d.id}
            onClick={() => set({ scope: { kind: "deck", id: d.id } })}
            onDoubleClick={() => setEditing(d.id)}
            onContextMenu={(e) => {
              e.preventDefault();
              set({ menu: { x: e.clientX, y: e.clientY, kind: "deck", id: d.id } });
            }}
            onDragStart={(e) => {
              e.dataTransfer.setData(DECK_MIME, String(d.id));
              setDragging(d.id);
            }}
            onDragEnd={() => setDragging(null)}
            onDragOver={(e) => {
              if (e.dataTransfer.types.includes(PLUGIN_MIME) || e.dataTransfer.types.includes(DECK_MIME)) {
                e.preventDefault();
                setDropOn(d.id);
              }
            }}
            onDragLeave={() => setDropOn(null)}
            onDrop={(e) => {
              setDropOn(null);
              const plugin = e.dataTransfer.getData(PLUGIN_MIME);
              const deck = e.dataTransfer.getData(DECK_MIME);
              if (plugin) commit(() => api.deckAdd(d.id, Number(plugin)));
              else if (deck && Number(deck) !== d.id) reorder(Number(deck), d.id);
            }}
          >
            {editing === d.id ? (
              <input
                autoFocus
                defaultValue={d.nome}
                onBlur={(e) => {
                  setEditing(null);
                  if (e.target.value.trim() && e.target.value !== d.nome) commit(() => api.deckRename(d.id, e.target.value));
                }}
                onKeyDown={(e) => {
                  if (e.key === "Enter") e.currentTarget.blur();
                  if (e.key === "Escape") setEditing(null);
                }}
                onClick={(e) => e.stopPropagation()}
              />
            ) : (
              <span className="label">{d.nome}</span>
            )}
            <span className="count">{d.plugin.length}</span>
            <button
              className="icon-btn"
              aria-pressed={d.fissato}
              title={d.fissato ? tr("Sblocca") : tr("Fissa in cima")}
              onClick={(e) => {
                e.stopPropagation();
                commit(() => api.deckSetPinned(d.id, !d.fissato));
              }}
            >
              <PinIcon />
            </button>
          </div>
        );
      })}
      {creating && (
        <div className="side-item">
          <input
            autoFocus
            placeholder={tr("Nome del deck")}
            onBlur={(e) => {
              setCreating(false);
              if (e.target.value.trim()) commit(() => api.deckCreate(e.target.value));
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter") e.currentTarget.blur();
              if (e.key === "Escape") {
                e.currentTarget.value = "";
                e.currentTarget.blur();
              }
            }}
          />
        </div>
      )}
      {!lib.deck.length && !creating && (
        <button className="side-item ghost" onClick={() => setCreating(true)}>
          <PlusIcon /> <span className="label">{tr("Nuovo deck")}</span>
        </button>
      )}
    </div>
  );
}

/** Voci che aprono un'altra vista (Salute, Live), con un numero facoltativo da guardare. */
function ViewItem({ view, label, icon, badge }: { view: View; label: string; icon: UiIconName; badge?: number }) {
  const current = useStore((s) => s.view === view);
  const set = useStore((s) => s.set);
  return (
    <button className="side-item" aria-current={current} onClick={() => set({ view })}>
      <UiIcon name={icon} size={12} />
      <span className="label">{label}</span>
      {badge ? <span className="side-badge">{badge}</span> : null}
    </button>
  );
}

/** Voci di salute da guardare dall'ultimo controllo. */
function useHealthCount() {
  const [n, setN] = useState(0);
  useEffect(() => {
    const load = () => healthApi.get().then((i) => setN(attention(i.report))).catch(() => {});
    load();
    const un = listen("health-updated", load);
    return () => {
      un.then((f) => f());
    };
  }, []);
  return n;
}

function Tool({ icon, label, onClick }: { icon: UiIconName; label: string; onClick: () => void }) {
  return (
    <button className="side-tool" onClick={onClick}>
      <UiIcon name={icon} size={12} />
      {label}
    </button>
  );
}

export function Sidebar() {
  const { items, lib, status, set } = useStore();
  const f = facets(items);
  const fav = items.filter((i) => i.p.preferito).length + lib.preset.filter((p) => p.preferito).length;
  const total = items.filter((i) => i.p.stato !== "mancante").length;
  const health = useHealthCount();

  return (
    <aside className="side">
      <div className="side-head">
        <span className="side-mark"><Monogram size={30} /></span>
        <span className="steel">Thak Library</span>
        <button className="icon-btn side-settings" title={tr("Impostazioni")} aria-label={tr("Impostazioni")} onClick={() => useStore.setState({ setupOpen: true })}>
          <UiIcon name="impostazioni" size={16} />
        </button>
      </div>
      <nav className="side-scroll">
        <Item scope={{ kind: "preferiti" }} label={tr("Preferiti")} count={fav} icon={<StarIcon filled size={12} />} />
        <Item scope={{ kind: "tutti" }} label={tr("Tutti i plugin")} count={total} icon={<UiIcon name="griglia" size={12} />} />
        <ViewItem view="live" label="Live" icon="live" />
        <ViewItem view="salute" label={tr("Salute")} icon="salute" badge={health} />
        <div className="side-sec">
          <div className="side-sec-head">
            <span className="title">{tr("Preset di tono")}</span>
            <span>
              <button className="icon-btn" title={tr("Importa catene da FXChains")} onClick={() => set({ dialog: { kind: "importa" } })}>
                <span className="mono">↓</span>
              </button>
              <button className="icon-btn" title={tr("Salva tono dalla traccia selezionata")} onClick={() => set({ dialog: { kind: "salva" } })}>
                <PlusIcon />
              </button>
            </span>
          </div>
          <Item scope={{ kind: "preset", strumento: null }} label={tr("Tutti i preset")} count={lib.preset.length} />
          {STRUMENTI.filter((st) => lib.preset.some((p) => p.strumento === st)).map((st) => (
            <Item
              key={st}
              scope={{ kind: "preset", strumento: st }}
              label={tr(st[0].toUpperCase() + st.slice(1))}
              count={lib.preset.filter((p) => p.strumento === st).length}
              icon={<InstrumentIcon strumento={st} size={12} />}
            />
          ))}
          {!lib.preset.length && (
            <button className="side-item ghost" onClick={() => set({ dialog: { kind: "salva" } })}>
              <PlusIcon /> <span className="label">{tr("Salva dalla traccia")}</span>
            </button>
          )}
        </div>
        <Decks />
        {lib.tag.length > 0 && (
          <div className="side-sec">
            <div className="side-sec-head"><span className="title">Tag</span></div>
            {lib.tag.map((t) => (
              <div
                key={t.id}
                onContextMenu={(e) => {
                  e.preventDefault();
                  set({ menu: { x: e.clientX, y: e.clientY, kind: "tag", id: t.id } });
                }}
              >
                <Item scope={{ kind: "tag", id: t.id }} label={t.nome} count={items.filter((i) => i.p.tag.includes(t.id)).length + lib.preset.filter((p) => p.tag.includes(t.id)).length} />
              </div>
            ))}
          </div>
        )}
        <div className="side-sec">
          <div className="side-sec-head"><span className="title">{tr("Categorie")}</span></div>
          {f.categorie.map(([c, n]) => <Item key={c} scope={{ kind: "categoria", nome: c }} label={c} count={n} />)}
          {f.senzaCategoria > 0 && <Item scope={{ kind: "categoria", nome: SENZA_CATEGORIA }} label={tr(SENZA_CATEGORIA)} count={f.senzaCategoria} />}
        </div>
        <div className="side-sec">
          <div className="side-sec-head"><span className="title">{tr("Marche")}</span></div>
          {f.marche.map(([m, n]) => <Item key={m} scope={{ kind: "marca", nome: m }} label={m} count={n} />)}
        </div>
      </nav>
      <div className="side-tools">
        <Tool icon="telecomando" label={tr("Telecomando")} onClick={() => useStore.setState({ remoteOpen: true })} />
        <Tool icon="copertine" label={tr("Copertine")} onClick={() => useStore.setState({ coversOpen: true })} />
      </div>
      <button className="side-support" onClick={openSupport} title={tr("Thak Library è gratuita: contributo volontario, della cifra che vuoi")}>
        <UiIcon name="sostieni" size={12} />
        {tr("Sostieni Thak")}
      </button>
      <div
        className={`status ${status?.connected ? "on" : "off"}`}
        role="button"
        title={status?.connected ? `${status.reaper ?? ""} · ${tr("procedura guidata")}` : tr("Apri la procedura guidata")}
        onClick={() => useStore.setState({ setupOpen: true })}
      >
        <span className="dot" />
        {statusLabel(status)}
      </div>
    </aside>
  );
}
