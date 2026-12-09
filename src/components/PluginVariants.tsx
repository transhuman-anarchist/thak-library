import { useEffect, useMemo, useState } from "react";
import { formatCombo } from "../lib/keys";
import { FONTE_LABEL, variantApi, type FoundPreset, type PluginVariant } from "../lib/library";
import { useStore } from "../store";
import { Modal } from "./ToneDialogs";
import { tr } from "../lib/i18n";

/**
 * Varianti di un plugin singolo (iterazione 9): lo stesso plugin con preset diversi. I preset si
 * scelgono tra quelli trovati nei file (REAPER, fabbrica, .rpl, .vstpreset) o si scrivono a mano
 * con il nome che hanno nel menu dei preset di REAPER.
 */
export function PluginVariantsDialog({ pluginId }: { pluginId: number }) {
  const { lib, keymap, set, reload, loadVariant, unassign } = useStore();
  const p = lib.plugin.find((x) => x.id === pluginId);
  const mine = lib.varianti.filter((v) => v.plugin_id === pluginId);
  const [found, setFound] = useState<FoundPreset[] | null>(null);
  const [q, setQ] = useState("");
  const [manual, setManual] = useState("");
  const [err, setErr] = useState<string | null>(null);
  const close = () => set({ dialog: null });

  useEffect(() => {
    variantApi.presets(pluginId).then(setFound).catch((e) => { setErr(String(e)); setFound([]); });
  }, [pluginId]);

  const shown = useMemo(() => {
    const s = q.trim().toLowerCase();
    return (found ?? []).filter((f) => !s || `${f.nome} ${f.gruppo ?? ""}`.toLowerCase().includes(s));
  }, [found, q]);

  const op = async (f: () => Promise<unknown>) => {
    try {
      setErr(null);
      await f();
    } catch (e) {
      setErr(String(e));
    }
    await reload();
  };
  const move = (i: number, d: number) => {
    const ids = mine.map((v) => v.id);
    const j = i + d;
    if (j < 0 || j >= ids.length) return;
    [ids[i], ids[j]] = [ids[j], ids[i]];
    op(() => variantApi.reorder(ids));
  };
  const keysOf = (v: PluginVariant) => keymap.filter((m) => m.tipo === "variante_plugin" && m.ref === String(v.id));

  if (!p) return null;
  return (
    <Modal title={`${tr("Varianti")} · ${p.nome}`} wide onClose={close}>
      <p className="ash">
        {tr("Lo stesso plugin con un preset diverso: il preset si applica subito dopo il caricamento. Clic su CARICA per la traccia selezionata, TAKE per l'item selezionato. Si annulla con un solo Ctrl+Z.")}
      </p>

      <div className="title ash">{tr("Varianti di questo plugin")}</div>
      {mine.length === 0 && <p className="dust">{tr("Nessuna variante: aggiungine una dai preset qui sotto.")}</p>}
      <div className="var-list">
        {mine.map((v, i) => (
          <div key={v.id} className="var-row pv-row">
            <input
              className="var-name"
              defaultValue={v.nome}
              aria-label={tr("Nome della variante")}
              onBlur={(e) => e.target.value.trim() !== v.nome && op(() => variantApi.rename(v.id, e.target.value))}
              onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
            />
            <span className="mono dust pv-src" title={v.preset}>{tr(FONTE_LABEL[v.fonte])}</span>
            {keysOf(v).map((m) => (
              <button key={m.codice} className="chip" title={tr("Togli il tasto")} onClick={() => unassign(m.codice)}>{formatCombo(m.codice)} ×</button>
            ))}
            <button className="chip" disabled={i === 0} onClick={() => move(i, -1)} aria-label={tr("Su")}>↑</button>
            <button className="chip" disabled={i === mine.length - 1} onClick={() => move(i, 1)} aria-label={tr("Giù")}>↓</button>
            <button className="chip" onClick={() => loadVariant(v.id, "track")}>{tr("CARICA")}</button>
            <button className="chip" onClick={() => loadVariant(v.id, "take")}>TAKE</button>
            <button className="chip" onClick={() => set({ assigning: { target: { tipo: "variante_plugin", id: v.id, nome: `${p.nome} · ${v.nome}` } } })}>{tr("TASTO…")}</button>
            <button className="chip" onClick={() => useStore.setState({ midiAssigning: { tipo: "variante_plugin", id: v.id, nome: `${p.nome} · ${v.nome}` } })}>MIDI…</button>
            <button className="chip" title={tr("Elimina la variante")} onClick={() => op(() => variantApi.remove(v.id))}>×</button>
          </div>
        ))}
      </div>

      <div className="title ash">{tr("Preset trovati")} {found ? <span className="mono dust">· {found.length}</span> : null}</div>
      <div className="edge"><input className="field" placeholder={tr("Filtra i preset")} value={q} onChange={(e) => setQ(e.target.value)} /></div>
      <div className="import-list pv-found">
        {found === null && <p className="dust">{tr("Lettura dei preset…")}</p>}
        {found && found.length === 0 && (
          <p className="dust">
            {tr("Nessun preset nei file di REAPER per questo plugin. Puoi scrivere a mano il nome di un preset come appare nel menu dei preset di REAPER.")}
          </p>
        )}
        {shown.map((f) => {
          const taken = mine.some((v) => v.preset === f.preset);
          return (
            <div key={`${f.fonte}|${f.preset}`} className="import-row pv-found-row">
              <span className="pv-name">{f.nome}</span>
              <span className="mono dust">{tr(FONTE_LABEL[f.fonte])}{f.gruppo ? ` · ${f.gruppo}` : ""}</span>
              <button className="chip" disabled={taken} onClick={() => op(() => variantApi.add(pluginId, f.nome, f.preset, f.fonte))}>
                {taken ? tr("GIÀ VARIANTE") : tr("+ AGGIUNGI")}
              </button>
            </div>
          );
        })}
      </div>

      <div className="form-row">
        <span className="title ash">{tr("Preset a mano")}</span>
        <div className="pv-manual">
        <div className="edge" style={{ flex: 1 }}>
          <input
            className="field"
            placeholder={tr("Nome come nel menu dei preset di REAPER, o percorso di un .vstpreset")}
            value={manual}
            onChange={(e) => setManual(e.target.value)}
          />
        </div>
        <div className="edge">
          <button
            className="btn"
            disabled={!manual.trim()}
            onClick={() => {
              const preset = manual.trim();
              const nome = preset.replace(/^.*[\\/]/, "").replace(/\.vstpreset$/i, "");
              op(() => variantApi.add(pluginId, nome, preset, preset.toLowerCase().endsWith(".vstpreset") ? "vstpreset" : "manuale")).then(() => setManual(""));
            }}
          >
            {tr("Aggiungi")}
          </button>
        </div>
        </div>
      </div>
      {err && <p className="fault-text">{err}</p>}
      <div className="modal-actions">
        <div className="edge"><button className="btn primary" onClick={close}>{tr("Chiudi")}</button></div>
      </div>
    </Modal>
  );
}
