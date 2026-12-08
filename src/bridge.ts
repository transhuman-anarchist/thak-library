import { invoke } from "@tauri-apps/api/core";

export interface BridgeStatus {
  connected: boolean;
  age_s: number | null;
  reaper: string | null;
}

export interface BridgeResponse<T = unknown> {
  id: string;
  ok: boolean;
  data?: T;
  error?: string;
  bridge_ms?: number;
}

export interface Reply<T = unknown> {
  resp: BridgeResponse<T>;
  ms: number;
}

export interface AddFxData {
  track_guid: string;
  track_created: boolean;
  fx_guid: string;
  added: { guid: string; name: string }[];
  fx_count: number;
}

export const bridgeStatus = () => invoke<BridgeStatus>("bridge_status");

export const bridgeSend = <T,>(cmd: string, args: Record<string, unknown> = {}) =>
  invoke<Reply<T>>("bridge_send", { cmd, args });

export const statusLabel = (s: BridgeStatus | null) =>
  s?.connected ? "REAPER · COLLEGATO" : "REAPER · NON COLLEGATO";

/** Testo di esito di un caricamento, con il messaggio d'errore esatto del ponte. */
export function describeAddFx(r: Reply<AddFxData>): string {
  if (!r.resp.ok || !r.resp.data) return `Errore: ${r.resp.error ?? "risposta vuota"}`;
  const d = r.resp.data;
  return `Caricato ${d.added.map((a) => a.name).join(", ")} · ${d.fx_count} FX sulla traccia · ${r.ms.toFixed(0)} ms`;
}
