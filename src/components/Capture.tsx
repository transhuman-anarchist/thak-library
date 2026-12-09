import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { captureApi, type CaptureInfo, type CaptureMode, type CaptureProgress } from "../lib/library";
import { useStore } from "../store";
import { tr } from "../lib/i18n";

/**
 * Cattura delle copertine (descrizione §6.5, design §10): finestra di avvio, barra di avanzamento
 * con INTERROMPI sempre visibile, esito finale. Si lancia sempre a mano.
 */
export function Capture() {
  const open = useStore((s) => s.coversOpen);
  const [prog, setProg] = useState<CaptureProgress | null>(null);
  const [done, setDone] = useState<CaptureProgress | null>(null);

  useEffect(() => {
    captureApi.info().then((i) => i.progress.attivo && setProg(i.progress)).catch(() => {});
    const un = listen<CaptureProgress>("capture-progress", (e) => {
      setProg(e.payload.attivo ? e.payload : null);
      if (!e.payload.attivo) setDone(e.payload);
    });
    const unLib = listen("library-changed", () => useStore.getState().reload());
    // durante la cattura le carte si aggiornano ogni 10 plugin
    return () => {
      un.then((f) => f());
      unLib.then((f) => f());
    };
  }, []);

  useEffect(() => {
    if (prog && prog.fatti > 0 && prog.fatti % 10 === 0) useStore.getState().reload();
  }, [prog?.fatti]);

  return (
    <>
      {open && <CaptureDialog running={!!prog} onClose={() => useStore.setState({ coversOpen: false })} />}
      {prog && (
        <div className="capbar" role="status">
          <div className="capbar-fill" style={{ width: `${prog.totale ? (prog.fatti / prog.totale) * 100 : 0}%` }} />
          <span className="mono">
            {tr("CATTURA")} · {prog.fatti} / {prog.totale}
            {prog.falliti > 0 && <span className="fault"> · {prog.falliti} {tr("FALLITI")}</span>}
          </span>
          <span className="mono ash capbar-cur">{prog.corrente ?? ""}</span>
          <div className="edge"><button className="btn" onClick={() => captureApi.stop()}>{tr("Interrompi")}</button></div>
        </div>
      )}
      {!prog && done && (
        <div className={`capbar end${done.errore ? " err" : ""}`} role="alert">
          <span className="mono">
            {done.errore ? tr("CATTURA FERMATA") : done.interrotto ? tr("CATTURA INTERROTTA") : tr("CATTURA FINITA")} · {done.riusciti} {tr("RIUSCITI")}
            {done.falliti > 0 && ` · ${done.falliti} ${tr("FALLITI")}`} · {done.fatti} / {done.totale}
          </span>
          <span className="capbar-cur">{done.errore ?? done.ultimo_errore ?? ""}</span>
          <div className="edge"><button className="btn" onClick={() => { setDone(null); useStore.setState({ coversOpen: true }); }}>{tr("Copertine…")}</button></div>
          <div className="edge"><button className="btn" onClick={() => setDone(null)}>{tr("Chiudi")}</button></div>
        </div>
      )}
    </>
  );
}

function CaptureDialog({ running, onClose }: { running: boolean; onClose: () => void }) {
  const [info, setInfo] = useState<CaptureInfo | null>(null);
  const [wait, setWait] = useState(1500);
  const [err, setErr] = useState<string | null>(null);

  useEffect(() => {
    captureApi.info().then((i) => { setInfo(i); setWait(i.attesa_ms); }).catch((e) => setErr(String(e)));
    const k = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  }, [onClose]);

  const start = async (mode: CaptureMode) => {
    try {
      await captureApi.start(mode, wait);
      onClose();
    } catch (e) {
      setErr(String(e));
    }
  };
  const c = info?.counts;

  return (
    <div className="modal-back" onMouseDown={onClose}>
      <div className="modal tone" role="dialog" aria-label={tr("Copertine")} onMouseDown={(e) => e.stopPropagation()}>
        <div className="modal-in">
          <div className="title ash">{tr("Copertine dei plugin")}</div>
          {c && (
            <div className="cap-counts mono">
              <span><b>{c.con_immagine}</b> {tr("con immagine")}</span>
              <span><b>{c.da_fare}</b> {tr("da catturare")}</span>
              <span className={c.falliti ? "fault" : ""}><b>{c.falliti}</b> {tr("falliti")}</span>
              <span className="dust">{tr("su")} {c.totale}</span>
            </div>
          )}
          <p className="ash">
            {tr("REAPER apre un progetto vuoto dedicato e, per ogni plugin, lo carica, ne fotografa la finestra e lo toglie. Chiudi prima i tuoi progetti: se ne trova uno aperto, la cattura non parte.")}
          </p>
          <p className="ash">
            {tr("Alcuni plugin aprono dialoghi di licenza (vengono chiusi e il plugin resta con la lapide) o fanno chiudere REAPER: in quel caso riaprilo e riprendi, si riparte dal successivo.")}
          </p>
          <label className="form-row">
            <span className="title ash">{tr("Attesa prima della foto (ms)")}</span>
            <div className="edge" style={{ width: 140 }}>
              <input className="field" type="number" min={200} max={20000} step={100} value={wait} onChange={(e) => setWait(Number(e.target.value))} />
            </div>
          </label>
          {err && <p className="fault mono">{err}</p>}
          {running && <p className="mono signal">{tr("Cattura in corso: usa INTERROMPI nella barra in basso.")}</p>}
          <div className="modal-actions">
            <div className="edge"><button className="btn" onClick={onClose}>{tr("Chiudi")}</button></div>
            <div className="edge"><button className="btn" disabled={running || !c} onClick={() => start("tutti")} title={tr("Rifà tutte le immagini, tranne quelle scelte a mano")}>{tr("Rifai tutte")}</button></div>
            <div className="edge"><button className="btn" disabled={running || !c?.falliti} onClick={() => start("falliti")}>{tr("Riprova i falliti")}</button></div>
            <div className="edge"><button className="btn primary" disabled={running || !c?.da_fare} onClick={() => start("nuovi")}>{tr("Cattura")} {c?.da_fare ?? ""}</button></div>
          </div>
        </div>
      </div>
    </div>
  );
}
