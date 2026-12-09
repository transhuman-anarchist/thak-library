import { useEffect, useState } from "react";
import { api, fxLabel, STRUMENTI, toneApi, type Preset, type Strumento, type Target } from "../lib/library";
import { PluginVariantsDialog } from "./PluginVariants";
import { formatCombo } from "../lib/keys";
import { useStore } from "../store";
import { InstrumentIcon } from "./icons";
import { tr } from "../lib/i18n";

/** Contenitore comune: sfondo, Esc per chiudere, clic fuori per chiudere. */
export function Modal({ title, wide, onClose, children }: { title: string; wide?: boolean; onClose: () => void; children: React.ReactNode }) {
  useEffect(() => {
    const k = (e: KeyboardEvent) => {
      // con "Assegna tasto" aperta sopra, Esc chiude solo quella
      if (e.key === "Escape" && !useStore.getState().assigning) {
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener("keydown", k, true);
    return () => window.removeEventListener("keydown", k, true);
  }, [onClose]);
  return (
    <div className="modal-back" onMouseDown={onClose}>
      <div className={`modal tone${wide ? " wide" : ""}`} role="dialog" aria-label={tr(title)} onMouseDown={(e) => e.stopPropagation()}>
        <div className="modal-in">
          <div className="title ash">{tr(title)}</div>
          {children}
        </div>
      </div>
    </div>
  );
}

function StrumentoPicker({ value, onChange }: { value: Strumento; onChange: (s: Strumento) => void }) {
  return (
    <div className="chips">
      {STRUMENTI.map((s) => (
        <button key={s} type="button" className="chip" aria-pressed={value === s} onClick={() => onChange(s)}>
          <InstrumentIcon strumento={s} size={11} /> {tr(s[0].toUpperCase() + s.slice(1)).toUpperCase()}
        </button>
      ))}
    </div>
  );
}

/** Tag esistenti da attivare, più un campo per crearne uno nuovo (Invio). */
function TagPicker({ value, onChange }: { value: number[]; onChange: (t: number[]) => void }) {
  const tags = useStore((s) => s.lib.tag);
  const reload = useStore((s) => s.reload);
  return (
    <div className="chips">
      {tags.map((t) => {
        const on = value.includes(t.id);
        return (
          <button key={t.id} type="button" className="chip" aria-pressed={on} onClick={() => onChange(on ? value.filter((x) => x !== t.id) : [...value, t.id])}>
            {t.nome}
          </button>
        );
      })}
      <input
        className="tag-new"
        placeholder={tr("Nuovo tag… (Invio)")}
        onKeyDown={async (e) => {
          const nome = e.currentTarget.value.trim();
          if (e.key !== "Enter" || !nome) return;
          e.preventDefault();
          const input = e.currentTarget;
          const id = await api.tagCreate(nome);
          input.value = "";
          await reload();
          onChange([...value, id]);
        }}
      />
    </div>
  );
}

function Field({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <label className="form-row">
      <span className="title ash">{tr(label)}</span>
      {children}
    </label>
  );
}

/** "Salva tono": la catena FX della traccia selezionata in REAPER diventa un preset. */
function SaveDialog() {
  const { set, reload } = useStore();
  const [nome, setNome] = useState("");
  const [strumento, setStrumento] = useState<Strumento>("chitarra");
  const [variante, setVariante] = useState(tr("principale"));
  const [tags, setTags] = useState<number[]>([]);
  const [note, setNote] = useState("");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const close = () => set({ dialog: null });

  const save = async () => {
    setBusy(true);
    setErr(null);
    try {
      const id = await toneApi.save(nome, strumento, note, tags, variante);
      await reload();
      useStore.setState({ dialog: null, scope: { kind: "preset", strumento: null }, lastAction: { nome: tr("tono salvato: {nome}", { nome }), ms: 0 } });
      void id;
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal title="Salva tono dalla traccia selezionata" onClose={close}>
      <Field label="Nome">
        <div className="edge"><input className="field" autoFocus value={nome} onChange={(e) => setNome(e.target.value)} onKeyDown={(e) => e.key === "Enter" && nome.trim() && save()} /></div>
      </Field>
      <Field label="Strumento"><StrumentoPicker value={strumento} onChange={setStrumento} /></Field>
      <Field label="Nome della prima variante">
        <div className="edge"><input className="field" value={variante} onChange={(e) => setVariante(e.target.value)} /></div>
      </Field>
      <Field label="Tag"><TagPicker value={tags} onChange={setTags} /></Field>
      <Field label="Note">
        <div className="edge"><textarea className="field area" rows={2} value={note} onChange={(e) => setNote(e.target.value)} /></div>
      </Field>
      <p className="mono dust">{tr("Salvata in")} FXChains\Thak Library\.</p>
      {err && <p className="fault-text">{err}</p>}
      <div className="modal-actions">
        <div className="edge"><button className="btn" onClick={close}>{tr("Annulla")}</button></div>
        <div className="edge"><button className="btn primary" disabled={busy || !nome.trim()} onClick={save}>{busy ? tr("Salvataggio…") : tr("Salva tono")}</button></div>
      </div>
    </Modal>
  );
}

/** Modifica di un preset: dati, tag, copertina (clic su un FX della catena), varianti. */
function EditDialog({ pr }: { pr: Preset }) {
  const { set, run, loadPreset, lib } = useStore();
  const keymap = useStore((s) => s.keymap);
  const [nome, setNome] = useState(pr.nome);
  const [strumento, setStrumento] = useState<Strumento>(pr.strumento);
  const [note, setNote] = useState(pr.note);
  const [tags, setTags] = useState(pr.tag);
  const [selVar, setSelVar] = useState(pr.varianti[0]?.id ?? 0);
  const [editing, setEditing] = useState<number | null>(null);
  const [newVar, setNewVar] = useState("");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [confirmDel, setConfirmDel] = useState(false);
  const close = () => set({ dialog: null });
  const v = pr.varianti.find((x) => x.id === selVar) ?? pr.varianti[0];
  const cover = pr.copertina_plugin_id ?? pr.varianti[0]?.fx.find((f) => f.plugin_id != null)?.plugin_id ?? null;
  const dirty = nome !== pr.nome || strumento !== pr.strumento || note !== pr.note || tags.join() !== pr.tag.join();

  const act = async (op: () => Promise<unknown>) => {
    setErr(null);
    try {
      await op();
    } catch (e) {
      setErr(String(e));
    }
    await useStore.getState().reload();
  };
  const move = (id: number, d: -1 | 1) => {
    const ids = pr.varianti.map((x) => x.id);
    const i = ids.indexOf(id);
    if (i + d < 0 || i + d >= ids.length) return;
    [ids[i], ids[i + d]] = [ids[i + d], ids[i]];
    act(() => toneApi.variantReorder(pr.id, ids));
  };
  const addVariant = async () => {
    setBusy(true);
    await act(() => toneApi.addVariant(pr.id, newVar));
    setNewVar("");
    setBusy(false);
  };

  return (
    <Modal title="Preset di tono" wide onClose={close}>
      <div className="tone-grid">
        <div className="tone-col">
          <Field label="Nome"><div className="edge"><input className="field" value={nome} onChange={(e) => setNome(e.target.value)} /></div></Field>
          <Field label="Strumento"><StrumentoPicker value={strumento} onChange={setStrumento} /></Field>
          <Field label="Tag"><TagPicker value={tags} onChange={setTags} /></Field>
          <Field label="Note"><div className="edge"><textarea className="field area" rows={3} value={note} onChange={(e) => setNote(e.target.value)} /></div></Field>
          <div className="edge" style={{ alignSelf: "flex-start" }}>
            <button
              className="btn"
              disabled={!dirty}
              onClick={() => act(async () => { await toneApi.update(pr.id, nome, strumento, note); await toneApi.setTags(pr.id, tags); })}
            >
              {tr("Salva modifiche")}
            </button>
          </div>
        </div>
        <div className="tone-col">
          <span className="title ash">{tr("Varianti · la prima si carica di default")}</span>
          <div className="var-list">
            {pr.varianti.map((x, i) => (
              <div key={x.id} className="var-row" aria-current={x.id === v?.id} onClick={() => setSelVar(x.id)}>
                {editing === x.id ? (
                  <input
                    autoFocus
                    defaultValue={x.nome}
                    onClick={(e) => e.stopPropagation()}
                    onBlur={(e) => { setEditing(null); if (e.target.value.trim() && e.target.value !== x.nome) act(() => toneApi.variantRename(x.id, e.target.value)); }}
                    onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); if (e.key === "Escape") { e.stopPropagation(); setEditing(null); } }}
                  />
                ) : (
                  <span className="var-name" onDoubleClick={() => setEditing(x.id)} title={tr("Doppio clic per rinominare")}>{x.nome}</span>
                )}
                {(() => {
                  const k = keymap.find((m) => m.tipo === "variante" && m.ref === String(x.id))?.codice;
                  return k ? <span className="mono signal" title={tr("Tasto: {k}", { k: formatCombo(k) })}>{formatCombo(k)}</span> : null;
                })()}
                <span className="mono dust">{x.mancante ? tr("MANCANTE") : `${x.fx.length} FX`}</span>
                <button className="icon-btn" title={tr("Su")} disabled={i === 0} onClick={(e) => { e.stopPropagation(); move(x.id, -1); }}>↑</button>
                <button className="icon-btn" title={tr("Giù")} disabled={i === pr.varianti.length - 1} onClick={(e) => { e.stopPropagation(); move(x.id, 1); }}>↓</button>
                <button className="chip" onClick={(e) => { e.stopPropagation(); loadPreset(pr.id, x.id); }}>{tr("CARICA")}</button>
                <button className="chip" onClick={(e) => { e.stopPropagation(); set({ assigning: { target: { tipo: "variante", id: x.id, nome: `${pr.nome} · ${x.nome}` } } }); }}>{tr("TASTO")}</button>
                <button className="icon-btn" title={tr("Togli variante")} disabled={pr.varianti.length < 2} onClick={(e) => { e.stopPropagation(); act(() => toneApi.variantDelete(x.id)); }}>×</button>
              </div>
            ))}
          </div>
          <div className="var-add">
            <div className="edge" style={{ flex: 1 }}><input className="field" placeholder={tr("Nome della nuova variante")} value={newVar} onChange={(e) => setNewVar(e.target.value)} /></div>
            <div className="edge"><button className="btn" disabled={busy || !newVar.trim()} onClick={addVariant}>{busy ? "…" : tr("Dalla traccia selezionata")}</button></div>
          </div>
          <span className="title ash">{tr("Catena")} · {v?.nome} · {tr("clic su un FX per la copertina")}</span>
          <div className="chain-list">
            {(v?.fx ?? []).map((f, i) => {
              const p = f.plugin_id != null ? lib.plugin.find((x) => x.id === f.plugin_id) : null;
              return (
                <button
                  key={i}
                  className="chain-row"
                  aria-pressed={f.plugin_id != null && f.plugin_id === cover}
                  disabled={f.plugin_id == null}
                  title={f.plugin_id == null ? tr("Non è nell'indice: non può fare da copertina") : tr("Usa come copertina")}
                  onClick={() => act(() => toneApi.setCover(pr.id, f.plugin_id))}
                >
                  <span className="mono dust">{i + 1}</span>
                  <span className="chain-name">{p?.nome ?? fxLabel(f.chiave)}</span>
                  <span className="mono dust">{p ? `${p.marca ?? "—"} · ${p.formato}` : f.chiave.split(":")[0]}</span>
                </button>
              );
            })}
          </div>
        </div>
      </div>
      {err && <p className="fault-text">{err}</p>}
      <div className="modal-actions">
        {confirmDel ? (
          <>
            <span className="fault-text" style={{ marginRight: "auto" }}>{tr("Eliminare il preset? I file in")} FXChains\Thak Library\ {tr("si cancellano; le catene importate restano.")}</span>
            <div className="edge"><button className="btn" onClick={() => setConfirmDel(false)}>{tr("No")}</button></div>
            <div className="edge"><button className="btn danger" onClick={() => { close(); run(() => toneApi.remove(pr.id)); }}>{tr("Elimina")}</button></div>
          </>
        ) : (
          <>
            <div className="edge" style={{ marginRight: "auto" }}><button className="btn danger" onClick={() => setConfirmDel(true)}>{tr("Elimina preset")}</button></div>
            <div className="edge"><button className="btn" onClick={() => set({ assigning: { target: { tipo: "preset", id: pr.id, nome: pr.nome } } })}>{tr("Assegna tasto…")}</button></div>
            <div className="edge"><button className="btn primary" onClick={close}>{tr("Chiudi")}</button></div>
          </>
        )}
      </div>
    </Modal>
  );
}

/** Importazione delle .RfxChain già presenti in FXChains: un preset per file, il file resta dov'è. */
function ImportDialog() {
  const { set, reload } = useStore();
  const [list, setList] = useState<string[] | null>(null);
  const [sel, setSel] = useState<Set<string>>(new Set());
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => {
    toneApi.importScan().then((l) => { setList(l); setSel(new Set(l)); }).catch((e) => setErr(String(e)));
  }, []);
  const close = () => set({ dialog: null });
  const go = async () => {
    try {
      const n = await toneApi.import([...sel]);
      await reload();
      useStore.setState({ dialog: null, scope: { kind: "preset", strumento: null }, lastAction: { nome: tr("{n} catene importate", { n }), ms: 0 } });
    } catch (e) {
      setErr(String(e));
    }
  };
  return (
    <Modal title="Importa catene da FXChains" onClose={close}>
      {!list ? <p className="ash">{tr("Lettura della cartella…")}</p> : list.length === 0 ? <p className="ash">{tr("Nessuna catena nuova: sono già tutte nei preset.")}</p> : (
        <div className="import-list">
          {list.map((p) => (
            <label key={p} className="import-row">
              <input type="checkbox" checked={sel.has(p)} onChange={(e) => { const n = new Set(sel); if (e.target.checked) n.add(p); else n.delete(p); setSel(n); }} />
              <span className="mono">{p}</span>
            </label>
          ))}
        </div>
      )}
      {err && <p className="fault-text">{err}</p>}
      <div className="modal-actions">
        <div className="edge"><button className="btn" onClick={close}>{tr("Annulla")}</button></div>
        <div className="edge"><button className="btn primary" disabled={!sel.size} onClick={go}>{tr("Importa")} {sel.size || ""}</button></div>
      </div>
    </Modal>
  );
}

/** Conferma della modalità replace: la catena attuale della traccia viene tolta. */
function ReplaceDialog({ preset, variante, target }: { preset: number; variante: number | null; target: Target }) {
  const { set, loadPreset, lib } = useStore();
  const pr = lib.preset.find((x) => x.id === preset);
  const v = variante != null ? pr?.varianti.find((x) => x.id === variante) : null;
  const close = () => set({ dialog: null });
  return (
    <Modal title="Sostituisci catena" onClose={close}>
      <p>
        {target === "take" ? tr("Gli effetti del take dell'item selezionato verranno tolti e al loro posto si caricherà") : tr("Gli effetti della traccia selezionata verranno tolti e al loro posto si caricherà")} <b>{pr?.nome}{v ? ` (${v.nome})` : ""}</b>.
      </p>
      <p className="ash">{tr("Si annulla con Ctrl+Z in REAPER.")}</p>
      <div className="modal-actions">
        <div className="edge"><button className="btn" onClick={close}>{tr("Annulla")}</button></div>
        <div className="edge"><button className="btn primary" autoFocus onClick={() => loadPreset(preset, variante, "replace", true, target)}>{tr("Sostituisci")}</button></div>
      </div>
    </Modal>
  );
}

export function ToneDialogs() {
  const d = useStore((s) => s.dialog);
  const presets = useStore((s) => s.lib.preset);
  if (!d) return null;
  switch (d.kind) {
    case "salva":
      return <SaveDialog />;
    case "importa":
      return <ImportDialog />;
    case "sostituisci":
      return <ReplaceDialog preset={d.preset} variante={d.variante} target={d.target} />;
    case "varianti_plugin":
      return <PluginVariantsDialog key={d.id} pluginId={d.id} />;
    case "modifica": {
      const pr = presets.find((x) => x.id === d.id);
      return pr ? <EditDialog key={pr.id} pr={pr} /> : null;
    }
  }
}
