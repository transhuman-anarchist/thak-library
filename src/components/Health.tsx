import { UiIcon } from "./icons";
import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { useStore } from "../store";
import {
  formatBytes,
  healthApi,
  ignoreKey,
  isMissing,
  projectDir,
  projectName,
  STATE_LABEL,
  type HealthInfo,
  type ProjectCheck,
  type Report,
} from "../lib/health";
import { lang, tr } from "../lib/i18n";

const fmtDate = (ms: number) =>
  new Date(ms).toLocaleString(lang() === "it" ? "it-IT" : "en-GB", { day: "2-digit", month: "2-digit", year: "numeric", hour: "2-digit", minute: "2-digit" });

/** Pulsante MOSTRA: apre Esplora risorse sul file. L'app non cancella mai file di plugin (§6.6). */
function Reveal({ path, onError }: { path: string | null; onError: (e: string) => void }) {
  if (!path) return null;
  return (
    <div className="edge"><button className="btn" title={path} onClick={() => healthApi.reveal(path).catch((e) => onError(String(e)))}>{tr("Mostra")}</button></div>
  );
}

/** Elenco di progetti richiudibile: i primi 3 sempre visibili. */
function Projects({ list, roots }: { list: string[]; roots: string[] }) {
  const [all, setAll] = useState(false);
  const shown = all ? list : list.slice(0, 3);
  return (
    <span className="hl-projs">
      {shown.map((p) => (
        <span key={p} className="hl-proj" title={p}>{projectName(p)} <span className="dust">{projectDir(p, roots)}</span></span>
      ))}
      {list.length > 3 && (
        <button className="hl-more mono" onClick={() => setAll(!all)}>{all ? tr("meno") : `+${list.length - 3}`}</button>
      )}
    </span>
  );
}

function CheckResult({ name, check, onClose }: { name: string; check: ProjectCheck; onClose: () => void }) {
  return (
    <div className="hl-check">
      <div className="hl-row-head">
        <span className="title">{name}</span>
        <span className={`mono ${check.mancanti ? "fault" : "signal"}`}>
          {check.fx.length} PLUGIN · {check.mancanti ? `${check.mancanti} ${tr("MANCANTI")}` : tr("NESSUN MANCANTE")}
        </span>
        <span className="spacer" />
        <div className="edge"><button className="btn" onClick={onClose}>{tr("Chiudi")}</button></div>
      </div>
      {check.fx.length === 0 && <p className="ash">{tr("Il progetto non contiene plugin.")}</p>}
      <table className="hl-table">
        <tbody>
          {check.fx.map((f) => (
            <tr key={`${f.tipo}|${f.nome}|${f.file}`} className={isMissing(f.stato) ? "bad" : ""}>
              <td className="hl-state mono">{tr(STATE_LABEL[f.stato])}</td>
              <td>{f.tipo === "JS" ? `JS: ${f.nome}` : f.nome}</td>
              <td className="mono dust hl-path" title={f.file}>{f.tipo === "JS" ? "" : f.file}</td>
              <td className="mono ash hl-num">{f.istanze > 1 ? `×${f.istanze}` : ""}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function Section({ title, count, children, note }: { title: string; count: string; children: React.ReactNode; note?: string }) {
  return (
    <section className="hl-sec">
      <div className="hl-sec-head">
        <span className="title">{tr(title)}</span>
        <span className="mono ash">{count}</span>
      </div>
      {note && <p className="hl-note ash">{tr(note)}</p>}
      {children}
    </section>
  );
}

/** Vista SALUTE: duplicati, spazio recuperabile, non caricabili, progetti, "Controlla progetto". */
export function Health() {
  const [info, setInfo] = useState<HealthInfo | null>(null);
  const [running, setRunning] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [check, setCheck] = useState<{ name: string; check: ProjectCheck } | null>(null);
  const [dragging, setDragging] = useState(false);
  const [showIgnored, setShowIgnored] = useState(false);

  const refresh = useCallback(async () => {
    try {
      const i = await healthApi.get();
      setInfo(i);
      setRunning(i.in_corso);
    } catch (e) {
      setErr(String(e));
    }
  }, []);

  useEffect(() => {
    refresh();
    const un = listen<{ errore: string | null }>("health-updated", (e) => {
      if (e.payload.errore) setErr(e.payload.errore);
      refresh();
    });
    return () => {
      un.then((f) => f());
    };
  }, [refresh]);

  const runCheck = async () => {
    setErr(null);
    setRunning(true);
    try {
      await healthApi.check();
    } catch (e) {
      setErr(String(e));
    }
    await refresh();
  };

  const setFolders = async (cartelle: string[]) => {
    try {
      await healthApi.setFolders(cartelle);
      await refresh();
    } catch (e) {
      setErr(String(e));
    }
  };

  const addFolder = async () => {
    const dir = await open({ directory: true, multiple: false, title: tr("Cartella dei progetti di REAPER") }).catch((e) => {
      setErr(String(e));
      return null;
    });
    if (typeof dir === "string") await setFolders([...(info?.cartelle ?? []), dir]);
  };

  const checkFile = async (f: File) => {
    if (!/\.rpp$/i.test(f.name)) {
      setErr(`${f.name}: ${tr("non è un progetto di REAPER (.RPP)")}`);
      return;
    }
    try {
      setCheck({ name: projectName(f.name), check: await healthApi.checkProject(await f.text()) });
      setErr(null);
    } catch (e) {
      setErr(String(e));
    }
  };

  const checkPath = async (p: string) => {
    try {
      setCheck({ name: projectName(p), check: await healthApi.checkProjectPath(p) });
    } catch (e) {
      setErr(String(e));
    }
  };

  const toggleIgnore = async (key: string, on: boolean) => {
    try {
      await healthApi.ignore(key, on);
      await refresh();
    } catch (e) {
      setErr(String(e));
    }
  };

  const r: Report | null = info?.report ?? null;
  const roots = info?.cartelle ?? [];
  const unl = r?.non_caricabili.filter((u) => showIgnored || !u.ignorato) ?? [];
  const ignoredCount = r?.non_caricabili.filter((u) => u.ignorato).length ?? 0;
  const hasFiles = (e: React.DragEvent) => e.dataTransfer.types.includes("Files");

  return (
    <div
      className={`hl${dragging ? " dragging" : ""}`}
      onDragOver={(e) => {
        if (!hasFiles(e)) return;
        e.preventDefault();
        e.dataTransfer.dropEffect = "copy";
        setDragging(true);
      }}
      onDragLeave={(e) => {
        if (e.currentTarget === e.target) setDragging(false);
      }}
      onDrop={(e) => {
        if (!hasFiles(e)) return;
        e.preventDefault();
        setDragging(false);
        const f = e.dataTransfer.files[0];
        if (f) checkFile(f);
      }}
    >
      <div className="hl-head">
        <button className="back" title={tr("Torna alla libreria (Esc)")} onClick={() => useStore.getState().set({ view: "griglia" })}><UiIcon name="indietro" />{tr("Libreria")}</button>
        <span className="title">{tr("Salute")}</span>
        <span className="mono ash">
          {running ? tr("CONTROLLO IN CORSO…") : info?.ultimo ? `${tr("ULTIMO CONTROLLO")} · ${fmtDate(info.ultimo)}` : tr("MAI CONTROLLATA")} 
        </span>
        <span className="spacer" />
        <div className="edge"><button className="btn primary" disabled={running} onClick={runCheck}>{running ? tr("Controllo…") : tr("Controlla ora")}</button></div>
      </div>
      {err && <div className="hl-err mono fault">{err}</div>}

      <div className="scroll hl-body">
        {r && (
          <div className="cap-counts mono hl-counts">
            <span><b>{r.duplicati_formati.length + r.duplicati_cartelle.length}</b> {tr("duplicati")}</span>
            <span><b>{formatBytes(r.spazio_recuperabile)}</b> {tr("recuperabili")}</span>
            <span className={r.non_caricabili.some((u) => !u.ignorato) ? "warn" : ""}><b>{r.non_caricabili.filter((u) => !u.ignorato).length}</b> {tr("non caricabili")}</span>
            <span><b>{r.progetti.length}</b> {tr("progetti")}</span>
            <span className={r.mancanti.length ? "fault" : ""}><b>{r.mancanti.length}</b> {tr("plugin mancanti nei progetti")}</span>
          </div>
        )}

        <Section title="Controlla progetto" count="">
          {check ? (
            <CheckResult name={check.name} check={check.check} onClose={() => setCheck(null)} />
          ) : (
            <div className="hl-drop mono dust">{dragging ? tr("RILASCIA PER CONTROLLARE") : tr("TRASCINA QUI UN .RPP · SOLA LETTURA")}</div>
          )}
        </Section>

        <Section title="Progetti" count={r ? tr("{a} PROGETTI · {b} PLUGIN USATI · {c} MAI USATI", { a: r.progetti.length, b: r.usati.length, c: r.mai_usati }) : ""}>
          <div className="hl-folders">
            {roots.map((c) => (
              <span key={c} className="chip hl-folder" title={c}>
                {c}
                <button className="hl-x" aria-label={`${tr("Togli")} ${c}`} onClick={() => setFolders(roots.filter((x) => x !== c))}>×</button>
              </span>
            ))}
            <div className="edge"><button className="btn" onClick={addFolder}>{tr("Aggiungi cartella…")}</button></div>
          </div>
          {roots.length === 0 && <p className="hl-note ash">{tr("Aggiungi le cartelle dei progetti.")}</p>}
          {r && r.scansione.errori.length > 0 && (
            <p className="hl-note fault mono">{r.scansione.errori.length} {tr("progetti illeggibili")}: {r.scansione.errori.map(([p, e]) => `${projectName(p)} (${e})`).join(", ")}</p>
          )}

          {r && r.mancanti.length > 0 && (
            <>
              <div className="hl-sub title fault">{tr("Plugin mancanti")}</div>
              <table className="hl-table">
                <tbody>
                  {r.mancanti.map((m) => (
                    <tr key={`${m.tipo}|${m.nome}|${m.file}`} className="bad">
                      <td className="hl-state mono">{tr(STATE_LABEL[m.stato])}</td>
                      <td>{m.tipo === "JS" ? `JS: ${m.nome}` : m.nome}</td>
                      <td className="mono ash hl-num">{m.progetti.length} {tr("PROG.")}</td>
                      <td><Projects list={m.progetti} roots={roots} /></td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </>
          )}

          {r && r.progetti.length > 0 && (
            <>
              <div className="hl-sub title ash">{tr("Progetti")}</div>
              <table className="hl-table hl-click">
                <tbody>
                  {r.progetti.map((p) => (
                    <tr key={p.percorso} onClick={() => checkPath(p.percorso)} title={tr("Controlla questo progetto")}>
                      <td>{projectName(p.percorso)}</td>
                      <td className="mono dust hl-path">{projectDir(p.percorso, roots)}</td>
                      <td className="mono ash hl-num">{p.fx} FX</td>
                      <td className={`mono hl-num ${p.mancanti ? "fault" : "dust"}`}>{p.mancanti ? `${p.mancanti} ${tr("MANCANTI")}` : "—"}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </>
          )}

          {r && r.usati.length > 0 && (
            <>
              <div className="hl-sub title ash">{tr("Plugin ↔ progetti")}</div>
              <table className="hl-table">
                <tbody>
                  {r.usati.map((u) => (
                    <tr key={u.plugin_id}>
                      <td>{u.nome} <span className="mono dust">{u.formato}</span></td>
                      <td className="mono ash hl-num">{u.progetti.length} {tr("PROG.")}</td>
                      <td><Projects list={u.progetti} roots={roots} /></td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </>
          )}
        </Section>

        {r && (
          <Section
            title="Duplicati"
            count={`${r.duplicati_formati.length + r.duplicati_cartelle.length} · ${formatBytes(r.spazio_recuperabile)} ${tr("RECUPERABILI")}`}
            note="Il formato da tenere è segnato. L'app non cancella file: MOSTRA apre la cartella."
          >
            {r.duplicati_formati.length + r.duplicati_cartelle.length === 0 && <p className="hl-note ash">{tr("Nessun duplicato.")}</p>}
            {r.duplicati_formati.map((g) => (
              <div key={`${g.nome}|${g.marca}`} className="hl-group">
                <div className="hl-row-head">
                  <span>{g.nome}</span>
                  <span className="mono ash">{g.marca ?? ""}</span>
                  <span className="spacer" />
                  <span className="mono ash">{g.recuperabile ? `${formatBytes(g.recuperabile)} ${tr("RECUPERABILI")}` : ""}</span>
                </div>
                <table className="hl-table">
                  <tbody>
                    {g.voci.map((v) => (
                      <tr key={v.plugin_id}>
                        <td className="mono hl-fmt">{v.formato}</td>
                        <td className={`mono hl-state ${v.tenuto ? "signal" : "dust"}`}>{v.tenuto ? tr("DA TENERE") : tr("COPIA")}</td>
                        <td className="mono dust hl-path" title={v.percorso ?? ""}>{v.percorso}</td>
                        <td className="mono ash hl-num">{formatBytes(v.dimensione)}</td>
                        <td className={`mono hl-num ${v.progetti && !v.tenuto ? "warn" : "dust"}`}>{v.progetti ? `${v.progetti} ${tr("PROG.")}` : "—"}</td>
                        <td className="hl-act"><div className="hl-acts"><Reveal path={v.percorso} onError={setErr} /></div></td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            ))}
            {r.duplicati_cartelle.map((g) => (
              <div key={g.file} className="hl-group">
                <div className="hl-row-head">
                  <span>{g.file}</span>
                  <span className="mono ash">{tr("IN {n} CARTELLE", { n: g.copie.length })}</span>
                  <span className="spacer" />
                  <span className="mono ash">{g.recuperabile ? `${formatBytes(g.recuperabile)} ${tr("RECUPERABILI")}` : tr("GIÀ CONTATO SOPRA")}</span>
                </div>
                <table className="hl-table">
                  <tbody>
                    {g.copie.map((c) => (
                      <tr key={c.percorso}>
                        <td className="mono dust hl-path" title={c.percorso}>{c.percorso}</td>
                        <td className="mono ash hl-num">{formatBytes(c.dimensione)}</td>
                        <td className="hl-act"><div className="hl-acts"><Reveal path={c.percorso} onError={setErr} /></div></td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            ))}
          </Section>
        )}

        {r && (
          <Section
            title="Non caricabili"
            count={`${r.non_caricabili.length - ignoredCount}${ignoredCount ? ` · ${ignoredCount} ${tr("IGNORATI")}` : ""}`}
            note="Plugin che REAPER non carica, librerie di supporto e copertine fallite più volte."
          >
            {ignoredCount > 0 && (
              <button className="chip" aria-pressed={showIgnored} onClick={() => setShowIgnored(!showIgnored)}>{tr("MOSTRA IGNORATI")}</button>
            )}
            {unl.length === 0 && <p className="hl-note ash">{tr("Nessun plugin non caricabile.")}</p>}
            <table className="hl-table">
              <tbody>
                {unl.map((u) => (
                  <tr key={ignoreKey(u)} className={u.ignorato ? "ignored" : ""}>
                    <td className={`mono hl-state ${u.fonte === "reaper" ? "warn" : "ash"}`}>{u.fonte === "reaper" ? "REAPER" : tr("CATTURA")}</td>
                    <td>{u.file}<div className="mono dust hl-why">{u.motivo}</div></td>
                    <td className="mono dust hl-path" title={u.percorso ?? ""}>{u.fonte === "reaper" ? u.percorso : ""}</td>
                    <td className="mono ash hl-num">{u.fonte === "reaper" ? formatBytes(u.dimensione) : ""}</td>
                    <td className="hl-act">
                      <div className="hl-acts">
                        {u.fonte === "reaper" && <Reveal path={u.percorso} onError={setErr} />}
                        <div className="edge"><button className="btn" onClick={() => toggleIgnore(ignoreKey(u), !u.ignorato)}>{u.ignorato ? tr("Ripristina") : tr("Ignora")}</button></div>
                      </div>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </Section>
        )}

        {!r && !running && (
          <p className="hl-note ash">{tr("Nessun controllo ancora.")}</p>
        )}
      </div>
    </div>
  );
}
