/**
 * Analisi offline delle basi (fase 5): tipi speculari a `src-tauri/src/show/analisi.rs` e passaggio
 * dai tempi nel file a quelli del progetto di REAPER (item spostato, tagliato o rallentato).
 */

/** Strumenti cercati nella base, nell'ordine dell'analisi: indice di Thak Colpo e nota General MIDI. */
export const STRUMENTI_BASE = [
  { nome: "Cassa", src: 1, nota: 36 },
  { nome: "Rullante", src: 0, nota: 38 },
  { nome: "Charleston", src: 2, nota: 42 },
] as const;

export interface ColpoBase {
  /** Secondi dall'inizio del file. */
  t: number;
  /** Indice in `STRUMENTI_BASE`. */
  k: number;
  /** Forza 1..127. */
  v: number;
}

export interface Analisi {
  durata: number;
  frequenza: number;
  colpi: ColpoBase[];
}

/** Item della base selezionato in REAPER (`show_base_info` del ponte 0.22.0). */
export interface BaseInfo {
  guid: string;
  nome: string;
  traccia: string;
  file: string;
  /** Inizio dell'item nel progetto e sua lunghezza (s). */
  pos: number;
  len: number;
  /** Punto del file da cui suona l'item (s) e velocità di riproduzione. */
  offs: number;
  rate: number;
  /** Marcatori di stretch: i tempi dentro l'item non seguono più `rate`. */
  stretch: boolean;
}

/** Tratto del file che suona nell'item: da dove e per quanto (s, tempo del file). */
export function tratto(b: BaseInfo): { da: number; durata: number } {
  const rate = b.rate > 0 ? b.rate : 1;
  const da = Math.max(0, b.offs);
  return { da, durata: Math.max(0, b.len * rate - (da - b.offs)) };
}

/** Tempo del progetto di un istante del file. */
export function tempoProgetto(b: BaseInfo, t: number): number {
  return b.pos + (t - b.offs) / (b.rate > 0 ? b.rate : 1);
}

/** Note da scrivere in REAPER, `[tempo del progetto, nota, velocity]`, solo per gli strumenti scelti e
 * solo dentro l'item. */
export function noteBase(b: BaseInfo, a: Analisi, scelti: boolean[]): [number, number, number][] {
  const fine = b.pos + b.len;
  const out: [number, number, number][] = [];
  for (const c of a.colpi) {
    const s = STRUMENTI_BASE[c.k];
    if (!s || !scelti[c.k]) continue;
    const t = tempoProgetto(b, c.t);
    if (t < b.pos - 1e-9 || t >= fine) continue;
    out.push([Math.round(t * 1e6) / 1e6, s.nota, Math.max(1, Math.min(127, Math.round(c.v)))]);
  }
  return out;
}

/** Colpi trovati per strumento. */
export function contaBase(a: Analisi): number[] {
  const n = STRUMENTI_BASE.map(() => 0);
  for (const c of a.colpi) if (c.k >= 0 && c.k < n.length) n[c.k] += 1;
  return n;
}

/** Nome breve del file, per i messaggi. */
export function nomeFile(percorso: string): string {
  return percorso.split(/[\\/]/).pop() ?? percorso;
}
