import type { Step } from "react-joyride";
import { lang } from "../lib/i18n";

type Modulo = "ingressi" | "scena" | "luci" | "uscite";

/** Attende un paio di fotogrammi: il pannello appena scelto deve essere nel DOM e misurato. */
const dopo = () => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r())));

/**
 * Tutorial della vista Live (console Show): la catena del rack modulo per modulo, e per ognuno
 * il pannello che si apre sotto. I passi sui pannelli scelgono il modulo da soli (`before`).
 * I testi sono in due lingue: il JSX non passa dal dizionario.
 */
export function passiShow(setMod: (m: Modulo) => void, setToni: (t: boolean) => void): Step[] {
  const apri = (m: Modulo) => () => {
    setToni(false);
    setMod(m);
    return dopo();
  };
  const en = lang() === "en";
  return [
    {
      target: "body",
      placement: "center",
      title: en ? "The Live view" : "La vista Live",
      content: en ? (
        <>
          <p>This is where what <b>plays</b> meets what <b>is seen</b>: drum hits drive the scenes, the DMX lights and the OSC messages, in sync with REAPER.</p>
          <p className="dust">One minute, one module at a time. Esc closes it whenever you like.</p>
        </>
      ) : (
        <>
          <p>Qui si collega quello che <b>suona</b> a quello che <b>si vede</b>: i colpi della batteria muovono le scene, le luci DMX e i messaggi OSC, sincronizzati con REAPER.</p>
          <p className="dust">Un minuto, un modulo alla volta. Esc chiude quando vuoi.</p>
        </>
      ),
      before: () => { setToni(false); return dopo(); },
    },
    {
      target: ".rk-chain",
      title: en ? "The chain" : "La catena",
      content: en
        ? <p>Four modules in a row, like a rack: <b>inputs → scene → lights → outputs</b>. On every hit the cables light up one after another. Click a module to open its panel below.</p>
        : <p>Quattro moduli in fila, come un rack: <b>ingressi → scena → luci → uscite</b>. A ogni colpo i cavi si accendono uno dopo l'altro. Clicca un modulo per aprire il suo pannello qui sotto.</p>,
      placement: "bottom",
    },
    {
      target: '[data-tour="ingressi"]',
      title: en ? "Inputs" : "Ingressi",
      content: en
        ? <p>REAPER's transport (play, time, BPM and beat) and a meter for every instrument sending hits.</p>
        : <p>Il trasporto di REAPER (play, tempo, BPM e battito) e un meter per ogni strumento che manda colpi.</p>,
      before: apri("ingressi"),
    },
    {
      target: ".rk-panel",
      title: en ? "Where the hits come from" : "Da dove arrivano i colpi",
      content: en ? (
        <ul>
          <li><b>REAPER project</b>: the lights tell you whether the folder, Thak Uscita and ReaStream are in place.</li>
          <li><b>+ On the selected track</b>: Thak Colpo listens to one mic for one instrument.</li>
          <li><b>+ Trained kit</b>: one mic for the whole kit; Thak Kit learns from examples.</li>
          <li><b>+ MIDI notes</b>: electronic drums or a MIDI file.</li>
          <li><b>Backing tracks</b>: analyses the selected audio item and writes the hits as notes.</li>
        </ul>
      ) : (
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
      title: en ? "Scene" : "Scena",
      content: en
        ? <p>A preview of what goes on Stage, the name of the active scene and ◀ ▶ to change it.</p>
        : <p>L'anteprima di quello che va sul Palco, il nome della scena attiva e ◀ ▶ per cambiarla.</p>,
      before: apri("scena"),
    },
    {
      target: ".rk-panel",
      title: en ? "Set list and layers" : "Scaletta e livelli",
      content: en ? (
        <ul>
          <li><b>Set list</b>: the order of the scenes; double-click one to make it active.</li>
          <li><b>Layers</b>: images, videos, colours and text; <b>reactions</b> make them move with the hits.</li>
          <li><b>+ Marker / + Region</b>: with “scenes from markers”, REAPER's playback changes the scene.</li>
        </ul>
      ) : (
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
      title: en ? "Lights" : "Luci",
      content: en
        ? <p>A lamp for every fixture showing the colour going out right now, the <b>Master</b> and the total <b>BLACKOUT</b> always at hand.</p>
        : <p>Una lampada per ogni faro con il colore che esce adesso, il <b>Master</b> e il <b>BUIO</b> totale sempre a portata di mano.</p>,
      before: apri("luci"),
    },
    {
      target: ".rk-panel",
      title: en ? "Fixtures and light cues" : "Fari e scene di luce",
      content: en ? (
        <ul>
          <li><b>Thak Show</b>: lights in cues. <b>GO</b> moves to the next one, <b>CUE HERE</b> pins it on the timeline.</li>
          <li><b>Fixtures</b>: add them and pick their model from the <b>Library</b> (Open Fixture Library too).</li>
          <li><b>Master</b>: blackout, channel test and DMX monitor to check the cabling.</li>
          <li><b>Light timeline</b>: the cues written as automation in REAPER.</li>
        </ul>
      ) : (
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
      title: en ? "Outputs" : "Uscite",
      content: en
        ? <p>A light for every output: DMX, OSC, Stage, timecode and engine. Red means something is wrong.</p>
        : <p>Una spia per ogni uscita: DMX, OSC, Palco, timecode e motore. Rossa vuol dire che qualcosa non va.</p>,
      before: apri("uscite"),
    },
    {
      target: ".rk-palco",
      title: en ? "The Stage" : "Il Palco",
      content: en
        ? <p>Opens the scenes full screen, on the monitor chosen in the <b>Stage</b> panel: it's what the audience sees.</p>
        : <p>Apre le scene a schermo intero, sul monitor scelto nel pannello <b>Palco</b>: è quello che vede il pubblico.</p>,
      before: apri("uscite"),
    },
    {
      target: ".rk-panel",
      title: en ? "Where everything goes" : "Dove va tutto",
      content: en ? (
        <ul>
          <li><b>DMX</b>: protocol and universe towards the lights.</li>
          <li><b>OSC</b>: incoming for commands, outgoing to other software with your own rules.</li>
          <li><b>Engine and safety</b>: if nothing arrives from REAPER any more, after a few seconds the lights fade to the base look.</li>
          <li><b>Timecode and MIDI</b>: LTC and MTC to sync other machines.</li>
        </ul>
      ) : (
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
      title: en ? "Rack and Tone bank" : "Rack e Banco toni",
      content: en
        ? <p><b>Tone bank</b> is the other half of live: 16 preset slots to recall with a MIDI note or a Program Change, and the live screen readable from a distance.</p>
        : <p><b>Banco toni</b> è l'altra metà del live: 16 posizioni di preset da richiamare con una nota MIDI o un Program Change, e lo schermo live leggibile da lontano.</p>,
      placement: "bottom",
    },
    {
      target: '[data-tour="reaper"]',
      title: en ? "Connection" : "Collegamento",
      content: en
        ? <p>● REAPER lit means the data is arriving. If it's off, check that REAPER is open with the bridge script running.</p>
        : <p>● REAPER acceso vuol dire che i dati arrivano. Se è spento, controlla che REAPER sia aperto con lo script ponte attivo.</p>,
      placement: "bottom-end",
    },
    {
      target: '[data-tour="tutorial"]',
      title: en ? "The book stays here" : "Il libro resta qui",
      content: en ? <p>Open it again whenever you want a refresher.</p> : <p>Riaprilo quando vuoi ripassare.</p>,
      placement: "bottom",
    },
  ];
}
