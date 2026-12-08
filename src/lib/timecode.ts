/**
 * Timecode SMPTE come lo calcola Thak Timecode (show/jsfx/timecode.jsfx): stessa aritmetica, per
 * mostrare nel rack il codice che esce. Modi nell'ordine del primo slider del JSFX.
 */

export interface Modo {
  nome: string;
  /** Fotogrammi nominali al secondo (quelli dell'etichetta). */
  nb: number;
  /** Fotogrammi reali al secondo. */
  rate: number;
  drop: boolean;
}

export const MODI: Modo[] = [
  { nome: "24", nb: 24, rate: 24, drop: false },
  { nome: "25", nb: 25, rate: 25, drop: false },
  { nome: "29.97 DF", nb: 30, rate: 30000 / 1001, drop: true },
  { nome: "29.97", nb: 30, rate: 30000 / 1001, drop: false },
  { nome: "30", nb: 30, rate: 30, drop: false },
];

export interface Etichetta {
  h: number;
  m: number;
  s: number;
  f: number;
}

function modo(i: number): Modo {
  return MODI[Math.max(0, Math.min(MODI.length - 1, Math.round(i)))];
}

/** Fotogrammi in 24 ore. */
export function giorno(i: number): number {
  const md = modo(i);
  return md.drop ? 2589408 : md.nb * 86400;
}

/** Fotogrammi contati dalla mezzanotte per un'etichetta. */
export function conta(i: number, { h, m, s, f }: Etichetta): number {
  const md = modo(i);
  if (md.drop) {
    const tm = h * 60 + m;
    return (tm * 60 + s) * 30 + f - 2 * (tm - Math.floor(tm / 10));
  }
  return ((h * 60 + m) * 60 + s) * md.nb + f;
}

/** Etichetta di un numero di fotogrammi (drop frame: salta 0 e 1 a ogni minuto tranne i decimi). */
export function etichetta(i: number, fc: number): Etichetta {
  const md = modo(i);
  const day = giorno(i);
  fc = fc - Math.floor(fc / day) * day;
  if (md.drop) {
    const d = Math.floor(fc / 17982);
    const r = fc - d * 17982;
    fc += 18 * d + (r < 2 ? 0 : 2 * Math.floor((r - 2) / 1798));
  }
  const n = Math.floor(fc / md.nb);
  return { h: Math.floor(n / 3600) % 24, m: Math.floor(n / 60) % 60, s: n % 60, f: fc - n * md.nb };
}

/** Codice alla posizione `ms` del progetto, con la partenza scelta nel JSFX. */
export function codice(i: number, ms: number, partenza: Etichetta): Etichetta {
  return etichetta(i, Math.floor((ms / 1000) * modo(i).rate + 1e-6) + conta(i, partenza));
}

export function formatCodice(i: number, e: Etichetta): string {
  const p = (n: number) => String(n).padStart(2, "0");
  return `${p(e.h)}:${p(e.m)}:${p(e.s)}${modo(i).drop ? ";" : ":"}${p(e.f)}`;
}
