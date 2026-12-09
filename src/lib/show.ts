import { invoke } from "@tauri-apps/api/core";
import type { FxNome } from "./jsfx";
import type { Analisi } from "./base";
import { tr } from "./i18n";

/**
 * Console live (iterazione 21): tipi speculari a `src-tauri/src/show`, comandi e il motore delle
 * reazioni delle grafiche (puro, provato in `show.test.ts`).
 */

/** Strumenti di Thak Colpo, nell'ordine del backend (`proto::SOURCES`). */
export const SORGENTI_COLPO = ["rullante", "cassa", "charleston", "tom", "piatti", "percussioni", "voce", "altro"] as const;
export type SorgenteColpo = (typeof SORGENTI_COLPO)[number];
export type Sorgente = SorgenteColpo | "qualsiasi" | "battito" | "misura" | "scena";

export const SORGENTI: { id: Sorgente; nome: string }[] = [
  ...SORGENTI_COLPO.map((s) => ({ id: s, nome: s[0].toUpperCase() + s.slice(1) })),
  { id: "qualsiasi", nome: "Qualsiasi colpo" },
  { id: "battito", nome: "Battito del progetto" },
  { id: "misura", nome: "Inizio della misura" },
  { id: "scena", nome: "Entrata nella scena" },
];

export type Effetto =
  | "lampo" | "colore" | "buio" | "zoom" | "scossa" | "ruota" | "inverti" | "glitch" | "rgb" | "sfoca"
  | "strobo" | "appari" | "sparisci" | "avanti" | "casuale";

export const EFFETTI: { id: Effetto; nome: string; aiuto: string }[] = [
  { id: "lampo", nome: "Lampo", aiuto: "schiarisce verso il bianco e torna" },
  { id: "colore", nome: "Colore", aiuto: "tinge del colore del livello" },
  { id: "buio", nome: "Buio", aiuto: "scurisce e torna" },
  { id: "zoom", nome: "Zoom", aiuto: "spinta in avanti" },
  { id: "scossa", nome: "Scossa", aiuto: "scuote l'immagine" },
  { id: "ruota", nome: "Rotazione", aiuto: "piccola rotazione" },
  { id: "inverti", nome: "Negativo", aiuto: "inverte i colori" },
  { id: "glitch", nome: "Glitch", aiuto: "strisce spostate" },
  { id: "rgb", nome: "RGB separato", aiuto: "aberrazione cromatica" },
  { id: "sfoca", nome: "Sfocatura", aiuto: "sfoca e torna nitido" },
  { id: "strobo", nome: "Strobo", aiuto: "lampeggia per la durata" },
  { id: "appari", nome: "Appari", aiuto: "il livello si vede solo dopo il colpo" },
  { id: "sparisci", nome: "Sparisci", aiuto: "il livello sparisce al colpo" },
  { id: "avanti", nome: "Immagine successiva", aiuto: "passa al media dopo" },
  { id: "casuale", nome: "Immagine a caso", aiuto: "salta a un media a caso" },
];

export interface Reazione {
  id: string;
  sorgente: Sorgente;
  effetto: Effetto;
  /** 0..1 */
  quantita: number;
  /** ms */
  durata: number;
  /** ogni quanti colpi validi */
  ogni: number;
  /** forza minima 1..127 */
  forzaMin: number;
  /** la forza del colpo scala l'effetto */
  forzaConta: boolean;
}

export type Fusione = "normale" | "somma" | "schermo" | "moltiplica";

export interface Livello {
  id: string;
  nome: string;
  tipo: "media" | "colore" | "testo";
  /** nomi dei file nella cartella dello show */
  media: string[];
  colore: string;
  /** per i livelli di testo; {scena} = nome della scena */
  testo: string;
  fusione: Fusione;
  /** 0..1 */
  opacita: number;
  adatta: "riempi" | "contieni";
  visibile: boolean;
  reazioni: Reazione[];
}

export interface Scena {
  id: string;
  nome: string;
  /** nome del marker o della regione di REAPER che la attiva (vuoto = il nome) */
  segnale: string;
  sfondo: string;
  /** dissolvenza d'entrata, ms */
  dissolvenza: number;
  livelli: Livello[];
}

export interface ShowDoc {
  scene: Scena[];
}

export interface OscRegola {
  evento: string;
  indirizzo: string;
  valore: string;
}

export interface OscTarget {
  nome: string;
  host: string;
  porta: number;
  attivo: boolean;
  standard: boolean;
  regole: OscRegola[];
}

export interface DmxOutput {
  protocollo: "spento" | "artnet" | "sacn" | "enttec";
  ip: string;
  porta: string;
  universo_base: number;
  frequenza: number;
  universi_sempre: number;
  sicurezza: Sicurezza;
}
/** Cosa fanno le luci se REAPER smette di mandare dati (vedi dmx.rs). */
export interface Sicurezza {
  modo: "tieni" | "base" | "buio";
  attesa_ms: number;
  dissolvenza_ms: number;
  /** aspetto base: valori per universo, catturati dalla console */
  base: number[][];
}

export interface ShowConfig {
  dmx: DmxOutput;
  osc: OscTarget[];
  osc_in: number | null;
  porta: number;
  ident: string;
  scene_da_marker: boolean;
  palco_monitor: number | null;
  /** Palco nel motore (non si interrompe mai) invece che nell'app */
  palco_nel_motore: boolean;
  /** se l'app cade, il motore la riapre */
  riapri_app: boolean;
}
/** Il motore dello show (processo a parte) visto dall'app. */
export interface MotoreInfo {
  collegato: boolean;
  errore?: string;
  versione?: string;
  avviato_s?: number;
  app?: boolean;
  riavvii_app?: number;
  palco?: boolean;
  pid?: number;
}

export interface Trasporto {
  play: number;
  ms: number;
  bpm: number;
  beat: number;
  ts_num: number;
}

export interface ShowStato {
  collegato: boolean;
  pacchetti: number;
  ultimo_pacchetto_ms: number | null;
  /** salute del collegamento con REAPER, ultimi 10 s */
  pacchetti_al_secondo?: number;
  buco_max_ms?: number | null;
  ascolto_errore: string | null;
  trasporto: Trasporto;
  colpi: { nome: string; conteggio: number; forza: number; fa_ms: number | null }[];
  marker: { pos: number; end: number; nome: string; regione: boolean }[];
  scena: string | null;
  dmx: { protocollo: string; errore: string | null; inviati: number; buio: boolean; prova: number | null; usati: boolean[]; sicurezza?: number; silenzio_ms?: number | null };
  osc_errore: string | null;
  osc_in_errore: string | null;
  /** finestra Palco visibile */
  palco?: boolean;
  motore?: MotoreInfo;
}

export interface ShowInfo {
  config: ShowConfig;
  scene: string;
  stato: ShowStato;
  media_dir: string;
  jsfx: boolean;
}

export interface ReaperShowStatus {
  uscita_guid?: string;
  audio: boolean;
  cartella: boolean;
  uscita: boolean;
  reastream: boolean;
  colpi: { guid: string; nome: string; strumento: string }[];
  luci: { guid: string; nome: string; universo: number; indirizzo: number; canali: number; tipo: "luce" | "canali" }[];
  timecode?: TimecodeTraccia;
}

/** Traccia Timecode: uscita hardware audio (LTC, primo canale; -1 = nessuna) e MIDI (MTC e note). */
export interface TimecodeTraccia {
  guid: string;
  fx: boolean;
  audio: number;
  stereo: boolean;
  audio_nome?: string;
  midi: number;
  midi_nome?: string;
}

/** Uscite di REAPER (`show_devices` del ponte). */
export interface UsciteReaper {
  audio: { indice: number; nome: string }[];
  midi: { indice: number; nome: string }[];
}

/** Valori dei JSFX Thak di una traccia (`show_values` del ponte). */
export interface FxValori {
  guid: string;
  nome: string;
  fx: FxNome;
  valori: number[];
  /** Parametri con un'automazione in REAPER (dal ponte 0.20.0): li muove la timeline. */
  auto?: number[];
  /** Thak Luce dalla libreria (ponte 0.21.0): scheda JSON salvata nella traccia (marca, modello, modo, nomi). */
  scheda?: string;
  acceso: boolean;
  aperto: boolean;
}

export interface Monitor {
  indice: number;
  nome: string;
  larghezza: number;
  altezza: number;
  principale: boolean;
}

export const showApi = {
  info: () => invoke<ShowInfo>("show_info"),
  status: () => invoke<ShowStato>("show_status"),
  setConfig: (config: ShowConfig) => invoke<void>("show_config_set", { config }),
  saveScene: (doc: ShowDoc) => invoke<void>("show_scene_save", { json: JSON.stringify(doc) }),
  selectScene: (id: string) => invoke<boolean>("show_scene_select", { id }),
  stepScene: (delta: number) => invoke<boolean>("show_scene_step", { delta }),
  testHit: (src: number, forza?: number) => invoke<void>("show_test_hit", { src, forza }),
  dmxSnapshot: () => invoke<number[][]>("show_dmx_snapshot"),
  buio: (on: boolean) => invoke<void>("show_dmx_buio", { on }),
  prova: (valore: number | null) => invoke<void>("show_dmx_prova", { valore }),
  serialPorts: () => invoke<string[]>("show_serial_ports"),
  importMedia: (paths: string[]) => invoke<string[]>("show_media_import", { paths }),
  mediaList: () => invoke<string[]>("show_media_list"),
  reaper: <T = unknown>(cmd: string, args?: Record<string, unknown>) => invoke<T>("show_reaper", { cmd, args }),
  monitors: () => invoke<Monitor[]>("show_monitors"),
  openStage: (monitor?: number | null) => invoke<void>("show_stage_open", { monitor }),
  closeStage: () => invoke<void>("show_stage_close"),
  restartMotore: () => invoke<void>("show_motore_riavvia"),
  fariGet: () => invoke<string>("show_fari_get"),
  fariSave: (json: string) => invoke<void>("show_fari_save", { json }),
  readJson: (path: string) => invoke<string>("show_read_json", { path }),
  /** Analisi offline di una base (fase 5): tempi dall'inizio del file. */
  analizza: (percorso: string, da: number, durata: number, sens: number[]) => invoke<Analisi>("show_analizza", { percorso, da, durata, sens }),
};

/** Profili di Thak Luce, nell'ordine del cursore "Tipo". */
export const PROFILI_LUCE = [
  "Dimmer", "RGB", "RGBW", "RGBA", "RGBWA", "RGBWA+UV", "Dimmer+RGB", "Dimmer+RGBW", "RGB+Dimmer",
  "Dimmer+RGB+Strobo", "Dimmer+Strobo+RGB", "Dimmer+RGBWA+UV", "Dimmer+RGBW+Strobo",
];
/** Reazioni ed effetti di Thak Luce, nell'ordine dei suoi cursori. */
export const LUCE_REAGISCE = ["Nessuno", "Rullante", "Cassa", "Charleston", "Tom", "Piatti", "Percussioni", "Voce", "Altro", "Qualsiasi colpo", "Battito del progetto", "Inizio della misura", "Note MIDI della traccia"];
export const LUCE_EFFETTI = ["Lampo", "Lampo colorato", "Buio", "Strobo", "Passo di colore", "Segui il suono", "Accendi e spegni", "Rincorsa"];

// ------------------------------------------------------------------ documento delle scene

export const uid = () => Math.random().toString(36).slice(2, 10);

export function nuovaReazione(p: Partial<Reazione> = {}): Reazione {
  return { id: uid(), sorgente: "rullante", effetto: "lampo", quantita: 0.8, durata: 220, ogni: 1, forzaMin: 1, forzaConta: true, ...p };
}

export function nuovoLivello(tipo: Livello["tipo"], p: Partial<Livello> = {}): Livello {
  return {
    id: uid(),
    nome: tr(tipo === "media" ? "Immagini" : tipo === "colore" ? "Colore" : "Testo"),
    tipo,
    media: [],
    colore: tipo === "colore" ? "#e3122d" : "#ffffff",
    testo: "{scena}",
    fusione: tipo === "colore" ? "somma" : "normale",
    opacita: 1,
    adatta: "riempi",
    visibile: true,
    reazioni: tipo === "colore" ? [nuovaReazione({ effetto: "appari", quantita: 1 })] : [nuovaReazione()],
    ...p,
  };
}

export function nuovaScena(nome: string): Scena {
  return { id: uid(), nome, segnale: "", sfondo: "#000000", dissolvenza: 300, livelli: [] };
}

/** Documento letto dal DB, completato con i valori mancanti (documenti di versioni precedenti). */
export function parseDoc(json: string): ShowDoc {
  let raw: { scene?: Partial<Scena>[] } = {};
  try {
    raw = JSON.parse(json) ?? {};
  } catch {
    raw = {};
  }
  return {
    scene: (raw.scene ?? []).map((s) => ({
      ...nuovaScena(s.nome ?? "Scena"),
      ...s,
      livelli: (s.livelli ?? []).map((l) => ({
        ...nuovoLivello(l.tipo ?? "media"),
        ...l,
        reazioni: (l.reazioni ?? []).map((r) => nuovaReazione(r)),
      })),
    })) as Scena[],
  };
}

// ------------------------------------------------------------------ motore delle reazioni

/** Parametri di disegno di un livello in un istante. */
export interface Resa {
  opacita: number;
  lampo: number;
  colore: number;
  buio: number;
  zoom: number;
  scossa: [number, number];
  ruota: number;
  inverti: number;
  glitch: number;
  rgb: number;
  sfoca: number;
  media: number;
}

interface Inviluppo {
  inizio: number;
  durata: number;
  ampiezza: number;
}

interface StatoLivello {
  inv: Map<string, Inviluppo>;
  contatori: Map<string, number>;
  media: number;
}

/** Curva di discesa: rapida all'inizio, coda morbida (come Thak Luce). */
export function discesa(p: number) {
  if (p < 0 || p >= 1) return 0;
  return (1 - p) * (1 - p);
}

const corrisponde = (r: Reazione, sorgente: Sorgente) =>
  r.sorgente === sorgente || (r.sorgente === "qualsiasi" && (SORGENTI_COLPO as readonly string[]).includes(sorgente));

/**
 * Stato delle reazioni di tutti i livelli. Gli eventi (`evento`) fanno partire gli inviluppi;
 * `resa` dà i parametri di disegno a un istante. Il tempo è in ms (performance.now()).
 */
export class Motore {
  private stati = new Map<string, StatoLivello>();

  private stato(id: string) {
    let s = this.stati.get(id);
    if (!s) {
      s = { inv: new Map(), contatori: new Map(), media: 0 };
      this.stati.set(id, s);
    }
    return s;
  }

  /** Un evento per una scena: colpo (con forza), battito, misura o entrata nella scena. */
  evento(scena: Scena, sorgente: Sorgente, forza: number, ora: number, caso: () => number = Math.random) {
    for (const l of scena.livelli) {
      const s = this.stato(l.id);
      for (const r of l.reazioni) {
        if (!corrisponde(r, sorgente) || forza < r.forzaMin) continue;
        const n = (s.contatori.get(r.id) ?? 0) + 1;
        if (n < Math.max(1, r.ogni)) {
          s.contatori.set(r.id, n);
          continue;
        }
        s.contatori.set(r.id, 0);
        const amp = r.quantita * (r.forzaConta ? forza / 127 : 1);
        if (r.effetto === "avanti") s.media += 1;
        else if (r.effetto === "casuale" && l.media.length > 1) {
          const prima = s.media % l.media.length;
          let k = Math.floor(caso() * (l.media.length - 1));
          if (k >= prima) k += 1;
          s.media = k;
        } else s.inv.set(r.id, { inizio: ora, durata: Math.max(10, r.durata), ampiezza: amp });
      }
    }
  }

  resa(l: Livello, ora: number, caso: () => number = Math.random): Resa {
    const s = this.stato(l.id);
    const out: Resa = { opacita: l.opacita, lampo: 0, colore: 0, buio: 0, zoom: 1, scossa: [0, 0], ruota: 0, inverti: 0, glitch: 0, rgb: 0, sfoca: 0, media: 0 };
    let appari: number | null = null;
    for (const r of l.reazioni) {
      if (r.effetto === "appari") appari = appari ?? 0;
      const inv = s.inv.get(r.id);
      if (!inv) continue;
      const p = (ora - inv.inizio) / inv.durata;
      const e = discesa(p) * inv.ampiezza;
      switch (r.effetto) {
        case "lampo": out.lampo = Math.max(out.lampo, e); break;
        case "colore": out.colore = Math.max(out.colore, e); break;
        case "buio": out.buio = Math.max(out.buio, e); break;
        case "zoom": out.zoom += e * 0.25; break;
        case "scossa": {
          const a = caso() * Math.PI * 2;
          out.scossa = [out.scossa[0] + Math.cos(a) * e * 0.04, out.scossa[1] + Math.sin(a) * e * 0.04];
          break;
        }
        case "ruota": out.ruota += e * 0.15; break;
        case "inverti": out.inverti = Math.max(out.inverti, e); break;
        case "glitch": out.glitch = Math.max(out.glitch, e); break;
        case "rgb": out.rgb = Math.max(out.rgb, e * 0.02); break;
        case "sfoca": out.sfoca = Math.max(out.sfoca, e); break;
        case "strobo":
          if (p >= 0 && p < 1 && Math.floor((ora - inv.inizio) / 40) % 2 === 1) out.opacita *= 1 - inv.ampiezza;
          break;
        case "appari": appari = Math.max(appari ?? 0, e); break;
        case "sparisci": out.opacita *= 1 - e; break;
      }
      if (p >= 1) s.inv.delete(r.id);
    }
    if (appari !== null) out.opacita *= Math.min(1, appari);
    out.media = l.media.length ? ((s.media % l.media.length) + l.media.length) % l.media.length : 0;
    return out;
  }

  /** Dimentica i livelli che non esistono più. */
  pulisci(doc: ShowDoc) {
    const vivi = new Set(doc.scene.flatMap((s) => s.livelli.map((l) => l.id)));
    for (const id of this.stati.keys()) if (!vivi.has(id)) this.stati.delete(id);
  }
}

/** Fattori di adattamento della texture allo schermo (coordinate centrate, vedi lo shader). */
export function adatta(schermo: number, texture: number, modo: Livello["adatta"]): [number, number] {
  const copri = modo === "riempi";
  if (texture > schermo) return copri ? [schermo / texture, 1] : [1, texture / schermo];
  return copri ? [1, texture / schermo] : [schermo / texture, 1];
}

export function formatTempo(ms: number) {
  const s = Math.floor(ms / 1000);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}.${String(Math.floor((ms % 1000) / 100))}`;
}
