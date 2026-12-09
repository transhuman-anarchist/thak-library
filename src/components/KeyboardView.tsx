import { useEffect, useMemo, useState } from "react";
import { FORMS } from "../lib/forms";
import type { Item } from "../lib/filter";
import {
  actionCommand,
  combo,
  comboFromEvent,
  formatCombo,
  keyText,
  LOADS,
  keysApi,
  mappingLabel,
  MAIN_ROWS,
  NAV_ROWS,
  NUM_ROWS,
  parseCombo,
  searchActions,
  writesText,
  type HotkeyStatus,
  type KeyDef,
  type Mods,
} from "../lib/keys";
import { MidiPanel } from "./Midi";
import { useStore } from "../store";
import { PLUGIN_MIME, PRESET_MIME } from "./Card";
import type { Preset } from "../lib/library";
import { Grid, useWidth } from "./Grid";
import { tr } from "../lib/i18n";

const MOD_KEYS: Record<string, keyof Mods> = {
  ControlLeft: "ctrl", ControlRight: "ctrl", AltLeft: "alt", ShiftLeft: "shift", ShiftRight: "shift",
};

function Key({ d, u, mods, sel, onSelect }: { d: KeyDef; u: number; mods: Mods; sel: string | null; onSelect: (c: string) => void }) {
  const keymap = useStore((s) => s.keymap);
  const shortcuts = useStore((s) => s.shortcuts);
  const lib = useStore((s) => s.lib);
  const requestAssign = useStore((s) => s.requestAssign);
  const [over, setOver] = useState(false);
  const w = (d.w ?? 1) * u - 4;
  if (!d.code) return <div style={{ width: (d.w ?? 1) * u }} />;

  const mod = MOD_KEYS[d.code];
  if (d.fixed) {
    return (
      <button
        className="key fixed"
        style={{ width: w, height: u - 4 }}
        aria-pressed={mod ? mods[mod] : undefined}
        disabled={!mod}
        data-mod={mod /* Ctrl, Alt e Shift cambiano livello: clic gestito dalla tastiera */}
      >
        <span className="key-label">{keyText(d.label)}</span>
      </button>
    );
  }

  const c = combo(d.code, mods);
  const m = keymap.find((x) => x.codice === c);
  const reaper = shortcuts[c] ?? [];
  const name = m ? mappingLabel(m, lib) : null;
  const tip = [
    formatCombo(c),
    name ? `Thak Library: ${name}` : null,
    reaper.length ? `REAPER: ${reaper.map((r) => r.name).join(" · ")}` : null,
  ].filter(Boolean).join("\n");

  return (
    <button
      className={`key${m ? " mapped" : ""}${reaper.length ? " used" : ""}${over ? " over" : ""}`}
      style={{ width: w, height: u - 4 }}
      aria-pressed={sel === c}
      title={tip}
      onClick={() => onSelect(c)}
      onDragOver={(e) => {
        if (e.dataTransfer.types.includes(PLUGIN_MIME) || e.dataTransfer.types.includes(PRESET_MIME)) {
          e.preventDefault();
          setOver(true);
        }
      }}
      onDragLeave={() => setOver(false)}
      onDrop={(e) => {
        setOver(false);
        const tone = e.dataTransfer.getData(PRESET_MIME);
        if (tone) {
          const pr = lib.preset.find((x) => x.id === Number(tone));
          if (pr) {
            onSelect(c);
            requestAssign(c, { tipo: "preset", id: pr.id, nome: pr.nome });
          }
          return;
        }
        const id = Number(e.dataTransfer.getData(PLUGIN_MIME));
        const p = lib.plugin.find((x) => x.id === id);
        if (p) {
          onSelect(c);
          requestAssign(c, { tipo: "plugin", id, nome: p.nome });
        }
      }}
    >
      <span className="key-label">{keyText(d.label)}</span>
      {name && (
        <span className="key-name">
          {m!.tipo === "azione" && <span className="glyph">▸</span>}
          {m!.tipo === "forma" && <span className="glyph signal">◎</span>}
          {(m!.tipo === "preset" || m!.tipo === "variante") && <span className="glyph nebula">◆</span>}
          {m!.tipo === "variante_plugin" && <span className="glyph">◇</span>}
          {name}
        </span>
      )}
    </button>
  );
}

function Block({ rows, u, ...rest }: { rows: KeyDef[][]; u: number; mods: Mods; sel: string | null; onSelect: (c: string) => void }) {
  return (
    <div className="kb-block">
      {rows.map((r, i) => (
        <div className="kb-row" key={i} style={{ height: u, marginBottom: i === 0 ? u * 0.25 : 0 }}>
          {r.map((d, j) => <Key key={d.code || `g${j}`} d={d} u={u} {...rest} />)}
        </div>
      ))}
    </div>
  );
}

/** Dettaglio del tasto selezionato: mappatura, conflitti con REAPER, assegnazione di un'azione. */
function Detail({ sel }: { sel: string | null }) {
  const { keymap, shortcuts, actions, lib, unassign, requestAssign, assign } = useStore();
  const [q, setQ] = useState("");
  const results = useMemo(() => searchActions(actions, q), [actions, q]);
  if (!sel) {
    return (
      <div className="kb-detail">
        <div className="title ash">{tr("Tasto")}</div>
        <p className="ash">{tr("Trascina una carta su un tasto o selezionane uno.")}</p>
      </div>
    );
  }
  const m = keymap.find((x) => x.codice === sel);
  const reaper = shortcuts[sel] ?? [];
  const name = m ? mappingLabel(m, lib) : null;
  return (
    <div className="kb-detail">
      <div className="kb-combo mono">{formatCombo(sel)}</div>
      <div className="title ash">Thak Library</div>
      {m ? (
        <div className="kb-line">
          <span style={{ flex: 1 }}>
            {m.tipo === "azione" && <span className="mono dust">{tr("AZIONE")} · </span>}
            {m.tipo === "forma" && <span className="mono dust">{tr("FORMA")} · </span>}
            {(m.tipo === "preset" || m.tipo === "variante") && <span className="mono dust">{tr("TONO")} · </span>}
            {m.tipo === "variante_plugin" && <span className="mono dust">{tr("VARIANTE")} · </span>}
            {name}
          </span>
          <button className="chip" onClick={() => unassign(sel)}>{tr("Togli")}</button>
        </div>
      ) : (
        <p className="dust">{tr("Libero")}</p>
      )}
      {m && (LOADS as readonly string[]).includes(m.tipo) ? (
        <div className="kb-line">
          <span className="mono dust" style={{ flex: 1 }}>{tr("CARICA SU")}</span>
          {(["track", "take"] as const).map((t) => (
            <button
              key={t}
              className="chip"
              aria-pressed={(m.contesto === "take" ? "take" : "track") === t}
              title={t === "take" ? tr("Item selezionato: take FX, come AudioSuite") : tr("Traccia selezionata (o una nuova)")}
              onClick={() => assign(sel, { tipo: m.tipo as "plugin", id: Number(m.ref), nome: name ?? "", contesto: t === "take" ? "take" : null })}
            >
              {t === "take" ? "ITEM (TAKE FX)" : tr("TRACCIA")}
            </button>
          ))}
        </div>
      ) : null}
      <div className="title ash">REAPER</div>
      {reaper.length ? (
        <ul className="kb-reaper">
          {reaper.map((r) => <li key={r.command} className="warn">{r.name} <span className="mono dust">{r.command}</span></li>)}
        </ul>
      ) : (
        <p className="dust">{actions.length ? tr("Nessuna azione di REAPER") : tr("Nessuna azione nota: collega REAPER e premi AGGIORNA")}</p>
      )}
      {writesText(sel) && <p className="mono dust">{tr("Sospeso in REAPER mentre scrivi in un campo.")}</p>}
      <div className="title ash">{tr("Apri una forma")}</div>
      <div className="kb-forms">
        {FORMS.map((f) => (
          <button key={f.form} className="chip" title={tr(f.desc)} aria-pressed={m?.tipo === "forma" && m.ref === f.form} onClick={() => requestAssign(sel, { tipo: "forma", form: f.form, nome: `${tr("Forma")}: ${tr(f.nome)}` })}>
            {tr(f.nome)}
          </button>
        ))}
      </div>
      <div className="title ash">{tr("Assegna un'azione di REAPER")}</div>
      <div className="edge"><input className="field" placeholder={tr("Nome o ID di comando")} value={q} onChange={(e) => setQ(e.target.value)} /></div>
      <div className="kb-results">
        {results.map((a) => (
          <button key={a.id} className="menu-item" title={a.name} onClick={() => { requestAssign(sel, { tipo: "azione", command: actionCommand(a), nome: a.name }); setQ(""); }}>
            <span className="kb-res-name">{a.name}</span>
            <span className="mono dust">{a.named ?? a.id}</span>
          </button>
        ))}
        {q && !results.length && <p className="dust">{tr("Nessuna azione trovata")}</p>}
      </div>
    </div>
  );
}

/** Vista Mappatura (design §5, Tastiera): tastiera QWERTY italiana sopra, carte da trascinare sotto. */
export function KeyboardView({ items, presets }: { items: Item[]; presets: Preset[] }) {
  const [ref, width] = useWidth<HTMLDivElement>();
  const [mods, setMods] = useState<Mods>({ ctrl: false, alt: false, shift: false });
  const [sel, setSel] = useState<string | null>(null);
  const [hk, setHk] = useState<HotkeyStatus | null>(null);
  const connected = useStore((s) => s.status?.connected ?? false);
  const { refreshReaper, loadKeys, actions } = useStore();

  // 15 + 3 + 4 unità più due spazi da mezza unità
  const u = Math.max(28, Math.min(52, Math.floor((width - 2) / 23)));

  useEffect(() => {
    loadKeys();
    if (connected) refreshReaper();
    const t = setInterval(() => keysApi.status().then(setHk).catch(() => setHk(null)), 1000);
    return () => clearInterval(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // pressione di un tasto fisico: seleziona tasto e livello dei modificatori
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement;
      if (t.closest("input, textarea, select") || useStore.getState().assigning) return;
      const c = comboFromEvent(e);
      if (!c || (e.ctrlKey && ["KeyF", "KeyD"].includes(e.code))) return;
      e.preventDefault();
      const p = parseCombo(c);
      setMods({ ctrl: p.ctrl, alt: p.alt, shift: p.shift });
      setSel(c);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const onSelect = (c: string) => setSel(c);
  const block = { u, mods, sel, onSelect };
  const toggle = (k: keyof Mods) => setMods((m) => ({ ...m, [k]: !m[k] }));

  const hkText = !hk
    ? `${tr("SCORCIATOIE")} · —`
    : hk.active
      ? `${tr("SCORCIATOIE")} · ${tr("ATTIVE IN REAPER")} · ${hk.registered.length}${hk.typing ? ` · ${tr("CAMPO DI TESTO: SOLO CTRL/ALT")}` : ""}`
      : `${tr("SCORCIATOIE")} · ${tr("IN ATTESA DI REAPER")} · ${hk.foreground || "—"}`;

  return (
    <div className="kb-view">
      <div className="kb-panel" ref={ref}>
        <div className="kb-head">
          <span className="title">{tr("Mappatura")}</span>
          {(["ctrl", "alt", "shift"] as const).map((k) => (
            <button key={k} className="chip" aria-pressed={mods[k]} onClick={() => toggle(k)}>{k === "ctrl" ? "CTRL" : k === "alt" ? "ALT" : "SHIFT"}</button>
          ))}
          <span className={`mono ${hk?.active ? "signal" : "dust"}`} title={hk?.failed.length ? tr("Rifiutate da Windows: {k}", { k: hk.failed.join(", ") }) : undefined}>
            {hkText}
            {hk?.failed.length ? <span className="warn"> · {hk.failed.length} {tr("RIFIUTATE")}</span> : null}
          </span>
          <span className="spacer" />
          <span className="mono dust">{actions.length ? `${actions.length} ${tr("AZIONI")}` : tr("AZIONI NON LETTE")}</span>
          <div className="edge"><button className="btn" disabled={!connected} onClick={() => refreshReaper()}>{tr("Aggiorna da REAPER")}</button></div>
        </div>
        {width > 0 && (
          <div
            className="kb"
            onClickCapture={(e) => {
              const mod = (e.target as HTMLElement).closest<HTMLElement>("[data-mod]")?.dataset.mod as keyof Mods | undefined;
              if (mod) toggle(mod);
            }}
          >
            <Block rows={MAIN_ROWS} {...block} />
            <div style={{ width: u / 2 }} />
            <Block rows={NAV_ROWS} {...block} />
            <div style={{ width: u / 2 }} />
            <Block rows={NUM_ROWS} {...block} />
          </div>
        )}
        <div className="kb-legend mono dust">
          <span><i className="lg mapped" /> {tr("ASSEGNATO")}</span>
          <span><i className="lg used" /> {tr("USATO IN REAPER")}</span>
        </div>
      </div>
      <MidiPanel />
      <div className="kb-bottom">
        <Detail sel={sel} />
        <Grid items={items} presets={presets} />
      </div>
    </div>
  );
}
