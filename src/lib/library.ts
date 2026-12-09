import { invoke } from "@tauri-apps/api/core";
import { tr } from "./i18n";

export type Formato = "VST2" | "VST3" | "CLAP" | "JSFX";
export const FORMATI: Formato[] = ["VST2", "VST3", "CLAP", "JSFX"];

export interface Plugin {
  id: number;
  chiave: string;
  nome: string;
  marca: string | null;
  formato: Formato;
  strumento: boolean;
  categoria: string | null;
  stato: "ok" | "mancante" | "cattura_fallita" | "non_caricabile";
  immagine: string | null;
  /** Immagine scelta dall'utente: la cattura non la sovrascrive. */
  immagine_manuale: boolean;
  /** GUI generica di Windows (cursori grigi dei plugin di REAPER e dei JSFX): carta scura col nome sopra. */
  immagine_generica: boolean;
  /** Perché l'ultima cattura è fallita. */
  motivo: string | null;
  preferito: boolean;
  tag: number[];
}

export interface Tag {
  id: number;
  nome: string;
}

export interface Deck {
  id: number;
  nome: string;
  fissato: boolean;
  plugin: number[];
}

export const STRUMENTI = ["basso", "chitarra", "voce", "batteria", "bus", "master", "altro"] as const;
export type Strumento = (typeof STRUMENTI)[number];

export interface ChainFx {
  chiave: string;
  plugin_id: number | null;
}

export interface Variante {
  id: number;
  nome: string;
  /** Percorso relativo a FXChains, con `/`. */
  path: string;
  fx: ChainFx[];
  mancante: boolean;
}

/** Preset di tono (descrizione §6.4). La prima variante è quella che si carica di default. */
export interface Preset {
  id: number;
  nome: string;
  strumento: Strumento;
  note: string;
  tag: number[];
  preferito: boolean;
  copertina_plugin_id: number | null;
  varianti: Variante[];
  creato_il: number;
}

/** Variante di un plugin singolo (iterazione 9): lo stesso plugin con un preset. */
export interface PluginVariant {
  id: number;
  plugin_id: number;
  nome: string;
  /** Nome come nel menu dei preset di REAPER, o percorso di un `.vstpreset`. */
  preset: string;
  fonte: "reaper" | "fabbrica" | "rpl" | "vstpreset" | "manuale";
}

/** Preset trovato nei file per un plugin, da cui creare una variante. */
export interface FoundPreset {
  nome: string;
  preset: string;
  fonte: PluginVariant["fonte"];
  gruppo: string | null;
}

export const FONTE_LABEL: Record<PluginVariant["fonte"], string> = {
  reaper: "REAPER",
  fabbrica: "FABBRICA",
  rpl: "RPL",
  vstpreset: "VSTPRESET",
  manuale: "A MANO",
};

export interface Library {
  plugin: Plugin[];
  tag: Tag[];
  deck: Deck[];
  preset: Preset[];
  varianti: PluginVariant[];
}

/** Destinazione di un caricamento: traccia selezionata o item selezionato (take FX, iterazione 9). */
export type Target = "track" | "take";

/** Plugin di copertina: quello scelto, altrimenti il primo FX della catena presente nell'indice. */
export function coverPluginId(p: Preset): number | null {
  return p.copertina_plugin_id ?? p.varianti[0]?.fx.find((f) => f.plugin_id != null)?.plugin_id ?? null;
}

/** Nome leggibile di un FX della catena: `VST3: Pro-Q 4 (FabFilter)` → `Pro-Q 4`. */
export function fxLabel(chiave: string): string {
  const tail = chiave.replace(/^[A-Z0-9]+i?:\s*/, "");
  return tail.replace(/\s*\([^)]*\)\s*$/, "") || tail;
}

export interface Loaded {
  track_guid: string;
  track_name: string;
  track_created: boolean;
  fx_guid: string;
  fx_name: string;
  ms: number;
  target: Target;
  take_name: string | null;
  preset: string | null;
}

export const api = {
  loadPlugin: (id: number, target: Target = "track") => invoke<Loaded>("load_plugin", { id, target }),
  loadVariant: (id: number, target: Target = "track") => invoke<Loaded>("load_variant", { id, target }),
  load: () => invoke<Library>("library_load"),
  setFavorite: (id: number, on: boolean) => invoke<void>("plugin_set_favorite", { id, on }),
  tagCreate: (nome: string) => invoke<number>("tag_create", { nome }),
  tagDelete: (id: number) => invoke<void>("tag_delete", { id }),
  tagAssign: (plugin: number, tag: number, on: boolean) => invoke<void>("tag_assign", { plugin, tag, on }),
  deckCreate: (nome: string) => invoke<number>("deck_create", { nome }),
  deckRename: (id: number, nome: string) => invoke<void>("deck_rename", { id, nome }),
  deckSetPinned: (id: number, on: boolean) => invoke<void>("deck_set_pinned", { id, on }),
  deckDelete: (id: number) => invoke<void>("deck_delete", { id }),
  deckReorder: (ids: number[]) => invoke<void>("deck_reorder", { ids }),
  deckAdd: (deck: number, plugin: number) => invoke<void>("deck_add", { deck, plugin }),
  deckRemove: (deck: number, plugin: number) => invoke<void>("deck_remove", { deck, plugin }),
  rescan: () => invoke<unknown>("index_rescan"),
};

export const variantApi = {
  presets: (id: number) => invoke<FoundPreset[]>("plugin_presets", { id }),
  add: (plugin: number, nome: string, preset: string, fonte: PluginVariant["fonte"]) => invoke<number>("variant_add", { plugin, nome, preset, fonte }),
  rename: (id: number, nome: string) => invoke<void>("variant_plugin_rename", { id, nome }),
  remove: (id: number) => invoke<void>("variant_plugin_delete", { id }),
  reorder: (ids: number[]) => invoke<void>("variant_plugin_reorder", { ids }),
};

export type LoadMode = "append" | "replace";

export const toneApi = {
  save: (nome: string, strumento: Strumento, note: string, tags: number[], variante: string) =>
    invoke<number>("tone_save", { nome, strumento, note, tags, variante }),
  addVariant: (preset: number, nome: string) => invoke<number>("tone_add_variant", { preset, nome }),
  load: (preset: number | null, variante: number | null, mode: LoadMode, target: Target = "track") =>
    invoke<Loaded>("tone_load", { preset, variante, mode, target }),
  getMode: () => invoke<LoadMode>("tone_mode_get"),
  setMode: (mode: LoadMode) => invoke<void>("tone_mode_set", { mode }),
  update: (id: number, nome: string, strumento: Strumento, note: string) => invoke<void>("tone_update", { id, nome, strumento, note }),
  setTags: (id: number, tags: number[]) => invoke<void>("tone_set_tags", { id, tags }),
  setFavorite: (id: number, on: boolean) => invoke<void>("tone_set_favorite", { id, on }),
  setCover: (id: number, plugin: number | null) => invoke<void>("tone_set_cover", { id, plugin }),
  remove: (id: number) => invoke<void>("tone_delete", { id }),
  variantRename: (id: number, nome: string) => invoke<void>("variant_rename", { id, nome }),
  variantReorder: (preset: number, ids: number[]) => invoke<void>("variant_reorder", { preset, ids }),
  variantDelete: (id: number) => invoke<void>("variant_delete", { id }),
  importScan: () => invoke<string[]>("tone_import_scan"),
  import: (paths: string[]) => invoke<number>("tone_import", { paths }),
};

// ---------------------------------------------------------------- copertine (iterazione 6)

export type CaptureMode = "nuovi" | "falliti" | "tutti";

export interface CaptureProgress {
  attivo: boolean;
  fatti: number;
  totale: number;
  riusciti: number;
  falliti: number;
  corrente: string | null;
  ultimo_errore: string | null;
  errore: string | null;
  interrotto: boolean;
}

export interface CaptureInfo {
  counts: { totale: number; con_immagine: number; falliti: number; da_fare: number };
  attesa_ms: number;
  progress: CaptureProgress;
}

export const captureApi = {
  info: () => invoke<CaptureInfo>("capture_info"),
  start: (mode: CaptureMode, attesaMs: number) => invoke<void>("capture_start", { mode, attesaMs }),
  stop: () => invoke<void>("capture_stop"),
  imageSet: (plugin: number, data: number[]) => invoke<string>("image_set", { plugin, data }),
  imageClear: (plugin: number) => invoke<void>("image_clear", { plugin }),
};

/** Larghezza massima dell'immagine scelta dall'utente (come per le catture). */
const MAX_W = 800;

/** Converte un'immagine trascinata (PNG, JPG, WebP, GIF…) in WebP con il canvas di WebView2. */
export async function imageFileToWebp(file: File): Promise<number[]> {
  if (!file.type.startsWith("image/")) throw new Error(tr("{f} non è un'immagine", { f: file.name }));
  const bmp = await createImageBitmap(file);
  const scale = Math.min(1, MAX_W / bmp.width);
  const c = document.createElement("canvas");
  c.width = Math.max(1, Math.round(bmp.width * scale));
  c.height = Math.max(1, Math.round(bmp.height * scale));
  c.getContext("2d")!.drawImage(bmp, 0, 0, c.width, c.height);
  bmp.close();
  const blob = await new Promise<Blob | null>((r) => c.toBlob(r, "image/webp", 0.85));
  if (!blob || blob.type !== "image/webp") throw new Error(tr("conversione in WebP non riuscita"));
  return Array.from(new Uint8Array(await blob.arrayBuffer()));
}
