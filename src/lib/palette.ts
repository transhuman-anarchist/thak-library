/**
 * Palette dei comandi (P9, Ctrl+K): plugin, varianti, preset di tono, azioni di REAPER e comandi
 * dell'app in un solo elenco. Qui la ricerca, pura e provata; i comandi li costruisce il componente.
 */

export type PaletteKind = "app" | "plugin" | "variante_plugin" | "preset" | "variante" | "azione";

export interface PaletteEntry {
  /** Unico e stabile: serve per i recenti (`plugin:12`, `azione:40044`, `app:live`). */
  id: string;
  kind: PaletteKind;
  label: string;
  /** Marca e formato, strumento, ID di comando… */
  detail: string;
  /** Altre parole che trovano la voce (sinonimi, categoria). */
  keywords?: string;
  fav?: boolean;
}

export const KIND_LABEL: Record<PaletteKind, string> = {
  app: "APP",
  plugin: "PLUGIN",
  variante_plugin: "VARIANTE",
  preset: "TONO",
  variante: "TONO",
  azione: "REAPER",
};

/** Minuscole e senza accenti: "modalità" trova "modalita". */
export const norm = (s: string) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

/**
 * Voci che contengono tutte le parole della ricerca, dalla più pertinente. Con la ricerca vuota:
 * i recenti, poi i comandi dell'app, poi i preferiti.
 */
export function rankPalette<T extends PaletteEntry>(entries: T[], query: string, recent: string[] = [], limit = 60): T[] {
  const q = norm(query.trim());
  const rec = new Map(recent.map((id, i) => [id, i]));
  if (!q) {
    const r = recent.map((id) => entries.find((e) => e.id === id)).filter((e): e is T => !!e);
    const rest = entries.filter((e) => !rec.has(e.id) && (e.kind === "app" || e.fav));
    rest.sort((a, b) => Number(b.kind === "app") - Number(a.kind === "app") || a.label.localeCompare(b.label));
    return [...r, ...rest].slice(0, limit);
  }
  const words = q.split(/\s+/);
  const scored: { e: T; s: number }[] = [];
  for (const e of entries) {
    const label = norm(e.label);
    const hay = `${label} ${norm(e.detail)} ${e.keywords ? norm(e.keywords) : ""}`;
    if (!words.every((w) => hay.includes(w))) continue;
    let s = 0;
    if (label === q) s += 120;
    else if (label.startsWith(q)) s += 100;
    else if (new RegExp(`(^|[^a-z0-9])${q.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}`).test(label)) s += 70;
    else if (label.includes(q)) s += 45;
    else if (words.every((w) => label.includes(w))) s += 30;
    if (e.fav) s += 6;
    if (rec.has(e.id)) s += 12 - Math.min(rec.get(e.id)!, 10);
    // le azioni di REAPER sono migliaia: passano davanti a plugin, toni e comandi solo col prefisso del nome
    if (e.kind === "azione") s -= 30;
    scored.push({ e, s });
  }
  scored.sort((a, b) => b.s - a.s || a.e.label.length - b.e.label.length || a.e.label.localeCompare(b.e.label));
  return scored.slice(0, limit).map((x) => x.e);
}

/** I recenti in testa, senza doppioni, al massimo `max`. */
export function pushRecent(recent: string[], id: string, max = 12): string[] {
  return [id, ...recent.filter((x) => x !== id)].slice(0, max);
}
