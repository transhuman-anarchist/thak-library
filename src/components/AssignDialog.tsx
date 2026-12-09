import { useEffect } from "react";
import { comboFromEvent, formatCombo, mappingLabel } from "../lib/keys";
import { conflictsOf, useStore } from "../store";
import { tr } from "../lib/i18n";

/**
 * Assegnazione di un tasto (descrizione §6.3): attende la pressione della combinazione, poi,
 * se la combinazione è già usata in REAPER o da un'altra mappatura, mostra chi la usa e chiede
 * conferma. Esc annulla.
 */
export function AssignDialog() {
  const a = useStore((s) => s.assigning);
  const shortcuts = useStore((s) => s.shortcuts);
  const keymap = useStore((s) => s.keymap);
  const lib = useStore((s) => s.lib);
  const { set, requestAssign, assign } = useStore.getState();

  useEffect(() => {
    if (!a) return;
    const onKey = (e: KeyboardEvent) => {
      // fase di cattura: i tasti non arrivano al resto dell'app mentre la finestra è aperta
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape" && !e.ctrlKey && !e.altKey && !e.shiftKey) return set({ assigning: null });
      if (a.codice) {
        if (e.key === "Enter") assign(a.codice, a.target);
        return;
      }
      const c = comboFromEvent(e);
      if (c) requestAssign(c, a.target);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [a, set, requestAssign, assign]);

  if (!a) return null;
  const c = a.codice ? conflictsOf({ shortcuts, keymap }, a.codice, a.target) : null;
  const mineName = (m: NonNullable<NonNullable<typeof c>["mine"]>) => mappingLabel(m, lib);

  return (
    <div className="modal-back" onMouseDown={() => set({ assigning: null })}>
      <div className="modal" role="dialog" aria-label={tr("Assegna tasto")} onMouseDown={(e) => e.stopPropagation()}>
        <div className="modal-in">
          <div className="title ash">{tr("Assegna tasto")}</div>
          <div className="modal-target">
            {a.target.tipo === "azione" && <span className="mono dust">{tr("AZIONE")} · </span>}
            {(a.target.tipo === "preset" || a.target.tipo === "variante") && <span className="mono dust">{tr("TONO")} · </span>}
            {a.target.nome}
          </div>
          {!a.codice ? (
            <>
              <div className="capture mono">{tr("PREMI LA COMBINAZIONE")}</div>
              <p className="ash">{tr("Ctrl, Alt e Shift si possono combinare. Esc annulla.")}</p>
            </>
          ) : (
            <>
              <div className="capture mono warn">{formatCombo(a.codice)}</div>
              {c!.reaper.length > 0 && (
                <div className="conflict">
                  <div className="title warn">{tr("Già usato in REAPER")}</div>
                  <ul>
                    {c!.reaper.map((r) => (
                      <li key={r.command}>
                        {r.name} <span className="mono dust">{r.command}</span>
                      </li>
                    ))}
                  </ul>
                  <p className="ash">{tr("Con REAPER davanti, sostituisce questa azione.")}</p>
                </div>
              )}
              {c!.mine && (
                <div className="conflict">
                  <div className="title warn">{tr("Già assegnato in Thak Library")}</div>
                  <p>
                    {mineName(c!.mine)} <span className="ash">· {tr("verrà sostituito.")}</span>
                  </p>
                </div>
              )}
              <div className="modal-actions">
                <div className="edge"><button className="btn" onClick={() => set({ assigning: null })}>{tr("Annulla")}</button></div>
                <div className="edge"><button className="btn primary" autoFocus onClick={() => assign(a.codice!, a.target)}>{tr("Assegna comunque")}</button></div>
              </div>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
