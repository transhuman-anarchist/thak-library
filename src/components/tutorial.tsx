import type { Step } from "react-joyride";

type Modulo = "ingressi" | "scena" | "luci" | "uscite";

/** Attende un paio di fotogrammi: il pannello appena scelto deve essere nel DOM e misurato. */
const dopo = () => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r())));

/**
 * Tutorial della vista Live (console Show): la catena del rack modulo per modulo, e per ognuno
 * il pannello che si apre sotto. I passi sui pannelli scelgono il modulo da soli (`before`).
 */
export function passiShow(setMod: (m: Modulo) => void, setToni: (t: boolean) => void): Step[] {
  const apri = (m: Modulo) => () => {
    setToni(false);
    setMod(m);
    return dopo();
  };
  return [
    {
      target: "body",
      placement: "center",
      title: "La vista Live",
      content: (
        <>
          <p>Qui si collega quello che <b>suona</b> a quello che <b>si vede</b>: i colpi della batteria muovono le scene, le luci DMX e i messaggi OSC, sincronizzati con REAPER.</p>
          <p className="dust">Un minuto, un modulo alla volta. Esc chiude quando vuoi.</p>
        </>
      ),
      before: () => { setToni(false); return dopo(); },
    },
    {
      target: ".rk-chain",
      title: "La catena",
      content: <p>Quattro moduli in fila, come un rack: <b>ingressi → scena → luci → uscite</b>. A ogni colpo i cavi si accendono uno dopo l'altro. Clicca un modulo per aprire il suo pannello qui sotto.</p>,
      placement: "bottom",
    },
    {
      target: '[data-tour="ingressi"]',
      title: "Ingressi",
      content: <p>Il trasporto di REAPER (play, tempo, BPM e battito) e un meter per ogni strumento che manda colpi.</p>,
      before: apri("ingressi"),
    },
    {
      target: ".rk-panel",
      title: "Da dove arrivano i colpi",
      content: (
        <ul>
          <li><b>Progetto REAPER</b>: le spie dicono se cartella, Thak Uscita e ReaStream sono a posto.</li>
          <li><b>+ Sulla traccia selezionata</b>: Thak Colpo ascolta un microfono per uno strumento.</li>
          <li><b>+ Kit allenato</b>: un microfono per tutta la batteria; Thak Kit impara dagli esempi.</li>
          <li><b>+ Note MIDI</b>: batteria elettronica o file MIDI.</li>
          <li><b>Basi</b>: analizza l'item audio selezionato e scrive i colpi come note.</li>
        </ul>
      ),
      placement: "top",
      before: apri("ingressi"),
    },
    {
      target: '[data-tour="scena"]',
      title: "Scena",
      content: <p>L'anteprima di quello che va sul Palco, il nome della scena attiva e ◀ ▶ per cambiarla.</p>,
      before: apri("scena"),
    },
    {
      target: ".rk-panel",
      title: "Scaletta e livelli",
      content: (
        <ul>
          <li><b>Scaletta</b>: l'ordine delle scene; doppio clic ne attiva una.</li>
          <li><b>Livelli</b>: immagini, video, colori e testi; le <b>reazioni</b> li fanno muovere coi colpi.</li>
          <li><b>+ Marker / + Regione</b>: con «scene dai marker» è la riproduzione di REAPER a cambiare scena.</li>
        </ul>
      ),
      placement: "top",
      before: apri("scena"),
    },
    {
      target: '[data-tour="luci"]',
      title: "Luci",
      content: <p>Una lampada per ogni faro con il colore che esce adesso, il <b>Master</b> e il <b>BUIO</b> totale sempre a portata di mano.</p>,
      before: apri("luci"),
    },
    {
      target: ".rk-panel",
      title: "Fari e scene di luce",
      content: (
        <ul>
          <li><b>Thak Show</b>: le luci a scene. <b>GO</b> passa alla successiva, <b>CUE QUI</b> la fissa sulla timeline.</li>
          <li><b>Fari</b>: aggiungili e scegline il modello dalla <b>Libreria</b> (anche da Open Fixture Library).</li>
          <li><b>Master</b>: buio, prova canali e monitor DMX per controllare i cavi.</li>
          <li><b>Timeline delle luci</b>: i cue scritti come automazione in REAPER.</li>
        </ul>
      ),
      placement: "top",
      before: apri("luci"),
    },
    {
      target: '[data-tour="uscite"]',
      title: "Uscite",
      content: <p>Una spia per ogni uscita: DMX, OSC, Palco, timecode e motore. Rossa vuol dire che qualcosa non va.</p>,
      before: apri("uscite"),
    },
    {
      target: ".rk-palco",
      title: "Il Palco",
      content: <p>Apre le scene a schermo intero, sul monitor scelto nel pannello <b>Palco</b>: è quello che vede il pubblico.</p>,
      before: apri("uscite"),
    },
    {
      target: ".rk-panel",
      title: "Dove va tutto",
      content: (
        <ul>
          <li><b>DMX</b>: protocollo e universo verso le luci.</li>
          <li><b>OSC</b>: in entrata per i comandi, in uscita verso altri programmi con le tue regole.</li>
          <li><b>Motore e sicurezza</b>: se da REAPER non arriva più niente, dopo qualche secondo le luci sfumano sull'aspetto base.</li>
          <li><b>Timecode e MIDI</b>: LTC e MTC per sincronizzare altre macchine.</li>
        </ul>
      ),
      placement: "top",
      before: apri("uscite"),
    },
    {
      target: '[data-tour="modo"]',
      title: "Rack e Banco toni",
      content: <p><b>Banco toni</b> è l'altra metà del live: 16 posizioni di preset da richiamare con una nota MIDI o un Program Change, e lo schermo live leggibile da lontano.</p>,
      placement: "bottom",
    },
    {
      target: '[data-tour="reaper"]',
      title: "Collegamento",
      content: <p>● REAPER acceso vuol dire che i dati arrivano. Se è spento, controlla che REAPER sia aperto con lo script ponte attivo.</p>,
      placement: "bottom-end",
    },
    {
      target: '[data-tour="tutorial"]',
      title: "Il libro resta qui",
      content: <p>Riaprilo quando vuoi ripassare.</p>,
      placement: "bottom",
    },
  ];
}
