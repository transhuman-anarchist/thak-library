import { useEffect, useRef, useState } from "react";
import { remoteApi, type RemoteInfo } from "../lib/remote";
import { useStore } from "../store";
import { Modal } from "./ToneDialogs";
import { lang, tr } from "../lib/i18n";

const fmt = (ms: number) => new Date(ms).toLocaleString(lang() === "it" ? "it-IT" : "en-GB", { day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit" });

/**
 * Telecomando, versione snella (03/12/2026): solo l'hotspot del PC, che ha l'indirizzo fisso
 * 192.168.137.1, così il telefono si abbina una volta e l'app installata lo ritrova sempre.
 * Aprire la finestra accende tutto (server e hotspot, anche ai prossimi avvii) e mostra i due QR
 * affiancati: quello della rete e quello del telecomando. Porta,
 * dispositivi e spegnimento stanno sotto «Avanzate».
 */
export function RemoteDialog() {
  const open = useStore((s) => s.remoteOpen);
  if (!open) return null;
  return <RemoteBody onClose={() => useStore.setState({ remoteOpen: false })} />;
}

function RemoteBody({ onClose }: { onClose: () => void }) {
  const [info, setInfo] = useState<RemoteInfo | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [spento, setSpento] = useState(false);
  const [nuovo, setNuovo] = useState(false);
  const [port, setPort] = useState("");
  const avviato = useRef(false);

  const load = () =>
    remoteApi.info().then((i) => {
      setInfo(i);
      setPort((p) => p || String(i.porta));
      return i;
    });

  const accendi = async (i: RemoteInfo) => {
    setErr(null);
    setBusy(true);
    try {
      if (!i.attivo) await remoteApi.set(true);
      if (!i.hotspot_auto || !i.hotspot.attivo) await remoteApi.hotspotAuto(true);
      setSpento(false);
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(false);
      load().catch(() => {});
    }
  };

  useEffect(() => {
    load()
      .then((i) => {
        if (avviato.current) return;
        avviato.current = true;
        accendi(i);
      })
      .catch((e) => setErr(String(e)));
    // i telefoni che entrano nella rete e quelli abbinati compaiono da soli
    const t = setInterval(() => load().catch(() => {}), 2000);
    return () => clearInterval(t);
  }, []);

  const spegni = async () => {
    setErr(null);
    setBusy(true);
    try {
      await remoteApi.hotspotAuto(false);
      await remoteApi.hotspot(false);
      await remoteApi.set(false);
      setSpento(true);
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(false);
      load().catch(() => {});
    }
  };

  const cambiaPorta = async () => {
    const p = Number(port);
    if (!(p >= 1024 && p <= 65534)) {
      setErr(tr("La porta va da 1024 a 65534 (quella dopo serve all'HTTPS)."));
      return;
    }
    setErr(null);
    try {
      setInfo(await remoteApi.set(true, p));
    } catch (e) {
      setErr(String(e));
    }
  };

  const pronto = !!info?.attivo && !!info.hotspot.attivo;
  const abbinati = info?.dispositivi ?? [];
  const mostraQr = pronto && (abbinati.length === 0 || nuovo);

  return (
    <Modal title="Telecomando" onClose={onClose}>
      {spento ? (
        <>
          <p className="ash">{tr("Telecomando e hotspot spenti, anche ai prossimi avvii.")}</p>
          <div className="rm-row">
            <div className="edge">
              <button className="btn primary" disabled={busy || !info} onClick={() => info && accendi(info)}>{tr("Riaccendi")}</button>
            </div>
          </div>
        </>
      ) : !pronto || !info ? (
        <p className="ash">{busy || !info ? tr("Accendo il telecomando e l'hotspot del PC…") : tr("Il telecomando non è acceso.")}</p>
      ) : mostraQr ? (
        <>
          <div className="rm-due">
            <div className="rm-passo">
              <div className="rm-big">1 · {tr("Entra nella rete")}</div>
              {info.qr_wifi ? <div className="rm-qr" dangerouslySetInnerHTML={{ __html: info.qr_wifi }} /> : null}
              <p className="dust mono">{tr("RETE")} {info.hotspot.ssid}<br />PASSWORD {info.hotspot.password}</p>
              <p className="mono">{(info.hotspot.client ?? 0) > 0 ? `${info.hotspot.client} ${tr("COLLEGATI")} ✓` : tr("NESSUNO COLLEGATO")}</p>
            </div>
            <div className="rm-passo">
              <div className="rm-big">2 · {tr("Apri il telecomando")}</div>
              <div className="rm-qr" dangerouslySetInnerHTML={{ __html: info.qr_hotspot ?? "" }} />
              <p className="dust mono">{info.url_hotspot?.split("#")[0]}<br />{tr("CODICE")} {info.codice}</p>
            </div>
          </div>
          <p className="ash">
            {tr("Il secondo QR funziona solo dopo che il telefono è entrato nella rete del primo. Se il browser avvisa che il collegamento non è privato, tocca «Avanzate» e poi «Procedi»: è il certificato del PC.")}
          </p>
          {abbinati.length > 0 && (
            <div className="rm-row">
              <button className="chip" onClick={() => setNuovo(false)}>{tr("Annulla")}</button>
            </div>
          )}
        </>
      ) : (
        <>
          <div className="rm-big">{tr("Pronto: apri Thak sul telefono")}</div>
          <p className="ash">
            {abbinati.length === 1 ? tr("Abbinato: {n}.", { n: abbinati[0].nome }) : tr("{n} telefoni abbinati.", { n: abbinati.length })} {tr("Il telefono deve essere nella rete")}{" "}
            <b>{info.hotspot.ssid}</b> ({tr("{n} collegati adesso", { n: info.hotspot.client ?? 0 })}).
          </p>
          <div className="rm-row">
            <div className="edge">
              <button className="btn" onClick={() => { setNuovo(true); }}>{tr("Abbina un altro telefono")}</button>
            </div>
          </div>
        </>
      )}

      {(err || info?.errore) && <p className="fault-text">{err ?? info?.errore}</p>}

      <details className="rm-adv">
        <summary className="title ash">{tr("Avanzate")}</summary>
        <div className="form-row">
          <span className="title ash">{tr("Porta")}</span>
          <div className="rm-row">
            <div className="edge" style={{ width: 110 }}>
              <input className="field" inputMode="numeric" value={port} onChange={(e) => setPort(e.target.value.replace(/\D/g, ""))} />
            </div>
            <button className="chip" disabled={!info || String(info.porta) === port} onClick={cambiaPorta}>{tr("Applica")}</button>
            <span className="dust">{tr("Se Windows chiede il permesso del firewall, concedilo anche per le reti pubbliche.")}</span>
          </div>
        </div>
        <div className="title ash">{tr("Dispositivi abbinati")}</div>
        {abbinati.length === 0 && <p className="dust">{tr("Nessuno.")}</p>}
        {abbinati.map((d) => (
          <div key={d.id} className="kb-line">
            <span style={{ flex: 1 }}>{d.nome}</span>
            <span className="mono dust">{tr("ABBINATO")} {fmt(d.creato_il)}{d.visto_il ? ` · ${tr("VISTO")} ${fmt(d.visto_il)}` : ""}</span>
            <button className="chip" onClick={() => remoteApi.revoke(d.id).then(load).catch((e) => setErr(String(e)))}>{tr("Revoca")}</button>
          </div>
        ))}
        {!spento && (
          <div className="rm-row">
            <button className="chip" disabled={busy} onClick={spegni}>{tr("Spegni telecomando e hotspot")}</button>
          </div>
        )}
      </details>

      <div className="modal-actions">
        <div className="edge"><button className="btn" onClick={onClose}>{tr("Chiudi")}</button></div>
      </div>
    </Modal>
  );
}
