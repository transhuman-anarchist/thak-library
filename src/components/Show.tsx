import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { UiIcon } from "./icons";
import { LiveBank } from "./Live";
import { TourButton, useTour } from "./Tour";
import { passiShow } from "./tutorial";
import { Stage } from "./Stage";
import { useStore } from "../store";
import { lang, tr } from "../lib/i18n";
import {
  EFFETTI, LUCE_EFFETTI, LUCE_REAGISCE, PROFILI_LUCE, SORGENTI, SORGENTI_COLPO,
  formatTempo, nuovaReazione, nuovaScena, nuovoLivello, parseDoc, showApi,
  type DmxOutput, type FxValori, type Livello, type Monitor, type OscTarget, type Reazione, type ReaperShowStatus, type Scena,
  type ShowConfig, type ShowDoc, type ShowInfo, type ShowStato, type Sicurezza, type TimecodeTraccia, type UsciteReaper,
} from "../lib/show";
import { MODI, codice, formatCodice } from "../lib/timecode";
import { carico, chiave, contaRitocchi, cueVicino, fissabili, scala, tempo, type Cosa, type Dove, type Ritocchi, type Timeline } from "../lib/fissa";
import { P, PARAMS, PROFILI, TIPO_LIBERO, coloreFaro, formatParam, fromHex, quantize, rgbCss, toHex, type FxNome, type Param } from "../lib/jsfx";
import {
  FUNZIONI, GENERICI, MAX_CANALI, canaliShow, cerca, copia, daOFL, layoutLibero, leggiLibreria, leggiScheda, libero, nuovoId, problema, scheda,
  type CanaleDef, type FaroDef, type Funzione, type ModoDef,
} from "../lib/fari";
import { STRUMENTI_BASE, contaBase, noteBase, tratto, type Analisi, type BaseInfo } from "../lib/base";
import {
  TS_ALTRO, TS_NF, TS_NSC, TS_PAR, TS_TIPI, indirizzi, nomeScena, sceneInTimeline, sovrapposti, tempoScena, type TsStato,
} from "../lib/thakshow";

/**
 * Console live come un unico rack (iterazione 21): una catena di moduli, INGRESSI → SCENA → LUCI →
 * USCITE, con le spie dal vivo; sotto, il pannello del modulo scelto. Le manopole di colpi e fari
 * muovono i parametri dei JSFX in REAPER (là si automatizzano).
 */

type Modulo = "ingressi" | "scena" | "luci" | "uscite";

// ------------------------------------------------------------------ dati

/** Info dello show, stato 4 volte al secondo, documento delle scene. */
function useShow() {
  const [info, setInfo] = useState<ShowInfo | null>(null);
  const [stato, setStato] = useState<ShowStato | null>(null);
  const [doc, setDoc] = useState<ShowDoc>({ scene: [] });
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => {
    showApi.info().then((i) => {
      setInfo(i);
      setStato(i.stato);
      setDoc(parseDoc(i.scene));
    }).catch((e) => setErr(String(e)));
    const t = setInterval(() => showApi.status().then(setStato).catch(() => {}), 250);
    return () => clearInterval(t);
  }, []);
  return { info, setInfo, stato, doc, setDoc, err };
}

/**
 * Progetto REAPER visto dal rack: struttura (ogni 3 s) e valori dei JSFX (2 volte al secondo).
 * Le modifiche si vedono subito e partono raggruppate ogni 60 ms; per poco più di un secondo il
 * valore locale vince su quello letto, così la manopola non salta indietro.
 */
function useReaper() {
  const [st, setSt] = useState<ReaperShowStatus | null>(null);
  const [vals, setVals] = useState<FxValori[]>([]);
  const [err, setErr] = useState<string | null>(null);
  const locali = useRef(new Map<string, { v: number; t: number }>());
  const coda = useRef(new Map<string, Map<number, number>>());
  const inVolo = useRef(false);
  // ritocchi dall'ultima volta che si è fissato: parametro → valore prima del primo ritocco
  const ritocchi = useRef<Ritocchi>(new Map());
  const [nRitocchi, setNRitocchi] = useState(0);
  const valsRef = useRef<FxValori[]>([]);
  valsRef.current = vals;

  const loadStatus = useCallback(() => showApi.reaper<ReaperShowStatus>("show_status").then((s) => { setSt(s); setErr(null); }).catch((e) => setErr(String(e))), []);
  const loadValues = useCallback(() => showApi.reaper<{ tracce: FxValori[] }>("show_values").then((r) => {
    const ora = performance.now();
    setVals(r.tracce.map((x) => ({
      ...x,
      valori: x.valori.map((v, i) => {
        const l = locali.current.get(`${x.guid}:${x.fx}:${i}`);
        return l && ora - l.t < 1200 ? l.v : v;
      }),
    })));
  }).catch(() => {}), []);

  useEffect(() => {
    loadStatus();
    loadValues();
    const a = setInterval(loadStatus, 3000);
    const b = setInterval(loadValues, 500);
    const c = setInterval(() => {
      if (inVolo.current || coda.current.size === 0) return;
      const lavoro = [...coda.current.entries()];
      coda.current.clear();
      inVolo.current = true;
      Promise.all(lavoro.map(([k, m]) => {
        const [guid, fx] = k.split("|");
        return showApi.reaper("show_fx_set", { guid, fx, set: [...m.entries()] }).catch((e) => setErr(String(e)));
      })).finally(() => (inVolo.current = false));
    }, 60);
    return () => [a, b, c].forEach(clearInterval);
  }, [loadStatus, loadValues]);

  const set = useCallback((guid: string, fx: FxNome, coppie: [number, number][]) => {
    const ora = performance.now();
    const k = `${guid}|${fx}`;
    const m = coda.current.get(k) ?? new Map<number, number>();
    const x = valsRef.current.find((y) => y.guid === guid && y.fx === fx);
    const rit = ritocchi.current.get(k) ?? new Map<number, number>();
    for (const [p, v] of coppie) {
      if (x && !rit.has(p) && x.valori[p] !== undefined && x.valori[p] !== v) rit.set(p, x.valori[p]);
      m.set(p, v);
      locali.current.set(`${guid}:${fx}:${p}`, { v, t: ora });
    }
    coda.current.set(k, m);
    if (rit.size) ritocchi.current.set(k, rit);
    setNRitocchi(contaRitocchi(valsRef.current, ritocchi.current));
    setVals((list) => list.map((x) => x.guid === guid && x.fx === fx ? { ...x, valori: x.valori.map((v, i) => coppie.find(([p]) => p === i)?.[1] ?? v) } : x));
  }, []);

  /** Comando del ponte che cambia la struttura: poi si rilegge tutto. */
  const run = useCallback((cmd: string, args?: Record<string, unknown>) =>
    showApi.reaper(cmd, args).then((r) => { loadStatus(); loadValues(); setErr(null); return r; }).catch((e) => { setErr(String(e)); throw e; }), [loadStatus, loadValues]);

  /**
   * Fissa sulla timeline l'aspetto dei fari (tutti, o solo `guid`): i valori partono prima,
   * poi il ponte scrive i punti di automazione. Dopo, i ritocchi di quei fari ripartono da zero.
   */
  const fix = useCallback(async (o: { dove: Dove; cosa: Cosa; sfumatura: number; guid?: string }) => {
    const fari = valsRef.current.filter((x) => (x.fx === "Thak Luce" || x.fx === "Thak Canali") && (!o.guid || x.guid === o.guid));
    const luci = carico(fari, o.cosa, ritocchi.current);
    if (luci.length === 0) throw new Error(o.cosa === "ritocchi" ? tr("Niente da fissare: muovi prima un colore o un'intensità, o scegli «Aspetto intero».") : tr("Nessun faro da fissare."));
    // le modifiche in coda devono arrivare a REAPER prima dei punti
    for (const l of luci) {
      const m = coda.current.get(chiave(l.guid, l.fx));
      if (m?.size) { coda.current.delete(chiave(l.guid, l.fx)); await showApi.reaper("show_fx_set", { guid: l.guid, fx: l.fx, set: [...m.entries()] }); }
    }
    const r = await showApi.reaper<{ t0: number; t1?: number; punti: number; parametri: number }>("show_fix", { dove: o.dove, sfumatura: o.sfumatura, luci });
    for (const l of luci) ritocchi.current.delete(chiave(l.guid, l.fx));
    setNRitocchi(contaRitocchi(valsRef.current, ritocchi.current));
    loadValues();
    return r;
  }, [loadValues]);

  const ritoccato = useCallback((guid: string, fx: string) => {
    const x = valsRef.current.find((y) => y.guid === guid && y.fx === fx);
    const m = ritocchi.current.get(chiave(guid, fx));
    if (!x || !m) return false;
    const ok = fissabili(x);
    return [...m.keys()].some((p) => ok.has(p));
  }, []);

  return { st, vals, err, set, run, fix, nRitocchi, ritoccato };
}

type Reaper = ReturnType<typeof useReaper>;

function useDmx(ms = 200) {
  const [u, setU] = useState<number[][]>([]);
  useEffect(() => {
    const t = setInterval(() => showApi.dmxSnapshot().then(setU).catch(() => {}), ms);
    return () => clearInterval(t);
  }, [ms]);
  return u;
}

const quiet = (p: Promise<unknown>) => p.catch(() => {});
/** Nome di uno strumento o di una sorgente con l'iniziale maiuscola (è la chiave del dizionario). */
const cap = (s: string) => (s ? s[0].toUpperCase() + s.slice(1) : s);

// ------------------------------------------------------------------ comandi di base

function Knob({ p, value, onChange, size = 44, label, auto }: { p: Param; value: number; onChange: (v: number) => void; size?: number; label?: string; auto?: boolean }) {
  const drag = useRef<{ y: number; v: number } | null>(null);
  const k = (value - p.min) / (p.max - p.min || 1);
  const a0 = -135, a = a0 + 270 * Math.min(1, Math.max(0, k));
  const r = size / 2 - 4, c = size / 2;
  const pt = (deg: number, rr = r) => [c + rr * Math.sin((deg * Math.PI) / 180), c - rr * Math.cos((deg * Math.PI) / 180)];
  const arc = (from: number, to: number) => {
    const [x0, y0] = pt(from), [x1, y1] = pt(to);
    return `M${x0} ${y0} A${r} ${r} 0 ${to - from > 180 ? 1 : 0} 1 ${x1} ${y1}`;
  };
  const [px, py] = pt(a, r - 5);
  const fine = (e: { shiftKey: boolean }) => (e.shiftKey ? 0.2 : 1);
  return (
    <div className="knob" data-auto={auto || undefined}
      title={`${tr(p.nome)}: ${formatParam(p, value)} — ${tr("trascina o rotella; doppio clic =")} ${formatParam(p, p.def)}; ${tr("Maiusc = fine")}${auto ? "\n" + tr("Segue la timeline: in riproduzione vince l'automazione. Per cambiarla, ritocca e premi FISSA.") : ""}`}>
      <svg width={size} height={size}
        onPointerDown={(e) => { e.stopPropagation(); e.currentTarget.setPointerCapture(e.pointerId); drag.current = { y: e.clientY, v: value }; }}
        onPointerMove={(e) => {
          if (!drag.current) return;
          const dv = ((drag.current.y - e.clientY) / 180) * (p.max - p.min) * fine(e);
          onChange(quantize(p, drag.current.v + dv));
        }}
        onPointerUp={() => (drag.current = null)}
        onClick={(e) => e.stopPropagation()}
        onDoubleClick={() => onChange(p.def)}
        onWheel={(e) => onChange(quantize(p, value + Math.sign(-e.deltaY) * Math.max(p.passo || 0, (p.max - p.min) / 100) * fine(e)))}>
        <path d={arc(a0, 135)} className="knob-track" />
        {k > 0.002 && <path d={arc(a0, a)} className="knob-val" />}
        <circle cx={c} cy={c} r={Math.max(2, r - 7)} className="knob-cap" />
        <line x1={c} y1={c} x2={px} y2={py} className="knob-ptr" />
      </svg>
      <span className="knob-v mono">{formatParam(p, value)}</span>
      <span className="knob-l mono">{auto && <b className="knob-a">A</b>}{tr(label ?? p.nome)}</span>
    </div>
  );
}

/** Controllo di un parametro di un JSFX: manopola, interruttore o menu, dal tipo dello slider. */
function ParamCtl({ p, value, onChange, size, auto }: { p: Param; value: number; onChange: (v: number) => void; size?: number; auto?: boolean }) {
  if (p.scelte && p.scelte.length === 2 && p.scelte[0] === "No")
    return <button className="chip rk-toggle" aria-pressed={value >= 0.5} title={tr(p.nome)} onClick={() => onChange(value >= 0.5 ? 0 : 1)}>{tr(p.nome)}</button>;
  if (p.scelte)
    return (
      <label className="rk-pick">
        <span className="mono ash">{tr(p.nome)}</span>
        <Pick value={Math.round(value)} onChange={onChange} options={p.scelte.map((n, i) => ({ id: i + p.min, nome: tr(n) }))} />
      </label>
    );
  return <Knob p={p} value={value} onChange={onChange} size={size} auto={auto} />;
}

function Field({ label, children, wide }: { label: string; children: ReactNode; wide?: boolean }) {
  return <label className={`sh-field${wide ? " wide" : ""}`}><span className="mono ash">{tr(label)}</span>{children}</label>;
}

function Text({ value, onChange, placeholder }: { value: string; onChange: (v: string) => void; placeholder?: string }) {
  return <div className="edge"><input className="field" value={value} placeholder={placeholder} onChange={(e) => onChange(e.target.value)} /></div>;
}

function Num({ value, onChange, min, max, step }: { value: number; onChange: (v: number) => void; min?: number; max?: number; step?: number }) {
  return (
    <div className="edge">
      <input className="field" type="number" value={Number.isFinite(value) ? value : ""} min={min} max={max} step={step ?? 1}
        onChange={(e) => {
          const n = Number(e.target.value);
          if (e.target.value !== "" && Number.isFinite(n)) onChange(Math.min(max ?? Infinity, Math.max(min ?? -Infinity, n)));
        }} />
    </div>
  );
}

function Pick<T extends string | number>({ value, options, onChange }: { value: T; options: { id: T; nome: string }[]; onChange: (v: T) => void }) {
  return (
    <div className="edge sel">
      <select className="field" value={String(value)} onChange={(e) => {
        const o = options.find((x) => String(x.id) === e.target.value);
        if (o) onChange(o.id);
      }}>
        {options.map((o) => <option key={String(o.id)} value={String(o.id)}>{o.nome}</option>)}
      </select>
    </div>
  );
}

function Btn({ children, onClick, primary, title, disabled, danger }: { children: ReactNode; onClick: () => void; primary?: boolean; title?: string; disabled?: boolean; danger?: boolean }) {
  return <div className="edge"><button className={`btn${primary ? " primary" : ""}${danger ? " danger" : ""}`} onClick={onClick} title={title} disabled={disabled}>{children}</button></div>;
}

function Led({ on, fault, title }: { on: boolean; fault?: boolean; title?: string }) {
  return <span className="led" data-on={on} data-fault={fault} title={title} />;
}

/** Sezione del pannello: una piastra con il suo titolo. */
function Bay({ title, children, extra, className }: { title: string; children: ReactNode; extra?: ReactNode; className?: string }) {
  return (
    <section className={`rk-bay ${className ?? ""}`}>
      <div className="rk-bay-head"><span className="mono">{tr(title)}</span><span className="spacer" />{extra}</div>
      {children}
    </section>
  );
}

// ------------------------------------------------------------------ facce dei moduli (il rack)

function Unit({ id, nome, sel, onSel, children, led }: { id: Modulo; nome: string; sel: boolean; onSel: (m: Modulo) => void; children: ReactNode; led?: ReactNode }) {
  return (
    <div className="rk-unit" data-tour={id} aria-current={sel} onClick={() => onSel(id)} role="button" tabIndex={0}
      onKeyDown={(e) => (e.key === "Enter" || e.key === " ") && e.target === e.currentTarget && onSel(id)}>
      <div className="rk-unit-in">
        <div className="rk-unit-head"><span className="rk-unit-name">{tr(nome)}</span><span className="spacer" />{led}</div>
        <div className="rk-unit-body">{children}</div>
      </div>
    </div>
  );
}

function Battito({ t }: { t: ShowStato["trasporto"] }) {
  const num = Math.max(1, t.ts_num);
  const b = Math.floor(t.beat);
  return <span className="mono">{Math.floor(b / num) + 1}.{(b % num) + 1}</span>;
}

/** Canali occupati da un faro o da un blocco di canali liberi. */
function canaliDi(x: FxValori): number {
  if (x.fx === "Thak Canali") return Math.round(x.valori[P.canali.quanti] ?? 1);
  return layoutDi(x).length || 1;
}

/** Lettere dei canali di un Thak Luce (profilo fisso o schema libero dalla libreria). */
function layoutDi(x: FxValori): string {
  const tipo = Math.round(x.valori[P.luce.tipo] ?? 0);
  return tipo === TIPO_LIBERO ? layoutLibero(x.valori, P.luce.liberoQuanti, P.luce.liberoFunz) : PROFILI[tipo] ?? "D";
}

/**
 * Valori che escono davvero, per i pallini dei fari: col buio niente, con lo stato di sicurezza
 * la sfumatura verso l'aspetto base (o il buio) che fa il motore (vedi dmx.rs, `frame`).
 */
function dmxUscita(dmx: number[][], stato: ShowStato, cfg: ShowConfig): number[][] {
  if (stato.dmx.buio) return [];
  const w = stato.dmx.sicurezza ?? 0;
  if (w <= 0) return dmx;
  const base = cfg.dmx.sicurezza.modo === "base" ? cfg.dmx.sicurezza.base : [];
  return dmx.map((u, k) => u.map((v, ch) => Math.round(v + ((base[k]?.[ch] ?? 0) - v) * w)));
}

function luceColore(x: FxValori, dmx: number[][]): [number, number, number] {
  const u = Math.round(x.valori[0] ?? 1) - 1;
  const addr = Math.round(x.valori[1] ?? 1) - 1;
  const uni = dmx[u] ?? [];
  if (x.fx === "Thak Canali") {
    const m = Math.max(0, ...uni.slice(addr, addr + canaliDi(x))) / 255;
    return [m, m * 0.85, m * 0.7];
  }
  const lay = layoutDi(x);
  return coloreFaro(lay, uni.slice(addr, addr + lay.length));
}

// ------------------------------------------------------------------ pannello INGRESSI

/**
 * Forza dell'ultimo colpo di uno strumento finché la spia è accesa (null da spenta). Segue l'evento
 * `show-hit`: lo stato arriva ogni 250 ms e un lampo di 150 ms lo salterebbe quasi sempre.
 */
function useVivo(src: number): number | null {
  const [f, setF] = useState<number | null>(null);
  useEffect(() => {
    let t: number | undefined;
    const un = listen<{ src: number; forza: number }>("show-hit", (e) => {
      if (e.payload.src !== src) return;
      setF(e.payload.forza);
      window.clearTimeout(t);
      t = window.setTimeout(() => setF(null), 150);
    });
    return () => {
      window.clearTimeout(t);
      un.then((u) => u());
    };
  }, [src]);
  return f;
}

function FaceMeter({ src, ultima }: { src: number; ultima: number }) {
  const vivo = useVivo(src);
  return (
    <div className="rk-face-meter" data-on={vivo != null}>
      <span className="mono">{tr(cap(SORGENTI_COLPO[src] ?? "")).slice(0, 4).toUpperCase()}</span>
      <span className="rk-meter"><span style={{ width: `${((vivo ?? ultima) / 127) * 100}%`, opacity: vivo != null ? 1 : 0.3 }} /></span>
    </div>
  );
}

function ColpoStrip({ x, stato, r }: { x: FxValori; stato: ShowStato; r: Reaper }) {
  const prm = PARAMS["Thak Colpo"];
  const v = (i: number) => x.valori[i] ?? prm[i].def;
  const set = (i: number) => (val: number) => r.set(x.guid, "Thak Colpo", [[i, val]]);
  const src = Math.round(v(P.colpo.strumento));
  const hit = stato.colpi[src];
  const forzaViva = useVivo(src);
  const vivo = forzaViva != null;
  return (
    <div className="rk-strip" data-off={!x.acceso}>
      <div className="rk-strip-head">
        <Led on={vivo} title={tr("Colpo")} />
        <span className="rk-strip-name" title={x.nome}>{x.nome}</span>
        <span className="spacer" />
        <button className="chip" aria-pressed={x.acceso} title={tr("Acceso / spento")} onClick={() => quiet(r.run("show_fx_set", { guid: x.guid, fx: x.fx, acceso: !x.acceso }))}>⏻</button>
        <button className="chip" title={tr("Togli Thak Colpo da questa traccia (Ctrl+Z in REAPER)")} onClick={() => quiet(r.run("show_remove", { guid: x.guid, fx: x.fx }))}>✕</button>
      </div>
      <Pick value={src} onChange={set(P.colpo.strumento)} options={prm[P.colpo.strumento].scelte!.map((n, i) => ({ id: i, nome: tr(n) }))} />
      <div className="rk-meter"><span style={{ width: `${((forzaViva ?? hit?.forza ?? 0) / 127) * 100}%`, opacity: vivo ? 1 : 0.35 }} /></div>
      <div className="rk-knobs">
        <Knob p={prm[P.colpo.salto]} value={v(P.colpo.salto)} onChange={set(P.colpo.salto)} label="Salto" />
        <Knob p={prm[P.colpo.soglia]} value={v(P.colpo.soglia)} onChange={set(P.colpo.soglia)} label="Soglia" />
        <Knob p={prm[P.colpo.selettivita]} value={v(P.colpo.selettivita)} onChange={set(P.colpo.selettivita)} label="Selettività" />
        <Knob p={prm[P.colpo.blocco]} value={v(P.colpo.blocco)} onChange={set(P.colpo.blocco)} label="Blocco" />
        <Knob p={prm[P.colpo.guadagno]} value={v(P.colpo.guadagno)} onChange={set(P.colpo.guadagno)} label="Guadagno" />
      </div>
      <div className="rk-row">
        <ParamCtl p={{ ...prm[P.colpo.filtro], scelte: ["No", "Sì"], nome: "BANDA MANUALE" }} value={v(P.colpo.filtro)} onChange={set(P.colpo.filtro)} />
        <ParamCtl p={{ ...prm[P.colpo.nota], nome: "NOTA MIDI" }} value={v(P.colpo.nota)} onChange={set(P.colpo.nota)} />
      </div>
      {v(P.colpo.filtro) >= 0.5 && (
        <div className="rk-knobs">
          <Knob p={prm[P.colpo.da]} value={v(P.colpo.da)} onChange={set(P.colpo.da)} label="Da Hz" />
          <Knob p={prm[P.colpo.a]} value={v(P.colpo.a)} onChange={set(P.colpo.a)} label="A Hz" />
        </div>
      )}
      <div className="rk-row">
        <button className="chip" aria-pressed={x.aperto} title={tr("Finestra di Thak Colpo in REAPER, con il grafico del livello")} onClick={() => quiet(r.run("show_fx_open", { guid: x.guid, fx: x.fx }))}>{tr("GRAFICO")}</button>
        <button className="chip" title={tr("Seleziona la traccia in REAPER")} onClick={() => quiet(r.run("show_select", { guid: x.guid }))}>{tr("TRACCIA")}</button>
        <button className="chip" title={tr("Colpo di prova per grafiche e OSC")} onClick={() => showApi.testHit(src, 110)}>{tr("PROVA")}</button>
      </div>
    </div>
  );
}

// ---- fase 5: kit allenato, note di batteria, analisi delle basi

/** Strumenti allenabili di Thak Kit (indice = sorgente di Thak Colpo). */
const KIT_STRUMENTI = PARAMS["Thak Kit"][P.kit.impara].scelte!.slice(1);

function KitPad({ nome, src, esempi, attivo, onClick }: { nome: string; src: number; esempi: number; attivo: boolean; onClick: () => void }) {
  const vivo = useVivo(src);
  return (
    <button className="rk-pad" aria-pressed={attivo} data-hit={vivo != null} onClick={onClick}
      title={attivo ? tr("Smetti di imparare {n}", { n: tr(nome).toLowerCase() }) : tr("Impara {n}: ogni colpo che suoni diventa un esempio", { n: tr(nome).toLowerCase() })}>
      <span>{tr(nome)}</span>
      <b className="mono">{esempi}</b>
    </button>
  );
}

function KitStrip({ x, r }: { x: FxValori; r: Reaper }) {
  const prm = PARAMS["Thak Kit"];
  const v = (i: number) => x.valori[i] ?? prm[i].def;
  const set = (i: number) => (val: number) => r.set(x.guid, "Thak Kit", [[i, val]]);
  const [conferma, setConferma] = useState(false);
  const impara = Math.round(v(P.kit.impara)) - 1;
  const esempi = KIT_STRUMENTI.map((_, c) => Math.round(v(P.kit.esempi + c)));
  const totale = esempi.reduce((a, b) => a + b, 0);
  const ultimo = Math.round(v(P.kit.ultimo)) - 1;
  const dimentica = (quale: 1 | 2) => { set(P.kit.dimentica)(quale); setConferma(false); };
  return (
    <div className="rk-strip" data-off={!x.acceso}>
      <div className="rk-strip-head">
        <Led on={impara >= 0} title={impara >= 0 ? tr("Sta imparando") : undefined} />
        <span className="rk-strip-name" title={x.nome}>{x.nome}</span>
        <span className="rk-badge mono">KIT</span>
        <span className="spacer" />
        <button className="chip" aria-pressed={x.acceso} title={tr("Acceso / spento")} onClick={() => quiet(r.run("show_fx_set", { guid: x.guid, fx: x.fx, acceso: !x.acceso }))}>⏻</button>
        <button className="chip" title={tr("Togli Thak Kit da questa traccia, con i suoi esempi (Ctrl+Z in REAPER)")} onClick={() => quiet(r.run("show_remove", { guid: x.guid, fx: x.fx }))}>✕</button>
      </div>
      <p className="rk-kit-stato mono" data-impara={impara >= 0}>
        {impara >= 0 ? tr("IMPARA {n}: suonalo da solo, piano e forte", { n: tr(KIT_STRUMENTI[impara]).toUpperCase() })
          : totale === 0 ? tr("DA ALLENARE: tocca uno strumento e suonalo")
          : ultimo >= 0 ? tr("ULTIMO: {n} · distanza {d} dB", { n: tr(KIT_STRUMENTI[ultimo]).toUpperCase(), d: v(P.kit.distanzaUltimo).toFixed(1) })
          : tr("PRONTO · ultimo colpo scartato (troppo diverso dagli esempi)")}
      </p>
      <div className="rk-kit">
        {KIT_STRUMENTI.map((n, c) => <KitPad key={c} nome={n} src={c} esempi={esempi[c]} attivo={impara === c} onClick={() => set(P.kit.impara)(impara === c ? 0 : c + 1)} />)}
      </div>
      <div className="rk-knobs">
        <Knob p={prm[P.kit.salto]} value={v(P.kit.salto)} onChange={set(P.kit.salto)} label="Salto" />
        <Knob p={prm[P.kit.soglia]} value={v(P.kit.soglia)} onChange={set(P.kit.soglia)} label="Soglia" />
        <Knob p={prm[P.kit.blocco]} value={v(P.kit.blocco)} onChange={set(P.kit.blocco)} label="Blocco" />
        <Knob p={prm[P.kit.distanza]} value={v(P.kit.distanza)} onChange={set(P.kit.distanza)} label="Distanza" />
        <Knob p={prm[P.kit.guadagno]} value={v(P.kit.guadagno)} onChange={set(P.kit.guadagno)} label="Guadagno" />
      </div>
      <div className="rk-row">
        <ParamCtl p={{ ...prm[P.kit.nota], nome: "NOTA MIDI" }} value={v(P.kit.nota)} onChange={set(P.kit.nota)} />
        {impara >= 0 && esempi[impara] > 0 && (
          <button className="chip" title={tr("Cancella gli esempi di {n}", { n: tr(KIT_STRUMENTI[impara]).toLowerCase() })} onClick={() => dimentica(1)}>{tr("DIMENTICA")} {tr(KIT_STRUMENTI[impara]).toUpperCase()}</button>
        )}
        {impara < 0 && totale > 0 && (conferma
          ? <><button className="chip" data-danger onClick={() => dimentica(2)}>{tr("SÌ, DIMENTICA TUTTO")}</button><button className="chip" onClick={() => setConferma(false)}>{tr("NO")}</button></>
          : <button className="chip" title={tr("Cancella tutti gli esempi del kit")} onClick={() => setConferma(true)}>{tr("DIMENTICA TUTTO")}</button>)}
      </div>
      <div className="rk-row">
        <button className="chip" aria-pressed={x.aperto} title={tr("Finestra di Thak Kit in REAPER, con l'impronta dell'ultimo colpo")} onClick={() => quiet(r.run("show_fx_open", { guid: x.guid, fx: x.fx }))}>{tr("GRAFICO")}</button>
        <button className="chip" title={tr("Seleziona la traccia in REAPER")} onClick={() => quiet(r.run("show_select", { guid: x.guid }))}>{tr("TRACCIA")}</button>
      </div>
    </div>
  );
}

function NoteStrip({ x, r }: { x: FxValori; r: Reaper }) {
  const prm = PARAMS["Thak Note"];
  const v = (i: number) => x.valori[i] ?? prm[i].def;
  const set = (i: number) => (val: number) => r.set(x.guid, "Thak Note", [[i, val]]);
  const base = x.nome.startsWith("Colpi:");
  return (
    <div className="rk-strip" data-off={!x.acceso}>
      <div className="rk-strip-head">
        <Led on={x.acceso} />
        <span className="rk-strip-name" title={x.nome}>{x.nome}</span>
        <span className="rk-badge mono">{base ? tr("BASE") : "MIDI"}</span>
        <span className="spacer" />
        <button className="chip" aria-pressed={x.acceso} title={tr("Acceso / spento")} onClick={() => quiet(r.run("show_fx_set", { guid: x.guid, fx: x.fx, acceso: !x.acceso }))}>⏻</button>
        <button className="chip" title={base ? tr("Togli la traccia dei colpi della base, con le note (Ctrl+Z in REAPER)") : tr("Togli Thak Note da questa traccia (Ctrl+Z in REAPER)")} onClick={() => quiet(r.run("show_remove", { guid: x.guid, fx: x.fx }))}>✕</button>
      </div>
      <p className="sh-note">{base ? tr("Colpi trovati nella base: le note si correggono in REAPER (doppio clic sull'item).") : tr("Ogni nota di batteria che arriva è un colpo: cassa 36, rullante 38, charleston 42, tom, piatti…")}</p>
      <div className="rk-row">
        <ParamCtl p={{ ...prm[P.note.passa], nome: "LASCIA PASSARE" }} value={v(P.note.passa)} onChange={set(P.note.passa)} />
        <ParamCtl p={{ ...prm[P.note.canale], nome: "CANALE" }} value={v(P.note.canale)} onChange={set(P.note.canale)} />
      </div>
      <div className="rk-row">
        <button className="chip" aria-pressed={x.aperto} title={tr("Finestra di Thak Note in REAPER, con i colpi contati")} onClick={() => quiet(r.run("show_fx_open", { guid: x.guid, fx: x.fx }))}>{tr("GRAFICO")}</button>
        <button className="chip" title={tr("Seleziona la traccia in REAPER")} onClick={() => quiet(r.run("show_select", { guid: x.guid }))}>{tr("TRACCIA")}</button>
      </div>
    </div>
  );
}

const SENS: Param = { i: 0, nome: "Sensibilità", unita: "%", def: 50, min: 0, max: 100, passo: 1, scelte: null };

/** Analisi offline: l'item selezionato in REAPER diventa una traccia di note con Thak Note. */
function BasiBay({ r }: { r: Reaper }) {
  const [sens, setSens] = useState([50, 50, 50]);
  const [scelti, setScelti] = useState([true, true, true]);
  const [lavoro, setLavoro] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [esito, setEsito] = useState<{ a: Analisi; b: BaseInfo; note: number } | null>(null);
  const analizza = async () => {
    setErr(null);
    setLavoro(true);
    try {
      const b = await showApi.reaper<BaseInfo>("show_base_info");
      const { da, durata } = tratto(b);
      const a = await showApi.analizza(b.file, da, durata, sens);
      const note = noteBase(b, a, scelti);
      const w = await r.run("show_base_scrivi", { item: b.guid, nome: b.nome || nomeFile(b.file), pos: b.pos, fine: b.pos + b.len, note }) as { note: number };
      setEsito({ a, b, note: w.note });
    } catch (e) {
      setErr(String(e));
    } finally {
      setLavoro(false);
    }
  };
  const n = esito ? contaBase(esito.a) : null;
  return (
    <Bay title="BASI" className="wide rk-basi" extra={<Btn primary onClick={analizza} disabled={lavoro || !scelti.some(Boolean)} title={tr("Analizza l'item audio selezionato in REAPER e scrive i colpi come note sotto la sua traccia")}>{lavoro ? tr("Analizzo…") : tr("Analizza l'item selezionato")}</Btn>}>
      <p className="sh-note">{tr("Per le canzoni con la base registrata: seleziona in REAPER l'item della base e analizzalo. Cassa, rullante e charleston diventano note in una traccia «Colpi» sotto la base, con Thak Note: le luci le seguono come i colpi dal vivo, anche senza microfoni, e le note sbagliate si spostano o si cancellano in REAPER. Una nuova analisi della stessa base sostituisce le note.")}</p>
      <div className="rk-knobs">
        {STRUMENTI_BASE.map((s, k) => (
          <div key={s.nome} className="rk-base-str" data-off={!scelti[k]}>
            <Knob p={SENS} value={sens[k]} onChange={(v) => setSens((x) => x.map((y, i) => (i === k ? v : y)))} label={s.nome} />
            <button className="chip" aria-pressed={scelti[k]} title={scelti[k] ? tr("Non scrivere {n}", { n: tr(s.nome).toLowerCase() }) : tr("Scrivi anche {n}", { n: tr(s.nome).toLowerCase() })} onClick={() => setScelti((x) => x.map((y, i) => (i === k ? !y : y)))}>{scelti[k] ? tr("SÌ") : tr("NO")}</button>
          </div>
        ))}
      </div>
      <p className="sh-note">{tr("Sensibilità: più alta trova anche i colpi deboli (e qualcuno in più), più bassa solo quelli sicuri.")}</p>
      {err && <p className="fault-text">{err}</p>}
      {esito && n && (
        <div className="rk-base-esito mono">
          <b>{nomeFile(esito.b.file)}</b> · {tempo(esito.a.durata)} {tr("analizzati")}
          <br />{STRUMENTI_BASE.map((s, k) => `${tr(s.nome).toLowerCase()} ${n[k]}`).join(" · ")} → {tr("{n} note in", { n: esito.note })} «Colpi: {esito.b.nome || nomeFile(esito.b.file)}»
          {esito.b.stretch && <><br /><span className="warn">{tr("L'item ha marcatori di stretch: dopo il primo i colpi possono essere fuori tempo.")}</span></>}
        </div>
      )}
    </Bay>
  );
}

function IngressiPanel({ info, stato, r, onConfig }: { info: ShowInfo; stato: ShowStato; r: Reaper; onConfig: (c: Partial<ShowConfig>) => void }) {
  const [strumento, setStrumento] = useState(0);
  const st = r.st;
  const colpi = r.vals.filter((x) => x.fx === "Thak Colpo");
  const kit = r.vals.filter((x) => x.fx === "Thak Kit");
  const note = r.vals.filter((x) => x.fx === "Thak Note");
  const pronto = st?.cartella && st.uscita && st.reastream;
  const t = stato.trasporto;
  return (
    <div className="rk-panel-grid">
      <Bay title="PROGETTO REAPER" className="narrow">
        <ul className="sh-checks mono">
          <li data-ok={!!st?.cartella}>{tr("CARTELLA THAK SHOW")}</li>
          <li data-ok={!!st?.uscita}>{tr("THAK USCITA")}</li>
          <li data-ok={!!st?.reastream}>REASTREAM</li>
          <li data-ok={!!st?.audio}>{tr("AUDIO ACCESO")}</li>
          <li data-ok={stato.collegato}>{tr("DATI IN ARRIVO")}</li>
        </ul>
        <Btn primary={!pronto} onClick={() => quiet(r.run("show_setup", { ident: info.config.ident }))}>{pronto ? tr("Ricontrolla") : tr("Prepara il progetto")}</Btn>
        <div className="sh-transport">
          <span className="mono sh-play">{t.play & 1 ? (t.play & 4 ? "● REC" : "▶") : t.play & 2 ? "❚❚" : "■"}</span>
          <span className="mono sh-time">{formatTempo(t.ms)}</span>
        </div>
        <p className="mono ash">{t.bpm.toFixed(1)} BPM · <Battito t={t} /></p>
        <div className="sh-form">
          <Field label="PORTA"><Num value={info.config.porta} min={1} max={65535} onChange={(porta) => onConfig({ porta })} /></Field>
          <Field label="IDENTIFICATORE"><Text value={info.config.ident} onChange={(ident) => onConfig({ ident })} /></Field>
        </div>
        {stato.ascolto_errore && <p className="fault-text">{stato.ascolto_errore}</p>}
      </Bay>
      <Bay title="COLPI" className="wide" extra={
        <div className="rk-row">
          <Pick value={strumento} onChange={setStrumento} options={SORGENTI_COLPO.map((s, i) => ({ id: i, nome: tr(cap(s)) }))} />
          <Btn onClick={() => quiet(r.run("show_add_detector", { strumento }))} title={tr("Aggiunge Thak Colpo alle tracce selezionate in REAPER")}>{tr("+ Sulla traccia selezionata")}</Btn>
          <Btn onClick={() => quiet(r.run("show_add_kit"))} title={tr("Un microfono (o il mix) per tutta la batteria: Thak Kit impara i tuoi strumenti dagli esempi")}>{tr("+ Kit allenato")}</Btn>
          <Btn onClick={() => quiet(r.run("show_add_note"))} title={tr("Note di batteria come colpi: batteria elettronica o file MIDI sulla traccia selezionata")}>{tr("+ Note MIDI")}</Btn>
        </div>}>
        {colpi.length + kit.length + note.length === 0 ? (
          <p className="sh-note">{tr("Seleziona in REAPER la traccia del rullante (o di cassa, voce…) e aggiungi Thak Colpo. Ogni traccia diventa una striscia qui: salto e soglia decidono quando è un colpo, la selettività scarta il rientro degli altri strumenti. Con un solo microfono per tutta la batteria usa il kit allenato; con una batteria elettronica, le note MIDI.")}</p>
        ) : (
          <div className="rk-strips">
            {colpi.map((x) => <ColpoStrip key={x.guid} x={x} stato={stato} r={r} />)}
            {kit.map((x) => <KitStrip key={x.guid} x={x} r={r} />)}
            {note.map((x) => <NoteStrip key={x.guid} x={x} r={r} />)}
          </div>
        )}
      </Bay>
      <BasiBay r={r} />
    </div>
  );
}

// ------------------------------------------------------------------ pannello LUCI

function LuceStrip({ x, dmx, r, onFix }: { x: FxValori; dmx: number[][]; r: Reaper; onFix: (guid: string) => void }) {
  const [altro, setAltro] = useState(false);
  const auto = (i: number) => x.auto?.includes(i) ?? false;
  const fx = x.fx as FxNome;
  const prm = PARAMS[fx];
  const v = (i: number) => x.valori[i] ?? prm[i].def;
  const set = (i: number) => (val: number) => r.set(x.guid, fx, [[i, val]]);
  const luce = fx === "Thak Luce";
  const uni = Math.round(v(0)), addr = Math.round(v(1));
  const n = canaliDi(x);
  const tipo = Math.round(v(P.luce.tipo));
  const lib = luce && tipo === TIPO_LIBERO;
  const sch = lib ? leggiScheda(x.scheda) : null;
  const principali: number[] = luce ? [P.luce.intensita, P.luce.quantita, P.luce.durata] : [];
  const usati = new Set<number>(luce
    ? [P.luce.universo, P.luce.indirizzo, P.luce.tipo, P.luce.r, P.luce.g, P.luce.b, P.luce.reagisce, P.luce.effetto, ...principali]
    : prm.map((p) => p.i).filter((i) => i <= P.canali.quanti || i >= P.canali.primoValore));
  if (luce) {
    // lo schema libero si cambia dalla libreria, i suoi valori fissi qui sotto per nome
    for (let i = P.luce.liberoQuanti; i < P.luce.liberoFisso + MAX_CANALI; i++) usati.add(i);
    // canali che il profilo del faro non ha: le loro manopole non farebbero niente
    const lay = layoutDi(x);
    const per: [string, number][] = [["W", P.luce.w], ["A", P.luce.ambra], ["U", P.luce.uv], ["S", P.luce.strobo]];
    for (const [c, i] of per) if (!lay.includes(c)) usati.add(i);
  }
  return (
    <div className="rk-strip" data-off={!x.acceso}>
      <div className="rk-strip-head">
        <span className="rk-lamp" style={{ "--lamp": rgbCss(luceColore(x, dmx)) } as CSSProperties} title={tr("Quello che esce adesso in DMX")} />
        <span className="rk-strip-name" title={x.nome}>{x.nome}</span>
        <span className="spacer" />
        <button className="chip" aria-pressed={x.acceso} title={tr("Acceso / spento")} onClick={() => quiet(r.run("show_fx_set", { guid: x.guid, fx, acceso: !x.acceso }))}>⏻</button>
        <button className="chip" title={tr("Togli il faro (la traccia; Ctrl+Z in REAPER)")} onClick={() => quiet(r.run("show_remove", { guid: x.guid, fx }))}>✕</button>
      </div>
      <p className="mono ash rk-addr">U{uni} · {addr}{n > 1 ? `–${addr + n - 1}` : ""}{lib ? ` · ${sch ? `${sch.modello} · ${sch.modo}` : tr("schema libero")}` : luce ? ` · ${tr(PROFILI_LUCE[tipo])}` : ` · ${tr("canali liberi")}`}</p>
      {luce ? (
        <>
          <div className="rk-row">
            <label className="rk-color" data-auto={auto(P.luce.r) || auto(P.luce.g) || auto(P.luce.b) || undefined}
              title={auto(P.luce.r) || auto(P.luce.g) || auto(P.luce.b) ? tr("Colore del faro — segue la timeline: ritocca e premi FISSA per cambiarlo lì") : tr("Colore del faro")}>
              <input type="color" value={toHex(v(P.luce.r), v(P.luce.g), v(P.luce.b))}
                onChange={(e) => { const [rr, gg, bb] = fromHex(e.target.value); r.set(x.guid, fx, [[P.luce.r, rr], [P.luce.g, gg], [P.luce.b, bb]]); }} />
            </label>
            <div className="rk-grow" data-auto={auto(P.luce.reagisce) || undefined}>
              <Pick value={Math.round(v(P.luce.reagisce))} onChange={set(P.luce.reagisce)} options={LUCE_REAGISCE.map((nm, i) => ({ id: i, nome: tr(nm) }))} />
            </div>
          </div>
          <div data-auto={auto(P.luce.effetto) || undefined}>
            <Pick value={Math.round(v(P.luce.effetto))} onChange={set(P.luce.effetto)} options={LUCE_EFFETTI.map((nm, i) => ({ id: i, nome: tr(nm) }))} />
          </div>
          <div className="rk-knobs">
            {principali.map((i) => <Knob key={i} p={prm[i]} value={v(i)} onChange={set(i)} label={tr(prm[i].nome).split(" ")[0]} auto={auto(i)} />)}
          </div>
        </>
      ) : (
        <div className="rk-knobs">
          {Array.from({ length: n }, (_, k) => P.canali.primoValore + k).map((i) => <Knob key={i} p={prm[i]} value={v(i)} onChange={set(i)} size={36} label={`Ch ${addr + i - P.canali.primoValore}`} auto={auto(i)} />)}
        </div>
      )}
      <div className="rk-row">
        <button className="chip" aria-pressed={altro} onClick={() => setAltro(!altro)}>{altro ? tr("MENO") : tr("ALTRO")}</button>
        <button className="chip" aria-pressed={x.aperto} title={tr("Finestra del JSFX in REAPER")} onClick={() => quiet(r.run("show_fx_open", { guid: x.guid, fx }))}>{tr("FINESTRA")}</button>
        <button className="chip" title={tr("Seleziona la traccia in REAPER (per le automazioni)")} onClick={() => quiet(r.run("show_select", { guid: x.guid }))}>{tr("TRACCIA")}</button>
        <button className="chip rk-fix" data-pending={r.ritoccato(x.guid, fx) || undefined}
          title={tr("Fissa sulla timeline l'aspetto di questo faro (dove e come si scelgono nella TIMELINE DELLE LUCI)")} onClick={() => onFix(x.guid)}>{tr("FISSA")}</button>
      </div>
      {altro && (
        <div className="rk-more">
          <div className="sh-form">
            <Field label="UNIVERSO"><Num value={uni} min={1} max={4} onChange={set(0)} /></Field>
            <Field label="INDIRIZZO"><Num value={addr} min={1} max={512} onChange={set(1)} /></Field>
            {lib ? <Field label="CANALI"><span className="mono ash rk-fixed">{tr("Dalla libreria")} · {n}</span></Field>
              : luce ? <Field label="CANALI"><Pick value={tipo} onChange={set(P.luce.tipo)} options={PROFILI_LUCE.map((nm, i) => ({ id: i, nome: tr(nm) }))} /></Field>
              : <Field label="QUANTI"><Num value={n} min={1} max={16} onChange={set(P.canali.quanti)} /></Field>}
          </div>
          {lib && (
            <>
              {/* prima i canali che seguono il faro, poi quelli fissi da regolare */}
              <div className="rk-schema">
                {Array.from({ length: n }, (_, k) => k).filter((k) => Math.round(v(P.luce.liberoFunz + k)) !== 0).map((k) => {
                  const f = FUNZIONI[Math.round(v(P.luce.liberoFunz + k))] ?? FUNZIONI[0];
                  const nome = sch?.nomi[k] ?? `${tr("Canale")} ${k + 1}`;
                  return <span key={k} className="rk-ch mono" title={tr("{n}: segue {f} del faro", { n: nome, f: tr(f.nome).toLowerCase() })}><b>{addr + k}</b> {nome}<i>{f.lettera}</i></span>;
                })}
              </div>
              <div className="rk-knobs">
                {Array.from({ length: n }, (_, k) => k).filter((k) => Math.round(v(P.luce.liberoFunz + k)) === 0).map((k) => (
                  <Knob key={k} p={prm[P.luce.liberoFisso + k]} value={v(P.luce.liberoFisso + k)} onChange={set(P.luce.liberoFisso + k)} size={36}
                    label={`${addr + k} ${sch?.nomi[k] ?? `${tr("Canale")} ${k + 1}`}`} auto={auto(P.luce.liberoFisso + k)} />
                ))}
              </div>
            </>
          )}
          <div className="rk-knobs">
            {prm.filter((p) => !usati.has(p.i)).map((p) => <ParamCtl key={p.i} p={p} value={v(p.i)} onChange={set(p.i)} size={36} auto={auto(p.i)} />)}
          </div>
        </div>
      )}
    </div>
  );
}

type Fari = ReturnType<typeof useFari>;

/** Libreria dei fari: quelli dell'utente (nel database dell'app) più i generici di serie. */
function useFari() {
  const [miei, setMiei] = useState<FaroDef[]>([]);
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => {
    showApi.fariGet().then((j) => setMiei(leggiLibreria(j))).catch((e) => setErr(String(e)));
  }, []);
  const salva = useCallback(async (lista: FaroDef[]) => {
    setMiei(lista);
    try {
      await showApi.fariSave(JSON.stringify(lista));
      setErr(null);
    } catch (e) {
      setErr(String(e));
      throw e;
    }
  }, []);
  return { miei, tutti: [...miei, ...GENERICI], salva, err };
}

const FONTE = { generico: "GENERICO", mio: "MIO", ofl: "OFL" } as const;
const fonte = (f: keyof typeof FONTE) => tr(FONTE[f]);

function CanaliPreview({ m, da = 1 }: { m: ModoDef; da?: number }) {
  return (
    <div className="rk-schema">
      {m.canali.map((k, i) => {
        const f = FUNZIONI.find((x) => x.id === k.f) ?? FUNZIONI[0];
        return <span key={i} className="rk-ch mono" data-fisso={k.f === "fisso" || undefined} title={k.f === "fisso" ? `${k.nome}: ${tr("fisso a")} ${k.v ?? 0}` : `${k.nome}: ${tr(f.nome)}`}>
          <b>{da + i}</b> {k.nome}<i>{k.f === "fisso" ? `=${k.v ?? 0}` : f.lettera}</i>
        </span>;
      })}
    </div>
  );
}

function AddFaro({ r, fari, onDone, onLibreria }: { r: Reaper; fari: Fari; onDone: () => void; onLibreria: () => void }) {
  const [f, setF] = useState({ nome: "", tipo: 6, reagisce: 1, effetto: 0, jsfx: "libreria" as "libreria" | "luce" | "canali", canali: 8, universo: 0, indirizzo: 0 });
  const [q, setQ] = useState("");
  const [sel, setSel] = useState<string | null>(null);
  const [modo, setModo] = useState(0);
  const [err, setErr] = useState<string | null>(null);
  const trovati = cerca(fari.tutti, q);
  const faro = fari.tutti.find((x) => x.id === sel) ?? null;
  const usabili = faro ? faro.modi.map((m, i) => ({ m, i })).filter(({ m }) => !m.no) : [];
  const m = faro && usabili.length ? (faro.modi[modo] && !faro.modi[modo].no ? faro.modi[modo] : usabili[0].m) : null;
  const scegli = (x: FaroDef) => {
    setSel(x.id);
    setModo(Math.max(0, x.modi.findIndex((mm) => !mm.no)));
  };
  const aggiungi = () => {
    setErr(null);
    const base = { nome: f.nome, reagisce: f.reagisce, effetto: f.effetto, universo: f.universo, indirizzo: f.indirizzo };
    const args = f.jsfx === "libreria"
      ? (faro && m ? { ...base, jsfx: "luce", nome: f.nome || faro.modello, libero: libero(m), scheda: scheda(faro, m) } : null)
      : { ...f, jsfx: f.jsfx };
    if (!args) return setErr(tr("Scegli un faro e un modo dalla libreria."));
    r.run("show_add_light", args).then(onDone).catch((e) => setErr(String(e)));
  };
  return (
    <div className="rk-add">
      <div className="sh-form">
        <Field label="GENERE"><Pick value={f.jsfx} onChange={(jsfx) => setF({ ...f, jsfx })} options={[
          { id: "libreria", nome: tr("Dalla libreria dei fari") }, { id: "luce", nome: tr("Faro con un ordine di canali comune") }, { id: "canali", nome: tr("Canali liberi (fumo, teste mobili a mano)") },
        ]} /></Field>
        <Field label="NOME"><Text value={f.nome} onChange={(nome) => setF({ ...f, nome })} placeholder={f.jsfx === "libreria" ? faro?.modello ?? tr("PAR sinistro") : tr("PAR sinistro")} /></Field>
      </div>
      {f.jsfx === "libreria" && (
        <>
          <div className="rk-row">
            <div className="rk-grow"><Text value={q} onChange={setQ} placeholder={tr("Cerca marca, modello o modo")} /></div>
            <button className="chip" onClick={onLibreria} title={tr("Importa da Open Fixture Library, crea o modifica i tuoi fari")}>{tr("LIBRERIA…")}</button>
          </div>
          <div className="rk-lib" role="listbox" aria-label={tr("Fari della libreria")}>
            {trovati.length === 0 && <p className="sh-note dust">{tr("Nessun faro trovato. Con LIBRERIA… importi la scheda da Open Fixture Library o ne crei uno.")}</p>}
            {trovati.slice(0, 80).map((x) => (
              <button key={x.id} className="rk-lib-row" role="option" aria-selected={x.id === sel} onClick={() => scegli(x)}>
                <span className="rk-lib-name">{x.modello}</span>
                <span className="ash">{x.marca}</span>
                <span className="spacer" />
                <span className="mono dust">{x.modi.length === 1 ? `${x.modi[0].canali.length} CH` : `${x.modi.length} ${tr("MODI")}`}</span>
                <span className="rk-badge mono" data-fonte={x.fonte}>{fonte(x.fonte)}</span>
              </button>
            ))}
          </div>
          {faro && (
            <div className="rk-lib-pick">
              {usabili.length > 0 && m ? (
                <>
                  {faro.modi.length > 1 && (
                    <Field label="MODO"><Pick value={faro.modi.indexOf(m)} onChange={setModo} options={usabili.map(({ m: mm, i }) => ({ id: i, nome: `${mm.nome} (${tr("{n} canali", { n: mm.canali.length })})` }))} /></Field>
                  )}
                  <CanaliPreview m={m} da={f.indirizzo || 1} />
                </>
              ) : <p className="sh-note rk-tl-err">{tr("Nessun modo di questo faro si può usare.")}</p>}
              {faro.modi.some((mm) => mm.no) && <p className="sh-note dust">{tr("Non disponibili")}: {faro.modi.filter((mm) => mm.no).map((mm) => `${mm.nome} (${mm.no})`).join("; ")}.</p>}
              {faro.note && <p className="sh-note dust">{faro.note}</p>}
            </div>
          )}
        </>
      )}
      <div className="sh-form">
        {f.jsfx === "luce" && <Field label="CANALI"><Pick value={f.tipo} onChange={(tipo) => setF({ ...f, tipo })} options={PROFILI_LUCE.map((n, i) => ({ id: i, nome: tr(n) }))} /></Field>}
        {f.jsfx !== "canali" ? (
          <>
            <Field label="REAGISCE A"><Pick value={f.reagisce} onChange={(reagisce) => setF({ ...f, reagisce })} options={LUCE_REAGISCE.map((n, i) => ({ id: i, nome: tr(n) }))} /></Field>
            <Field label="EFFETTO"><Pick value={f.effetto} onChange={(effetto) => setF({ ...f, effetto })} options={LUCE_EFFETTI.map((n, i) => ({ id: i, nome: tr(n) }))} /></Field>
          </>
        ) : <Field label="QUANTI CANALI"><Num value={f.canali} min={1} max={16} onChange={(canali) => setF({ ...f, canali })} /></Field>}
        <Field label="UNIVERSO (0 = AUTO)"><Num value={f.universo} min={0} max={4} onChange={(universo) => setF({ ...f, universo })} /></Field>
        <Field label="INDIRIZZO (0 = AUTO)"><Num value={f.indirizzo} min={0} max={512} onChange={(indirizzo) => setF({ ...f, indirizzo })} /></Field>
      </div>
      {err && <p className="sh-note rk-tl-err">{err}</p>}
      <Btn primary onClick={aggiungi} disabled={f.jsfx === "libreria" && !m}>{tr("+ Aggiungi alla catena")}</Btn>
    </div>
  );
}

const nomeFile = (p: string) => p.split(/[\\/]/).pop() ?? p;

/** Libreria dei fari: importa schede di Open Fixture Library, crea, copia, modifica, togli. */
function LibreriaBay({ fari, onClose }: { fari: Fari; onClose: () => void }) {
  const [q, setQ] = useState("");
  const [edit, setEdit] = useState<FaroDef | null>(null);
  const [msg, setMsg] = useState<{ testo: string; errore?: boolean } | null>(null);
  const salvaUno = async (x: FaroDef) => {
    const c = fari.miei.some((y) => y.id === x.id) ? fari.miei.map((y) => (y.id === x.id ? x : y)) : [x, ...fari.miei];
    await fari.salva(c);
    setEdit(null);
    setMsg({ testo: tr("Salvato «{m}».", { m: x.modello }) });
  };
  const importa = async () => {
    const res = await open({ multiple: true, title: tr("Schede di Open Fixture Library"), filters: [{ name: "Open Fixture Library (.json)", extensions: ["json"] }] }).catch(() => null);
    const paths = Array.isArray(res) ? res : res ? [res] : [];
    if (!paths.length) return;
    const nuovi: FaroDef[] = [];
    const errori: string[] = [];
    for (const p of paths) {
      try {
        nuovi.push(daOFL(await showApi.readJson(p), p));
      } catch (e) {
        errori.push(`${nomeFile(p)}: ${e instanceof Error ? e.message : String(e)}`);
      }
    }
    // la stessa scheda reimportata sostituisce quella di prima
    const stesso = (a: FaroDef, b: FaroDef) => a.fonte === "ofl" && a.marca === b.marca && a.modello === b.modello;
    if (nuovi.length) await fari.salva([...nuovi, ...fari.miei.filter((y) => !nuovi.some((x) => stesso(y, x)))]).catch(() => {});
    setMsg({
      testo: [nuovi.length ? `${nuovi.length === 1 ? tr("Importato 1 faro") : tr("Importati {n} fari", { n: nuovi.length })}: ${nuovi.map((x) => x.modello).join(", ")}.` : "", ...errori].filter(Boolean).join(" "),
      errore: errori.length > 0 && nuovi.length === 0,
    });
  };
  const lista = cerca(fari.tutti, q);
  if (edit) return <FaroEditor f={edit} onSave={salvaUno} onCancel={() => setEdit(null)} />;
  return (
    <Bay title="LIBRERIA DEI FARI" className="tl" extra={<button className="chip" onClick={onClose}>{tr("CHIUDI")}</button>}>
      <div className="rk-tl-tools">
        <Btn primary onClick={importa} title={tr("Schede .json da open-fixture-library.org (pulsante «Download» → formato OFL)")}>{tr("IMPORTA DA OPEN FIXTURE LIBRARY")}</Btn>
        <Btn onClick={() => setEdit({ id: nuovoId("mio"), marca: "", modello: "", fonte: "mio", modi: [{ nome: "Standard", canali: [{ nome: "Dimmer", f: "dimmer" }] }] })}>{tr("+ NUOVO FARO")}</Btn>
        <div className="rk-grow"><Text value={q} onChange={setQ} placeholder={tr("Cerca")} /></div>
      </div>
      {(msg || fari.err) && <p className={`sh-note ${msg?.errore || fari.err ? "rk-tl-err" : "ash"}`}>{fari.err ?? msg?.testo}</p>}
      <div className="rk-lib rk-lib-big">
        {lista.map((x) => (
          <div key={x.id} className="rk-lib-row">
            <span className="rk-lib-name">{x.modello}</span>
            <span className="ash">{x.marca}</span>
            <span className="spacer" />
            <span className="mono dust">{x.modi.length === 1 ? `${x.modi[0].canali.length} CH` : `${x.modi.length} ${tr("MODI")}`}</span>
            <span className="rk-badge mono" data-fonte={x.fonte}>{fonte(x.fonte)}</span>
            {x.fonte !== "generico" && <button className="chip" onClick={() => setEdit(structuredClone(x))}>{tr("MODIFICA")}</button>}
            <button className="chip" title={tr("Copia tra i tuoi fari, da modificare")} onClick={() => setEdit(copia(x))}>{tr("COPIA")}</button>
            {x.fonte !== "generico" && <button className="chip" title={tr("Toglie il faro dalla libreria (i fari già nello show restano)")} onClick={() => {
              fari.salva(fari.miei.filter((y) => y.id !== x.id)).then(() => setMsg({ testo: tr("Tolto «{m}».", { m: x.modello }) })).catch(() => {});
            }}>{tr("TOGLI")}</button>}
          </div>
        ))}
      </div>
      <p className="sh-note dust">{tr("Le schede dei modelli veri si scaricano da open-fixture-library.org («Download» → OFL). Colori e dimmer seguono lo show; gli altri canali restano fissi su un valore sicuro (otturatore aperto, pan e tilt al centro) e si regolano dal faro, in ALTRO.")}</p>
    </Bay>
  );
}

function FaroEditor({ f, onSave, onCancel }: { f: FaroDef; onSave: (f: FaroDef) => Promise<void>; onCancel: () => void }) {
  const [d, setD] = useState<FaroDef>(f);
  const [err, setErr] = useState<string | null>(null);
  const setModo = (i: number, m: ModoDef) => setD({ ...d, modi: d.modi.map((x, k) => (k === i ? m : x)) });
  const setCanale = (i: number, j: number, c: CanaleDef) => setModo(i, { ...d.modi[i], canali: d.modi[i].canali.map((x, k) => (k === j ? c : x)), no: undefined });
  const sposta = (i: number, j: number, dj: number) => {
    const a = [...d.modi[i].canali];
    const t = j + dj;
    if (t < 0 || t >= a.length) return;
    [a[j], a[t]] = [a[t], a[j]];
    setModo(i, { ...d.modi[i], canali: a });
  };
  const salva = () => {
    const p = problema(d);
    if (p) return setErr(p);
    onSave({ ...d, modi: d.modi.map(({ no: _no, ...m }) => m) }).catch((e) => setErr(String(e)));
  };
  return (
    <Bay title={f.modello ? `${tr("MODIFICA")} · ${f.modello}` : tr("NUOVO FARO")} className="tl" extra={<><Btn primary onClick={salva}>{tr("SALVA")}</Btn><Btn onClick={onCancel}>{tr("ANNULLA")}</Btn></>}>
      <div className="sh-form">
        <Field label="MARCA"><Text value={d.marca} onChange={(marca) => setD({ ...d, marca })} placeholder={tr("Marca")} /></Field>
        <Field label="MODELLO"><Text value={d.modello} onChange={(modello) => setD({ ...d, modello })} placeholder={tr("Modello")} /></Field>
      </div>
      {err && <p className="sh-note rk-tl-err">{err}</p>}
      {d.modi.map((m, i) => (
        <div key={i} className="rk-modo">
          <div className="rk-row">
            <span className="mono ash">{tr("MODO")}</span>
            <div className="rk-grow"><Text value={m.nome} onChange={(nome) => setModo(i, { ...m, nome })} /></div>
            <span className="mono dust">{m.canali.length}/{MAX_CANALI} CH</span>
            {d.modi.length > 1 && <button className="chip" title={tr("Togli il modo")} onClick={() => setD({ ...d, modi: d.modi.filter((_, k) => k !== i) })}>✕</button>}
          </div>
          {m.no && <p className="sh-note rk-tl-err">{tr("Così non si può usare")}: {m.no}.</p>}
          <div className="rk-canali">
            {m.canali.map((c, j) => (
              <div key={j} className="rk-canale">
                <span className="mono dust">{j + 1}</span>
                <Text value={c.nome} onChange={(nome) => setCanale(i, j, { ...c, nome })} />
                <Pick value={c.f} onChange={(fz: Funzione) => setCanale(i, j, fz === "fisso" ? { ...c, f: fz, v: c.v ?? 0 } : { nome: c.nome, f: fz })}
                  options={FUNZIONI.map((x) => ({ id: x.id, nome: tr(x.nome) }))} />
                {c.f === "fisso" ? <Num value={c.v ?? 0} min={0} max={255} onChange={(v) => setCanale(i, j, { ...c, v })} /> : <span />}
                <button className="chip" title={tr("Su")} onClick={() => sposta(i, j, -1)}>↑</button>
                <button className="chip" title={tr("Giù")} onClick={() => sposta(i, j, 1)}>↓</button>
                <button className="chip" title={tr("Togli il canale")} onClick={() => setModo(i, { ...m, canali: m.canali.filter((_, k) => k !== j) })}>✕</button>
              </div>
            ))}
          </div>
          <div className="rk-row">
            <button className="chip" disabled={m.canali.length >= MAX_CANALI} onClick={() => setModo(i, { ...m, canali: [...m.canali, { nome: `${tr("Canale")} ${m.canali.length + 1}`, f: "fisso", v: 0 }] })}>{tr("+ CANALE")}</button>
          </div>
        </div>
      ))}
      <div className="rk-row">
        <button className="chip" onClick={() => setD({ ...d, modi: [...d.modi, { nome: `${tr("Modo")} ${d.modi.length + 1}`, canali: [] }] })}>{tr("+ MODO")}</button>
      </div>
      <p className="sh-note dust">{tr("Funzioni: Dimmer, i colori e Strobo seguono il faro nello show (intensità, colore, effetti, timeline). Fisso manda sempre il suo valore: programmi a 0, otturatore aperto, pan e tilt.")}</p>
    </Bay>
  );
}

const SFUMATURE = [0, 0.5, 1, 2, 4];

/**
 * Timeline delle luci (fase 3): i cue dei fari (punti di automazione in REAPER) su una barra con
 * marker, regioni, selezione e cursore. FISSA scrive l'aspetto dei fari al cursore, sulla
 * selezione di tempo o sulla regione; un clic sulla barra porta lì il cursore.
 */
function TimelineBay({ r, opz, onOpz, onFix, msg, fari }: {
  r: Reaper; opz: { dove: Dove; cosa: Cosa; sfumatura: number }; onOpz: (o: { dove: Dove; cosa: Cosa; sfumatura: number }) => void;
  onFix: () => void; msg: { testo: string; errore?: boolean } | null; fari: FxValori[];
}) {
  const [tl, setTl] = useState<Timeline | null>(null);
  const [sel, setSel] = useState<number | null>(null);
  const load = useCallback(() => showApi.reaper<Timeline>("show_timeline").then(setTl).catch(() => {}), []);
  useEffect(() => {
    load();
    const t = setInterval(load, 400);
    return () => clearInterval(t);
  }, [load]);
  if (!tl) return null;
  const max = scala(tl);
  const pc = (t: number) => `${(Math.min(max, Math.max(0, t)) / max) * 100}%`;
  const cue = sel != null ? tl.cue.find((c) => Math.abs(c.t - sel) < 0.001) ?? null : null;
  const nomi = (guids: string[]) => guids.map((g) => fari.find((x) => x.guid === g)?.nome ?? "?").join(", ");
  const go = (t: number) => quiet(showApi.reaper("show_goto", { t }).then(load));
  return (
    <Bay title="TIMELINE DELLE LUCI" className="tl" extra={<span className="mono ash">{tl.cue.length} {tr("cue")} · {tempo(tl.ora)}{tl.play ? " ▶" : ""}</span>}>
      <div className="rk-tl-tools">
        <Btn primary onClick={onFix} title={tr("Scrive l'aspetto dei fari come automazione dei JSFX in REAPER")}>
          {tr("FISSA")}{r.nRitocchi > 0 ? ` · ${r.nRitocchi}` : ""}
        </Btn>
        <Pick value={opz.dove} onChange={(d) => onOpz({ ...opz, dove: d })} options={[
          { id: "cursore", nome: tl.play ? tr("Adesso (in riproduzione)") : tr("Al cursore") },
          { id: "selezione", nome: tl.selezione ? `${tr("Sulla selezione")} ${tempo(tl.selezione[0])}–${tempo(tl.selezione[1])}` : tr("Sulla selezione (non c'è)") },
          { id: "regione", nome: tr("Sulla regione del cursore") },
        ] as { id: Dove; nome: string }[]} />
        <Pick value={opz.cosa} onChange={(c) => onOpz({ ...opz, cosa: c })} options={[
          { id: "ritocchi", nome: tr("Solo i ritocchi") },
          { id: "aspetto", nome: tr("Aspetto intero (colore e intensità)") },
          { id: "tutto", nome: tr("Aspetto e reazioni") },
        ] as { id: Cosa; nome: string }[]} />
        <Pick value={opz.sfumatura} onChange={(f) => onOpz({ ...opz, sfumatura: f })}
          options={SFUMATURE.map((f) => ({ id: f, nome: f === 0 ? tr("Di colpo") : tr("Sfuma in {s} s", { s: lang() === "it" ? String(f).replace(".", ",") : String(f) }) }))} />
      </div>
      <div className="rk-tl" role="slider" aria-label={tr("Timeline delle luci")} aria-valuemin={0} aria-valuemax={max} aria-valuenow={tl.ora} tabIndex={0}
        onClick={(e) => {
          const b = e.currentTarget.getBoundingClientRect();
          const t = ((e.clientX - b.left) / b.width) * max;
          const c = cueVicino(tl.cue, t, (6 / b.width) * max);
          if (c) setSel(c.t); else go(t);
        }}
        onKeyDown={(e) => {
          const i = tl.cue.findIndex((c) => c.t > tl.ora + 0.001);
          if (e.key === "ArrowRight" && i >= 0) { e.preventDefault(); go(tl.cue[i].t); }
          if (e.key === "ArrowLeft") {
            const prev = [...tl.cue].reverse().find((c) => c.t < tl.ora - 0.05);
            if (prev) { e.preventDefault(); go(prev.t); }
          }
        }}>
        {tl.marker.filter((m) => m.regione).map((m, i) => (
          <span key={`r${i}`} className="rk-tl-rgn" style={{ left: pc(m.pos), width: `calc(${pc(m.end)} - ${pc(m.pos)})` }} title={`${tr("Regione")} ${m.nome}`}><i>{m.nome}</i></span>
        ))}
        {tl.selezione && <span className="rk-tl-sel" style={{ left: pc(tl.selezione[0]), width: `calc(${pc(tl.selezione[1])} - ${pc(tl.selezione[0])})` }} />}
        {tl.marker.filter((m) => !m.regione).map((m, i) => <span key={`m${i}`} className="rk-tl-mk" style={{ left: pc(m.pos) }} title={`Marker ${m.nome}`} />)}
        {tl.cue.map((c) => (
          <span key={c.t} className="rk-tl-cue" aria-current={cue?.t === c.t || undefined}
            style={{ left: pc(c.t), width: c.fine ? `calc(${pc(c.fine)} - ${pc(c.t)})` : undefined }}
            title={`${tempo(c.t)}${c.fine ? `–${tempo(c.fine)}` : ""} · ${nomi(c.fari)}`} />
        ))}
        <span className="rk-tl-head" style={{ left: pc(tl.ora) }} />
      </div>
      <div className="rk-tl-scale mono dust"><span>0:00</span><span>{tempo(max / 2)}</span><span>{tempo(max)}</span></div>
      {cue ? (
        <div className="rk-row rk-tl-cue-info">
          <span className="mono">{tr("CUE")} {tempo(cue.t)}{cue.fine ? ` → ${tempo(cue.fine)}` : ""}</span>
          <span className="ash rk-grow" title={nomi(cue.fari)}>{cue.fari.length === 1 ? tr("1 faro") : tr("{n} fari", { n: cue.fari.length })}: {nomi(cue.fari)}</span>
          <button className="chip" onClick={() => go(cue.t)}>{tr("VAI")}</button>
          <button className="chip" title={tr("Toglie i punti di questo cue da tutti i fari (Ctrl+Z in REAPER)")}
            onClick={() => quiet(showApi.reaper("show_cue_remove", { t: cue.t, fine: cue.fine }).then(() => { setSel(null); load(); }))}>{tr("TOGLI")}</button>
          <button className="chip" onClick={() => setSel(null)}>✕</button>
        </div>
      ) : (
        <p className="sh-note dust">
          {msg ? <span className={msg.errore ? "rk-tl-err" : "ash"}>{msg.testo}</span>
            : opz.dove === "selezione" && !tl.selezione ? tr("Fai una selezione di tempo in REAPER per fissare su un tratto.")
            : tr("Ritocca colori e intensità dei fari, porta il cursore dove devono cambiare e premi FISSA. Clic su un cue per vederlo o toglierlo; frecce ← → per saltare da un cue all'altro.")}
        </p>
      )}
      {cue && msg && <p className={`sh-note ${msg.errore ? "rk-tl-err" : "ash"}`}>{msg.testo}</p>}
    </Bay>
  );
}

// ------------------------------------------------------------------ Thak Show (iterazione 24)

/**
 * Thak Show in REAPER visto dall'app: stato 2–3 volte al secondo dal ponte (show_ts_stato). Le
 * modifiche continue (fader, master) partono raggruppate ogni 80 ms e per poco più di un secondo il
 * valore locale vince su quello letto.
 */
function useThakShow(ident: string) {
  const [ts, setTs] = useState<TsStato | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const locali = useRef(new Map<string, { v: number; t: number }>());
  const coda = useRef<{ modifiche: Map<string, number[]>; set: Record<string, unknown> }>({ modifiche: new Map(), set: {} });
  const inVolo = useRef(false);
  const load = useCallback(() => showApi.reaper<TsStato>("show_ts_stato", { ident }).then((s) => {
    const ora = performance.now();
    const loc = (k: string) => { const l = locali.current.get(k); return l && ora - l.t < 1300 ? l.v : undefined; };
    if (s.fari) s.fari = s.fari.map((f) => ({ ...f, intensita: loc(`i${f.n}`) ?? f.intensita }));
    s.master = loc("master") ?? s.master;
    setTs(s);
    setErr(null);
  }).catch((e) => setErr(String(e))), [ident]);
  useEffect(() => {
    load();
    const a = setInterval(load, 400);
    const b = setInterval(() => {
      const c = coda.current;
      if (inVolo.current || (c.modifiche.size === 0 && Object.keys(c.set).length === 0)) return;
      const modifiche = [...c.modifiche.values()], set = c.set;
      coda.current = { modifiche: new Map(), set: {} };
      inVolo.current = true;
      Promise.all([
        modifiche.length ? showApi.reaper("show_ts_scena", { modifiche }) : null,
        Object.keys(set).length ? showApi.reaper("show_ts_set", set) : null,
      ]).catch((e) => setErr(String(e))).finally(() => (inVolo.current = false));
    }, 80);
    return () => [a, b].forEach(clearInterval);
  }, [load]);
  const run = useCallback((cmd: string, args: Record<string, unknown> = {}) =>
    showApi.reaper(cmd, args).then((r) => { load(); setErr(null); return r; }).catch((e) => { setErr(String(e)); throw e; }), [load]);
  /** valore di una scena (faro 1-16, 17 canali, 18 altro) */
  const scena = useCallback((s: number, faro: number, par: number, v: number) => {
    coda.current.modifiche.set(`${s}:${faro}:${par}`, [s, faro, par, v]);
    if (par === TS_PAR.intensita && faro <= TS_NF) locali.current.set(`i${faro}`, { v, t: performance.now() });
  }, []);
  const master = useCallback((v: number) => {
    coda.current.set.master = v;
    locali.current.set("master", { v, t: performance.now() });
    setTs((x) => (x ? { ...x, master: v } : x));
  }, []);
  return { ts, err, run, scena, master };
}
type ThakShow = ReturnType<typeof useThakShow>;

const PMASTER: Param = { i: 0, nome: "Master", unita: "%", def: 100, min: 0, max: 100, passo: 1, scelte: null };

/** Il banco luci di Thak Show: scene come cue (GO), master e buio, i 16 fari, la libreria. */
function ThakShowBay({ t, fariLib }: { t: ThakShow; fariLib: Fari }) {
  const { ts, run } = t;
  const [nomina, setNomina] = useState<{ n: number; testo: string } | null>(null);
  const [msg, setMsg] = useState<{ testo: string; errore?: boolean } | null>(null);
  const [lib, setLib] = useState<{ faro: number; id: string; modo: number; indirizzo: number; universo: number } | null>(null);
  const dire = (p: Promise<unknown>, ok?: string) => p.then(() => ok && setMsg({ testo: ok })).catch((e) => setMsg({ testo: String(e instanceof Error ? e.message : e), errore: true }));
  if (!ts) return null;
  if (!ts.presente)
    return (
      <Bay title="THAK SHOW" className="wide ts-bay">
        <p className="sh-note">{lang() === "en" ? <>Thak Show is the whole show in one plugin: hits from the drums, 16 fixtures with 32 cues, the cue list with GO, the output to the app. PREPARE creates the <code>THAK SHOW</code> track at the top of the project and connects the tracks selected in REAPER (the drums) to its inputs.</> : <>Thak Show è tutto lo show in un plugin: colpi dalla batteria, 16 fari con 32 scene, la lista dei cue con GO, l'uscita verso l'app. PREPARA crea in cima al progetto la traccia <code>THAK SHOW</code> e collega le tracce selezionate in REAPER (la batteria) ai suoi ingressi.</>}</p>
        <div className="rk-row"><Btn primary onClick={() => dire(run("show_ts_prepara"), tr("Pronto: Thak Show è sulla traccia THAK SHOW."))}>{tr("PREPARA THAK SHOW")}</Btn></div>
        {msg && <p className={msg.errore ? "fault-text" : "sh-note"}>{msg.testo}</p>}
      </Bay>
    );
  const scene = ts.scene ?? [], fari = ts.fari ?? [];
  const sc = ts.scena ?? 1;
  const att = scene[sc - 1] ?? { n: sc, tempo: -0.1, segue: 0 };
  const inTl = sceneInTimeline(ts.cue);
  const doppi = sovrapposti(fari);
  const set = (a: Record<string, unknown>) => dire(run("show_ts_set", a));
  const prossima = scene[sc];
  const tutti = [...GENERICI, ...fariLib.miei];
  const scelto = lib ? tutti.find((f) => f.id === lib.id) : undefined;
  const assegna = () => {
    if (!lib || !scelto) return;
    const m = scelto.modi[lib.modo];
    if (!m || m.no) return setMsg({ testo: m?.no ?? tr("Scegli un modo."), errore: true });
    dire(run("show_ts_faro", {
      faro: lib.faro, universo: lib.universo, indirizzo: lib.indirizzo,
      libreria: { nome: `${scelto.marca} ${scelto.modello}`.trim(), canali: canaliShow(m) },
    }), tr("Faro {f}: {m} · {n} canali da {a}.", { f: lib.faro, m: scelto.modello, n: m.canali.length, a: lib.indirizzo }));
    setLib(null);
  };
  return (
    <Bay title="THAK SHOW · LUCI A SCENE" className="wide ts-bay" extra={<>
      <span className="ts-stato mono" title={tr("Il plugin gira (anche a trasporto fermo, se la traccia è armata)")}><Led on={!!ts.vivo} fault={!ts.vivo} />PLUGIN</span>
      <span className="ts-stato mono" title={tr("ReaStream dopo Thak Show: lo rimette a posto il ponte")}><Led on={!!ts.reastream} fault={!ts.reastream} />REASTREAM</span>
      <span className="ts-stato mono" title={tr("Traccia armata in monitoraggio: il plugin lavora anche da fermo")}><Led on={!!ts.armata} fault={!ts.armata} />{tr("ARMATA")}</span>
      <button className="chip" aria-pressed={ts.aperto} title={tr("Finestra di Thak Show in REAPER")} onClick={() => dire(run("show_ts_apri"))}>{tr("FINESTRA")}</button>
    </>}>
      <div className="ts-top">
        <div className="ts-now">
          <span className="ts-num mono">{String(sc).padStart(2, "0")}</span>
          <span className="ts-name">{nomeScena(att)}</span>
          <span className="mono dust ts-next">{prossima ? `${tr("PROSSIMA")} ${String(prossima.n).padStart(2, "0")} · ${nomeScena(prossima)}` : tr("FINE DELLA LISTA")}</span>
        </div>
        <button className="ts-go" onClick={() => set({ go: 1 })} disabled={sc >= TS_NSC} title={tr("Scena successiva (anche da OSC /thak/luci/go e dal telecomando MIDI del plugin)")}>GO</button>
        <div className="ts-col">
          <button className="btn" onClick={() => set({ go: -1 })} disabled={sc <= 1}>{tr("INDIETRO")}</button>
          <button className="btn" title={tr("Fissa questa scena sulla timeline al cursore (in riproduzione: adesso). Ctrl+Z in REAPER.")} onClick={() => dire(run("show_ts_cue"), tr("Cue: scena {s} a {t}.", { s: sc, t: tempo(ts.cursore ?? 0) }))}>{tr("CUE QUI")}</button>
        </div>
        <Knob p={PMASTER} value={ts.master ?? 100} size={64} label="Master" onChange={t.master} />
        <button className="btn sh-big ts-buio" aria-pressed={!!ts.buio} onClick={() => set({ buio: !ts.buio })} title={tr("Buio totale del plugin (automatizzabile). Il BUIO del rack spegne invece l'uscita dell'app.")}>{ts.buio ? tr("BUIO ACCESO") : tr("BUIO")}</button>
        <div className="sh-form ts-times">
          <Field label="SFUMATURA GENERALE (S)"><Num value={ts.sfumatura ?? 1} min={0} max={10} step={0.1} onChange={(v) => set({ sfumatura: v })} /></Field>
          <Field label={tr("TEMPO SCENA {n}", { n: sc })}>
            <div className="rk-row">
              <button className="chip" aria-pressed={att.tempo < 0} title={tr("Usa la sfumatura generale")} onClick={() => t.scena(sc, TS_ALTRO, 0, att.tempo < 0 ? ts.sfumatura ?? 1 : -0.1)}>{tr("GEN.")}</button>
              {att.tempo >= 0 && <Num value={att.tempo} min={0} max={30} step={0.1} onChange={(v) => t.scena(sc, TS_ALTRO, 0, v)} />}
            </div>
          </Field>
          <Field label="SEGUE DOPO (S, 0 = NO)"><Num value={att.segue} min={0} max={600} step={0.5} onChange={(v) => t.scena(sc, TS_ALTRO, 1, v)} /></Field>
        </div>
      </div>
      <div className="ts-scenes">
        {scene.map((s) => nomina?.n === s.n ? (
          <div key={s.n} className="edge ts-scene-edit">
            <input className="field" autoFocus value={nomina.testo} maxLength={32}
              onChange={(e) => setNomina({ n: s.n, testo: e.target.value })}
              onKeyDown={(e) => {
                if (e.key === "Enter") { dire(run("show_ts_scena", { scena: s.n, nome: nomina.testo })); setNomina(null); }
                if (e.key === "Escape") setNomina(null);
              }}
              onBlur={() => { dire(run("show_ts_scena", { scena: s.n, nome: nomina.testo })); setNomina(null); }} />
          </div>
        ) : (
          <button key={s.n} className="ts-scene" aria-pressed={s.n === sc} data-cue={inTl.has(s.n) || undefined} data-named={!!s.nome || undefined}
            title={`${tr("Scena")} ${s.n} · ${nomeScena(s)}\n${tr("Sfumatura")} ${tempoScena(s, ts.sfumatura ?? 1)}${s.segue > 0 ? ` · ${tr("segue dopo {n} s", { n: s.segue })}` : ""}${inTl.has(s.n) ? "\n" + tr("Ha un cue sulla timeline") : ""}\n${tr("Clic = vai · doppio clic = rinomina")}`}
            onClick={() => set({ scena: s.n })} onDoubleClick={() => setNomina({ n: s.n, testo: s.nome ?? "" })}>
            <b className="mono">{String(s.n).padStart(2, "0")}</b><span>{nomeScena(s)}</span>
          </button>
        ))}
      </div>
      <div className="ts-fari">
        {fari.map((f) => {
          const on = f.attivo;
          return (
            <div key={f.n} className="ts-faro" data-off={!on} data-fault={doppi.has(f.n) || undefined}>
              <div className="rk-strip-head">
                <span className="rk-lamp" style={{ "--lamp": rgbCss(f.colore) } as CSSProperties} title={tr("Quello che esce adesso")} />
                <b className="mono">F{f.n}</b>
                <span className="spacer" />
                <button className="chip" aria-pressed={on} title={tr("Acceso / spento")} onClick={() => dire(run("show_ts_faro", { faro: f.n, attivo: !on }))}>⏻</button>
              </div>
              <span className="mono ash ts-addr" title={doppi.has(f.n) ? tr("Si sovrappone a un altro faro acceso") : tr(TS_TIPI[f.tipo] ?? "")}>{indirizzi(f)}</span>
              <input type="range" className="ts-fader" min={0} max={100} value={Math.round(f.intensita)} disabled={!on}
                title={tr("Intensità in scena {n}", { n: sc })} onChange={(e) => t.scena(sc, f.n, TS_PAR.intensita, Number(e.target.value))} />
              <span className="mono ts-val">{Math.round(f.intensita)}</span>
              <button className="chip" title={tr("Apri il faro {n} nel plugin", { n: f.n })} onClick={() => dire(run("show_ts_apri", { pagina: 3, faro: f.n }))}>{tr("APRI")}</button>
              <button className="chip" aria-pressed={lib?.faro === f.n} title={tr("Dalla libreria dei fari")} onClick={() => setLib(lib?.faro === f.n ? null : { faro: f.n, id: tutti[0]?.id ?? "", modo: 0, indirizzo: f.indirizzo, universo: f.universo })}>LIB</button>
            </div>
          );
        })}
      </div>
      {lib && (
        <div className="sh-form ts-lib">
          <Field label={tr("FARO {n} DALLA LIBRERIA", { n: lib.faro })} wide>
            <Pick value={lib.id} onChange={(id) => setLib({ ...lib, id, modo: 0 })} options={tutti.map((f) => ({ id: f.id, nome: `${f.marca ? f.marca + " · " : ""}${f.modello}` }))} />
          </Field>
          {scelto && scelto.modi.length > 1 && <Field label="MODO"><Pick value={lib.modo} onChange={(modo) => setLib({ ...lib, modo })} options={scelto.modi.map((m, i) => ({ id: i, nome: m.no ? `${m.nome} (no)` : m.nome }))} /></Field>}
          <Field label="UNIVERSO"><Num value={lib.universo} min={1} max={4} onChange={(universo) => setLib({ ...lib, universo })} /></Field>
          <Field label="INDIRIZZO"><Num value={lib.indirizzo} min={1} max={512} onChange={(indirizzo) => setLib({ ...lib, indirizzo })} /></Field>
          {scelto?.modi[lib.modo] && <CanaliPreview m={scelto.modi[lib.modo]} da={lib.indirizzo} />}
          <div className="rk-row"><Btn primary onClick={assegna}>{tr("ASSEGNA")}</Btn><Btn onClick={() => setLib(null)}>{tr("Annulla")}</Btn></div>
        </div>
      )}
      {msg && <p className={msg.errore ? "fault-text" : "sh-note"}>{msg.testo}</p>}
      {t.err && <p className="fault-text">{t.err}</p>}
      <p className="sh-note dust">{tr("Colori, posizione delle teste e reazioni ai colpi si regolano nella finestra del plugin (pagina LUCI). Da OSC:")} <code>/thak/luci/go</code>, <code>/thak/luci/indietro</code>, <code>/thak/luci/scena n</code>, <code>/thak/luci/master 0..1</code>.</p>
    </Bay>
  );
}

function LuciPanel({ stato, r, dmx, uscitaDmx, ts }: { stato: ShowStato; r: Reaper; dmx: number[][]; uscitaDmx: number[][]; ts: ThakShow }) {
  const fari = r.vals.filter((x) => x.fx === "Thak Luce" || x.fx === "Thak Canali");
  const uscita = r.vals.find((x) => x.fx === "Thak Uscita");
  const [uni, setUni] = useState(0);
  const [prova, setProva] = useState(128);
  const [aggiungi, setAggiungi] = useState(false);
  const [libreria, setLibreria] = useState(false);
  const fariLib = useFari();
  const [opz, setOpz] = useState<{ dove: Dove; cosa: Cosa; sfumatura: number }>({ dove: "cursore", cosa: "ritocchi", sfumatura: 0 });
  const [msg, setMsg] = useState<{ testo: string; errore?: boolean } | null>(null);
  const u = dmx[uni] ?? [];
  const pu = PARAMS["Thak Uscita"];
  const fissa = (guid?: string) => r.fix({ ...opz, guid })
    .then((x) => setMsg({ testo: x.parametri === 0 ? tr("Già così sulla timeline: niente da scrivere.") : `${x.parametri === 1 ? tr("Fissato 1 parametro") : tr("Fissati {n} parametri", { n: x.parametri })} ${x.t1 != null ? tr("da {a} a {b}", { a: tempo(x.t0), b: tempo(x.t1) }) : tr("a {a}", { a: tempo(x.t0) })} (${tr("Ctrl+Z in REAPER")}).` }))
    .catch((e) => setMsg({ testo: String(e instanceof Error ? e.message : e), errore: true }));
  return (
    <div className="rk-panel-grid">
      <ThakShowBay t={ts} fariLib={fariLib} />
      {libreria && <LibreriaBay fari={fariLib} onClose={() => setLibreria(false)} />}
      <TimelineBay r={r} opz={opz} onOpz={setOpz} onFix={() => fissa()} msg={msg} fari={fari} />
      <Bay title="FARI" className="wide" extra={<>
        <button className="chip" aria-pressed={libreria} onClick={() => setLibreria(!libreria)} title={tr("Libreria dei fari: Open Fixture Library e fari tuoi")}>{tr("LIBRERIA")}</button>
        <button className="chip" aria-pressed={aggiungi} onClick={() => setAggiungi(!aggiungi)}>{tr("+ FARO")}</button>
      </>}>
        {aggiungi && <AddFaro r={r} fari={fariLib} onDone={() => setAggiungi(false)} onLibreria={() => setLibreria(true)} />}
        {fari.length === 0 && !aggiungi ? (
          <p className="sh-note">{tr("Nessun faro. Ognuno è una traccia nella cartella THAK SHOW: intensità e colore si automatizzano in REAPER come ogni parametro, e il faro può reagire ai colpi, al battito o alle note MIDI.")}</p>
        ) : <div className="rk-strips">{fari.map((x) => <LuceStrip key={x.guid} x={x} dmx={uscitaDmx} r={r} onFix={fissa} />)}</div>}
      </Bay>
      <Bay title="MASTER" className="narrow">
        <div className="rk-master">
          {uscita ? (
            <Knob p={pu[P.uscita.master]} value={uscita.valori[P.uscita.master] ?? 100} size={84} label="Master luci"
              onChange={(v) => r.set(uscita.guid, "Thak Uscita", [[P.uscita.master, v]])} />
          ) : <p className="dust">{tr("Prepara il progetto per il master.")}</p>}
          <button className="btn sh-big" aria-pressed={stato.dmx.buio} onClick={() => showApi.buio(!stato.dmx.buio)} title={tr("Tutto a zero, qualunque cosa mandi REAPER")}>{stato.dmx.buio ? tr("BUIO ATTIVO") : tr("BUIO TOTALE")}</button>
        </div>
        <div className="rk-row">
          <button className="chip" aria-pressed={stato.dmx.prova != null} onClick={() => showApi.prova(stato.dmx.prova != null ? null : prova)} title={tr("Tutti i canali a un valore, per provare i cavi")}>{tr("PROVA CANALI")}</button>
          <input type="range" min={0} max={255} value={prova} onChange={(e) => {
            const v = Number(e.target.value);
            setProva(v);
            if (stato.dmx.prova != null) showApi.prova(v);
          }} />
          <span className="mono ash">{prova}</span>
        </div>
        <div className="rk-bay-head"><span className="mono">{tr("MONITOR DMX")}</span><span className="spacer" />
          <Pick value={uni} onChange={setUni} options={[0, 1, 2, 3].map((i) => ({ id: i, nome: `${tr("Universo")} ${i + 1}` }))} />
        </div>
        <div className="sh-dmx">
          {Array.from({ length: 512 }, (_, i) => <span key={i} title={`${i + 1}: ${u[i] ?? 0}`} style={{ "--v": (u[i] ?? 0) / 255 } as CSSProperties} />)}
        </div>
        <p className="sh-note dust">{tr("Valori come arrivano da REAPER, prima di buio e prova.")}</p>
      </Bay>
    </div>
  );
}

// ------------------------------------------------------------------ pannello SCENA

const PQ: Param = { i: 0, nome: "Quantità", unita: "%", def: 80, min: 0, max: 100, passo: 1, scelte: null };
const PD: Param = { i: 0, nome: "Durata", unita: "ms", def: 220, min: 10, max: 3000, passo: 10, scelte: null };
const PO: Param = { i: 0, nome: "Ogni", unita: "", def: 1, min: 1, max: 32, passo: 1, scelte: null };
const PF: Param = { i: 0, nome: "Forza min", unita: "", def: 1, min: 1, max: 127, passo: 1, scelte: null };
const POP: Param = { i: 0, nome: "Opacità", unita: "%", def: 100, min: 0, max: 100, passo: 1, scelte: null };

function ReazioneRow({ r, onChange, onDelete }: { r: Reazione; onChange: (r: Reazione) => void; onDelete: () => void }) {
  return (
    <div className="sh-react">
      <div className="sh-react-pick">
        <Pick value={r.sorgente} onChange={(sorgente) => onChange({ ...r, sorgente })} options={SORGENTI.map((s) => ({ id: s.id, nome: tr(s.nome) }))} />
        <span className="mono ash">→</span>
        <Pick value={r.effetto} onChange={(effetto) => onChange({ ...r, effetto })} options={EFFETTI.map((e) => ({ id: e.id, nome: tr(e.nome) }))} />
      </div>
      <Knob p={PQ} value={Math.round(r.quantita * 100)} onChange={(v) => onChange({ ...r, quantita: v / 100 })} size={34} />
      <Knob p={PD} value={r.durata} onChange={(durata) => onChange({ ...r, durata })} size={34} />
      <Knob p={PO} value={r.ogni} onChange={(ogni) => onChange({ ...r, ogni })} size={34} />
      <Knob p={PF} value={r.forzaMin} onChange={(forzaMin) => onChange({ ...r, forzaMin })} size={34} />
      <button className="chip" aria-pressed={r.forzaConta} title={tr("La forza del colpo scala l'effetto")} onClick={() => onChange({ ...r, forzaConta: !r.forzaConta })}>{tr("FORZA")}</button>
      <button className="chip" title={tr("Togli la reazione")} onClick={onDelete}>✕</button>
    </div>
  );
}

function LivelloEditor({ l, onChange, onDelete, onMove, media, onImport }: {
  l: Livello; onChange: (l: Livello) => void; onDelete: () => void; onMove: (d: number) => void; media: string[]; onImport: () => Promise<string[]>;
}) {
  return (
    <div className="rk-strip rk-layer" data-off={!l.visibile}>
      <div className="rk-strip-head">
        <button className="chip" aria-pressed={l.visibile} onClick={() => onChange({ ...l, visibile: !l.visibile })} title={tr("Mostra o nascondi")}>{l.visibile ? "◉" : "○"}</button>
        <div className="rk-grow"><Text value={l.nome} onChange={(nome) => onChange({ ...l, nome })} /></div>
        <span className="mono dust">{tr(cap(l.tipo)).toUpperCase()}</span>
        <button className="chip" onClick={() => onMove(1)} title={tr("Più sopra")}>↑</button>
        <button className="chip" onClick={() => onMove(-1)} title={tr("Più sotto")}>↓</button>
        <button className="chip" onClick={onDelete} title={tr("Togli il livello")}>✕</button>
      </div>
      <div className="rk-row rk-layer-ctl">
        <Knob p={POP} value={Math.round(l.opacita * 100)} onChange={(v) => onChange({ ...l, opacita: v / 100 })} size={40} />
        <label className="rk-color" title={tr("Colore")}><input type="color" value={l.colore} onChange={(e) => onChange({ ...l, colore: e.target.value })} /></label>
        <Field label="FUSIONE"><Pick value={l.fusione} onChange={(fusione) => onChange({ ...l, fusione })} options={[{ id: "normale", nome: tr("Normale") }, { id: "somma", nome: tr("Somma (luce)") }, { id: "schermo", nome: tr("Schermo") }, { id: "moltiplica", nome: tr("Moltiplica") }]} /></Field>
        {l.tipo === "media" && <Field label="ADATTA"><Pick value={l.adatta} onChange={(adatta) => onChange({ ...l, adatta })} options={[{ id: "riempi", nome: tr("Riempi") }, { id: "contieni", nome: tr("Tutta visibile") }]} /></Field>}
        {l.tipo === "testo" && <div className="rk-grow"><Field label="TESTO ({scena} = NOME)"><Text value={l.testo} onChange={(testo) => onChange({ ...l, testo })} /></Field></div>}
      </div>
      {l.tipo === "media" && (
        <div className="sh-media">
          {l.media.map((m, i) => (
            <span key={`${m}-${i}`} className="chip">{m}<button className="sh-x" onClick={() => onChange({ ...l, media: l.media.filter((_, k) => k !== i) })}>✕</button></span>
          ))}
          <button className="chip" onClick={() => onImport().then((names) => names.length && onChange({ ...l, media: [...l.media, ...names] }))}>{tr("+ FILE")}</button>
          {media.length > 0 && (
            <div className="edge sel sh-pick-media">
              <select className="field" value="" onChange={(e) => e.target.value && onChange({ ...l, media: [...l.media, e.target.value] })}>
                <option value="">{tr("+ dalla cartella dello show")}</option>
                {media.map((m) => <option key={m} value={m}>{m}</option>)}
              </select>
            </div>
          )}
        </div>
      )}
      <div className="sh-reacts">
        {l.reazioni.map((r) => (
          <ReazioneRow key={r.id} r={r}
            onChange={(nr) => onChange({ ...l, reazioni: l.reazioni.map((x) => (x.id === r.id ? nr : x)) })}
            onDelete={() => onChange({ ...l, reazioni: l.reazioni.filter((x) => x.id !== r.id) })} />
        ))}
        <button className="chip" onClick={() => onChange({ ...l, reazioni: [...l.reazioni, nuovaReazione()] })}>{tr("+ REAZIONE")}</button>
      </div>
    </div>
  );
}

function move<T>(arr: T[], i: number, d: number) {
  const j = i + d;
  if (j < 0 || j >= arr.length) return arr;
  const a = [...arr];
  [a[i], a[j]] = [a[j], a[i]];
  return a;
}

function ScenaPanel({ info, stato, doc, onDoc, onConfig, r }: { info: ShowInfo; stato: ShowStato; doc: ShowDoc; onDoc: (d: ShowDoc) => void; onConfig: (c: Partial<ShowConfig>) => void; r: Reaper }) {
  const [sel, setSel] = useState<string | null>(stato.scena ?? doc.scene[0]?.id ?? null);
  const [media, setMedia] = useState<string[]>([]);
  const [msg, setMsg] = useState<string | null>(null);
  const scena = doc.scene.find((s) => s.id === sel) ?? null;
  useEffect(() => {
    showApi.mediaList().then(setMedia).catch(() => {});
  }, []);
  const setScena = (s: Scena) => onDoc({ scene: doc.scene.map((x) => (x.id === s.id ? s : x)) });
  const importa = async () => {
    const res = await open({ multiple: true, title: tr("Immagini e video per lo show"), filters: [{ name: tr("Immagini e video"), extensions: ["png", "jpg", "jpeg", "gif", "webp", "bmp", "mp4", "webm", "mov", "m4v"] }] }).catch(() => null);
    const paths = Array.isArray(res) ? res : res ? [res] : [];
    if (!paths.length) return [];
    try {
      const names = await showApi.importMedia(paths);
      showApi.mediaList().then(setMedia).catch(() => {});
      return names;
    } catch (e) {
      setMsg(String(e));
      return [];
    }
  };
  const marca = (regione: boolean) => scena && r.run("show_add_marker", { nome: scena.segnale || scena.nome, regione }).then(() => setMsg(null)).catch((e) => setMsg(String(e)));

  return (
    <div className="rk-scenes">
      <Bay title="SCALETTA" className="rk-setlist">
        {doc.scene.map((s, i) => (
          <div key={s.id} className="sh-scene-item" aria-current={s.id === sel} data-live={s.id === stato.scena}>
            <button className="sh-scene-pick" onClick={() => setSel(s.id)} onDoubleClick={() => showApi.selectScene(s.id)} title={tr("Doppio clic: attiva ora")}>
              <span className="mono ash">{i + 1}</span>{s.nome}
            </button>
            <button className="chip" title={tr("Più su")} onClick={() => onDoc({ scene: move(doc.scene, i, -1) })}>↑</button>
            <button className="chip" title={tr("Più giù")} onClick={() => onDoc({ scene: move(doc.scene, i, 1) })}>↓</button>
          </div>
        ))}
        <Btn onClick={() => {
          const s = nuovaScena(`${tr("Scena")} ${doc.scene.length + 1}`);
          s.livelli.push(nuovoLivello("colore", { colore: "#e3122d" }));
          onDoc({ scene: [...doc.scene, s] });
          setSel(s.id);
        }}>{tr("+ Scena")}</Btn>
        <button className="chip" aria-pressed={info.config.scene_da_marker} onClick={() => onConfig({ scene_da_marker: !info.config.scene_da_marker })} title={tr("La riproduzione di REAPER sceglie la scena dai marker e dalle regioni")}>
          {info.config.scene_da_marker ? "✓ " : ""}{tr("SEGUE I MARKER")}
        </button>
        {msg && <p className="fault-text">{msg}</p>}
      </Bay>
      {scena ? (
        <div className="rk-scene-edit">
          <Bay title="SCENA" extra={<div className="rk-row">
            <Btn primary onClick={() => showApi.selectScene(scena.id)}>{tr("Attiva ora")}</Btn>
            <Btn onClick={() => {
              const c: Scena = JSON.parse(JSON.stringify(scena));
              c.id = nuovaScena("").id;
              c.nome = `${scena.nome} (${tr("copia")})`;
              c.livelli.forEach((l) => { l.id = nuovoLivello("media").id; l.reazioni.forEach((x) => (x.id = nuovaReazione().id)); });
              onDoc({ scene: [...doc.scene, c] });
              setSel(c.id);
            }}>{tr("Duplica")}</Btn>
            <Btn danger onClick={() => {
              onDoc({ scene: doc.scene.filter((s) => s.id !== scena.id) });
              setSel(doc.scene.find((s) => s.id !== scena.id)?.id ?? null);
            }}>{tr("Elimina")}</Btn>
          </div>}>
            <div className="rk-scene-top">
              <div className="sh-preview">
                <Stage doc={doc} scenaId={stato.scena} forza={scena.id} mediaDir={info.media_dir} />
                <div className="sh-preview-hits">
                  {SORGENTI_COLPO.slice(0, 4).map((s, i) => <button key={s} className="chip" onClick={() => showApi.testHit(i, 120)}>{tr(cap(s)).toUpperCase()}</button>)}
                </div>
              </div>
              <div className="sh-form">
                <Field label="NOME"><Text value={scena.nome} onChange={(nome) => setScena({ ...scena, nome })} /></Field>
                <Field label="MARKER IN REAPER (VUOTO = IL NOME)"><Text value={scena.segnale} placeholder={scena.nome} onChange={(segnale) => setScena({ ...scena, segnale })} /></Field>
                <Field label="SFONDO"><div className="edge"><input className="field sh-color" type="color" value={scena.sfondo} onChange={(e) => setScena({ ...scena, sfondo: e.target.value })} /></div></Field>
                <Field label="DISSOLVENZA (MS)"><Num value={scena.dissolvenza} min={0} max={10000} step={50} onChange={(dissolvenza) => setScena({ ...scena, dissolvenza })} /></Field>
                <Field label="SULLA TIMELINE DI REAPER" wide>
                  <div className="rk-row">
                    <Btn onClick={() => marca(false)} title={tr("Marker al cursore di modifica (o alla riproduzione)")}>{tr("+ Marker")}</Btn>
                    <Btn onClick={() => marca(true)} title={tr("Regione sulla selezione di tempo")}>{tr("+ Regione")}</Btn>
                  </div>
                </Field>
              </div>
            </div>
          </Bay>
          <Bay title="LIVELLI" extra={<div className="rk-row">
            <button className="chip" onClick={() => setScena({ ...scena, livelli: [...scena.livelli, nuovoLivello("media")] })}>{tr("+ IMMAGINI / VIDEO")}</button>
            <button className="chip" onClick={() => setScena({ ...scena, livelli: [...scena.livelli, nuovoLivello("colore")] })}>{tr("+ COLORE")}</button>
            <button className="chip" onClick={() => setScena({ ...scena, livelli: [...scena.livelli, nuovoLivello("testo")] })}>{tr("+ TESTO")}</button>
          </div>}>
            {scena.livelli.length === 0 && <p className="sh-note">{tr("Un livello è un'immagine, un video, un colore o un testo; le sue reazioni lo fanno muovere coi colpi.")}</p>}
            <div className="rk-layers">
              {[...scena.livelli].reverse().map((l) => {
                const i = scena.livelli.indexOf(l);
                return (
                  <LivelloEditor key={l.id} l={l} media={media} onImport={importa}
                    onChange={(nl) => setScena({ ...scena, livelli: scena.livelli.map((x) => (x.id === l.id ? nl : x)) })}
                    onDelete={() => setScena({ ...scena, livelli: scena.livelli.filter((x) => x.id !== l.id) })}
                    onMove={(d) => setScena({ ...scena, livelli: move(scena.livelli, i, d) })} />
                );
              })}
            </div>
          </Bay>
        </div>
      ) : (
        <p className="sh-note">{tr("Nessuna scena. Una scena è un insieme di livelli (immagini, video, colori, testi) che reagiscono ai colpi.")}</p>
      )}
    </div>
  );
}

// ------------------------------------------------------------------ pannello USCITE

const durata = (s: number) => (s < 90 ? `${s} s` : s < 5400 ? `${Math.round(s / 60)} min` : `${(s / 3600).toFixed(1)} h`);

/**
 * Il motore dello show (processo a parte che manda luci e OSC anche se l'app si blocca): salute del
 * collegamento con REAPER, stato di sicurezza, dove gira il Palco.
 */
function MotoreBay({ info, stato, onConfig }: { info: ShowInfo; stato: ShowStato; onConfig: (c: Partial<ShowConfig>) => void }) {
  const c = info.config;
  const sic = c.dmx.sicurezza;
  const setS = (p: Partial<Sicurezza>) => onConfig({ dmx: { ...c.dmx, sicurezza: { ...sic, ...p } } });
  const m = stato.motore;
  const peso = stato.dmx.sicurezza ?? 0;
  const accesi = sic.base.reduce((n, u) => n + u.filter((v) => v > 0).length, 0);
  const [msg, setMsg] = useState<string | null>(null);
  const cattura = () =>
    showApi.dmxSnapshot().then((base) => {
      setS({ base, modo: sic.modo === "tieni" ? "base" : sic.modo });
      setMsg(tr("Aspetto base catturato da quello che esce adesso."));
    }).catch((e) => setMsg(String(e)));
  return (
    <Bay title="MOTORE E SICUREZZA" className="wide" extra={<Led on={!!m?.collegato} fault={!m?.collegato} title={m?.collegato ? tr("motore collegato") : m?.errore} />}>
      <div className="rk-health">
        <div><span className="mono ash">{tr("MOTORE")}</span><b className={m?.collegato ? "" : "fault-text"}>{m?.collegato ? tr("acceso da {d}", { d: durata(m.avviato_s ?? 0) }) : tr("non collegato")}</b>
          {m?.collegato && (m.riavvii_app ?? 0) > 0 && <span className="mono dust">{tr("app riaperta {n}×", { n: m.riavvii_app ?? 0 })}</span>}</div>
        <div><span className="mono ash">REAPER</span><b className={stato.collegato ? "" : "dust"}>{stato.collegato ? tr("{n} pacchetti/s", { n: (stato.pacchetti_al_secondo ?? 0).toFixed(0) }) : tr("nessun dato")}</b>
          {stato.buco_max_ms != null && stato.collegato && <span className={`mono ${stato.buco_max_ms > 200 ? "fault-text" : "dust"}`}>{tr("buco max")} {stato.buco_max_ms} ms</span>}</div>
        <div><span className="mono ash">{tr("LUCI")}</span><b className={peso > 0 ? "fault-text" : ""}>{peso > 0 ? `${tr("sicurezza")} ${Math.round(peso * 100)}%` : stato.dmx.buio ? tr("buio") : tr("da REAPER")}</b>
          {peso > 0 && <span className="mono dust">{tr("REAPER tace da {n} s", { n: Math.round((stato.dmx.silenzio_ms ?? 0) / 1000) })}</span>}</div>
      </div>
      <div className="sh-form rk-sic">
        <Field label="SE REAPER SMETTE DI MANDARE DATI">
          <Pick value={sic.modo} onChange={(modo) => setS({ modo })} options={[
            { id: "tieni", nome: tr("Le luci restano come sono") },
            { id: "base", nome: tr("Sfumano sull'aspetto base") },
            { id: "buio", nome: tr("Sfumano a buio") },
          ]} />
        </Field>
        <Field label="DOPO (SECONDI DI SILENZIO)"><Num value={sic.attesa_ms / 1000} min={0} max={60} step={0.5} onChange={(v) => setS({ attesa_ms: Math.round(v * 1000) })} /></Field>
        <Field label="SFUMATURA (SECONDI)"><Num value={sic.dissolvenza_ms / 1000} min={0} max={30} step={0.5} onChange={(v) => setS({ dissolvenza_ms: Math.round(v * 1000) })} /></Field>
        <Field label="PALCO">
          <Pick value={c.palco_nel_motore ? 1 : 0} onChange={(v) => onConfig({ palco_nel_motore: v === 1 })} options={[
            { id: 0, nome: tr("Nell'app") },
            { id: 1, nome: tr("Nel motore") },
          ]} />
        </Field>
      </div>
      <div className="rk-row">
        <Btn onClick={cattura} title={tr("Le luci come sono adesso diventano l'aspetto di sicurezza")}>{tr("Cattura aspetto base")}</Btn>
        <span className="mono dust">{sic.base.length ? tr("{n} canali accesi nell'aspetto base", { n: accesi }) : tr("nessun aspetto base")}</span>
        <span className="spacer" />
        <button className="chip" aria-pressed={c.riapri_app} onClick={() => onConfig({ riapri_app: !c.riapri_app })}>{c.riapri_app ? "✓ " : ""}{tr("SE L'APP CADE, RIAPRILA")}</button>
        <button className="chip" title={tr("Ferma il motore e lo fa ripartire (le luci si fermano un attimo)")} onClick={() => showApi.restartMotore().catch(() => {})}>{tr("RIAVVIA IL MOTORE")}</button>
      </div>
      {msg && <p className="sh-note">{msg}</p>}
      <p className="sh-note dust">{c.palco_nel_motore ? tr("Palco nel motore: non si interrompe mai, nemmeno se l'app cade.") : tr("Palco nell'app: se l'app cade, il motore la riapre e il Palco torna da solo in un paio di secondi.")}</p>
      {sic.modo === "base" && !sic.base.length && <p className="fault-text">{tr("Senza aspetto base catturato, \"sfumano sull'aspetto base\" vuol dire buio: accendi le luci come le vuoi e premi Cattura.")}</p>}
      <p className="sh-note dust">{tr("Il motore è un programma a parte (thak-motore.exe, icona vicino all'orologio): luci, OSC e sicurezza continuano anche se questa finestra si blocca o la chiudi. Si ferma da solo dopo 10 minuti senza app e senza REAPER, o dal suo menu.")}</p>
    </Bay>
  );
}

// ------------------------------------------------------------------ timecode (versione professionale, fase 2)

/** Menu delle uscite di REAPER: audio (canale mono o coppia stereo) e MIDI. */
function useUscite() {
  const [u, setU] = useState<UsciteReaper | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const load = useCallback(() => showApi.reaper<UsciteReaper>("show_devices").then((x) => { setU(x); setErr(null); }).catch((e) => setErr(String(e))), []);
  useEffect(() => {
    load();
  }, [load]);
  return { u, err, load };
}

function audioOpzioni(u: UsciteReaper | null, stereo: boolean) {
  const list = u?.audio ?? [];
  return [{ id: -1, nome: tr("— nessuna —") }, ...list
    .filter((a) => !stereo || a.indice + 1 < list.length)
    .map((a) => ({ id: a.indice, nome: stereo ? `${a.nome} / ${list[a.indice + 1]?.nome ?? "?"}` : a.nome }))];
}

function midiOpzioni(u: UsciteReaper | null, attuale: TimecodeTraccia | undefined) {
  const list = u?.midi ?? [];
  const opts = [{ id: -1, nome: tr("— nessuna —") }, ...list.map((m) => ({ id: m.indice, nome: m.nome }))];
  if (attuale && attuale.midi >= 0 && !list.some((m) => m.indice === attuale.midi)) opts.push({ id: attuale.midi, nome: attuale.midi_nome ?? `${tr("uscita")} ${attuale.midi + 1}` });
  return opts;
}

function TimecodeBay({ stato, r }: { stato: ShowStato; r: Reaper }) {
  const { u, err, load } = useUscite();
  const tc = r.st?.timecode;
  const x = r.vals.find((v) => v.fx === "Thak Timecode");
  const prm = PARAMS["Thak Timecode"];
  const v = (i: number) => x?.valori[i] ?? prm[i].def;
  const set = (i: number) => (val: number) => x && r.set(x.guid, "Thak Timecode", [[i, val]]);
  // instradamento scelto prima di creare la traccia
  const [nuovo, setNuovo] = useState({ audio: -1, stereo: false, midi: -1 });
  const route = (p: Partial<{ audio: number; stereo: boolean; midi: number }>) => {
    if (!tc) return;
    quiet(r.run("show_timecode_route", { audio: tc.audio, stereo: tc.stereo, midi: tc.midi, ...p }));
  };

  if (!tc || !x) {
    return (
      <Bay title="TIMECODE E MIDI" className="wide" extra={<Led on={false} />}>
        <p className="sh-note">{lang() === "en" ? <>A <b>Timecode</b> track in the show folder: LTC on an audio interface output, MTC and hits as MIDI notes on a MIDI output, sample-accurate with REAPER's position. To sync lighting consoles, video and machines.</> : <>Una traccia <b>Timecode</b> nella cartella dello show: LTC su un'uscita della scheda audio, MTC e colpi come note MIDI su un'uscita MIDI, campione per campione con la posizione di REAPER. Per mandare in sincrono console luci, video e macchine.</>}</p>
        <div className="sh-form">
          <Field label="LTC SU">
            <Pick value={nuovo.audio} onChange={(audio) => setNuovo({ ...nuovo, audio })} options={audioOpzioni(u, nuovo.stereo)} />
          </Field>
          <Field label="MTC E NOTE SU">
            <Pick value={nuovo.midi} onChange={(midi) => setNuovo({ ...nuovo, midi })} options={midiOpzioni(u, undefined)} />
          </Field>
        </div>
        <div className="rk-row">
          <button className="chip" aria-pressed={nuovo.stereo} title={tr("LTC su due canali invece che su uno")} onClick={() => setNuovo({ ...nuovo, stereo: !nuovo.stereo, audio: -1 })}>STEREO</button>
          <span className="spacer" />
          <Btn primary onClick={() => quiet(r.run("show_add_timecode", nuovo))}>{tr("Aggiungi la traccia Timecode")}</Btn>
        </div>
        {err && <p className="fault-text">{err}</p>}
        <p className="sh-note dust">{tr("Fotogrammi al secondo e partenza si prendono dalle impostazioni del progetto (Project settings › Video e Inizio del progetto). Le uscite MIDI vanno abilitate in REAPER (Preferenze › MIDI Devices).")}</p>
      </Bay>
    );
  }

  const modo = Math.round(v(P.timecode.fps));
  const partenza = { h: v(P.timecode.ore), m: v(P.timecode.minuti), s: v(P.timecode.secondi), f: v(P.timecode.fotogrammi) };
  const t = stato.trasporto;
  const inMoto = (t.play & 1) === 1;
  const ltc = v(P.timecode.ltc) >= 0.5, mtc = v(P.timecode.mtc) >= 0.5, note = v(P.timecode.note) >= 0.5;
  const maxF = MODI[modo]?.nb - 1;
  return (
    <Bay title="TIMECODE E MIDI" className="wide" extra={<Led on={x.acceso && inMoto && (ltc || mtc)} fault={!x.acceso} title={x.acceso ? undefined : tr("Thak Timecode spento")} />}>
      <div className="rk-row rk-tc">
        <span className="mono rk-tc-code" data-on={x.acceso && inMoto}>{formatCodice(modo, codice(modo, t.ms, partenza))}</span>
        <span className="mono ash">{MODI[modo]?.nome} FPS</span>
        <span className="spacer" />
        <button className="chip" aria-pressed={x.acceso} title={tr("Acceso / spento")} onClick={() => quiet(r.run("show_fx_set", { guid: x.guid, fx: x.fx, acceso: !x.acceso }))}>⏻</button>
        <button className="chip" aria-pressed={x.aperto} title={tr("Finestra di Thak Timecode in REAPER")} onClick={() => quiet(r.run("show_fx_open", { guid: x.guid, fx: x.fx }))}>{tr("FINESTRA")}</button>
        <button className="chip" title={tr("Seleziona la traccia in REAPER")} onClick={() => quiet(r.run("show_select", { guid: x.guid }))}>{tr("TRACCIA")}</button>
        <button className="chip" title={tr("Togli la traccia Timecode (Ctrl+Z in REAPER)")} onClick={() => quiet(r.run("show_remove", { guid: x.guid, fx: x.fx }))}>✕</button>
      </div>
      <div className="sh-form">
        <ParamCtl p={prm[P.timecode.fps]} value={modo} onChange={set(P.timecode.fps)} />
        <Field label="PARTENZA (ORE · MIN · SEC · FOT.)">
          <div className="rk-row rk-tc-start">
            <Num value={partenza.h} min={0} max={23} onChange={set(P.timecode.ore)} />
            <Num value={partenza.m} min={0} max={59} onChange={set(P.timecode.minuti)} />
            <Num value={partenza.s} min={0} max={59} onChange={set(P.timecode.secondi)} />
            <Num value={partenza.f} min={0} max={maxF} onChange={set(P.timecode.fotogrammi)} />
          </div>
        </Field>
      </div>
      <div className="rk-tc-cols">
        <div className="rk-strip" data-off={!ltc}>
          <div className="rk-strip-head"><Led on={ltc && inMoto && x.acceso} /><span className="rk-strip-name">LTC · AUDIO</span><span className="spacer" />
            <ParamCtl p={{ ...prm[P.timecode.ltc], nome: ltc ? "ACCESO" : "SPENTO" }} value={v(P.timecode.ltc)} onChange={set(P.timecode.ltc)} /></div>
          <Pick value={tc.audio} onChange={(audio) => route({ audio })} options={audioOpzioni(u, tc.stereo)} />
          <div className="rk-row">
            <Knob p={prm[P.timecode.livello]} value={v(P.timecode.livello)} onChange={set(P.timecode.livello)} label="Livello" />
            <button className="chip" aria-pressed={tc.stereo} title={tr("LTC su due canali invece che su uno")} onClick={() => route({ stereo: !tc.stereo, audio: -1 })}>STEREO</button>
          </div>
          {tc.audio < 0 && <p className="sh-note dust">{tr("Senza uscita l'LTC non esce dalla scheda.")}</p>}
        </div>
        <div className="rk-strip" data-off={!mtc && !note}>
          <div className="rk-strip-head"><Led on={(mtc || note) && x.acceso && tc.midi >= 0} /><span className="rk-strip-name">MIDI</span></div>
          <Pick value={tc.midi} onChange={(midi) => route({ midi })} options={midiOpzioni(u, tc)} />
          <div className="rk-row">
            <ParamCtl p={{ ...prm[P.timecode.mtc], nome: "MTC" }} value={v(P.timecode.mtc)} onChange={set(P.timecode.mtc)} />
            <ParamCtl p={{ ...prm[P.timecode.note], nome: "COLPI COME NOTE" }} value={v(P.timecode.note)} onChange={set(P.timecode.note)} />
            {note && <Field label="CANALE"><Num value={v(P.timecode.canale)} min={1} max={16} onChange={set(P.timecode.canale)} /></Field>}
          </div>
          {tc.midi < 0 && <p className="sh-note dust">{tr("Senza uscita MTC e note restano in REAPER.")}</p>}
        </div>
      </div>
      <div className="rk-row">
        <span className="mono dust">{tc.audio_nome ? `LTC → ${tc.audio_nome}` : "LTC → —"} · {tc.midi_nome ? `MIDI → ${tc.midi_nome}` : "MIDI → —"}</span>
        <span className="spacer" />
        <button className="chip" title={tr("Rilegge le uscite audio e MIDI di REAPER")} onClick={load}>{tr("AGGIORNA USCITE")}</button>
      </div>
      {err && <p className="fault-text">{err}</p>}
      <p className="sh-note dust">{tr("LTC solo in riproduzione; MTC: quarti di fotogramma in riproduzione, fotogramma intero alla partenza, a ogni salto e quando si sposta il cursore da fermo. Note dei colpi: rullante 38, cassa 36, charleston 42, tom 45, piatti 49, percussioni 39, voce 61, altro 60. La traccia non va mai al master; le uscite MIDI vanno abilitate nelle Preferenze di REAPER.")}</p>
    </Bay>
  );
}

function UscitePanel({ info, stato, monitors, onConfig, r }: { info: ShowInfo; stato: ShowStato; monitors: Monitor[]; onConfig: (c: Partial<ShowConfig>) => void; r: Reaper }) {
  const c = info.config;
  const d = c.dmx;
  const setD = (p: Partial<DmxOutput>) => onConfig({ dmx: { ...d, ...p } });
  const setT = (i: number, t: OscTarget) => onConfig({ osc: c.osc.map((x, k) => (k === i ? t : x)) });
  const [ports, setPorts] = useState<string[]>([]);
  useEffect(() => {
    showApi.serialPorts().then(setPorts).catch(() => {});
  }, []);
  return (
    <div className="rk-panel-grid">
      <Bay title="DMX" className="narrow" extra={<Led on={d.protocollo !== "spento" && !stato.dmx.errore} fault={!!stato.dmx.errore} />}>
        <div className="sh-form">
          <Field label="PROTOCOLLO">
            <Pick value={d.protocollo} onChange={(protocollo) => setD({ protocollo, universo_base: protocollo === "sacn" ? Math.max(1, d.universo_base) : d.universo_base, ip: protocollo === "sacn" && d.ip === "2.255.255.255" ? "" : d.ip })}
              options={[{ id: "spento", nome: tr("Spento") }, { id: "artnet", nome: "Art-Net" }, { id: "sacn", nome: "sACN (E1.31)" }, { id: "enttec", nome: "Enttec DMX USB Pro" }]} />
          </Field>
          {(d.protocollo === "artnet" || d.protocollo === "sacn") && (
            <Field label={d.protocollo === "artnet" ? "IP (NODO O BROADCAST)" : "IP (VUOTO = MULTICAST)"}>
              <Text value={d.ip} onChange={(ip) => setD({ ip })} placeholder={d.protocollo === "artnet" ? "2.255.255.255" : "multicast"} />
            </Field>
          )}
          {d.protocollo === "enttec" && <Field label="PORTA"><Pick value={d.porta} onChange={(porta) => setD({ porta })} options={[{ id: "", nome: tr("— scegli —") }, ...ports.map((p) => ({ id: p, nome: p }))]} /></Field>}
          {d.protocollo !== "enttec" && <Field label="UNIVERSO DI PARTENZA"><Num value={d.universo_base} min={0} max={32767} onChange={(universo_base) => setD({ universo_base })} /></Field>}
          <Field label="INVII AL SECONDO"><Num value={d.frequenza} min={1} max={60} onChange={(frequenza) => setD({ frequenza })} /></Field>
          <Field label="UNIVERSI SEMPRE ATTIVI"><Num value={d.universi_sempre} min={0} max={4} onChange={(universi_sempre) => setD({ universi_sempre })} /></Field>
        </div>
        <p className={`mono ${stato.dmx.errore ? "fault-text" : "ash"}`}>{d.protocollo === "spento" ? tr("SPENTO") : stato.dmx.errore ?? `${stato.dmx.inviati} ${tr("PACCHETTI")}`}</p>
        <p className="sh-note dust">{tr("L'universo 1 di REAPER diventa quello di partenza (Art-Net di solito 0, sACN 1). L'interfaccia USB porta solo l'universo 1.")}</p>
      </Bay>
      <Bay title="PALCO" className="narrow" extra={<Led on={!!stato.palco} />}>
        <Field label="SCHERMO">
          <Pick value={c.palco_monitor ?? -1} onChange={(v) => onConfig({ palco_monitor: v < 0 ? null : v })}
            options={[{ id: -1, nome: tr("Ultimo schermo") }, ...monitors.map((m) => ({ id: m.indice, nome: `${m.nome} · ${m.larghezza}×${m.altezza}${m.principale ? ` · ${tr("principale")}` : ""}` }))]} />
        </Field>
        <div className="rk-row">
          <Btn primary onClick={() => showApi.openStage(c.palco_monitor)}>{tr("Apri")}</Btn>
          <Btn onClick={() => showApi.closeStage()}>{tr("Chiudi")}</Btn>
        </div>
        <p className="sh-note dust">{tr("Nel Palco: Esc chiude, frecce cambiano scena.")}</p>
        <div className="rk-bay-head"><span className="mono">{tr("OSC IN ENTRATA")}</span><span className="spacer" /><Led on={c.osc_in != null && !stato.osc_in_errore} fault={!!stato.osc_in_errore} /></div>
        <div className="rk-row">
          <button className="chip" aria-pressed={c.osc_in != null} onClick={() => onConfig({ osc_in: c.osc_in != null ? null : 9000 })}>{c.osc_in != null ? tr("IN ASCOLTO") : tr("SPENTO")}</button>
          {c.osc_in != null && <div className="sh-port"><Num value={c.osc_in} min={1} max={65535} onChange={(osc_in) => onConfig({ osc_in })} /></div>}
        </div>
        {stato.osc_in_errore && <p className="fault-text">{stato.osc_in_errore}</p>}
        <p className="sh-note"><code>/thak/scena s|i</code>, <code>/thak/scena/succ</code>, <code>/thak/scena/prec</code>, <code>/thak/colpo/&lt;strumento&gt; [f]</code>, <code>/thak/buio i</code>, <code>/thak/prova i</code></p>
      </Bay>
      <MotoreBay info={info} stato={stato} onConfig={onConfig} />
      <TimecodeBay stato={stato} r={r} />
      <Bay title="OSC IN USCITA" className="wide" extra={<button className="chip" onClick={() => onConfig({ osc: [...c.osc, { nome: `${tr("Destinazione")} ${c.osc.length + 1}`, host: "127.0.0.1", porta: 7000, attivo: true, standard: true, regole: [] }] })}>{tr("+ DESTINAZIONE")}</button>}>
        {c.osc.length === 0 && <p className="sh-note">{tr("Nessuna. Aggiungi Resolume, TouchDesigner, QLC+, una console luci…")}</p>}
        {stato.osc_errore && <p className="fault-text">{stato.osc_errore}</p>}
        {c.osc.map((t, i) => (
          <div key={i} className="rk-strip rk-osc" data-off={!t.attivo}>
            <div className="rk-row">
              <Led on={t.attivo} />
              <div className="rk-grow"><Text value={t.nome} onChange={(nome) => setT(i, { ...t, nome })} /></div>
              <div className="sh-host"><Text value={t.host} onChange={(host) => setT(i, { ...t, host })} /></div>
              <div className="sh-port"><Num value={t.porta} min={1} max={65535} onChange={(porta) => setT(i, { ...t, porta })} /></div>
              <button className="chip" aria-pressed={t.attivo} onClick={() => setT(i, { ...t, attivo: !t.attivo })}>⏻</button>
              <button className="chip" aria-pressed={t.standard} title={tr("Manda anche i messaggi /thak/…")} onClick={() => setT(i, { ...t, standard: !t.standard })}>/THAK</button>
              <button className="chip" onClick={() => onConfig({ osc: c.osc.filter((_, k) => k !== i) })}>✕</button>
            </div>
            {t.regole.map((rg, k) => (
              <div key={k} className="rk-row sh-rule">
                <div className="sh-ev"><Text value={rg.evento} placeholder="colpo:rullante" onChange={(evento) => setT(i, { ...t, regole: t.regole.map((x, j) => (j === k ? { ...x, evento } : x)) })} /></div>
                <span className="mono ash">→</span>
                <div className="rk-grow"><Text value={rg.indirizzo} placeholder="/composition/layers/1/clips/1/connect" onChange={(indirizzo) => setT(i, { ...t, regole: t.regole.map((x, j) => (j === k ? { ...x, indirizzo } : x)) })} /></div>
                <div className="sh-val"><Text value={rg.valore} placeholder={tr("valore")} onChange={(valore) => setT(i, { ...t, regole: t.regole.map((x, j) => (j === k ? { ...x, valore } : x)) })} /></div>
                <button className="chip" onClick={() => setT(i, { ...t, regole: t.regole.filter((_, j) => j !== k) })}>✕</button>
              </div>
            ))}
            <button className="chip" onClick={() => setT(i, { ...t, regole: [...t.regole, { evento: "colpo:rullante", indirizzo: "", valore: "forza" }] })}>{tr("+ REGOLA")}</button>
          </div>
        ))}
        <p className="sh-note">
          <b>{tr("Eventi")}</b>: <code>colpo:rullante</code> ({tr("cassa, charleston, tom, piatti, percussioni, voce, altro")}), <code>colpo:*</code>, <code>scena:nome</code>, <code>scena:*</code>, <code>battito</code>, <code>misura</code>, <code>play</code>, <code>stop</code>.
          {" "}<b>{tr("Valori")}</b>: {tr("vuoto")}, <code>forza</code> (0–1), <code>forza127</code>, <code>scena</code>, <code>numero</code>, {tr("un numero o un testo")}.
          {" "}<b>Standard</b>: <code>/thak/colpo/&lt;strumento&gt; f</code>, <code>/thak/scena s</code>, <code>/thak/scena/numero i</code>, <code>/thak/battito i</code>, <code>/thak/misura i</code>, <code>/thak/play i</code>, <code>/thak/tempo f</code>.
        </p>
      </Bay>
    </div>
  );
}

// ------------------------------------------------------------------ console

/** Targhetta BETA della console live: provata senza luci e interfacce DMX vere. */
function Beta({ small }: { small?: boolean }) {
  return <span className={`beta-tag${small ? " small" : ""}`} title={tr("Non ancora provata con luci e interfacce DMX reali")}>BETA</span>;
}

export function ShowConsole() {
  const { info, setInfo, stato, doc, setDoc, err } = useShow();
  const r = useReaper();
  const ts = useThakShow(info?.config.ident ?? "thak");
  const dmx = useDmx();
  const [mod, setMod] = useState<Modulo>("ingressi");
  const [toni, setToni] = useState(false);
  const [monitors, setMonitors] = useState<Monitor[]>([]);
  const [saveErr, setSaveErr] = useState<string | null>(null);
  const timer = useRef<number | undefined>(undefined);
  const cavi = useRef<(HTMLDivElement | null)[]>([]);
  const passi = useMemo(() => passiShow(setMod, setToni), []);
  const tour = useTour(passi);

  useEffect(() => {
    showApi.monitors().then(setMonitors).catch(() => {});
    // un colpo accende i cavi della catena, uno dopo l'altro (ritardo nel CSS)
    const un = listen("show-hit", () => {
      for (const el of cavi.current) {
        if (!el) continue;
        el.classList.remove("on");
        void el.offsetWidth;
        el.classList.add("on");
      }
    });
    return () => {
      un.then((f) => f());
    };
  }, []);

  const onDoc = (d: ShowDoc) => {
    setDoc(d);
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => showApi.saveScene(d).then(() => setSaveErr(null)).catch((e) => setSaveErr(String(e))), 400);
  };
  const onConfig = (p: Partial<ShowConfig>) => {
    if (!info) return;
    const config = { ...info.config, ...p };
    setInfo({ ...info, config });
    showApi.setConfig(config).catch((e) => setSaveErr(String(e)));
  };

  const head = (
    <div className="live-bank-head">
      <button className="back" title={tr("Torna alla libreria (Esc)")} onClick={() => useStore.getState().set({ view: "griglia" })}><UiIcon name="indietro" />{tr("Libreria")}</button>
      <span className="title">Show</span>
      {!toni && <Beta />}
      <div className="seg rk-mode" data-tour="modo" style={{ "--n": 2 } as CSSProperties} role="tablist">
        <button role="tab" aria-selected={!toni} onClick={() => setToni(false)}>Rack <Beta small /></button>
        <button role="tab" aria-selected={toni} onClick={() => setToni(true)}>{tr("Banco toni")}</button>
      </div>
      <span className="spacer" />
      <TourButton onClick={tour.start} />
      {stato && <span data-tour="reaper" className={`mono ${stato.collegato ? "signal" : "dust"}`}>{stato.collegato ? "● REAPER" : "○ REAPER"}</span>}
    </div>
  );

  if (toni) return <div className="show">{head}{tour.Tour}<div className="sh-body"><LiveBank /></div></div>;
  if (!info || !stato) return <div className="show">{head}{tour.Tour}{err ? <p className="fault-text">{err}</p> : <p className="dust">{tr("Caricamento…")}</p>}</div>;

  const t = stato.trasporto;
  const colpi = r.vals.filter((x) => x.fx === "Thak Colpo");
  // strumenti con un ingresso: Thak Colpo, Thak Kit (quelli allenati), Thak Note (cassa, rullante, charleston)
  const sorgenti = [...new Set([
    ...colpi.map((x) => Math.round(x.valori[P.colpo.strumento] ?? 0)),
    ...r.vals.filter((x) => x.fx === "Thak Kit").flatMap((x) => KIT_STRUMENTI.map((_, c) => c).filter((c) => (x.valori[P.kit.esempi + c] ?? 0) > 0)),
    ...(r.vals.some((x) => x.fx === "Thak Note") ? [1, 0, 2] : []),
  ])];
  const fari = r.vals.filter((x) => x.fx === "Thak Luce" || x.fx === "Thak Canali");
  const uscita = r.vals.find((x) => x.fx === "Thak Uscita");
  const timecode = r.vals.find((x) => x.fx === "Thak Timecode");
  const scenaIdx = doc.scene.findIndex((s) => s.id === stato.scena);
  const oscOn = info.config.osc.filter((o) => o.attivo).length;
  const stop = (e: { stopPropagation: () => void }) => e.stopPropagation();

  return (
    <div className="show">
      {head}
      {tour.Tour}
      {(err || saveErr || r.err) && <p className="fault-text">{err ?? saveErr ?? r.err}</p>}
      <div className="rk-chain">
        <Unit id="ingressi" nome="ingressi" sel={mod === "ingressi"} onSel={setMod} led={<Led on={stato.collegato} title={stato.collegato ? tr("REAPER collegato") : tr("nessun dato da REAPER")} />}>
          <div className="rk-face-transport">
            <span className="mono sh-play">{t.play & 1 ? "▶" : t.play & 2 ? "❚❚" : "■"}</span>
            <span className="mono rk-face-time">{formatTempo(t.ms)}</span>
          </div>
          <p className="mono ash rk-face-small">{t.bpm.toFixed(0)} BPM · <Battito t={t} /></p>
          <div className="rk-face-meters">
            {sorgenti.length === 0 && <span className="mono dust rk-face-small">{tr("NESSUN INGRESSO DI COLPI")}</span>}
            {sorgenti.slice(0, 5).map((src) => <FaceMeter key={src} src={src} ultima={stato.colpi[src]?.forza ?? 0} />)}
          </div>
        </Unit>
        <div className="rk-cable" ref={(el) => { cavi.current[0] = el; }}><span /></div>
        <Unit id="scena" nome="scena" sel={mod === "scena"} onSel={setMod} led={<Led on={scenaIdx >= 0} />}>
          <div className="rk-face-split">
            <div className="rk-face-preview"><Stage doc={doc} scenaId={stato.scena} mediaDir={info.media_dir} /></div>
            <div className="rk-face-side">
              <span className="rk-face-scene-name">{scenaIdx >= 0 ? doc.scene[scenaIdx].nome : "—"}</span>
              <p className="mono dust rk-face-small">{scenaIdx >= 0 ? `${scenaIdx + 1} / ${doc.scene.length}` : tr("{n} SCENE", { n: doc.scene.length })}{info.config.scene_da_marker ? " · MARKER" : ""}</p>
              <div className="rk-face-scene" onClick={stop}>
                <button className="chip" onClick={() => showApi.stepScene(-1)} title={tr("Scena precedente")}>◀</button>
                <button className="chip" onClick={() => showApi.stepScene(1)} title={tr("Scena successiva")}>▶</button>
              </div>
            </div>
          </div>
        </Unit>
        <div className="rk-cable" ref={(el) => { cavi.current[1] = el; }}><span /></div>
        <Unit id="luci" nome="luci" sel={mod === "luci"} onSel={setMod} led={<Led on={fari.length > 0 && !stato.dmx.buio} fault={stato.dmx.buio} title={stato.dmx.buio ? tr("buio totale") : undefined} />}>
          <div className="rk-face-lamps">
            {ts.ts?.presente && <span className="mono rk-face-small ts-face">{tr("SCENA")} {String(ts.ts.scena ?? 1).padStart(2, "0")}</span>}
            {(ts.ts?.fari ?? []).filter((f) => f.attivo).map((f) => <span key={`ts${f.n}`} className="rk-lamp" title={`Thak Show · ${tr("faro")} ${f.n}`} style={{ "--lamp": rgbCss(f.colore) } as CSSProperties} />)}
            {fari.length === 0 && !ts.ts?.presente && <span className="mono dust rk-face-small">{tr("NESSUN FARO")}</span>}
            {fari.slice(0, 24).map((x) => <span key={x.guid} className="rk-lamp" title={x.nome} style={{ "--lamp": rgbCss(luceColore(x, dmxUscita(dmx, stato, info.config))) } as CSSProperties} />)}
          </div>
          <div className="rk-face-luci" onClick={stop}>
            {uscita && <Knob p={PARAMS["Thak Uscita"][P.uscita.master]} value={uscita.valori[P.uscita.master] ?? 100} size={40} label="Master" onChange={(v) => r.set(uscita.guid, "Thak Uscita", [[P.uscita.master, v]])} />}
            <button className="btn rk-buio" aria-pressed={stato.dmx.buio} onClick={() => showApi.buio(!stato.dmx.buio)} title={tr("Buio totale")}>{tr("BUIO")}</button>
          </div>
        </Unit>
        <div className="rk-cable" ref={(el) => { cavi.current[2] = el; }}><span /></div>
        <Unit id="uscite" nome="uscite" sel={mod === "uscite"} onSel={setMod} led={<Led on={!stato.dmx.errore && !stato.osc_errore} fault={!!(stato.dmx.errore || stato.osc_errore)} />}>
          <div className="rk-face-outs mono">
            <span><Led on={info.config.dmx.protocollo !== "spento" && !stato.dmx.errore} fault={!!stato.dmx.errore} />{info.config.dmx.protocollo === "spento" ? tr("DMX SPENTO") : info.config.dmx.protocollo.toUpperCase()}</span>
            <span><Led on={oscOn > 0 && !stato.osc_errore} fault={!!stato.osc_errore} />OSC · {oscOn}</span>
            <span><Led on={info.config.osc_in != null && !stato.osc_in_errore} fault={!!stato.osc_in_errore} />OSC IN{info.config.osc_in != null ? ` · ${info.config.osc_in}` : ""}</span>
            <span><Led on={!!stato.palco} />{tr("PALCO")}</span>
            {timecode && <span><Led on={timecode.acceso && (t.play & 1) === 1} fault={!timecode.acceso} />TC · {MODI[Math.round(timecode.valori[P.timecode.fps] ?? 1)]?.nome}</span>}
            <span><Led on={!!stato.motore?.collegato && !(stato.dmx.sicurezza ?? 0)} fault={!stato.motore?.collegato || (stato.dmx.sicurezza ?? 0) > 0} />{(stato.dmx.sicurezza ?? 0) > 0 ? tr("SICUREZZA") : tr("MOTORE")}</span>
          </div>
          <div onClick={stop}>
            <button className="btn primary rk-palco" onClick={() => (stato.palco ? showApi.closeStage() : showApi.openStage(info.config.palco_monitor))}>{stato.palco ? tr("Chiudi il Palco") : tr("Apri il Palco")}</button>
          </div>
        </Unit>
      </div>
      <div className="rk-panel" data-mod={mod}>
        {mod === "ingressi" ? <IngressiPanel info={info} stato={stato} r={r} onConfig={onConfig} />
          : mod === "scena" ? <ScenaPanel info={info} stato={stato} doc={doc} onDoc={onDoc} onConfig={onConfig} r={r} />
          : mod === "luci" ? <LuciPanel stato={stato} r={r} dmx={dmx} uscitaDmx={dmxUscita(dmx, stato, info.config)} ts={ts} />
          : <UscitePanel info={info} stato={stato} monitors={monitors} onConfig={onConfig} r={r} />}
      </div>
    </div>
  );
}
