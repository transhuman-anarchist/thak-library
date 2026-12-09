import { create } from "zustand";
import { bridgeStatus, type BridgeStatus } from "./bridge";
import { NO_FILTERS, prepare, type Filters, type Item, type Scope } from "./lib/filter";
import { keysApi, type Action, type ActionRef, type KeyFired, type Mapping } from "./lib/keys";
import { api, toneApi, type Library, type Loaded, type LoadMode, type Target } from "./lib/library";
import { synthetic } from "./lib/synthetic";
import { tr } from "./lib/i18n";

export type View = "griglia" | "scaffali" | "mappatura" | "salute" | "live";

/** Cosa si sta assegnando a un tasto. */
export type AssignTarget =
  | { tipo: "plugin" | "preset" | "variante" | "variante_plugin"; id: number; nome: string; contesto?: "take" | null }
  | { tipo: "azione"; command: string; nome: string }
  | { tipo: "forma"; form: string; nome: string };

/** Finestre dei preset di tono. */
export type Dialog =
  | { kind: "salva" }
  | { kind: "modifica"; id: number }
  | { kind: "importa" }
  | { kind: "sostituisci"; preset: number; variante: number | null; target: Target }
  | { kind: "varianti_plugin"; id: number };

/** Finestra di assegnazione: senza `codice` attende la pressione; con `codice` chiede conferma (conflitto). */
export interface Assigning {
  target: AssignTarget;
  codice?: string;
}

export interface MenuState {
  x: number;
  y: number;
  kind: "plugin" | "deck" | "tag" | "preset";
  id: number;
}

interface State {
  lib: Library;
  items: Item[];
  loaded: boolean;
  error: string | null;
  status: BridgeStatus | null;
  scope: Scope;
  query: string;
  filters: Filters;
  view: View;
  selected: number | null;
  menu: MenuState | null;
  stress: boolean;
  /** Ultimo caricamento riuscito: la carta lampeggia (n cambia a ogni caricamento). */
  flash: { id: number; n: number } | null;
  /** Errore del ponte, con il testo esatto (design §10). */
  bridgeError: string | null;
  lastLoad: (Loaded & { nome: string }) | null;
  /** Ultima azione di REAPER lanciata da un tasto. */
  lastAction: { nome: string; ms: number } | null;
  loading: number;
  /** Carte con un caricamento in corso: i clic ripetuti su di esse si ignorano. */
  pending: number[];
  /** Mappature dei tasti (iterazione 4). */
  keymap: Mapping[];
  /** Scorciatoie di REAPER per combinazione: i conflitti. */
  shortcuts: Record<string, ActionRef[]>;
  /** Azioni di REAPER (sezione Main), per assegnarle ai tasti. */
  actions: Action[];
  assigning: Assigning | null;
  dialog: Dialog | null;
  /** Lampo sulla carta del preset appena caricato. */
  flashPreset: { id: number; n: number } | null;
  pendingPreset: number[];
  /** Finestra delle copertine (iterazione 6). */
  coversOpen: boolean;
  /** Caricamento partito da un tasto o dal MIDI e non ancora finito: nome per l'avviso. */
  pendingLoad: string | null;
  /** Finestra del telecomando (iterazione 10). */
  remoteOpen: boolean;
  /** Apprendimento MIDI in corso per questo bersaglio. */
  midiAssigning: AssignTarget | null;
  /** Palette dei comandi aperta (Ctrl+K, iterazione 11). */
  paletteOpen: boolean;
  /** Procedura guidata aperta (iterazione 12). */
  setupOpen: boolean;
  /** Un tono caricato senza scegliere la modalità sostituisce la catena o si aggiunge (impostazioni). */
  toneMode: LoadMode;

  refreshStatus: () => Promise<void>;
  reload: () => Promise<void>;
  set: (p: Partial<Pick<State, "scope" | "query" | "filters" | "view" | "selected" | "menu" | "assigning" | "dialog">>) => void;
  toggleFavorite: (id: number) => Promise<void>;
  run: (op: () => Promise<unknown>) => Promise<void>;
  toggleStress: () => void;
  /** Carica un plugin sulla traccia selezionata o, con `take`, sull'item selezionato. */
  loadPlugin: (id: number, target?: Target) => Promise<void>;
  /** Carica una variante (plugin + preset). */
  loadVariant: (id: number, target?: Target) => Promise<void>;
  loadKeys: () => Promise<void>;
  /**
   * Carica un preset (prima variante) o una sua variante. Senza `mode` usa la modalità delle
   * impostazioni, subito; un `replace` scelto apposta (menu) chiede conferma se non `confirmed`.
   */
  loadPreset: (preset: number, variante?: number | null, mode?: LoadMode, confirmed?: boolean, target?: Target) => Promise<void>;
  togglePresetFavorite: (id: number) => Promise<void>;
  setToneMode: (mode: LoadMode) => Promise<void>;
  /** Rilegge azioni e scorciatoie da REAPER (se collegato), poi i conflitti. */
  refreshReaper: () => Promise<void>;
  /** Assegna subito se non ci sono conflitti, altrimenti apre la conferma. */
  requestAssign: (codice: string, target: AssignTarget) => void;
  assign: (codice: string, target: AssignTarget) => Promise<void>;
  unassign: (codice: string) => Promise<void>;
  onKeyFired: (ev: KeyFired) => void;
}

/** Conflitti di una combinazione: azioni di REAPER e mappatura già presente (diversa dal bersaglio). */
export function conflictsOf(st: Pick<State, "shortcuts" | "keymap">, codice: string, target?: AssignTarget) {
  const reaper = st.shortcuts[codice] ?? [];
  const mine = st.keymap.find((m) => m.codice === codice) ?? null;
  const ref = !target ? null : target.tipo === "azione" ? target.command : target.tipo === "forma" ? target.form : String(target.id);
  const same = mine && target && mine.tipo === target.tipo && mine.ref === ref;
  return { reaper, mine: same ? null : mine };
}

const EMPTY: Library = { plugin: [], tag: [], deck: [], preset: [], varianti: [] };

const withStress = (lib: Library, on: boolean): Item[] =>
  prepare(on ? [...lib.plugin, ...synthetic(2000)] : lib.plugin, lib.tag);

export const useStore = create<State>((set, get) => ({
  lib: EMPTY,
  items: [],
  loaded: false,
  error: null,
  status: null,
  scope: { kind: "tutti" },
  query: "",
  filters: NO_FILTERS,
  view: "griglia",
  selected: null,
  menu: null,
  stress: false,
  flash: null,
  bridgeError: null,
  lastLoad: null,
  lastAction: null,
  loading: 0,
  pending: [],
  keymap: [],
  shortcuts: {},
  actions: [],
  assigning: null,
  dialog: null,
  flashPreset: null,
  pendingPreset: [],
  coversOpen: false,
  remoteOpen: false,
  pendingLoad: null,
  midiAssigning: null,
  paletteOpen: false,
  setupOpen: false,
  toneMode: "replace",

  refreshStatus: async () => {
    try {
      set({ status: await bridgeStatus() });
    } catch {
      set({ status: null });
    }
  },
  reload: async () => {
    try {
      const [lib, mode] = await Promise.all([api.load(), toneApi.getMode().catch(() => null)]);
      set({ lib, items: withStress(lib, get().stress), loaded: true, error: null, toneMode: mode === "append" ? "append" : "replace" });
    } catch (e) {
      set({ error: String(e), loaded: true });
    }
  },
  // scegliere una voce della barra laterale da Salute o Live riporta alla libreria
  set: (p) => set(p.scope && !p.view && (get().view === "salute" || get().view === "live") ? { ...p, view: "griglia" } : p),
  // Aggiornamento ottimistico: la stella risponde subito, poi si salva.
  toggleFavorite: async (id) => {
    const lib = get().lib;
    const p = lib.plugin.find((x) => x.id === id);
    if (!p) return;
    const plugin = lib.plugin.map((x) => (x.id === id ? { ...x, preferito: !x.preferito } : x));
    set({ lib: { ...lib, plugin }, items: withStress({ ...lib, plugin }, get().stress) });
    await get().run(() => api.setFavorite(id, !p.preferito));
  },
  run: async (op) => {
    try {
      await op();
    } catch (e) {
      set({ error: String(e) });
    }
    await get().reload();
  },
  loadVariant: async (vid, target = "track") => {
    const v = get().lib.varianti.find((x) => x.id === vid);
    if (!v || get().pending.includes(v.plugin_id)) return;
    const id = v.plugin_id;
    const p = get().lib.plugin.find((x) => x.id === id);
    set({ loading: get().loading + 1, pending: [...get().pending, id] });
    try {
      const r = await api.loadVariant(vid, target);
      set({ flash: { id, n: (get().flash?.n ?? 0) + 1 }, bridgeError: null, lastLoad: { ...r, nome: `${p?.nome ?? ""} (${v.nome})` }, lastAction: null });
    } catch (e) {
      set({ bridgeError: String(e) });
    } finally {
      set({ loading: get().loading - 1, pending: get().pending.filter((x) => x !== id) });
    }
  },
  loadPlugin: async (id, target = "track") => {
    if (get().pending.includes(id)) return; // clic ripetuto mentre la stessa carta sta caricando
    const p = get().lib.plugin.find((x) => x.id === id);
    set({ loading: get().loading + 1, pending: [...get().pending, id] });
    try {
      const r = await api.loadPlugin(id, target);
      set({ flash: { id, n: (get().flash?.n ?? 0) + 1 }, bridgeError: null, lastLoad: { ...r, nome: p?.nome ?? "" }, lastAction: null });
    } catch (e) {
      set({ bridgeError: String(e) });
    } finally {
      set({ loading: get().loading - 1, pending: get().pending.filter((x) => x !== id) });
    }
  },
  loadPreset: async (preset, variante = null, chosen, confirmed = false, target = "track") => {
    const mode = chosen ?? get().toneMode;
    if (mode === "replace" && chosen && !confirmed) {
      set({ dialog: { kind: "sostituisci", preset, variante, target } });
      return;
    }
    if (get().pendingPreset.includes(preset)) return; // clic ripetuto durante il caricamento
    const pr = get().lib.preset.find((x) => x.id === preset);
    const v = variante != null ? pr?.varianti.find((x) => x.id === variante) : null;
    set({ loading: get().loading + 1, pendingPreset: [...get().pendingPreset, preset], dialog: null });
    try {
      const r = await toneApi.load(variante != null ? null : preset, variante, mode, target);
      set({
        flashPreset: { id: preset, n: (get().flashPreset?.n ?? 0) + 1 },
        bridgeError: null,
        lastAction: null,
        lastLoad: { ...r, nome: `${pr?.nome ?? tr("tono")}${v ? ` (${v.nome})` : ""}${mode === "replace" ? ` · ${tr("sostituita")}` : ""}` },
      });
    } catch (e) {
      set({ bridgeError: String(e) });
    } finally {
      set({ loading: get().loading - 1, pendingPreset: get().pendingPreset.filter((x) => x !== preset) });
    }
  },
  setToneMode: async (mode) => {
    set({ toneMode: mode });
    try {
      await toneApi.setMode(mode);
    } catch (e) {
      set({ error: String(e) });
    }
  },
  togglePresetFavorite: async (id) => {
    const lib = get().lib;
    const p = lib.preset.find((x) => x.id === id);
    if (!p) return;
    set({ lib: { ...lib, preset: lib.preset.map((x) => (x.id === id ? { ...x, preferito: !x.preferito } : x)) } });
    await get().run(() => toneApi.setFavorite(id, !p.preferito));
  },
  loadKeys: async () => {
    try {
      const [keymap, shortcuts] = await Promise.all([keysApi.list(), keysApi.shortcuts()]);
      set({ keymap: keymap ?? [], shortcuts: shortcuts ?? {} });
    } catch (e) {
      set({ error: String(e) });
    }
  },
  refreshReaper: async () => {
    try {
      set({ actions: (await keysApi.actions(true)) ?? [] });
    } catch (e) {
      set({ error: String(e) });
    }
    await get().loadKeys();
  },
  requestAssign: (codice, target) => {
    const c = conflictsOf(get(), codice, target);
    if (c.reaper.length || c.mine) set({ assigning: { target, codice } });
    else void get().assign(codice, target);
  },
  assign: async (codice, target) => {
    set({ assigning: null });
    const m: Mapping =
      target.tipo === "azione"
        ? { codice, tipo: "azione", ref: target.command, nome: target.nome }
        : target.tipo === "forma"
          ? { codice, tipo: "forma", ref: target.form, nome: null }
          : { codice, tipo: target.tipo, ref: String(target.id), nome: null, contesto: target.contesto ?? null };
    try {
      await keysApi.set(m);
    } catch (e) {
      set({ error: String(e) });
    }
    await get().loadKeys();
  },
  unassign: async (codice) => {
    try {
      await keysApi.remove(codice);
    } catch (e) {
      set({ error: String(e) });
    }
    await get().loadKeys();
  },
  onKeyFired: (ev) => {
    set({ pendingLoad: null });
    if (!ev.ok) {
      set({ bridgeError: ev.error ?? `${ev.codice}: ${tr("errore")}` });
      return;
    }
    const m = ev.mapping;
    if ((m?.tipo === "plugin" || m?.tipo === "variante_plugin") && ev.loaded) {
      const v = m.tipo === "variante_plugin" ? get().lib.varianti.find((x) => String(x.id) === m.ref) : null;
      const id = v ? v.plugin_id : Number(m.ref);
      const p = get().lib.plugin.find((x) => x.id === id);
      const nome = `${p?.nome ?? ""}${v ? ` (${v.nome})` : ""}`;
      set({ flash: { id, n: (get().flash?.n ?? 0) + 1 }, bridgeError: null, lastLoad: { ...ev.loaded, nome }, lastAction: null });
    } else if ((m?.tipo === "preset" || m?.tipo === "variante") && ev.loaded) {
      const lib = get().lib;
      const pr = m.tipo === "preset" ? lib.preset.find((x) => String(x.id) === m.ref) : lib.preset.find((x) => x.varianti.some((v) => String(v.id) === m.ref));
      const v = m.tipo === "variante" ? pr?.varianti.find((x) => String(x.id) === m.ref) : null;
      if (pr) set({ flashPreset: { id: pr.id, n: (get().flashPreset?.n ?? 0) + 1 } });
      set({ bridgeError: null, lastAction: null, lastLoad: { ...ev.loaded, nome: `${pr?.nome ?? tr("tono")}${v ? ` (${v.nome})` : ""}` } });
    } else if (m?.tipo === "azione") {
      set({ bridgeError: null, lastAction: { nome: m.nome ?? m.ref, ms: ev.ms } });
    }
  },
  // Solo in sviluppo (Ctrl+Maiusc+S): aggiunge 2000 carte finte per provare lo scorrimento.
  toggleStress: () => {
    const stress = !get().stress;
    set({ stress, items: withStress(get().lib, stress) });
  },
}));
