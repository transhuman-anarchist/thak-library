import { invoke } from "@tauri-apps/api/core";
import type { Mapping } from "./keys";
import { tr } from "./i18n";

/** Telecomando sulla LAN e ingresso MIDI (iterazione 10). Tipi speculari a `lib.rs`. */

export interface Device {
  id: number;
  nome: string;
  creato_il: number;
  visto_il: number | null;
}

export interface RemoteInfo {
  attivo: boolean;
  porta: number;
  url: string | null;
  url_abbina: string | null;
  codice: string | null;
  /** SVG generato dal backend (crate `qrcode`). */
  qr: string | null;
  dispositivi: Device[];
  errore: string | null;
  /** Hotspot mobile di Windows: rete del PC, senza router (indirizzo fisso 192.168.137.1). */
  hotspot: HotspotStato;
  /** Accendi l'hotspot all'avvio e riaccendilo se Windows lo spegne. */
  hotspot_auto: boolean;
  /** QR per entrare nella rete dell'hotspot. */
  qr_wifi: string | null;
  /** Indirizzo del telecomando sulla rete dell'hotspot (con il codice) e il suo QR. */
  url_hotspot: string | null;
  qr_hotspot: string | null;
}

export interface HotspotStato {
  attivo: boolean;
  ssid: string | null;
  password: string | null;
  client: number | null;
}

export interface MidiPort {
  nome: string;
  aperta: boolean;
  errore: string | null;
}

export interface MidiInfo {
  porte: MidiPort[];
  mappature: Mapping[];
  impara: boolean;
}

export interface MidiEvent {
  porta: string;
  codice: string;
}

export const remoteApi = {
  info: () => invoke<RemoteInfo>("remote_info"),
  set: (on: boolean, porta?: number) => invoke<RemoteInfo>("remote_set", { on, porta: porta ?? null }),
  revoke: (id: number) => invoke<void>("remote_revoke", { id }),
  hotspot: (on: boolean) => invoke<HotspotStato>("hotspot_set", { on }),
  hotspotAuto: (on: boolean) => invoke<void>("hotspot_auto_set", { on }),
};

export const midiApi = {
  info: () => invoke<MidiInfo>("midi_info"),
  learn: (on: boolean) => invoke<void>("midi_learn", { on }),
  retry: () => invoke<void>("midi_retry"),
  set: (mapping: Mapping) => invoke<void>("midi_map_set", { mapping }),
  remove: (codice: string) => invoke<void>("midi_map_delete", { codice }),
};

const NOTE = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

/** `nota:1:60` → `NOTA C4 · CH 1` (60 = C4, come in REAPER), `cc:2:20` → `CC 20 · CH 2`, `pc:1:5` → `PC 5 · CH 1`. */
export function formatMidi(code: string): string {
  const [kind, ch, n] = code.split(":");
  const num = Number(n);
  if (kind === "nota") return `${tr("NOTA")} ${NOTE[num % 12]}${Math.floor(num / 12) - 1} · CH ${ch}`;
  if (kind === "cc") return `CC ${num} · CH ${ch}`;
  if (kind === "pc") return `PC ${num} · CH ${ch}`;
  return code;
}
