import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { formatCombo } from "../lib/keys";
import { api, captureApi } from "../lib/library";
import { liveApi } from "../lib/live";
import { useStore } from "../store";
import { setPluginImage } from "./Card";
import { formsApi, RING_POS, type Voce } from "../lib/forms";

/** Sottomenu dell'Anello: le 8 posizioni con l'occupante attuale; la voce si sposta, non si duplica. */
function RingMenu({ tipo, id, done }: { tipo: Voce["tipo"]; id: number; done: (op: () => Promise<unknown>) => void }) {
  const [ring, setRing] = useState<(Voce | null)[] | null>(null);
  useEffect(() => {
    formsApi.ringList().then(setRing).catch(() => setRing([]));
  }, []);
  if (!ring) return null;
  const at = ring.findIndex((v) => v?.tipo === tipo && v.id === id);
  return (
    <>
      <div className="menu-sep" />
      <div className="menu-head title">Anello · posizione</div>
      <div className="menu-ring">
        {RING_POS.map((pos, i) => (
          <button
            key={i}
            className="chip"
            aria-pressed={at === i}
            title={`${i + 1} · ${pos}${ring[i] && at !== i ? ` (ora: ${ring[i]!.nome})` : ""}`}
            onClick={() => done(() => formsApi.ringSet(i, tipo, id))}
          >
            {i + 1}
            {ring[i] && at !== i ? <span className="ring-dot" /> : null}
          </button>
        ))}
      </div>
      {at >= 0 && <button className="menu-item" onClick={() => done(() => formsApi.ringClear(at))}>Togli dall'Anello</button>}
      <button className="menu-item" title="Nessuna posizione fissata: l'Anello mostra i primi 8 preferiti" onClick={() => done(() => formsApi.ringReset())}>Anello dai preferiti</button>
    </>
  );
}

/** Dialogo di Windows per scegliere un'immagine (alternativa al trascinamento). */
function pickImage(id: number) {
  const input = document.createElement("input");
  input.type = "file";
  input.accept = "image/*";
  input.onchange = () => {
    const f = input.files?.[0];
    if (f) setPluginImage(id, f);
  };
  input.click();
}

/** Menu contestuale di carte, deck e tag. Si chiude con un clic fuori o con Esc. */
export function ContextMenu() {
  const { menu, lib, scope, keymap, set, run, toggleFavorite, unassign, loadPreset, togglePresetFavorite, loadPlugin, loadVariant } = useStore();
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState({ x: 0, y: 0 });

  useEffect(() => {
    if (!menu) return;
    const close = (e: MouseEvent | KeyboardEvent) => {
      if (e instanceof KeyboardEvent ? e.key === "Escape" : !ref.current?.contains(e.target as Node)) set({ menu: null });
    };
    window.addEventListener("mousedown", close);
    window.addEventListener("keydown", close);
    return () => {
      window.removeEventListener("mousedown", close);
      window.removeEventListener("keydown", close);
    };
  }, [menu, set]);

  // tiene il menu dentro la finestra
  useLayoutEffect(() => {
    if (!menu || !ref.current) return;
    const r = ref.current.getBoundingClientRect();
    setPos({ x: Math.min(menu.x, innerWidth - r.width - 4), y: Math.min(menu.y, innerHeight - r.height - 4) });
  }, [menu]);

  if (!menu) return null;
  const done = (op: () => Promise<unknown>) => {
    set({ menu: null });
    run(op);
  };

  let body: React.ReactNode = null;
  if (menu.kind === "plugin") {
    const p = lib.plugin.find((x) => x.id === menu.id);
    if (!p) return null;
    body = (
      <>
        <div className="menu-head mono">{p.nome}</div>
        <button className="menu-item" onClick={() => { set({ menu: null }); loadPlugin(p.id, "take"); }}>
          Carica sull'item selezionato (take FX) <span className="mono dust" style={{ marginLeft: "auto" }}>Alt+clic</span>
        </button>
        {lib.varianti.some((v) => v.plugin_id === p.id) && (
          <>
            <div className="menu-sep" />
            <div className="menu-head title">Varianti <span className="mono dust">· Alt: take</span></div>
            {lib.varianti.filter((v) => v.plugin_id === p.id).map((v) => (
              <button key={v.id} className="menu-item" title={v.preset} onClick={(e) => { set({ menu: null }); loadVariant(v.id, e.altKey ? "take" : "track"); }}>
                {v.nome}
                {keymap.filter((m) => m.tipo === "variante_plugin" && m.ref === String(v.id)).map((m) => (
                  <span key={m.codice} className="mono ash" style={{ marginLeft: "auto" }}>{formatCombo(m.codice)}</span>
                ))}
              </button>
            ))}
          </>
        )}
        <button className="menu-item" onClick={() => set({ menu: null, dialog: { kind: "varianti_plugin", id: p.id } })}>Varianti (preset)…</button>
        <div className="menu-sep" />
        <button className="menu-item" onClick={() => { set({ menu: null }); toggleFavorite(p.id); }}>
          {p.preferito ? "Togli dai preferiti" : "Aggiungi ai preferiti"} <span className="mono dust" style={{ marginLeft: "auto" }}>Ctrl+D</span>
        </button>
        <button className="menu-item" onClick={() => set({ menu: null, assigning: { target: { tipo: "plugin", id: p.id, nome: p.nome } } })}>
          Assegna tasto…
        </button>
        <button className="menu-item" onClick={() => { set({ menu: null }); useStore.setState({ midiAssigning: { tipo: "plugin", id: p.id, nome: p.nome } }); }}>
          Assegna MIDI…
        </button>
        {keymap.filter((m) => m.tipo === "plugin" && m.ref === String(p.id)).map((m) => (
          <button key={m.codice} className="menu-item" onClick={() => { set({ menu: null }); unassign(m.codice); }}>
            Togli tasto <span className="mono ash" style={{ marginLeft: "auto" }}>{formatCombo(m.codice)}</span>
          </button>
        ))}
        {scope.kind === "deck" && (
          <button className="menu-item" onClick={() => done(() => api.deckRemove(scope.id, p.id))}>Togli da questo deck</button>
        )}
        <div className="menu-sep" />
        <button className="menu-item" onClick={() => { set({ menu: null }); pickImage(p.id); }}>
          Scegli immagine… <span className="mono dust" style={{ marginLeft: "auto" }}>o trascinala</span>
        </button>
        {p.immagine && (
          <button className="menu-item" onClick={() => done(() => captureApi.imageClear(p.id))}>
            {p.immagine_manuale ? "Togli l'immagine scelta" : "Togli l'immagine catturata"}
          </button>
        )}
        <RingMenu tipo="plugin" id={p.id} done={done} />
        <div className="menu-sep" />
        <div className="menu-head title">Aggiungi a deck</div>
        {lib.deck.length === 0 && <div className="menu-head mono">Nessun deck: crealo con + nella barra laterale</div>}
        {lib.deck.map((d) => {
          const inDeck = d.plugin.includes(p.id);
          return (
            <button key={d.id} className="menu-item" onClick={() => done(() => (inDeck ? api.deckRemove(d.id, p.id) : api.deckAdd(d.id, p.id)))}>
              <span className="check">{inDeck ? "✓" : ""}</span>{d.nome}
            </button>
          );
        })}
        <div className="menu-sep" />
        <div className="menu-head title">Tag</div>
        {lib.tag.map((t) => {
          const on = p.tag.includes(t.id);
          return (
            <button key={t.id} className="menu-item" onClick={() => done(() => api.tagAssign(p.id, t.id, !on))}>
              <span className="check">{on ? "✓" : ""}</span>{t.nome}
            </button>
          );
        })}
        <input
          placeholder="Nuovo tag… (Invio)"
          onKeyDown={(e) => {
            const nome = e.currentTarget.value.trim();
            if (e.key === "Enter" && nome) done(async () => api.tagAssign(p.id, await api.tagCreate(nome), true));
          }}
        />
      </>
    );
  } else if (menu.kind === "preset") {
    const pr = lib.preset.find((x) => x.id === menu.id);
    if (!pr) return null;
    const close = () => set({ menu: null });
    body = (
      <>
        <div className="menu-head mono">{pr.nome}</div>
        <button className="menu-item" onClick={() => { close(); loadPreset(pr.id); }}>Carica in coda alla catena</button>
        <button className="menu-item" onClick={() => { close(); loadPreset(pr.id, null, "replace"); }}>Sostituisci la catena…</button>
        <button className="menu-item" onClick={() => { close(); loadPreset(pr.id, null, "append", false, "take"); }}>
          Carica sull'item selezionato (take FX) <span className="mono dust" style={{ marginLeft: "auto" }}>Alt+clic</span>
        </button>
        {pr.varianti.length > 1 && (
          <>
            <div className="menu-sep" />
            <div className="menu-head title">Varianti</div>
            {pr.varianti.map((v, i) => (
              <button key={v.id} className="menu-item" onClick={(e) => { close(); loadPreset(pr.id, v.id, "append", false, e.altKey ? "take" : "track"); }}>
                {v.nome} <span className="mono dust" style={{ marginLeft: "auto" }}>{i === 0 ? "DEFAULT · " : ""}{v.fx.length} FX</span>
              </button>
            ))}
          </>
        )}
        <div className="menu-sep" />
        <button className="menu-item" onClick={() => set({ menu: null, dialog: { kind: "modifica", id: pr.id } })}>Modifica, varianti, copertina…</button>
        <button className="menu-item" onClick={() => { close(); togglePresetFavorite(pr.id); }}>{pr.preferito ? "Togli dai preferiti" : "Aggiungi ai preferiti"}</button>
        <button className="menu-item" onClick={() => set({ menu: null, assigning: { target: { tipo: "preset", id: pr.id, nome: pr.nome } } })}>Assegna tasto…</button>
        <button className="menu-item" onClick={() => { close(); useStore.setState({ midiAssigning: { tipo: "preset", id: pr.id, nome: pr.nome } }); }}>Assegna MIDI…</button>
        <button
          className="menu-item"
          onClick={() => done(async () => {
            const pos = await liveApi.add(pr.id, null);
            useStore.setState({ lastAction: { nome: `${pr.nome} → banco live, posizione ${pos}`, ms: 0 } });
          })}
        >
          Aggiungi al banco live
        </button>
        <RingMenu tipo="preset" id={pr.id} done={done} />
        {keymap.filter((m) => m.tipo === "preset" && m.ref === String(pr.id)).map((m) => (
          <button key={m.codice} className="menu-item" onClick={() => { close(); unassign(m.codice); }}>
            Togli tasto <span className="mono ash" style={{ marginLeft: "auto" }}>{formatCombo(m.codice)}</span>
          </button>
        ))}
      </>
    );
  } else if (menu.kind === "deck") {
    const d = lib.deck.find((x) => x.id === menu.id);
    if (!d) return null;
    body = (
      <>
        <div className="menu-head mono">{d.nome}</div>
        <button className="menu-item" onClick={() => done(() => api.deckSetPinned(d.id, !d.fissato))}>{d.fissato ? "Sblocca" : "Fissa in cima"}</button>
        <button
          className="menu-item danger"
          onClick={() => {
            if (scope.kind === "deck" && scope.id === d.id) set({ scope: { kind: "tutti" } });
            done(() => api.deckDelete(d.id));
          }}
        >
          Elimina deck (i plugin restano)
        </button>
      </>
    );
  } else {
    const t = lib.tag.find((x) => x.id === menu.id);
    if (!t) return null;
    body = (
      <>
        <div className="menu-head mono">{t.nome}</div>
        <button
          className="menu-item danger"
          onClick={() => {
            if (scope.kind === "tag" && scope.id === t.id) set({ scope: { kind: "tutti" } });
            done(() => api.tagDelete(t.id));
          }}
        >
          Elimina tag
        </button>
      </>
    );
  }

  return (
    <div className="menu" ref={ref} style={{ left: pos.x, top: pos.y }}>
      <div className="menu-in">{body}</div>
    </div>
  );
}
