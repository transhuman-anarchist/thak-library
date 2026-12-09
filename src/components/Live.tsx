import { UiIcon } from "./icons";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { bridgeStatus } from "../bridge";
import { liveApi, liveView, POSIZIONI, type LiveConfig, type LiveInfo, type LiveStato } from "../lib/live";
import { formatMidi, midiApi, type MidiEvent } from "../lib/remote";
import { useStore } from "../store";
import { lang, tr } from "../lib/i18n";

/** Banco, configurazione e stato, aggiornati dagli eventi del backend. */
function useLive() {
  const [info, setInfo] = useState<LiveInfo | null>(null);
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => {
    const load = () => liveApi.info().then((i) => { setInfo(i); setErr(null); }).catch((e) => setErr(String(e)));
    load();
    const unBank = listen("live-bank", load);
    const unState = listen<LiveStato>("live-state", (e) => setInfo((i) => (i ? { ...i, stato: e.payload } : i)));
    // la libreria può cambiare nomi e preset (o eliminarli)
    const unIdx = listen("index-updated", load);
    return () => {
      unBank.then((f) => f());
      unState.then((f) => f());
      unIdx.then((f) => f());
    };
  }, []);
  return { info, err };
}

/** Riduce il carattere finché il testo non sta nella sua scatola (minimo `min` px). */
function useFit(text: string, max: number, min: number) {
  const ref = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState(max);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    let width = -1;
    const fit = () => {
      // finestra nascosta (larghezza 0): si misura quando diventa visibile
      if (el.clientWidth === 0 || el.clientWidth === width) return;
      width = el.clientWidth;
      let s = max;
      el.style.fontSize = `${s}px`;
      // tolleranza: le lettere sporgono di qualche pixel oltre la riga
      while (s > min && (el.scrollWidth > el.clientWidth + 1 || el.scrollHeight > el.clientHeight + s * 0.2)) {
        s -= 4;
        el.style.fontSize = `${s}px`;
      }
      setSize(s);
    };
    fit();
    const ro = new ResizeObserver(fit);
    ro.observe(el);
    return () => ro.disconnect();
  }, [text, max, min]);
  return { ref, size };
}

/**
 * Schermo live (design §7): nome del preset attivo a 96 px, strumento sotto, precedente e
 * successivo ai lati in `--dust`, una linea `--nebula` che attraversa lo schermo al cambio.
 * Frecce, PagSu/PagGiù e Spazio cambiano preset; 1–9 e 0 scelgono la posizione; Esc esce.
 */
export function LiveScreen() {
  const { info, err } = useLive();
  const [connected, setConnected] = useState(true);
  const [sweep, setSweep] = useState(0);
  const lastFocus = useRef<number | null>(null);

  useEffect(() => {
    const t = setInterval(() => bridgeStatus().then((s) => setConnected(s.connected)).catch(() => setConnected(false)), 1000);
    const k = (e: KeyboardEvent) => {
      if (e.repeat) return;
      if (e.key === "Escape") liveApi.close();
      else if (["ArrowRight", "ArrowDown", "PageDown", " "].includes(e.key)) liveApi.step(1);
      else if (["ArrowLeft", "ArrowUp", "PageUp"].includes(e.key)) liveApi.step(-1);
      else if (/^[0-9]$/.test(e.key)) liveApi.select(e.key === "0" ? 10 : Number(e.key));
      else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", k);
    return () => {
      clearInterval(t);
      window.removeEventListener("keydown", k);
    };
  }, []);

  const view = info ? liveView(info.voci, info.stato) : null;
  const focus = view?.current?.pos ?? null;
  useEffect(() => {
    if (focus != null && lastFocus.current != null && focus !== lastFocus.current) setSweep((n) => n + 1);
    lastFocus.current = focus;
  }, [focus]);

  const name = view?.current ? view.current.nome : info && info.voci.length === 0 ? tr("Banco vuoto") : "—";
  const fit = useFit(name, 96, 40);
  const st = info?.stato;
  const status = !connected
    ? { cls: "fault", text: tr("REAPER · NON COLLEGATO") }
    : err
      ? { cls: "fault", text: err }
      : st?.errore && !view?.loading
        ? { cls: "fault", text: st.errore }
        : view?.loading
          ? { cls: "ash", text: tr("CARICAMENTO…") }
          : { cls: "dust", text: view?.current ? `${view.current.pos} / ${info!.voci.length}${view.current.midi ? ` · ${formatMidi(view.current.midi)}` : ""}` : "" };

  return (
    <div className="live" onDoubleClick={() => liveApi.close()}>
      {sweep > 0 && <div key={sweep} className="live-sweep" aria-hidden />}
      <div className={`live-status mono ${status.cls}`}>{status.text}</div>
      <div className="live-row">
        <button className="live-side" disabled={!view?.prev} onClick={() => liveApi.step(-1)}>
          {view?.prev && <><span className="live-side-pos">{view.prev.pos}</span>{view.prev.nome}</>}
        </button>
        <div className="live-center">
          <div ref={fit.ref} className={`live-name${view?.loading ? " loading" : ""}`} style={{ fontSize: fit.size }}>{name}</div>
          <div className="live-sub">
            {view?.current ? `${tr(view.current.strumento[0].toUpperCase() + view.current.strumento.slice(1)).toLowerCase()}${view.current.variante ? ` · ${view.current.variante}` : ""}` : info && info.voci.length === 0 ? tr("riempi il banco dalla vista Live") : tr("premi una nota del banco")}
          </div>
        </div>
        <button className="live-side right" disabled={!view?.next} onClick={() => liveApi.step(1)}>
          {view?.next && <><span className="live-side-pos">{view.next.pos}</span>{view.next.nome}</>}
        </button>
      </div>
      <div className="live-hint mono">{tr("ESC · ESCI")}</div>
    </div>
  );
}

type Learning = { kind: "pos"; pos: number } | { kind: "succ" } | { kind: "prec" } | { kind: "seq" } | null;

/** Vista Live della finestra piena: 16 posizioni, note, Program Change, registro dei cambi. */
export function LiveBank() {
  const lib = useStore((s) => s.lib);
  const { info, err } = useLive();
  const [learning, setLearning] = useState<Learning>(null);
  const [msg, setMsg] = useState<string | null>(null);
  const [last, setLast] = useState<MidiEvent | null>(null);

  const act = (p: Promise<unknown>) => p.then(() => setMsg(null)).catch((e) => setMsg(String(e)));
  const cfg = info?.config;
  const setCfg = (p: Partial<LiveConfig>) => cfg && act(liveApi.setConfig({ ...cfg, ...p }));

  useEffect(() => {
    const un = listen<MidiEvent>("midi-in", (e) => setLast(e.payload));
    return () => {
      un.then((f) => f());
    };
  }, []);

  useEffect(() => {
    if (!learning) return;
    midiApi.learn(true).catch((e) => setMsg(String(e)));
    const un = listen<MidiEvent>("midi-learned", (e) => {
      const c = e.payload.codice;
      const l = learning;
      setLearning(null);
      if (l.kind === "pos") act(liveApi.setMidi(l.pos, c));
      else if (l.kind === "seq") liveApi.sequence(c).then((n) => setMsg(tr("{n} posizioni assegnate da {c}", { n, c: formatMidi(c) }))).catch((e) => setMsg(String(e)));
      else if (cfg) act(liveApi.setConfig({ ...cfg, [l.kind]: c }));
    });
    const k = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        setLearning(null);
      }
    };
    window.addEventListener("keydown", k, true);
    return () => {
      un.then((f) => f());
      window.removeEventListener("keydown", k, true);
      midiApi.learn(false).catch(() => {});
    };
  }, [learning]); // eslint-disable-line react-hooks/exhaustive-deps

  if (!info || !cfg) return <div className="live-bank"><p className="dust">{err ?? tr("Caricamento…")}</p></div>;
  const byPos = new Map(info.voci.map((v) => [v.pos, v]));
  const st = info.stato;
  const learnLabel = (on: boolean, code: string | null, empty: string) => (on ? tr("PREMI…") : code ? formatMidi(code) : tr(empty));

  return (
    <div className="live-bank">
      <div className="live-bank-head">
        <button className="back" title={tr("Torna alla libreria (Esc)")} onClick={() => useStore.getState().set({ view: "griglia" })}><UiIcon name="indietro" />{tr("Libreria")}</button>
        <span className="title">{tr("Banco live")}</span>
        <span className="spacer" />
        <div className="edge"><button className="btn primary" onClick={() => act(liveApi.open())} title={tr("Schermo intero, leggibile da lontano. Esc per uscire")}>{tr("Schermo live")}</button></div>
      </div>
      <div className="live-bank-midi">
        <label className="live-opt mono ash">
          PROGRAM CHANGE
          <div className="edge sel">
            <select className="field" value={cfg.pc ?? ""} onChange={(e) => setCfg({ pc: e.target.value === "" ? null : Number(e.target.value) })}>
              <option value="">{tr("spento")}</option>
              <option value="0">{tr("ogni canale")}</option>
              {Array.from({ length: 16 }, (_, i) => <option key={i} value={i + 1}>{tr("canale")} {i + 1}</option>)}
            </select>
          </div>
        </label>
        <label className="live-opt mono ash">
          {tr("AL CAMBIO")}
          <div className="edge sel">
            <select className="field" value={cfg.modo} onChange={(e) => setCfg({ modo: e.target.value as LiveConfig["modo"] })}>
              <option value="replace">{tr("sostituisce la catena")}</option>
              <option value="append">{tr("aggiunge in coda")}</option>
            </select>
          </div>
        </label>
        <span className="mono ash">{tr("PREC")}</span>
        <button className="chip" aria-pressed={learning?.kind === "prec"} onClick={() => setLearning({ kind: "prec" })}>{learnLabel(learning?.kind === "prec", cfg.prec, "assegna")}</button>
        {cfg.prec && <button className="chip" title={tr("Togli")} onClick={() => setCfg({ prec: null })}>✕</button>}
        <span className="mono ash">{tr("SUCC")}</span>
        <button className="chip" aria-pressed={learning?.kind === "succ"} onClick={() => setLearning({ kind: "succ" })}>{learnLabel(learning?.kind === "succ", cfg.succ, "assegna")}</button>
        {cfg.succ && <button className="chip" title={tr("Togli")} onClick={() => setCfg({ succ: null })}>✕</button>}
        <button className="chip" aria-pressed={learning?.kind === "seq"} disabled={info.voci.length === 0} onClick={() => setLearning({ kind: "seq" })} title={tr("Premi la prima nota: le posizioni occupate prendono le note successive")}>
          {learning?.kind === "seq" ? tr("PREMI LA PRIMA NOTA…") : tr("NOTE IN SEQUENZA")}
        </button>
      </div>
      {(msg || learning) && <p className={msg ? "fault-text" : "mono signal"}>{msg ?? tr("IN ASCOLTO… premi una nota, un pad o un controllo. Esc annulla.")}</p>}
      <div className="live-body">
        <div className="live-slots">
          {Array.from({ length: POSIZIONI }, (_, i) => i + 1).map((pos) => {
            const v = byPos.get(pos);
            const value = v ? (v.variante_id != null ? `v${v.variante_id}` : `p${v.preset_id}`) : "";
            const state = st.in_corso === pos || st.in_attesa === pos ? "loading" : st.attivo === pos ? "active" : undefined;
            return (
              <div key={pos} className={v ? "live-slot" : "live-slot vacant"} data-state={state}>
                <span className="mono live-slot-pos">{String(pos).padStart(2, "0")}</span>
                <div className="edge sel live-slot-pick">
                  <select
                    className="field"
                    value={value}
                    onChange={(e) => {
                      const val = e.target.value;
                      if (!val) return act(liveApi.clear(pos));
                      const id = Number(val.slice(1));
                      const preset = val[0] === "p" ? id : lib.preset.find((p) => p.varianti.some((x) => x.id === id))?.id;
                      if (preset != null) act(liveApi.set(pos, preset, val[0] === "v" ? id : null));
                    }}
                  >
                    <option value="">— {tr("vuota")} —</option>
                    {lib.preset.map((p) =>
                      p.varianti.length > 1 ? (
                        <optgroup key={p.id} label={p.nome}>
                          <option value={`p${p.id}`}>{p.nome}</option>
                          {p.varianti.map((x) => <option key={x.id} value={`v${x.id}`}>{p.nome} · {x.nome}</option>)}
                        </optgroup>
                      ) : (
                        <option key={p.id} value={`p${p.id}`}>{p.nome}</option>
                      ),
                    )}
                  </select>
                </div>
                <button
                  className="chip live-slot-midi"
                  disabled={!v}
                  aria-pressed={learning?.kind === "pos" && learning.pos === pos}
                  onClick={() => setLearning({ kind: "pos", pos })}
                  title={tr("Assegna una nota o un controllo a questa posizione")}
                >
                  {learning?.kind === "pos" && learning.pos === pos ? tr("PREMI…") : v?.midi ? formatMidi(v.midi) : cfg.pc != null && v ? `PC ${pos - 1}` : "MIDI"}
                </button>
                {v?.midi && <button className="chip" title={tr("Togli la nota")} onClick={() => act(liveApi.setMidi(pos, null))}>✕</button>}
                <button className="chip" title={tr("Sposta su")} disabled={pos === 1} onClick={() => act(liveApi.swap(pos, pos - 1))}>↑</button>
                <button className="chip" title={tr("Sposta giù")} disabled={pos === POSIZIONI} onClick={() => act(liveApi.swap(pos, pos + 1))}>↓</button>
                <button className="chip" title={tr("Carica ora (come dal MIDI)")} disabled={!v} onClick={() => liveApi.select(pos).then((r) => setMsg(r.startsWith("ignorato") ? r : null))}>▶</button>
              </div>
            );
          })}
        </div>
        <div className="live-log">
          <div className="title ash">{tr("Registro")}</div>
          <p className="mono ash">
            {st.caricamenti} {tr("CARICAMENTI")} · {st.ignorati} {tr("IGNORATI")}{st.ultimo_ignorato ? ` (${tr("ultimo")}: ${st.ultimo_ignorato})` : ""}
          </p>
          <p className="mono dust">{last ? `${tr("ULTIMO MIDI")} · ${formatMidi(last.codice)} · ${last.porta}` : tr("SUONA UNA NOTA PER PROVARE")}</p>
          {st.registro.length === 0 && <p className="dust">{tr("Nessun cambio.")}</p>}
          {st.registro.map((ev) => (
            <div key={`${ev.quando}-${ev.pos}`} className="kb-line mono">
              <span className="dust">{new Date(ev.quando).toLocaleTimeString(lang() === "it" ? "it-IT" : "en-GB")}</span>
              <span className="ash">{String(ev.pos).padStart(2, "0")}</span>
              {ev.ok ? <span style={{ flex: 1 }}>{ev.nome}</span> : <span className="fault-text" style={{ flex: 1 }}>{ev.errore}</span>}
              {ev.ok && <span className="dust">{ev.ms.toFixed(0)} ms</span>}
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
