import colpoSrc from "../../show/jsfx/colpo.jsfx?raw";
import luceSrc from "../../show/jsfx/luce.jsfx?raw";
import canaliSrc from "../../show/jsfx/canali.jsfx?raw";
import uscitaSrc from "../../show/jsfx/uscita.jsfx?raw";
import timecodeSrc from "../../show/jsfx/timecode.jsfx?raw";
import kitSrc from "../../show/jsfx/kit.jsfx?raw";
import noteSrc from "../../show/jsfx/note.jsfx?raw";
import { tr } from "./i18n";

/**
 * Parametri dei JSFX dello show letti dalle loro righe `sliderN:` (la fonte è una sola: il file che
 * va in REAPER). L'indice del parametro in REAPER è l'ordine degli slider, da 0.
 */

export interface Param {
  i: number;
  nome: string;
  unita: string;
  def: number;
  min: number;
  max: number;
  passo: number;
  scelte: string[] | null;
}

const SLIDER = /^slider(\d+):([-\d.]+)<([-\d.]+),([-\d.]+),([-\d.]+)(?:\{([^}]*)\})?>(-?)(.*)$/;

export function parseSliders(src: string): Param[] {
  const out: (Param & { n: number })[] = [];
  for (const line of src.split(/\r?\n/)) {
    const m = SLIDER.exec(line.trim());
    if (!m) continue;
    const full = m[8].trim();
    const u = /\(([^)]*)\)\s*$/.exec(full);
    const unita = u && /^(dB|%|ms|Hz)$/.test(u[1].split(",")[0].trim()) ? u[1].split(",")[0].trim() : "";
    out.push({
      n: Number(m[1]), i: 0, nome: unita ? full.slice(0, u!.index).trim() : full, unita,
      def: Number(m[2]), min: Number(m[3]), max: Number(m[4]), passo: Number(m[5]),
      scelte: m[6] ? m[6].split(",").map((s) => s.trim()) : null,
    });
  }
  return out.sort((a, b) => a.n - b.n).map(({ n: _n, ...p }, i) => ({ ...p, i }));
}

export type FxNome = "Thak Colpo" | "Thak Luce" | "Thak Canali" | "Thak Uscita" | "Thak Timecode" | "Thak Kit" | "Thak Note";

export const PARAMS: Record<FxNome, Param[]> = {
  "Thak Colpo": parseSliders(colpoSrc),
  "Thak Luce": parseSliders(luceSrc),
  "Thak Canali": parseSliders(canaliSrc),
  "Thak Uscita": parseSliders(uscitaSrc),
  "Thak Timecode": parseSliders(timecodeSrc),
  "Thak Kit": parseSliders(kitSrc),
  "Thak Note": parseSliders(noteSrc),
};

/** Indici dei parametri usati dal rack (vedi gli slider dei JSFX). */
export const P = {
  colpo: { strumento: 0, salto: 1, soglia: 2, blocco: 3, filtro: 4, da: 5, a: 6, nota: 7, guadagno: 8, selettivita: 9 },
  luce: { universo: 0, indirizzo: 1, tipo: 2, intensita: 3, r: 4, g: 5, b: 6, w: 7, ambra: 8, uv: 9, strobo: 10, reagisce: 11, effetto: 12, quantita: 13, durata: 14, ogni: 15, forzaMin: 16, r2: 17, g2: 18, b2: 19, forzaConta: 20, stroboHz: 21, gruppo: 22, posizione: 23, nelGruppo: 24, liberoQuanti: 25, liberoFunz: 26, liberoFisso: 42 },
  canali: { universo: 0, primo: 1, quanti: 2, buio: 3, primoValore: 4 },
  uscita: { master: 0, buio: 1, frequenza: 2 },
  timecode: { fps: 0, ltc: 1, livello: 2, mtc: 3, ore: 4, minuti: 5, secondi: 6, fotogrammi: 7, note: 8, canale: 9 },
  /** Thak Kit: "impara" e "ultimo" valgono 0 per niente, poi strumento + 1 (0 rullante, 1 cassa, ...). */
  kit: { impara: 0, salto: 1, soglia: 2, blocco: 3, nota: 4, guadagno: 5, distanza: 6, dimentica: 7, esempi: 8, ultimo: 14, distanzaUltimo: 15 },
  note: { passa: 0, canale: 1 },
} as const;

export function formatParam(p: Param, v: number): string {
  if (p.scelte) return tr(p.scelte[Math.round(v - p.min)] ?? String(v));
  const d = p.passo > 0 && p.passo < 1 ? 1 : 0;
  return `${v.toFixed(d)}${p.unita ? (p.unita === "%" ? "%" : ` ${p.unita}`) : ""}`;
}

export function quantize(p: Param, v: number): number {
  const c = Math.min(p.max, Math.max(p.min, v));
  return p.passo > 0 ? Math.round((c - p.min) / p.passo) * p.passo + p.min : c;
}

// ------------------------------------------------------------------ colore dei fari dal DMX

/** Canali di ogni profilo di Thak Luce (codici: D dimmer, R G B, W bianco, A ambra, U uv, S strobo). */
export const PROFILI: string[] = ["D", "RGB", "RGBW", "RGBA", "RGBWA", "RGBWAU", "DRGB", "DRGBW", "RGBD", "DRGBS", "DSRGB", "DRGBWAU", "DRGBWS", ""];
/** Tipo "Libero" (dalla libreria dei fari): lo schema dei canali sta nei parametri del JSFX. */
export const TIPO_LIBERO = 13;

/** Colore visibile di un faro dai valori DMX che escono (0..255 per canale). */
export function coloreFaro(profilo: number | string, valori: number[]): [number, number, number] {
  const lay = typeof profilo === "string" ? profilo || "D" : PROFILI[profilo] || "D";
  const v: Record<string, number> = {};
  [...lay].forEach((c, k) => (v[c] = (valori[k] ?? 0) / 255));
  const dim = lay.includes("D") ? v.D : 1;
  if (lay === "D") return [dim, dim * 0.92, dim * 0.8];
  const w = v.W ?? 0, a = v.A ?? 0, u = v.U ?? 0;
  const r = (v.R ?? 0) + w + a + u * 0.35;
  const g = (v.G ?? 0) + w + a * 0.55;
  const b = (v.B ?? 0) + w + u * 0.9;
  return [Math.min(1, r) * dim, Math.min(1, g) * dim, Math.min(1, b) * dim];
}

export const rgbCss = ([r, g, b]: [number, number, number]) => `rgb(${Math.round(r * 255)}, ${Math.round(g * 255)}, ${Math.round(b * 255)})`;

export const hex2 = (n: number) => Math.round(Math.min(255, Math.max(0, n))).toString(16).padStart(2, "0");
export const toHex = (r: number, g: number, b: number) => `#${hex2(r)}${hex2(g)}${hex2(b)}`;
export function fromHex(h: string): [number, number, number] {
  const n = parseInt(h.replace("#", ""), 16) || 0;
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}
