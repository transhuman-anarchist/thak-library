// Ricerca, filtri, ordinamento e scaffali. Funzioni pure: tutto il filtraggio è lato frontend.
import { fxLabel, type Deck, type Formato, type Plugin, type Preset, type Tag } from "./library";

/** Cosa mostra la vista, scelto dalla barra laterale. */
export type Scope =
  | { kind: "tutti" }
  | { kind: "preferiti" }
  | { kind: "deck"; id: number }
  | { kind: "categoria"; nome: string }
  | { kind: "marca"; nome: string }
  | { kind: "tag"; id: number }
  | { kind: "preset"; strumento: string | null };

/** Filtri della barra degli strumenti, combinabili tra loro (AND). Formati: OR tra quelli scelti. */
export interface Filters {
  formati: Formato[];
  categoria: string | null;
  marca: string | null;
  tag: number | null;
  soloPreferiti: boolean;
}

export const NO_FILTERS: Filters = { formati: [], categoria: null, marca: null, tag: null, soloPreferiti: false };
export const SENZA_CATEGORIA = "Senza categoria";

export const splitCats = (c: string | null): string[] =>
  c ? c.split("|").map((s) => s.trim()).filter(Boolean) : [];

export const normalize = (s: string) => s.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();

/** Voce pronta per il filtraggio: testo di ricerca e categorie precalcolati. */
export interface Item {
  p: Plugin;
  hay: string;
  cats: string[];
}

const collator = new Intl.Collator("it", { sensitivity: "base", numeric: true });

/**
 * Prepara le voci una volta per ogni cambio della libreria, nell'ordinamento di default:
 * preferiti prima, poi per nome; i mancanti in fondo (descrizione §6.8).
 */
export function prepare(plugins: Plugin[], tags: Tag[]): Item[] {
  const tagName = new Map(tags.map((t) => [t.id, t.nome]));
  const items = plugins.map((p) => ({
    p,
    cats: splitCats(p.categoria),
    hay: normalize([p.nome, p.marca ?? "", p.categoria ?? "", ...p.tag.map((t) => tagName.get(t) ?? "")].join(" ")),
  }));
  const rank = (p: Plugin) => (p.stato === "mancante" ? 2 : p.preferito ? 0 : 1);
  return items.sort((a, b) => rank(a.p) - rank(b.p) || collator.compare(a.p.nome, b.p.nome) || a.p.formato.localeCompare(b.p.formato));
}

/** Applica ambito, ricerca e filtri. Nel deck l'ordine è quello del deck. */
export function filterItems(items: Item[], scope: Scope, query: string, f: Filters, decks: Deck[]): Item[] {
  const words = normalize(query).split(/\s+/).filter(Boolean);
  const fmt = f.formati.length ? new Set(f.formati) : null;
  let deckOrder: Map<number, number> | null = null;
  if (scope.kind === "deck") {
    const d = decks.find((x) => x.id === scope.id);
    deckOrder = new Map((d?.plugin ?? []).map((id, i) => [id, i]));
  }

  const out: Item[] = [];
  for (const it of items) {
    const p = it.p;
    switch (scope.kind) {
      case "preset": continue; // solo preset di tono
      case "preferiti": if (!p.preferito) continue; break;
      case "deck": if (!deckOrder!.has(p.id)) continue; break;
      case "categoria": if (!(scope.nome === SENZA_CATEGORIA ? it.cats.length === 0 : it.cats.includes(scope.nome))) continue; break;
      case "marca": if (p.marca !== scope.nome) continue; break;
      case "tag": if (!p.tag.includes(scope.id)) continue; break;
    }
    if (fmt && !fmt.has(p.formato)) continue;
    if (f.soloPreferiti && !p.preferito) continue;
    if (f.categoria && !it.cats.includes(f.categoria)) continue;
    if (f.marca && p.marca !== f.marca) continue;
    if (f.tag != null && !p.tag.includes(f.tag)) continue;
    if (words.length && !words.every((w) => it.hay.includes(w))) continue;
    out.push(it);
  }
  if (deckOrder) out.sort((a, b) => deckOrder!.get(a.p.id)! - deckOrder!.get(b.p.id)!);
  return out;
}

/** Conteggi per la barra laterale e i menu dei filtri (esclusi i mancanti). */
export function facets(items: Item[]) {
  const cat = new Map<string, number>();
  const brand = new Map<string, number>();
  let senza = 0;
  for (const { p, cats } of items) {
    if (p.stato === "mancante") continue;
    if (!cats.length) senza++;
    for (const c of cats) cat.set(c, (cat.get(c) ?? 0) + 1);
    if (p.marca) brand.set(p.marca, (brand.get(p.marca) ?? 0) + 1);
  }
  const sorted = (m: Map<string, number>) => [...m].sort((a, b) => collator.compare(a[0], b[0]));
  return { categorie: sorted(cat), senzaCategoria: senza, marche: sorted(brand) };
}

/** Scaffali: una riga per categoria (un plugin con più categorie compare in più righe). */
export function shelves(items: Item[]): { nome: string; items: Item[] }[] {
  const m = new Map<string, Item[]>();
  for (const it of items) {
    for (const c of it.cats.length ? it.cats : [SENZA_CATEGORIA]) {
      if (!m.has(c)) m.set(c, []);
      m.get(c)!.push(it);
    }
  }
  return [...m]
    .sort((a, b) => (a[0] === SENZA_CATEGORIA ? 1 : b[0] === SENZA_CATEGORIA ? -1 : collator.compare(a[0], b[0])))
    .map(([nome, items]) => ({ nome, items }));
}

/**
 * Preset di tono visibili: nell'ambito "Preset di tono" (eventualmente per strumento), nei
 * Preferiti e nei tag. Con un filtro che vale solo per i plugin (formato, categoria, marca) non
 * compaiono. Ricerca su nome, strumento, note, tag, varianti e FX della catena.
 */
export function filterPresets(presets: Preset[], scope: Scope, query: string, f: Filters, tags: Tag[]): Preset[] {
  if (f.formati.length || f.categoria || f.marca) return [];
  if (scope.kind !== "preset" && scope.kind !== "preferiti" && scope.kind !== "tag") return [];
  const tagName = new Map(tags.map((t) => [t.id, t.nome]));
  const words = normalize(query).split(/\s+/).filter(Boolean);
  const out = presets.filter((p) => {
    if (scope.kind === "preset" && scope.strumento && p.strumento !== scope.strumento) return false;
    if (scope.kind === "preferiti" && !p.preferito) return false;
    if (scope.kind === "tag" && !p.tag.includes(scope.id)) return false;
    if (f.soloPreferiti && !p.preferito) return false;
    if (f.tag != null && !p.tag.includes(f.tag)) return false;
    if (!words.length) return true;
    const hay = normalize(
      [p.nome, p.strumento, p.note, ...p.tag.map((t) => tagName.get(t) ?? ""), ...p.varianti.map((v) => v.nome), ...(p.varianti[0]?.fx ?? []).map((x) => fxLabel(x.chiave))].join(" "),
    );
    return words.every((w) => hay.includes(w));
  });
  return out.sort((a, b) => Number(b.preferito) - Number(a.preferito) || collator.compare(a.nome, b.nome));
}
