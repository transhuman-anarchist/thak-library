import { tr } from "./i18n";
// Thak Show (iterazione 24): tutto lo show in un plugin solo, in REAPER. L'app lo legge e lo comanda
// attraverso il ponte (show_ts_*), che parla col plugin nella memoria condivisa "ThakShow".

/** Tipi dei fari, nell'ordine del parametro "Faro N: tipo" di thak_show.jsfx. */
export const TS_TIPI = [
  "Dimmer", "RGB", "RGBW", "RGBA", "RGBWA", "RGBWA+UV", "Dimmer+RGB", "Dimmer+RGBW", "RGB+Dimmer",
  "Dimmer+RGB+Strobo", "Dimmer+Strobo+RGB", "Dimmer+RGBWA+UV", "Dimmer+RGBW+Strobo",
  "Testa mobile: Pan Tilt Dimmer RGB", "Testa mobile 16 bit: Pan Tilt Dimmer RGBW", "Dalla libreria",
] as const;
export const TS_TLIB = 15;
export const TS_NF = 16;
export const TS_NSC = 32;
/** Parametri delle scene (gmem 7000..: [scena, faro, parametro, valore]): faro 17 canali, 18 altro. */
export const TS_PAR = { intensita: 0, r: 1, g: 2, b: 3, pan: 19, tilt: 20 } as const;
export const TS_CANALI = 17;
export const TS_ALTRO = 18;

export interface TsScena { n: number; nome?: string; tempo: number; segue: number }
export interface TsFaro {
  n: number; attivo: boolean; universo: number; indirizzo: number; tipo: number;
  intensita: number; canali: number; colore: [number, number, number];
}
export interface TsCue { t: number; scena: number }
export interface TsStato {
  presente: boolean;
  guid?: string; traccia?: string;
  /** il plugin sta girando (ha pubblicato i suoi dati) */
  vivo?: boolean;
  scena?: number; master?: number; buio?: boolean; sfumatura?: number;
  scene?: TsScena[]; fari?: TsFaro[]; cue?: TsCue[];
  aperto?: boolean; reastream?: boolean; armata?: boolean; cursore?: number;
}

export const nomeScena = (s: Pick<TsScena, "n" | "nome">) => s.nome?.trim() || `${tr("Scena")} ${s.n}`;

/** Scene che hanno almeno un cue sulla timeline. */
export function sceneInTimeline(cue: TsCue[] | undefined): Set<number> {
  return new Set((cue ?? []).map((c) => c.scena));
}

/** Tempo di sfumatura per le persone: il suo, o quello generale. */
export function tempoScena(s: TsScena, generale: number): string {
  return s.tempo < 0 ? `${generale.toFixed(1)} s (generale)` : `${s.tempo.toFixed(1)} s`;
}

/** Canali DMX occupati da un faro: "U1 · 100–106". */
export function indirizzi(f: TsFaro): string {
  const n = Math.max(1, f.canali);
  return `U${f.universo} · ${f.indirizzo}${n > 1 ? `–${f.indirizzo + n - 1}` : ""}`;
}

/** Fari che si sovrappongono nello stesso universo (tra quelli accesi): numeri dei fari. */
export function sovrapposti(fari: TsFaro[]): Set<number> {
  const on = fari.filter((f) => f.attivo && f.canali > 0);
  const out = new Set<number>();
  for (const a of on)
    for (const b of on)
      if (a.n < b.n && a.universo === b.universo && a.indirizzo < b.indirizzo + b.canali && b.indirizzo < a.indirizzo + a.canali) {
        out.add(a.n);
        out.add(b.n);
      }
  return out;
}

/** Cue precedente e successivo rispetto al tempo t (per GO dalla timeline). */
export function cueAttorno(cue: TsCue[] | undefined, t: number): { prima?: TsCue; dopo?: TsCue } {
  const l = [...(cue ?? [])].sort((a, b) => a.t - b.t);
  return { prima: [...l].reverse().find((c) => c.t <= t + 0.0005), dopo: l.find((c) => c.t > t + 0.0005) };
}
