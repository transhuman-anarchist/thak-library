import { tr } from "./i18n";
// Libreria dei fari (fase 4): fari generici di serie, fari propri dell'utente e schede importate
// da Open Fixture Library (https://open-fixture-library.org, file .json). Un modo di un faro
// diventa il tipo "Libero" di Thak Luce: fino a 16 canali, ognuno con una funzione o fisso.

/** Funzioni di un canale, nell'ordine dei codici del JSFX (slider "Libero: canale N"). */
export const FUNZIONI = [
  { id: "fisso", nome: "Fisso", lettera: "X" },
  { id: "dimmer", nome: "Dimmer", lettera: "D" },
  { id: "r", nome: "Rosso", lettera: "R" },
  { id: "g", nome: "Verde", lettera: "G" },
  { id: "b", nome: "Blu", lettera: "B" },
  { id: "w", nome: "Bianco", lettera: "W" },
  { id: "a", nome: "Ambra", lettera: "A" },
  { id: "uv", nome: "UV", lettera: "U" },
  { id: "strobo", nome: "Strobo", lettera: "S" },
  // teste mobili (iterazione 24): le segue solo Thak Show; per Thak Luce restano fisse al centro
  { id: "pan", nome: "Pan", lettera: "P" },
  { id: "tilt", nome: "Tilt", lettera: "T" },
] as const;
export type Funzione = (typeof FUNZIONI)[number]["id"];
export const codice = (f: Funzione) => FUNZIONI.findIndex((x) => x.id === f);

export const MAX_CANALI = 16;

export interface CanaleDef {
  nome: string;
  f: Funzione;
  /** valore dei canali fissi (0..255) */
  v?: number;
}
export interface ModoDef {
  nome: string;
  canali: CanaleDef[];
  /** perché questo modo non si può usare (troppi canali, matrice…) */
  no?: string;
}
export interface FaroDef {
  id: string;
  marca: string;
  modello: string;
  modi: ModoDef[];
  fonte: "generico" | "mio" | "ofl";
  note?: string;
}

/** Scheda salvata nella traccia del faro (P_EXT): per mostrare i nomi dei canali nel rack. */
export interface Scheda { marca: string; modello: string; modo: string; nomi: string[] }

const c = (nome: string, f: Funzione, v?: number): CanaleDef => (v === undefined ? { nome, f } : { nome, f, v });
const D = c("Dimmer", "dimmer"), R = c("Rosso", "r"), G = c("Verde", "g"), B = c("Blu", "b");
const W = c("Bianco", "w"), A = c("Ambra", "a"), U = c("UV", "uv"), S = c("Strobo", "strobo");
const gen = (id: string, modello: string, canali: CanaleDef[], note?: string): FaroDef =>
  ({ id: `gen:${id}`, marca: "Generico", modello, fonte: "generico", modi: [{ nome: `${canali.length} canali`, canali }], note });
const ORDINE = "L'ordine dei canali cambia da marca a marca: confrontalo con il manuale e, se serve, copialo tra i tuoi fari e correggilo.";

/** Fari generici: solo tipi comuni, nessuna scheda di un prodotto vero (quelle arrivano da Open Fixture Library). */
export const GENERICI: FaroDef[] = [
  gen("dimmer", "Dimmer (lampada alogena, canale di un dimmer)", [D]),
  gen("rgb", "PAR LED RGB", [R, G, B]),
  gen("rgbw", "PAR LED RGBW", [R, G, B, W]),
  gen("drgb", "PAR LED con dimmer e RGB", [D, R, G, B]),
  gen("rgbwauv", "PAR LED RGBWA+UV", [R, G, B, W, A, U]),
  gen("par7", "PAR LED 7 canali (dimmer, RGB, strobo, programmi, velocità)", [D, R, G, B, S, c("Programmi", "fisso", 0), c("Velocità", "fisso", 0)], ORDINE),
  gen("par8", "PAR LED 8 canali (dimmer, RGBW, strobo, programmi, velocità)", [D, R, G, B, W, S, c("Programmi", "fisso", 0), c("Velocità", "fisso", 0)], ORDINE),
  gen("par10", "PAR LED 10 canali (dimmer, RGBWA+UV, strobo, programmi)", [D, R, G, B, W, A, U, S, c("Programmi", "fisso", 0), c("Velocità", "fisso", 0)], ORDINE),
  gen("barra4", "Barra LED RGB a 4 sezioni (tutte insieme)", [1, 2, 3, 4].flatMap((n) => [c(`Rosso ${n}`, "r"), c(`Verde ${n}`, "g"), c(`Blu ${n}`, "b")])),
  gen("blinder2", "Blinder a 2 lampade", [c("Lampada 1", "dimmer"), c("Lampada 2", "dimmer")]),
];

// ------------------------------------------------------------------ verso il JSFX

/** Canali per show_add_light (Thak Luce): [{f: codice, v}]. Pan e tilt Thak Luce non li ha: fissi al centro. */
export function libero(m: ModoDef): { f: number; v: number }[] {
  return m.canali.map((k) => (k.f === "pan" || k.f === "tilt" ? { f: 0, v: 128 } : { f: codice(k.f), v: k.f === "fisso" ? clamp255(k.v ?? 0) : 0 }));
}

/** Codici dei canali di Thak Show: come Thak Luce fino allo strobo (8), poi 9 pan e 11 tilt. */
export function codiceShow(f: Funzione): number {
  return f === "pan" ? 9 : f === "tilt" ? 11 : codice(f);
}

/** Canali per un faro di Thak Show "Dalla libreria" (show_ts_faro): [{f: codice, v}] */
export function canaliShow(m: ModoDef): { f: number; v: number }[] {
  return m.canali.map((k) => ({ f: codiceShow(k.f), v: k.f === "fisso" ? clamp255(k.v ?? 0) : 0 }));
}

export function scheda(f: FaroDef, m: ModoDef): Scheda {
  return { marca: f.marca, modello: f.modello, modo: m.nome, nomi: m.canali.map((k) => k.nome) };
}

export function leggiScheda(s: string | undefined | null): Scheda | null {
  if (!s) return null;
  try {
    const j = JSON.parse(s);
    return typeof j?.modello === "string" && Array.isArray(j?.nomi) ? j : null;
  } catch {
    return null;
  }
}

/** Lettere dei canali di un faro libero dai valori del JSFX (es. "DRGBXX"): per il colore nel rack. */
export function layoutLibero(valori: number[], pQuanti: number, pFunz: number): string {
  const n = Math.max(1, Math.min(MAX_CANALI, Math.round(valori[pQuanti] ?? 1)));
  let s = "";
  for (let k = 0; k < n; k++) s += FUNZIONI[Math.round(valori[pFunz + k] ?? 0)]?.lettera ?? "X";
  return s;
}

/** Primo problema di un faro (per l'editor), o null. */
export function problema(f: FaroDef): string | null {
  if (!f.modello.trim()) return tr("Manca il modello.");
  if (f.modi.length === 0) return tr("Serve almeno un modo.");
  for (const m of f.modi) {
    if (!m.nome.trim()) return tr("Ogni modo ha bisogno di un nome.");
    if (m.canali.length === 0) return tr("Il modo «{m}» non ha canali.", { m: m.nome });
    if (m.canali.length > MAX_CANALI) return tr("Il modo «{m}» ha {n} canali: Thak Luce ne gestisce fino a {max}.", { m: m.nome, n: m.canali.length, max: MAX_CANALI });
  }
  return null;
}

export function cerca(lib: FaroDef[], q: string): FaroDef[] {
  const parole = q.toLowerCase().split(/\s+/).filter(Boolean);
  if (parole.length === 0) return lib;
  return lib.filter((f) => {
    const t = `${f.marca} ${f.modello} ${f.modi.map((m) => m.nome).join(" ")}`.toLowerCase();
    return parole.every((p) => t.includes(p));
  });
}

/** Elenco dei fari dell'utente letto dal database (scarta quello che non ha la forma giusta). */
export function leggiLibreria(json: string): FaroDef[] {
  try {
    const a = JSON.parse(json);
    if (!Array.isArray(a)) return [];
    return a.filter((f) => f && typeof f.id === "string" && typeof f.modello === "string" && Array.isArray(f.modi))
      .map((f) => ({ ...f, marca: String(f.marca ?? ""), fonte: f.fonte === "ofl" ? "ofl" : "mio" }));
  } catch {
    return [];
  }
}

export const nuovoId = (pre: string) => `${pre}:${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;

/** Copia modificabile (per partire da un generico o da una scheda importata). */
export function copia(f: FaroDef): FaroDef {
  return { ...structuredClone(f), id: nuovoId("mio"), fonte: "mio", marca: f.fonte === "generico" ? "" : f.marca, modello: f.fonte === "generico" ? f.modello : `${f.modello} (mia copia)` };
}

const clamp255 = (n: number) => Math.max(0, Math.min(255, Math.round(Number.isFinite(n) ? n : 0)));

// ------------------------------------------------------------------ Open Fixture Library

interface OflCap {
  type?: string;
  color?: string;
  shutterEffect?: string;
  dmxRange?: [number, number];
}
interface OflChannel {
  capability?: OflCap;
  capabilities?: OflCap[];
  defaultValue?: number | string;
  fineChannelAliases?: string[];
}

const COLORI: Record<string, Funzione> = {
  red: "r", green: "g", blue: "b", white: "w", "warm white": "w", "cold white": "w", amber: "a", uv: "uv",
};

/** "50%" o 128 → valore DMX 0..255 */
function dmx(v: number | string | undefined): number | undefined {
  if (typeof v === "number") return clamp255(v);
  if (typeof v === "string" && /^\d+(\.\d+)?%$/.test(v.trim())) return clamp255((parseFloat(v) / 100) * 255);
  return undefined;
}

/** Funzione di un canale OFL: colori, dimmer; tutto il resto fisso a un valore sicuro. */
function canaleOfl(nome: string, ch: OflChannel | undefined, fine: boolean): CanaleDef {
  if (!ch) return c(nome, "fisso", 0);
  if (fine) return c(nome, "fisso", 0);
  const caps = ch.capabilities ?? (ch.capability ? [ch.capability] : []);
  const one = caps.length === 1 ? caps[0] : undefined;
  const def = dmx(ch.defaultValue);
  if (one?.type === "Intensity") return c(nome, "dimmer");
  if (one?.type === "ColorIntensity" && one.color && COLORI[one.color.toLowerCase()]) return c(nome, COLORI[one.color.toLowerCase()]);
  if (caps.some((k) => k.type === "ShutterStrobe")) {
    // otturatore: fisso su "aperto", altrimenti con 0 molti fari restano al buio
    const open = caps.find((k) => k.type === "ShutterStrobe" && k.shutterEffect === "Open");
    return c(nome, "fisso", open ? (open.dmxRange?.[0] ?? 255) : def ?? 0);
  }
  if (one?.type === "Pan") return c(nome, "pan");
  if (one?.type === "Tilt") return c(nome, "tilt");
  if (def !== undefined) return c(nome, "fisso", def);
  const nulla = caps.find((k) => k.type === "NoFunction");
  return c(nome, "fisso", nulla?.dmxRange?.[0] ?? 0);
}

const CARTELLE_GENERICHE = /^(downloads?|scaricati|desktop|documenti|documents|fixtures?|ofl|tmp|temp)$/i;

/** "american-dj" → "American Dj" */
const bello = (s: string) => s.replace(/[-_]+/g, " ").replace(/\b\p{L}/gu, (m) => m.toUpperCase()).trim();

/**
 * Scheda di Open Fixture Library (formato .json del sito o del repository) → faro della libreria.
 * La marca, se il file non la dice, viene dalla cartella (nel repository: fixtures/<marca>/<faro>.json).
 */
export function daOFL(testo: string, percorso = ""): FaroDef {
  let j: Record<string, unknown>;
  try {
    j = JSON.parse(testo);
  } catch {
    throw new Error(tr("Il file non è JSON valido."));
  }
  const chans = j.availableChannels as Record<string, OflChannel> | undefined;
  const modes = j.modes as { name?: string; shortName?: string; channels?: unknown[] }[] | undefined;
  if (typeof j.name !== "string" || !chans || !Array.isArray(modes)) {
    throw new Error(tr("Non sembra una scheda di Open Fixture Library (mancano name, availableChannels o modes)."));
  }
  // canali "fine" (16 bit): restano a 0
  const fini = new Set<string>();
  for (const ch of Object.values(chans)) for (const a of ch?.fineChannelAliases ?? []) fini.add(a);
  const modi: ModoDef[] = modes.map((m, i) => {
    const nome = String(m.name ?? m.shortName ?? `Modo ${i + 1}`);
    const lista = Array.isArray(m.channels) ? m.channels : [];
    if (lista.some((x) => x !== null && typeof x !== "string")) {
      return { nome, canali: [], no: tr("usa canali a matrice (pixel): non ancora gestiti") };
    }
    const canali = (lista as (string | null)[]).map((k) => (k === null ? c("(vuoto)", "fisso", 0) : canaleOfl(k, chans[k], fini.has(k))));
    const no = canali.length > MAX_CANALI ? tr("{n} canali: Thak Luce ne gestisce fino a {max}", { n: canali.length, max: MAX_CANALI }) : undefined;
    return no ? { nome, canali, no } : { nome, canali };
  });
  const parti = percorso.split(/[\\/]/).filter(Boolean);
  const cartella = parti.length >= 2 ? parti[parti.length - 2] : "";
  const marcaFile = typeof j.manufacturerKey === "string" ? j.manufacturerKey : typeof j.manufacturer === "string" ? j.manufacturer : "";
  const marca = marcaFile ? bello(marcaFile) : cartella && !CARTELLE_GENERICHE.test(cartella) ? bello(cartella) : "";
  return {
    id: nuovoId("ofl"), marca, modello: j.name, modi, fonte: "ofl",
    note: "Da Open Fixture Library. Colori e dimmer seguono lo show; gli altri canali restano fissi (otturatore aperto, pan e tilt al centro).",
  };
}
