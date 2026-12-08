// Luci sulla timeline (fase 3): che cosa fissare di un faro come automazione in REAPER.
// Il ponte (show_fix) scrive i punti; qui si sceglie quali parametri e con quali valori.

import { P, PARAMS, type FxNome } from "./jsfx";
import type { FxValori } from "./show";

export type Dove = "cursore" | "selezione" | "regione";
/** ritocchi: solo i parametri mossi dal rack dall'ultima volta; aspetto: colore e intensità interi; tutto: anche le reazioni. */
export type Cosa = "ritocchi" | "aspetto" | "tutto";

/** Ritocchi in sospeso: per ogni "guid|fx", parametro → valore prima del primo ritocco. */
export type Ritocchi = Map<string, Map<number, number>>;

export const chiave = (guid: string, fx: string) => `${guid}|${fx}`;

const range = (a: number, b: number) => Array.from({ length: b - a + 1 }, (_, i) => a + i);

/** Parametri dell'aspetto di un faro: intensità, colori, strobo fisso; per i canali liberi, i canali in uso. */
export function aspetto(x: FxValori): number[] {
  if (x.fx === "Thak Luce") return range(P.luce.intensita, P.luce.strobo);
  if (x.fx === "Thak Canali") {
    const n = Math.max(1, Math.min(16, Math.round(x.valori[P.canali.quanti] ?? 8)));
    return range(P.canali.primoValore, P.canali.primoValore + n - 1);
  }
  return [];
}

/** Parametri delle reazioni (solo Thak Luce): a che cosa reagisce, effetto, quantità, durata, colore 2… */
export function reazioni(x: FxValori): number[] {
  return x.fx === "Thak Luce" ? range(P.luce.reagisce, P.luce.stroboHz) : [];
}

/** Parametri che si possono fissare sulla timeline (mai universo, indirizzo, profilo o rincorsa). */
export function fissabili(x: FxValori): Set<number> {
  return new Set([...aspetto(x), ...reazioni(x)]);
}

export type ParamFix = [number, number, number?, number?];
export interface LuceFix { guid: string; fx: FxNome; params: ParamFix[] }

/**
 * Carico di show_fix per i fari scelti. Ogni parametro: [indice, valore, prima?, discreto?].
 * "prima" serve al ponte solo se l'automazione non c'è ancora: diventa il valore da 0 al cue.
 * I fari senza niente da fissare restano fuori.
 */
export function carico(fari: FxValori[], cosa: Cosa, ritocchi: Ritocchi): LuceFix[] {
  const out: LuceFix[] = [];
  for (const x of fari) {
    const fx = x.fx as FxNome;
    const ok = fissabili(x);
    const mossi = ritocchi.get(chiave(x.guid, fx)) ?? new Map<number, number>();
    const scelti = cosa === "ritocchi" ? [...mossi.keys()].filter((p) => ok.has(p))
      : cosa === "aspetto" ? [...new Set([...aspetto(x), ...[...mossi.keys()].filter((p) => ok.has(p))])]
      : [...ok];
    if (scelti.length === 0) continue;
    const prm = PARAMS[fx];
    const params = scelti.sort((a, b) => a - b).map((p): ParamFix => {
      const v = x.valori[p] ?? prm[p]?.def ?? 0;
      const prima = mossi.get(p);
      const discreto = prm[p]?.scelte ? 1 : 0;
      return discreto ? [p, v, prima ?? v, 1] : prima !== undefined ? [p, v, prima] : [p, v];
    });
    out.push({ guid: x.guid, fx, params });
  }
  return out;
}

/** Quanti ritocchi fissabili ci sono in sospeso (per la spia del pulsante). */
export function contaRitocchi(fari: FxValori[], ritocchi: Ritocchi): number {
  let n = 0;
  for (const x of fari) {
    const ok = fissabili(x);
    for (const p of ritocchi.get(chiave(x.guid, x.fx))?.keys() ?? []) if (ok.has(p)) n++;
  }
  return n;
}

// ------------------------------------------------------------------ timeline

export interface Cue { t: number; fine?: number; fari: string[] }
export interface Marker { pos: number; end: number; nome: string; regione: boolean }
export interface Timeline {
  lunghezza: number;
  cursore: number;
  ora: number;
  play: boolean;
  selezione?: [number, number] | null;
  cue: Cue[];
  marker: Marker[];
}

/** Fine della scala: la più lontana tra progetto, cue, marker e cursore, con un po' di margine, almeno 30 s. */
export function scala(tl: Timeline): number {
  let m = Math.max(tl.lunghezza, tl.ora, tl.cursore);
  for (const c of tl.cue) m = Math.max(m, c.fine ?? c.t);
  for (const k of tl.marker) m = Math.max(m, k.end);
  if (tl.selezione) m = Math.max(m, tl.selezione[1]);
  return Math.max(30, Math.ceil((m * 1.08) / 10) * 10);
}

/** 83.25 → "1:23.2" */
export function tempo(t: number): string {
  const s = Math.max(0, t);
  const m = Math.floor(s / 60);
  const r = s - m * 60;
  return `${m}:${r < 10 ? "0" : ""}${r.toFixed(1)}`;
}

/** Cue più vicino a t entro tol secondi, o null. */
export function cueVicino(cue: Cue[], t: number, tol: number): Cue | null {
  let best: Cue | null = null;
  for (const c of cue) {
    const d = t < c.t ? c.t - t : t > (c.fine ?? c.t) ? t - (c.fine ?? c.t) : 0;
    if (d <= tol && (!best || d < Math.abs(best.t - t))) best = c;
  }
  return best;
}
