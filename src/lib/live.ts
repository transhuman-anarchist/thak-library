import { invoke } from "@tauri-apps/api/core";

/** Modalità live (P4, iterazione 11). Tipi speculari a `live.rs`. */

export const POSIZIONI = 16;

export interface LiveVoce {
  pos: number;
  preset_id: number;
  variante_id: number | null;
  midi: string | null;
  nome: string;
  strumento: string;
  variante: string | null;
}

export interface LiveConfig {
  /** null = Program Change spento, 0 = ogni canale, 1–16 = solo quel canale. */
  pc: number | null;
  modo: "replace" | "append";
  succ: string | null;
  prec: string | null;
}

export interface LiveEvento {
  pos: number;
  nome: string;
  ok: boolean;
  errore: string | null;
  ms: number;
  quando: number;
}

export interface LiveStato {
  attivo: number | null;
  in_corso: number | null;
  in_attesa: number | null;
  errore: string | null;
  caricamenti: number;
  ignorati: number;
  ultimo_ignorato: string | null;
  registro: LiveEvento[];
}

export interface LiveInfo {
  voci: LiveVoce[];
  config: LiveConfig;
  stato: LiveStato;
}

export const liveApi = {
  info: () => invoke<LiveInfo>("live_info"),
  set: (pos: number, preset: number, variante: number | null) => invoke<void>("live_set", { pos, preset, variante }),
  add: (preset: number, variante: number | null) => invoke<number>("live_add", { preset, variante }),
  clear: (pos: number) => invoke<void>("live_clear", { pos }),
  swap: (a: number, b: number) => invoke<void>("live_swap", { a, b }),
  setMidi: (pos: number, codice: string | null) => invoke<void>("live_set_midi", { pos, codice }),
  sequence: (codice: string) => invoke<number>("live_sequence", { codice }),
  setConfig: (config: LiveConfig) => invoke<void>("live_config_set", { config }),
  select: (pos: number) => invoke<string>("live_select", { pos }),
  step: (delta: number) => invoke<string>("live_step", { delta }),
  open: () => invoke<void>("live_open"),
  close: () => invoke<void>("live_close"),
};

/**
 * Cosa mostra lo schermo live: al centro il preset in caricamento (o in attesa) se c'è, altrimenti
 * l'attivo; ai lati il precedente e il successivo tra le posizioni occupate.
 */
export function liveView(voci: LiveVoce[], s: Pick<LiveStato, "attivo" | "in_corso" | "in_attesa">) {
  const focus = s.in_attesa ?? s.in_corso ?? s.attivo;
  const i = voci.findIndex((v) => v.pos === focus);
  return {
    current: i >= 0 ? voci[i] : null,
    prev: i > 0 ? voci[i - 1] : null,
    next: i >= 0 ? voci[i + 1] ?? null : voci[0] ?? null,
    loading: focus != null && focus !== s.attivo,
  };
}
