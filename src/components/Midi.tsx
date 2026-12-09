import { useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { actionCommand, mappingLabel, searchActions, type Mapping } from "../lib/keys";
import { formatMidi, midiApi, type MidiEvent, type MidiInfo } from "../lib/remote";
import { useStore, type AssignTarget } from "../store";
import { tr } from "../lib/i18n";

/** Mappatura da salvare per un bersaglio (come per i tasti, ma senza conflitti con REAPER). */
function toMapping(codice: string, t: AssignTarget): Mapping {
  if (t.tipo === "azione") return { codice, tipo: "azione", ref: t.command, nome: t.nome };
  if (t.tipo === "forma") throw new Error(tr("le forme non si aprono dal MIDI"));
  return { codice, tipo: t.tipo, ref: String(t.id), nome: null, contesto: t.contesto ?? null };
}

/**
 * Apprendimento MIDI (descrizione §6.3): "premi il tasto o la nota da assegnare". Il backend
 * manda il prossimo attacco come `midi-learned`; Esc annulla.
 */
export function MidiAssignDialog() {
  const target = useStore((s) => s.midiAssigning);
  const [err, setErr] = useState<string | null>(null);

  useEffect(() => {
    if (!target) return;
    setErr(null);
    midiApi.learn(true).catch((e) => setErr(String(e)));
    const un = listen<MidiEvent>("midi-learned", async (e) => {
      try {
        await midiApi.set(toMapping(e.payload.codice, target));
        useStore.setState({ midiAssigning: null, lastAction: { nome: `MIDI ${formatMidi(e.payload.codice)} → ${target.nome}`, ms: 0 } });
        window.dispatchEvent(new Event("thak-midi-changed"));
      } catch (err) {
        setErr(String(err));
        midiApi.learn(true).catch(() => {});
      }
    });
    const k = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        useStore.setState({ midiAssigning: null });
      }
    };
    window.addEventListener("keydown", k, true);
    return () => {
      un.then((f) => f());
      window.removeEventListener("keydown", k, true);
      midiApi.learn(false).catch(() => {});
    };
  }, [target]);

  if (!target) return null;
  return (
    <div className="modal-back" onMouseDown={() => useStore.setState({ midiAssigning: null })}>
      <div className="modal" role="dialog" aria-label={tr("Assegna MIDI")} onMouseDown={(e) => e.stopPropagation()}>
        <div className="modal-in">
          <div className="title ash">{tr("Assegna MIDI")}</div>
          <p>{tr("Premi la nota, il pad o il controllo da assegnare a")} <b>{target.nome}</b>{"contesto" in target && target.contesto === "take" ? ` ${tr("(sull'item selezionato)")}` : ""}.</p>
          <p className="mono signal">{tr("IN ASCOLTO…")}</p>
          <p className="dust">{tr("Valgono note, CC (pulsanti) e Program Change. Esc annulla.")}</p>
          {err && <p className="fault-text">{err}</p>}
          <div className="modal-actions">
            <div className="edge"><button className="btn" onClick={() => useStore.setState({ midiAssigning: null })}>{tr("Annulla")}</button></div>
          </div>
        </div>
      </div>
    </div>
  );
}

/** Pannello MIDI della vista Mappatura: porte, ultimo messaggio, mappature, azioni da assegnare. */
export function MidiPanel() {
  const lib = useStore((s) => s.lib);
  const actions = useStore((s) => s.actions);
  const [info, setInfo] = useState<MidiInfo | null>(null);
  const [last, setLast] = useState<MidiEvent | null>(null);
  const [open, setOpen] = useState(false);
  const [q, setQ] = useState("");
  const results = useMemo(() => (q ? searchActions(actions, q, 8) : []), [actions, q]);

  const load = () => midiApi.info().then(setInfo).catch(() => {});
  useEffect(() => {
    load();
    const t = setInterval(load, 3000);
    const un = listen<MidiEvent>("midi-in", (e) => setLast(e.payload));
    const ch = () => load();
    window.addEventListener("thak-midi-changed", ch);
    return () => {
      clearInterval(t);
      un.then((f) => f());
      window.removeEventListener("thak-midi-changed", ch);
    };
  }, []);

  const map = (codice: string) => info?.mappature.find((m) => m.codice === codice);
  return (
    <div className="midi-panel">
      <div className="midi-head">
        <button className="chip" aria-pressed={open} onClick={() => setOpen(!open)}>MIDI {info ? `· ${info.mappature.length}` : ""}</button>
        {info?.porte.length === 0 && <span className="mono dust">{tr("NESSUN DISPOSITIVO MIDI")}</span>}
        {info?.porte.map((p) => (
          <span key={p.nome} className={`mono ${p.aperta ? "signal" : "fault"}`} title={p.errore ?? tr("in ascolto")}>
            {p.aperta ? "●" : "○"} {p.nome}
          </span>
        ))}
        {info?.porte.some((p) => p.errore) && <button className="chip" onClick={() => midiApi.retry().then(load)}>{tr("RICOLLEGA")}</button>}
        <span className="spacer" />
        <span className="mono ash">
          {last ? `${tr("ULTIMO")} · ${formatMidi(last.codice)}${map(last.codice) ? ` → ${mappingLabel(map(last.codice)!, lib)}` : ` · ${tr("LIBERO")}`}` : tr("SUONA UNA NOTA PER PROVARE")}
        </span>
      </div>
      {open && (
        <div className="midi-body">
          <div className="midi-col">
            <div className="title ash">{tr("Mappature MIDI")}</div>
            {info?.mappature.length === 0 && <p className="dust">{tr("Nessuna. Dal menu di una carta: «Assegna MIDI…».")}</p>}
            {info?.mappature.map((m) => (
              <div key={m.codice} className="kb-line">
                <span className="mono midi-code">{formatMidi(m.codice)}</span>
                <span style={{ flex: 1 }}>{mappingLabel(m, lib)}</span>
                <button className="chip" onClick={() => midiApi.remove(m.codice).then(load)}>{tr("Togli")}</button>
              </div>
            ))}
          </div>
          <div className="midi-col">
            <div className="title ash">{tr("Azione di REAPER su MIDI")}</div>
            <div className="edge"><input className="field" placeholder={actions.length ? tr("Nome o ID di comando") : tr("Collega REAPER per leggere le azioni")} value={q} onChange={(e) => setQ(e.target.value)} /></div>
            <div className="kb-results">
              {results.map((a) => (
                <button key={a.id} className="menu-item" title={a.name} onClick={() => { useStore.setState({ midiAssigning: { tipo: "azione", command: actionCommand(a), nome: a.name } }); setQ(""); }}>
                  <span className="kb-res-name">{a.name}</span>
                  <span className="mono dust">{a.named ?? a.id}</span>
                </button>
              ))}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
