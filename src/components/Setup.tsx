import { useEffect, useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { backupName, bridgeReady, setupApi, type SetupInfo } from "../lib/setup";
import { useStore } from "../store";
import { Monogram } from "./icons";
import { lang, setLang, tr } from "../lib/i18n";

const STEPS = ["Cartella di REAPER", "Avvio automatico", "Primo collegamento", "Opzioni"] as const;

/**
 * Procedura guidata (iterazione 12): cartella risorse di REAPER, consenso per `__startup.lua`,
 * primo collegamento con un caricamento di prova, opzioni (avvio con Windows, backup).
 * Si apre da sola finché non è completata; poi dall'indicatore di collegamento o da Ctrl+K.
 */
export function SetupDialog() {
  const openNow = useStore((s) => s.setupOpen);
  const lib = useStore((s) => s.lib);
  const lastLoad = useStore((s) => s.lastLoad);
  const toneMode = useStore((s) => s.toneMode);
  const [info, setInfo] = useState<SetupInfo | null>(null);
  const [step, setStep] = useState(0);
  const [consent, setConsent] = useState(false);
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const [tested, setTested] = useState(false);

  const load = () => setupApi.status().then(setInfo).catch((e) => setMsg({ ok: false, text: String(e) }));

  useEffect(() => {
    if (!openNow) return;
    setMsg(null);
    setTested(false);
    setupApi.status().then((s) => {
      setInfo(s);
      // si riparte dal primo passo che manca
      setStep(!s.resource_valid ? 0 : !bridgeReady(s) ? 1 : !s.collegato ? 2 : s.completata ? 3 : 2);
    }).catch((e) => setMsg({ ok: false, text: String(e) }));
    const t = setInterval(load, 1000);
    return () => clearInterval(t);
  }, [openNow]);

  if (!openNow || !info) return null;
  const close = () => useStore.setState({ setupOpen: false });
  const run = async (op: () => Promise<string | void>) => {
    setBusy(true);
    setMsg(null);
    try {
      const r = await op();
      if (r) setMsg({ ok: true, text: r });
      await load();
    } catch (e) {
      setMsg({ ok: false, text: String(e) });
    } finally {
      setBusy(false);
    }
  };
  const useDir = (path: string) =>
    run(async () => {
      await setupApi.setResourceDir(path);
      await useStore.getState().reload();
      return tr("cartella impostata: {p}", { p: path });
    });
  const reaeq = lib.plugin.find((p) => p.nome === "ReaEQ" && p.stato !== "mancante");
  const canNext = [info.resource_valid, true, info.collegato, true][step];

  return (
    <div className="modal-back">
      <div className="modal setup" role="dialog" aria-label={tr("Procedura guidata")}>
        <div className="modal-in">
          <div className="setup-head">
            <Monogram size={36} spines={false} />
            <div>
              <div className="title">{tr("Impostazioni")}</div>
              <div className="mono dust">{tr("PASSO")} {step + 1} / {STEPS.length} · {tr(STEPS[step]).toUpperCase()}</div>
            </div>
          </div>
          <ol className="setup-steps mono">
            {STEPS.map((s, i) => (
              <li key={s} aria-current={i === step} className={i < step ? "done" : undefined}>
                <button className="chip" onClick={() => setStep(i)}>{String(i + 1).padStart(2, "0")} {tr(s).toUpperCase()}</button>
              </li>
            ))}
          </ol>

          {step === 0 && (
            <div className="setup-body">
              <p>{tr("Cartella risorse di REAPER, quella con")} <span className="mono">reaper.ini</span>.</p>
              <p className="mono">{info.resource_dir ?? tr("NON IMPOSTATA")} · <span className={info.resource_valid ? "signal" : "fault"}>{info.resource_valid ? tr("VALIDA") : tr("NON VALIDA")}</span></p>
              <div className="setup-actions-row">
                {info.proposta && info.proposta !== info.resource_dir && (
                  <div className="edge"><button className="btn" disabled={busy} onClick={() => useDir(info.proposta!)}>{tr("Usa")} {info.proposta}</button></div>
                )}
                <div className="edge">
                  <button
                    className="btn"
                    disabled={busy}
                    onClick={async () => {
                      const d = await open({ directory: true, multiple: false, title: tr("Cartella risorse di REAPER (con reaper.ini)") }).catch(() => null);
                      if (typeof d === "string") useDir(d);
                    }}
                  >
                    {tr("Scegli cartella…")}
                  </button>
                </div>
              </div>
              <p className="dust mono">REAPER › OPTIONS › SHOW REAPER RESOURCE PATH</p>
            </div>
          )}

          {step === 1 && (
            <div className="setup-body">
              <p>{tr("Il ponte è un piccolo script Lua che REAPER avvia all'apertura. Con il tuo consenso Thak Library scrive:")}</p>
              <ul className="setup-list">
                <li><span className="mono">Scripts\thak-library\</span>: {tr("il ponte")} (<span className="mono">bridge.lua</span>, <span className="mono">json.lua</span>) {tr("e una copia di")} <span className="mono">__startup.lua</span> {tr("com'era prima;")}</li>
                <li><span className="mono">Scripts\__startup.lua</span>: {tr("solo un blocco tra")} <span className="mono">-- THAK-LIBRARY BEGIN</span> {tr("e")} <span className="mono">END</span>. {tr("Il resto del file non si tocca.")}</li>
              </ul>
              <p className="dust">{tr("Nient'altro. La disinstallazione toglie tutto.")}</p>
              <p className="mono">
                {tr("ORA")} · {info.avvio === "nostro" ? <span className="signal">{tr("AVVIO AUTOMATICO ATTIVO")}</span> : info.avvio === "altro" ? <span className="warn">{tr("IL BLOCCO PUNTA A")} {info.avvio_dir}</span> : <span className="dust">{tr("NESSUN AVVIO AUTOMATICO")}</span>}
                {" · "}{tr("PONTE")} {info.ponte_installato ? `${info.ponte_versione_installata} ${tr("INSTALLATO")}` : tr("NON INSTALLATO")} · {tr("INCLUSO")} {info.ponte_versione_inclusa}
              </p>
              {bridgeReady(info) ? (
                <p className="signal mono">{tr("TUTTO A POSTO")}</p>
              ) : (
                <>
                  <label className="setup-check">
                    <input type="checkbox" checked={consent} onChange={(e) => setConsent(e.target.checked)} />
                    {tr("Acconsento: Thak Library può scrivere i file indicati qui sopra.")}
                  </label>
                  <div className="setup-actions-row">
                    <div className="edge"><button className="btn primary" disabled={!consent || busy || !info.resource_valid} onClick={() => run(setupApi.install)}>{info.avvio === "assente" ? tr("Installa") : tr("Aggiorna")}</button></div>
                  </div>
                </>
              )}
              <p className="dust">{tr("In alternativa: lancia il ponte a mano da Actions › Load ReaScript.")}</p>
            </div>
          )}

          {step === 2 && (
            <div className="setup-body">
              <p className="setup-big mono">
                <span className={info.collegato ? "signal" : "fault"}>● REAPER · {info.collegato ? tr("COLLEGATO") : tr("NON COLLEGATO")}</span>
                {info.collegato && info.ponte_in_esecuzione && <span className="dust"> · {tr("PONTE")} {info.ponte_in_esecuzione}</span>}
              </p>
              {!info.collegato && (
                <ul className="setup-list">
                  <li>{tr("Apri REAPER, o chiudilo e riaprilo: il ponte parte da solo.")}</li>
                  <li>{tr("Senza riavviare: Actions › Show action list › New action › Load ReaScript, scegli")} <span className="mono">{info.resource_dir}\Scripts\thak-library\bridge.lua</span> {tr("ed eseguilo.")}</li>
                </ul>
              )}
              {info.collegato && (
                <>
                  <p>{tr("Prova con ReaEQ sulla traccia selezionata. Ctrl+Z annulla.")}</p>
                  <div className="setup-actions-row">
                    <div className="edge">
                      <button
                        className="btn primary"
                        disabled={!reaeq || busy}
                        onClick={() => run(async () => {
                          await useStore.getState().loadPlugin(reaeq!.id);
                          const st = useStore.getState();
                          if (st.bridgeError) throw new Error(st.bridgeError);
                          setTested(true);
                        })}
                      >
                        {tr("Carica ReaEQ")}
                      </button>
                    </div>
                  </div>
                  {!reaeq && <p className="dust">{tr("ReaEQ non è nell'indice: prova con una carta qualsiasi.")}</p>}
                  {tested && lastLoad && <p className="signal mono">{tr("CARICATO")} · {lastLoad.nome} → {lastLoad.track_created ? tr("traccia nuova") : tr("traccia")} {lastLoad.track_name} · {lastLoad.ms.toFixed(0)} MS</p>}
                </>
              )}
            </div>
          )}

          {step === 3 && (
            <div className="setup-body">
              <label className="setup-check">
                <input type="checkbox" checked={info.avvio_windows} disabled={busy} onChange={(e) => run(async () => { await setupApi.autostart(e.target.checked); })} />
                {tr("Avvia Thak Library con Windows, nella barra di sistema (senza finestra)")}
              </label>
              <div className="setup-sep" />
              <div className="setup-actions-row">
                <span>{tr("Lingua dell'interfaccia")}</span>
                <div className="seg" role="tablist" aria-label={tr("Lingua dell'interfaccia")}>
                  <button role="tab" aria-selected={lang() === "it"} onClick={() => setLang("it")}>Italiano</button>
                  <button role="tab" aria-selected={lang() === "en"} onClick={() => setLang("en")}>English</button>
                </div>
              </div>
              <div className="setup-sep" />
              <div className="setup-actions-row">
                <span>{tr("Un tono caricato")}</span>
                <div className="seg" role="tablist" aria-label={tr("Un tono caricato")}>
                  <button role="tab" aria-selected={toneMode === "replace"} onClick={() => useStore.getState().setToneMode("replace")}>{tr("Sostituisce gli effetti")}</button>
                  <button role="tab" aria-selected={toneMode === "append"} onClick={() => useStore.getState().setToneMode("append")}>{tr("Si aggiunge agli effetti")}</button>
                </div>
              </div>
              <p className="ash">{tr("Vale per clic, tasti, MIDI, forme e telefono; il menu del tasto destro sul tono offre sempre tutte e due. Si annulla con Ctrl+Z in REAPER.")}</p>
              <div className="setup-sep" />
              <p>
                {tr("Backup automatico settimanale, gli ultimi 4.")}
                {" "}<span className="mono dust">{tr("ULTIMO")} · {info.ultimo_backup ? new Date(info.ultimo_backup).toLocaleString(lang() === "it" ? "it-IT" : "en-GB") : tr("MAI")}</span>
              </p>
              <div className="setup-actions-row">
                <div className="edge"><button className="btn" disabled={busy} onClick={() => run(async () => tr("backup salvato in {p}", { p: await setupApi.backupNow() }))}>{tr("Backup adesso")}</button></div>
                <div className="edge">
                  <button
                    className="btn"
                    disabled={busy}
                    onClick={async () => {
                      const p = await save({ title: tr("Esporta il database di Thak Library"), defaultPath: backupName(), filters: [{ name: tr("Database SQLite"), extensions: ["db"] }] }).catch(() => null);
                      if (p) run(async () => { await setupApi.backup(p); return tr("esportato in {p}", { p }); });
                    }}
                  >
                    {tr("Esporta…")}
                  </button>
                </div>
                <div className="edge"><button className="btn" onClick={() => setupApi.dataDir().then((d) => import("../lib/health").then((h) => h.healthApi.reveal(`${d}\\backup`)))}>{tr("Apri la cartella dei backup")}</button></div>
              </div>
            </div>
          )}

          {msg && <p className={msg.ok ? "signal mono" : "fault-text"}>{msg.text}</p>}
          <div className="modal-actions">
            {info.completata && <div className="edge"><button className="btn" onClick={close}>{tr("Chiudi")}</button></div>}
            {!info.completata && step < 3 && <div className="edge"><button className="btn" onClick={() => run(async () => { await setupApi.finish(true); close(); })} title={tr("La procedura si riapre dall'indicatore REAPER in basso a sinistra o da Ctrl+K")}>{tr("Salta per ora")}</button></div>}
            {step > 0 && <div className="edge"><button className="btn" onClick={() => setStep(step - 1)}>{tr("Indietro")}</button></div>}
            {step < 3 ? (
              <div className="edge"><button className="btn primary" disabled={!canNext} onClick={() => { setMsg(null); setStep(step + 1); }}>{tr("Avanti")}</button></div>
            ) : (
              <div className="edge"><button className="btn primary" onClick={() => run(async () => { await setupApi.finish(true); close(); })}>{tr("Fine")}</button></div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
