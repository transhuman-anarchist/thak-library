import { useEffect, useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { backupName, bridgeReady, setupApi, type SetupInfo } from "../lib/setup";
import { useStore } from "../store";
import { Monogram } from "./icons";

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
      return `cartella impostata: ${path}`;
    });
  const reaeq = lib.plugin.find((p) => p.nome === "ReaEQ" && p.stato !== "mancante");
  const canNext = [info.resource_valid, true, info.collegato, true][step];

  return (
    <div className="modal-back">
      <div className="modal setup" role="dialog" aria-label="Procedura guidata">
        <div className="modal-in">
          <div className="setup-head">
            <Monogram size={36} spines={false} />
            <div>
              <div className="title">Impostazioni</div>
              <div className="mono dust">PASSO {step + 1} / {STEPS.length} · {STEPS[step].toUpperCase()}</div>
            </div>
          </div>
          <ol className="setup-steps mono">
            {STEPS.map((s, i) => (
              <li key={s} aria-current={i === step} className={i < step ? "done" : undefined}>
                <button className="chip" onClick={() => setStep(i)}>{String(i + 1).padStart(2, "0")} {s.toUpperCase()}</button>
              </li>
            ))}
          </ol>

          {step === 0 && (
            <div className="setup-body">
              <p>Cartella risorse di REAPER, quella con <span className="mono">reaper.ini</span>.</p>
              <p className="mono">{info.resource_dir ?? "NON IMPOSTATA"} · <span className={info.resource_valid ? "signal" : "fault"}>{info.resource_valid ? "VALIDA" : "NON VALIDA"}</span></p>
              <div className="setup-actions-row">
                {info.proposta && info.proposta !== info.resource_dir && (
                  <div className="edge"><button className="btn" disabled={busy} onClick={() => useDir(info.proposta!)}>Usa {info.proposta}</button></div>
                )}
                <div className="edge">
                  <button
                    className="btn"
                    disabled={busy}
                    onClick={async () => {
                      const d = await open({ directory: true, multiple: false, title: "Cartella risorse di REAPER (con reaper.ini)" }).catch(() => null);
                      if (typeof d === "string") useDir(d);
                    }}
                  >
                    Scegli cartella…
                  </button>
                </div>
              </div>
              <p className="dust mono">REAPER › OPTIONS › SHOW REAPER RESOURCE PATH</p>
            </div>
          )}

          {step === 1 && (
            <div className="setup-body">
              <p>Il ponte è un piccolo script Lua che REAPER avvia all'apertura. Con il tuo consenso Thak Library scrive:</p>
              <ul className="setup-list">
                <li><span className="mono">Scripts\thak-library\</span>: il ponte (<span className="mono">bridge.lua</span>, <span className="mono">json.lua</span>) e una copia di <span className="mono">__startup.lua</span> com'era prima;</li>
                <li><span className="mono">Scripts\__startup.lua</span>: solo un blocco tra <span className="mono">-- THAK-LIBRARY BEGIN</span> e <span className="mono">END</span>. Il resto del file non si tocca.</li>
              </ul>
              <p className="dust">Nient'altro. La disinstallazione toglie tutto.</p>
              <p className="mono">
                ORA · {info.avvio === "nostro" ? <span className="signal">AVVIO AUTOMATICO ATTIVO</span> : info.avvio === "altro" ? <span className="warn">IL BLOCCO PUNTA A {info.avvio_dir}</span> : <span className="dust">NESSUN AVVIO AUTOMATICO</span>}
                {" · "}PONTE {info.ponte_installato ? `${info.ponte_versione_installata} INSTALLATO` : "NON INSTALLATO"} · INCLUSO {info.ponte_versione_inclusa}
              </p>
              {bridgeReady(info) ? (
                <p className="signal mono">TUTTO A POSTO</p>
              ) : (
                <>
                  <label className="setup-check">
                    <input type="checkbox" checked={consent} onChange={(e) => setConsent(e.target.checked)} />
                    Acconsento: Thak Library può scrivere i file indicati qui sopra.
                  </label>
                  <div className="setup-actions-row">
                    <div className="edge"><button className="btn primary" disabled={!consent || busy || !info.resource_valid} onClick={() => run(setupApi.install)}>{info.avvio === "assente" ? "Installa" : "Aggiorna"}</button></div>
                  </div>
                </>
              )}
              <p className="dust">In alternativa: lancia il ponte a mano da Actions › Load ReaScript.</p>
            </div>
          )}

          {step === 2 && (
            <div className="setup-body">
              <p className="setup-big mono">
                <span className={info.collegato ? "signal" : "fault"}>● REAPER · {info.collegato ? "COLLEGATO" : "NON COLLEGATO"}</span>
                {info.collegato && info.ponte_in_esecuzione && <span className="dust"> · PONTE {info.ponte_in_esecuzione}</span>}
              </p>
              {!info.collegato && (
                <ul className="setup-list">
                  <li>Apri REAPER, o chiudilo e riaprilo: il ponte parte da solo.</li>
                  <li>Senza riavviare: Actions › Show action list › New action › Load ReaScript, scegli <span className="mono">{info.resource_dir}\Scripts\thak-library\bridge.lua</span> ed eseguilo.</li>
                </ul>
              )}
              {info.collegato && (
                <>
                  <p>Prova con ReaEQ sulla traccia selezionata. Ctrl+Z annulla.</p>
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
                        Carica ReaEQ
                      </button>
                    </div>
                  </div>
                  {!reaeq && <p className="dust">ReaEQ non è nell'indice: prova con una carta qualsiasi.</p>}
                  {tested && lastLoad && <p className="signal mono">CARICATO · {lastLoad.nome} → {lastLoad.track_created ? "traccia nuova" : "traccia"} {lastLoad.track_name} · {lastLoad.ms.toFixed(0)} MS</p>}
                </>
              )}
            </div>
          )}

          {step === 3 && (
            <div className="setup-body">
              <label className="setup-check">
                <input type="checkbox" checked={info.avvio_windows} disabled={busy} onChange={(e) => run(async () => { await setupApi.autostart(e.target.checked); })} />
                Avvia Thak Library con Windows, nella barra di sistema (senza finestra)
              </label>
              <div className="setup-sep" />
              <p>
                Backup automatico settimanale, gli ultimi 4.
                {" "}<span className="mono dust">ULTIMO · {info.ultimo_backup ? new Date(info.ultimo_backup).toLocaleString("it-IT") : "MAI"}</span>
              </p>
              <div className="setup-actions-row">
                <div className="edge"><button className="btn" disabled={busy} onClick={() => run(async () => `backup salvato in ${await setupApi.backupNow()}`)}>Backup adesso</button></div>
                <div className="edge">
                  <button
                    className="btn"
                    disabled={busy}
                    onClick={async () => {
                      const p = await save({ title: "Esporta il database di Thak Library", defaultPath: backupName(), filters: [{ name: "Database SQLite", extensions: ["db"] }] }).catch(() => null);
                      if (p) run(async () => { await setupApi.backup(p); return `esportato in ${p}`; });
                    }}
                  >
                    Esporta…
                  </button>
                </div>
                <div className="edge"><button className="btn" onClick={() => setupApi.dataDir().then((d) => import("../lib/health").then((h) => h.healthApi.reveal(`${d}\\backup`)))}>Apri la cartella dei backup</button></div>
              </div>
            </div>
          )}

          {msg && <p className={msg.ok ? "signal mono" : "fault-text"}>{msg.text}</p>}
          <div className="modal-actions">
            {info.completata && <div className="edge"><button className="btn" onClick={close}>Chiudi</button></div>}
            {!info.completata && step < 3 && <div className="edge"><button className="btn" onClick={() => run(async () => { await setupApi.finish(true); close(); })} title="La procedura si riapre dall'indicatore REAPER in basso a sinistra o da Ctrl+K">Salta per ora</button></div>}
            {step > 0 && <div className="edge"><button className="btn" onClick={() => setStep(step - 1)}>Indietro</button></div>}
            {step < 3 ? (
              <div className="edge"><button className="btn primary" disabled={!canNext} onClick={() => { setMsg(null); setStep(step + 1); }}>Avanti</button></div>
            ) : (
              <div className="edge"><button className="btn primary" onClick={() => run(async () => { await setupApi.finish(true); close(); })}>Fine</button></div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
