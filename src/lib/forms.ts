import { invoke } from "@tauri-apps/api/core";

/** Le forme rapide (design §6): finestre dell'app, ciascuna con un tasto proprio. */
export type Form = "sidecar" | "mini" | "anello" | "finestra";

export const FORMS: { form: Form; nome: string; desc: string }[] = [
  { form: "sidecar", nome: "Sidecar", desc: "Colonna sempre in primo piano sul bordo destro; il tasto la apre e la chiude" },
  { form: "mini", nome: "Mini", desc: "Ricerca sotto il cursore con gli ultimi 9 caricamenti" },
  { form: "anello", nome: "Anello", desc: "8 voci attorno al cursore: il tasto lo apre, clic, Invio o 1–8 caricano, Esc chiude" },
  { form: "finestra", nome: "Finestra", desc: "Porta in primo piano la finestra di Thak Library (se è già davanti, torna a REAPER)" },
];

/** Voce dell'Anello o della Mini, risolta dal backend. */
export interface Voce {
  tipo: "plugin" | "preset";
  id: number;
  nome: string;
  immagine: string | null;
  generica: boolean;
}

export const formsApi = {
  open: (form: Form) => invoke<void>("form_open", { form }),
  hide: (form: Form) => invoke<void>("form_hide", { form }),
  miniPick: (tipo: Voce["tipo"], id: number) => invoke<void>("form_mini_pick", { tipo, id }),
  recent: () => invoke<Voce[]>("form_recent"),
  ringInput: (cmd: "next" | "prev" | "up" | "down" | "cancel" | "pick", sector?: number) => invoke<void>("ring_input", { cmd, sector }),
  ringList: () => invoke<(Voce | null)[]>("ring_list"),
  ringSet: (posizione: number, tipo: Voce["tipo"], id: number) => invoke<void>("ring_set", { posizione, tipo, id }),
  ringClear: (posizione: number) => invoke<void>("ring_clear", { posizione }),
  ringReset: () => invoke<void>("ring_reset"),
};

/** Posizioni dell'Anello come le vede l'utente: 1 in alto, poi in senso orario. */
export const RING_POS = ["in alto", "in alto a destra", "a destra", "in basso a destra", "in basso", "in basso a sinistra", "a sinistra", "in alto a sinistra"];
