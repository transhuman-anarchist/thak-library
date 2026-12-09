import { invoke } from "@tauri-apps/api/core";
import { lang, tr } from "./i18n";

/**
 * Tasti (descrizione §6.3). Una combinazione si scrive `Ctrl+Alt+Shift+<codice>`, con i
 * modificatori sempre in quest'ordine e il codice fisico W3C (`KeyboardEvent.code`): è la stessa
 * forma salvata dal backend. Il layout italiano serve solo per le etichette.
 */

export interface Mapping {
  codice: string;
  tipo: "plugin" | "azione" | "preset" | "variante" | "forma" | "variante_plugin";
  ref: string;
  nome: string | null;
  /** Destinazione: assente = traccia selezionata, `take` = item selezionato (iterazione 9). */
  contesto?: string | null;
}

/** I tipi di mappatura che caricano qualcosa, e quindi hanno una destinazione. */
export const LOADS = ["plugin", "variante_plugin", "preset", "variante"] as const;

export interface Action {
  id: number;
  name: string;
  named?: string | null;
  keys: string[];
}

export interface ActionRef {
  command: string;
  name: string;
}

export interface HotkeyStatus {
  active: boolean;
  foreground: string;
  typing: boolean;
  registered: string[];
  failed: string[];
  last: string | null;
}

export interface KeyFired {
  codice: string;
  origine: "inapp" | "globale" | "midi" | "telecomando";
  mapping: Mapping | null;
  ok: boolean;
  error: string | null;
  loaded: import("./library").Loaded | null;
  ms: number;
}

export const keysApi = {
  list: () => invoke<Mapping[]>("keymap_list"),
  set: (mapping: Mapping) => invoke<void>("keymap_set", { mapping }),
  remove: (codice: string) => invoke<void>("keymap_delete", { codice }),
  trigger: (codice: string) => invoke<void>("keymap_trigger", { codice }),
  status: () => invoke<HotkeyStatus>("hotkeys_status"),
  actions: (refresh: boolean) => invoke<Action[]>("reaper_actions", { refresh }),
  shortcuts: () => invoke<Record<string, ActionRef[]>>("reaper_shortcuts"),
};

// ------------------------------------------------------------------ layout QWERTY italiano

export interface KeyDef {
  code: string;
  /** Etichetta sul tasto (layout italiano). */
  label: string;
  /** Larghezza in unità (1 = tasto standard). */
  w?: number;
  /** Modificatore o tasto non assegnabile. */
  fixed?: boolean;
}

const k = (code: string, label: string, w?: number, fixed?: boolean): KeyDef => ({ code, label, w, fixed });
const letters = (s: string) => [...s].map((c) => k(`Key${c}`, c));
const gap = (w: number): KeyDef => ({ code: "", label: "", w, fixed: true });

/** Blocco principale, con riga delle funzioni. Le righe sono larghe 15 unità. */
export const MAIN_ROWS: KeyDef[][] = [
  [k("Escape", "Esc"), gap(1), ...[1, 2, 3, 4].map((n) => k(`F${n}`, `F${n}`)), gap(0.5), ...[5, 6, 7, 8].map((n) => k(`F${n}`, `F${n}`)), gap(0.5), ...[9, 10, 11, 12].map((n) => k(`F${n}`, `F${n}`))],
  [k("Backquote", "\\"), ...[1, 2, 3, 4, 5, 6, 7, 8, 9, 0].map((n) => k(`Digit${n}`, String(n))), k("Minus", "'"), k("Equal", "ì"), k("Backspace", "⌫", 2)],
  [k("Tab", "Tab", 1.5), ...letters("QWERTYUIOP"), k("BracketLeft", "è"), k("BracketRight", "+"), k("Enter", "Invio", 1.5)],
  [k("CapsLock", "Bloc", 1.75, true), ...letters("ASDFGHJKL"), k("Semicolon", "ò"), k("Quote", "à"), k("Backslash", "ù"), gap(1.25)],
  [k("ShiftLeft", "Shift", 1.25, true), k("IntlBackslash", "<"), ...letters("ZXCVBNM"), k("Comma", ","), k("Period", "."), k("Slash", "-"), k("ShiftRight", "Shift", 2.75, true)],
  [k("ControlLeft", "Ctrl", 1.5, true), k("MetaLeft", "Win", 1.25, true), k("AltLeft", "Alt", 1.25, true), k("Space", "Spazio", 6), k("AltRight", "AltGr", 1.25, true), k("ContextMenu", "Menu", 1.25, true), k("ControlRight", "Ctrl", 2.5, true)],
];

/** Tasti di navigazione e frecce (3 unità di larghezza). */
export const NAV_ROWS: KeyDef[][] = [
  [gap(3)],
  [k("Insert", "Ins"), k("Home", "Home"), k("PageUp", "PgSu")],
  [k("Delete", "Canc"), k("End", "Fine"), k("PageDown", "PgGiù")],
  [gap(3)],
  [gap(1), k("ArrowUp", "↑"), gap(1)],
  [k("ArrowLeft", "←"), k("ArrowDown", "↓"), k("ArrowRight", "→")],
];

/** Tastierino numerico (4 unità). Invio del tastierino non è assegnabile: Windows non lo distingue da Invio. */
export const NUM_ROWS: KeyDef[][] = [
  [gap(4)],
  [k("NumLock", "Bloc", 1, true), k("NumpadDivide", "/"), k("NumpadMultiply", "*"), k("NumpadSubtract", "-")],
  [k("Numpad7", "7"), k("Numpad8", "8"), k("Numpad9", "9"), k("NumpadAdd", "+")],
  [k("Numpad4", "4"), k("Numpad5", "5"), k("Numpad6", "6"), gap(1)],
  [k("Numpad1", "1"), k("Numpad2", "2"), k("Numpad3", "3"), k("NumpadEnter", "Inv", 1, true)],
  [k("Numpad0", "0", 2), k("NumpadDecimal", "."), gap(1)],
];

const ALL = [...MAIN_ROWS, ...NAV_ROWS, ...NUM_ROWS].flat().filter((d) => d.code);
const LABEL = new Map(ALL.map((d) => [d.code, d.label]));
export const ASSIGNABLE = new Set(ALL.filter((d) => !d.fixed).map((d) => d.code));

export interface Mods {
  ctrl: boolean;
  alt: boolean;
  shift: boolean;
}

export function combo(code: string, m: Mods): string {
  return `${m.ctrl ? "Ctrl+" : ""}${m.alt ? "Alt+" : ""}${m.shift ? "Shift+" : ""}${code}`;
}

export function parseCombo(c: string): Mods & { code: string } {
  const parts = c.split("+");
  const code = parts.pop() ?? "";
  return { code, ctrl: parts.includes("Ctrl"), alt: parts.includes("Alt"), shift: parts.includes("Shift") };
}

/** Combinazione di un evento di tastiera, o null se il tasto non è assegnabile (modificatori, Bloc…). */
export function comboFromEvent(e: Pick<KeyboardEvent, "code" | "ctrlKey" | "altKey" | "shiftKey">): string | null {
  if (!ASSIGNABLE.has(e.code)) return null;
  return combo(e.code, { ctrl: e.ctrlKey, alt: e.altKey, shift: e.shiftKey });
}

/** Nomi dei tasti della tastiera italiana, in inglese quando l'interfaccia è in inglese. */
const KEY_EN: Record<string, string> = { Invio: "Enter", Bloc: "Caps", Spazio: "Space", Canc: "Del", Fine: "End", PgSu: "PgUp", "PgGiù": "PgDn", Inv: "Ent" };
export const keyText = (label: string) => (lang() === "en" ? KEY_EN[label] ?? label : label);

export function keyLabel(code: string): string {
  const l = keyText(LABEL.get(code) ?? code);
  return code.startsWith("Numpad") ? `${lang() === "en" ? "Num" : "Tn"} ${l}` : l;
}

/** Forma breve per il badge della carta (design §5: `⇧F`). */
export function formatCombo(c: string): string {
  const p = parseCombo(c);
  const label = keyLabel(p.code);
  return `${p.ctrl ? "Ctrl+" : ""}${p.alt ? "Alt+" : ""}${p.shift ? "⇧" : ""}${label.length === 1 ? label.toUpperCase() : label}`;
}

/** Un tasto senza Ctrl né Alt scrive testo: in REAPER si sospende mentre il fuoco è in un campo di testo. */
export function writesText(c: string): boolean {
  const p = parseCombo(c);
  return !p.ctrl && !p.alt;
}

/** Ricerca tra le azioni di REAPER per nome (tutte le parole) o per ID di comando. */
export function searchActions(actions: Action[], q: string, limit = 60): Action[] {
  const s = q.trim().toLowerCase();
  if (!s) return [];
  const words = s.split(/\s+/);
  const out: Action[] = [];
  for (const a of actions) {
    const id = String(a.id);
    const hit =
      id === s || id.startsWith(s) || (a.named ?? "").toLowerCase().includes(s) || words.every((w) => a.name.toLowerCase().includes(w));
    if (hit) {
      out.push(a);
      if (out.length >= limit) break;
    }
  }
  return out;
}

/** Comando da salvare per un'azione: il nome `_RS…` per script e azioni personalizzate (stabile), altrimenti l'ID. */
export const actionCommand = (a: Action) => a.named ?? String(a.id);

/** Nome leggibile di ciò a cui punta una mappatura. */
export function mappingLabel(m: Mapping, lib: import("./library").Library): string {
  const base = mappingBase(m, lib);
  return m.contesto === "take" ? `${base} · TAKE` : base;
}

function mappingBase(m: Mapping, lib: import("./library").Library): string {
  switch (m.tipo) {
    case "variante_plugin": {
      const v = lib.varianti.find((x) => String(x.id) === m.ref);
      const p = v ? lib.plugin.find((x) => x.id === v.plugin_id) : null;
      return v ? `${p?.nome ?? "plugin"} · ${v.nome}` : `${tr("variante")} ${m.ref}`;
    }
    case "plugin":
      return lib.plugin.find((p) => String(p.id) === m.ref)?.nome ?? `plugin ${m.ref}`;
    case "preset":
      return lib.preset.find((p) => String(p.id) === m.ref)?.nome ?? `${tr("tono")} ${m.ref}`;
    case "variante": {
      const p = lib.preset.find((x) => x.varianti.some((v) => String(v.id) === m.ref));
      const v = p?.varianti.find((x) => String(x.id) === m.ref);
      return p && v ? `${p.nome} · ${v.nome}` : `${tr("variante")} ${m.ref}`;
    }
    case "forma":
      return `${tr("Forma")}: ${tr({ sidecar: "Sidecar", mini: "Mini", anello: "Anello", finestra: "Finestra" }[m.ref] ?? m.ref)}`;
    default:
      return m.nome ?? m.ref;
  }
}
