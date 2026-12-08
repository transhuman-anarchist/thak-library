import { invoke } from "@tauri-apps/api/core";

/** Salute della libreria e progetti (descrizione §6.6, iterazione 8). Tipi speculari a `health.rs`. */

export interface DupItem {
  plugin_id: number;
  formato: string;
  percorso: string | null;
  dimensione: number | null;
  /** Formato che si consiglia di tenere (CLAP, poi VST3, poi VST2). */
  tenuto: boolean;
  /** Progetti che usano questa copia. */
  progetti: number;
}

export interface DupFormats {
  nome: string;
  marca: string | null;
  voci: DupItem[];
  recuperabile: number;
}

export interface DupFolders {
  file: string;
  copie: { percorso: string; dimensione: number }[];
  recuperabile: number;
}

export interface Unloadable {
  file: string;
  percorso: string | null;
  dimensione: number | null;
  fonte: "reaper" | "cattura";
  motivo: string;
  plugin_id: number | null;
  ignorato: boolean;
}

export interface Usage {
  plugin_id: number;
  nome: string;
  formato: string;
  progetti: string[];
}

export type FxState = "ok" | "mancante" | "non_caricabile" | "sconosciuto" | "cattura_fallita";

export interface Missing {
  tipo: string;
  nome: string;
  file: string;
  stato: FxState;
  progetti: string[];
}

export interface ProjectRow {
  percorso: string;
  fx: number;
  mancanti: number;
}

export interface Report {
  quando: number;
  duplicati_formati: DupFormats[];
  duplicati_cartelle: DupFolders[];
  spazio_recuperabile: number;
  non_caricabili: Unloadable[];
  cartelle: string[];
  scansione: { trovati: number; letti: number; tolti: number; errori: [string, string][] };
  progetti: ProjectRow[];
  usati: Usage[];
  mancanti: Missing[];
  mai_usati: number;
}

export interface HealthInfo {
  report: Report | null;
  cartelle: string[];
  ultimo: number | null;
  in_corso: boolean;
}

export interface ProjectFx {
  tipo: string;
  nome: string;
  file: string;
  istanze: number;
  plugin_id: number | null;
  plugin_nome: string | null;
  stato: FxState;
}

export interface ProjectCheck {
  fx: ProjectFx[];
  mancanti: number;
}

export const healthApi = {
  get: () => invoke<HealthInfo>("health_get"),
  check: () => invoke<Report>("health_check"),
  setFolders: (cartelle: string[]) => invoke<string[]>("health_set_folders", { cartelle }),
  ignore: (chiave: string, on: boolean) => invoke<void>("health_ignore", { chiave, on }),
  checkProject: (testo: string) => invoke<ProjectCheck>("project_check", { testo }),
  checkProjectPath: (path: string) => invoke<ProjectCheck>("project_check_path", { path }),
  reveal: (path: string) => invoke<void>("reveal_path", { path }),
};

/** Chiave con cui si ignora una voce dei non caricabili (come in `health_ignore`). */
export const ignoreKey = (u: Unloadable) => (u.fonte === "cattura" && u.plugin_id != null ? `plugin:${u.plugin_id}` : u.percorso ?? "");

/** Dimensione leggibile, in base 1024 come Esplora risorse: `57,5 MB`. */
export function formatBytes(n: number | null | undefined): string {
  if (n == null) return "—";
  const u = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  let v = n;
  while (v >= 1024 && i < u.length - 1) {
    v /= 1024;
    i++;
  }
  const s = i === 0 ? String(v) : v.toFixed(v >= 100 ? 0 : 1).replace(".", ",");
  return `${s} ${u[i]}`;
}

/** Nome del progetto dal percorso: `C:\…\mix\canzone.rpp` → `canzone`. */
export function projectName(path: string): string {
  const base = path.split(/[\\/]/).pop() ?? path;
  return base.replace(/\.rpp$/i, "");
}

/** Cartella del progetto, accorciata rispetto alle cartelle scansionate. */
export function projectDir(path: string, roots: string[]): string {
  const dir = path.replace(/[\\/][^\\/]*$/, "");
  const root = roots.filter((r) => dir.toLowerCase().startsWith(r.toLowerCase())).sort((a, b) => b.length - a.length)[0];
  if (!root) return dir;
  const rest = dir.slice(root.length).replace(/^[\\/]/, "");
  const last = root.split(/[\\/]/).filter(Boolean).pop() ?? root;
  return rest ? `${last}\\${rest}` : last;
}

export const STATE_LABEL: Record<FxState, string> = {
  ok: "OK",
  cattura_fallita: "OK",
  mancante: "MANCANTE",
  non_caricabile: "NON CARICABILE",
  sconosciuto: "NON INSTALLATO",
};

export const isMissing = (s: FxState) => s !== "ok" && s !== "cattura_fallita";

/** Riepilogo per il pulsante SALUTE: quante cose chiedono attenzione (gli ignorati non contano). */
export function attention(r: Report | null): number {
  if (!r) return 0;
  return r.duplicati_formati.length + r.duplicati_cartelle.length + r.non_caricabili.filter((u) => !u.ignorato).length + r.mancanti.length;
}
