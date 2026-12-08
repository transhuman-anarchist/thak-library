import { describe, expect, it } from "vitest";
import { facets, filterItems, NO_FILTERS, prepare, SENZA_CATEGORIA, shelves } from "./filter";
import type { Deck, Plugin } from "./library";
import { synthetic } from "./synthetic";

const P = (id: number, nome: string, o: Partial<Plugin> = {}): Plugin => ({
  id, chiave: `VST3: ${nome}`, nome, marca: null, formato: "VST3", strumento: false, categoria: null,
  stato: "ok", immagine: null, immagine_manuale: false, immagine_generica: false, motivo: null, preferito: false, tag: [], ...o,
});

const plugins = [
  P(1, "Pro-Q 4", { marca: "FabFilter", categoria: "EQ" }),
  P(2, "ReaEQ", { marca: "Cockos", categoria: "EQ", formato: "VST2" }),
  P(3, "Saturn 2", { marca: "FabFilter", categoria: "Distortion|Dynamics", preferito: true, tag: [7] }),
  P(4, "Città Reverb", { formato: "JSFX" }),
  P(5, "Guitar Rig 7", { marca: "Native Instruments", stato: "mancante", preferito: true }),
];
const items = prepare(plugins, [{ id: 7, nome: "Basso" }]);
const names = (xs: { p: Plugin }[]) => xs.map((x) => x.p.nome);
const all = { kind: "tutti" } as const;

describe("ordinamento di default", () => {
  it("preferiti prima, poi per nome, mancanti in fondo", () => {
    expect(names(items)).toEqual(["Saturn 2", "Città Reverb", "Pro-Q 4", "ReaEQ", "Guitar Rig 7"]);
  });
});

describe("ricerca", () => {
  it("su nome, marca, categoria e tag, senza accenti né maiuscole", () => {
    expect(names(filterItems(items, all, "fabfilter", NO_FILTERS, []))).toEqual(["Saturn 2", "Pro-Q 4"]);
    expect(names(filterItems(items, all, "eq cockos", NO_FILTERS, []))).toEqual(["ReaEQ"]);
    expect(names(filterItems(items, all, "citta", NO_FILTERS, []))).toEqual(["Città Reverb"]);
    expect(names(filterItems(items, all, "dynamics", NO_FILTERS, []))).toEqual(["Saturn 2"]);
    expect(names(filterItems(items, all, "basso", NO_FILTERS, []))).toEqual(["Saturn 2"]);
  });
});

describe("filtri combinabili", () => {
  it("formato (OR) e marca, categoria, tag, preferiti (AND)", () => {
    expect(names(filterItems(items, all, "", { ...NO_FILTERS, formati: ["VST2", "JSFX"] }, []))).toEqual(["Città Reverb", "ReaEQ"]);
    expect(names(filterItems(items, all, "", { ...NO_FILTERS, marca: "FabFilter", categoria: "EQ" }, []))).toEqual(["Pro-Q 4"]);
    expect(names(filterItems(items, all, "", { ...NO_FILTERS, tag: 7 }, []))).toEqual(["Saturn 2"]);
    expect(names(filterItems(items, all, "", { ...NO_FILTERS, soloPreferiti: true }, []))).toEqual(["Saturn 2", "Guitar Rig 7"]);
  });
});

describe("ambiti della barra laterale", () => {
  const decks: Deck[] = [{ id: 1, nome: "Mix", fissato: false, plugin: [2, 1] }];
  it("preferiti, deck (nel suo ordine), categoria, senza categoria, marca", () => {
    expect(names(filterItems(items, { kind: "preferiti" }, "", NO_FILTERS, []))).toEqual(["Saturn 2", "Guitar Rig 7"]);
    expect(names(filterItems(items, { kind: "deck", id: 1 }, "", NO_FILTERS, decks))).toEqual(["ReaEQ", "Pro-Q 4"]);
    expect(names(filterItems(items, { kind: "categoria", nome: "Dynamics" }, "", NO_FILTERS, []))).toEqual(["Saturn 2"]);
    expect(names(filterItems(items, { kind: "categoria", nome: SENZA_CATEGORIA }, "", NO_FILTERS, []))).toEqual(["Città Reverb", "Guitar Rig 7"]);
    expect(names(filterItems(items, { kind: "marca", nome: "Cockos" }, "", NO_FILTERS, []))).toEqual(["ReaEQ"]);
  });
});

describe("conteggi e scaffali", () => {
  it("categorie multiple e righe per categoria", () => {
    const f = facets(items);
    expect(f.categorie).toEqual([["Distortion", 1], ["Dynamics", 1], ["EQ", 2]]);
    expect(f.senzaCategoria).toBe(1);
    expect(shelves(items).map((s) => `${s.nome}:${s.items.length}`)).toEqual(["Distortion:1", "Dynamics:1", "EQ:2", `${SENZA_CATEGORIA}:2`]);
  });
});

describe("accettazione: filtraggio di 2000 elementi in meno di 50 ms", () => {
  it("ricerca e filtri su 2000 plugin", () => {
    const big = prepare(synthetic(2000), []);
    const queries = ["", "a", "fab", "comp", "eq vst", "zzz", "pro q", "reverb", "dyn", "e"];
    const times: number[] = [];
    for (const q of queries) {
      const t0 = performance.now();
      filterItems(big, all, q, { ...NO_FILTERS, formati: q.length % 2 ? ["VST3"] : [] }, []);
      times.push(performance.now() - t0);
    }
    const worst = Math.max(...times);
    console.log(`2000 plugin, ${queries.length} filtraggi: peggiore ${worst.toFixed(2)} ms`);
    expect(worst).toBeLessThan(50);
  });
});
