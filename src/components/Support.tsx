import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useStore } from "../store";
import { tr } from "../lib/i18n";

/** Thak Library è gratuita: un tasto apre la pagina «Sostieni» del sito nel browser. */
export function openSupport() {
  invoke("open_support").catch((e) => useStore.setState({ error: String(e) }));
}

const FIRST_USE = "thak.primoUso";
const SHOWN = "thak.sostieniMostrato";
const AFTER_MS = 30 * 24 * 3600 * 1000;

/** Un solo invito, discreto, dopo 30 giorni d'uso. Mai durante il live; poi mai più. */
export function SupportReminder() {
  const view = useStore((s) => s.view);
  const [open, setOpen] = useState(false);

  useEffect(() => {
    const now = Date.now();
    const first = Number(localStorage.getItem(FIRST_USE));
    if (!first) {
      localStorage.setItem(FIRST_USE, String(now));
      return;
    }
    if (!localStorage.getItem(SHOWN) && now - first > AFTER_MS) setOpen(true);
  }, []);

  if (!open || view === "live") return null;

  const close = () => {
    localStorage.setItem(SHOWN, String(Date.now()));
    setOpen(false);
  };

  return (
    <div className="support-note" role="dialog" aria-label={tr("Sostieni Thak Library")}>
      <p>
        <strong>{tr("Un mese con Thak Library.")}</strong> {tr("È gratuita e lo resterà. Se ti è utile, puoi offrire un contributo, della cifra che vuoi. Questo avviso non tornerà.")}
      </p>
      <div className="support-note-btns">
        <button className="btn primary" onClick={() => { openSupport(); close(); }}>{tr("Sostieni")}</button>
        <button className="btn" onClick={close}>{tr("No, grazie")}</button>
      </div>
    </div>
  );
}
