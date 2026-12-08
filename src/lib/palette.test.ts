import { describe, expect, it } from "vitest";
import { pushRecent, rankPalette, type PaletteEntry } from "./palette";
import { liveView, type LiveVoce } from "./live";

const E = (id: string, kind: PaletteEntry["kind"], label: string, detail = "", extra: Partial<PaletteEntry> = {}): PaletteEntry => ({ id, kind, label, detail, ...extra });

const entries: PaletteEntry[] = [
  E("plugin:1", "plugin", "ReaEQ", "Cockos · VST2"),
  E("plugin:2", "plugin", "Pro-Q 4", "FabFilter · VST3", { fav: true }),
  E("plugin:3", "plugin", "ReaComp", "Cockos · VST2"),
  E("preset:1", "preset", "Basso pulito", "basso"),
  E("azione:40044", "azione", "Transport: Play/stop", "40044"),
  E("azione:1", "azione", "Item: Split items at edit cursor (equalize)", "40757"),
  E("app:live", "app", "Apri lo schermo live", "modalità live", { keywords: "concerto palco" }),
  E("app:salute", "app", "Vista Salute", ""),
];

describe("palette", () => {
  it("trova per tutte le parole, il prefisso del nome prima", () => {
    expect(rankPalette(entries, "rea").map((e) => e.id).slice(0, 2)).toEqual(["plugin:1", "plugin:3"]);
    expect(rankPalette(entries, "eq")[0].id).toBe("plugin:1");
    expect(rankPalette(entries, "play stop").map((e) => e.id)).toEqual(["azione:40044"]);
    expect(rankPalette(entries, "fabfilter")[0].id).toBe("plugin:2");
  });

  it("ignora maiuscole e accenti e usa le parole chiave", () => {
    expect(rankPalette(entries, "MODALITA")[0].id).toBe("app:live");
    expect(rankPalette(entries, "palco")[0].id).toBe("app:live");
    expect(rankPalette(entries, "xyz")).toEqual([]);
  });

  it("con la ricerca vuota: recenti, comandi dell'app, preferiti", () => {
    const ids = rankPalette(entries, "", ["plugin:3"]).map((e) => e.id);
    expect(ids).toEqual(["plugin:3", "app:live", "app:salute", "plugin:2"]);
  });

  it("i recenti salgono a parità di pertinenza", () => {
    expect(rankPalette(entries, "rea", ["plugin:1"])[0].id).toBe("plugin:1");
    expect(pushRecent(["a", "b", "c"], "b")).toEqual(["b", "a", "c"]);
    expect(pushRecent(["a", "b"], "c", 2)).toEqual(["c", "a"]);
  });
});

describe("schermo live", () => {
  const v = (pos: number, nome: string): LiveVoce => ({ pos, preset_id: pos, variante_id: null, midi: null, nome, strumento: "basso", variante: null });
  const voci = [v(1, "A"), v(2, "B"), v(5, "C")];

  it("attivo al centro, vicini ai lati", () => {
    const r = liveView(voci, { attivo: 2, in_corso: null, in_attesa: null });
    expect([r.prev?.nome, r.current?.nome, r.next?.nome, r.loading]).toEqual(["A", "B", "C", false]);
  });

  it("durante il caricamento mostra il preset richiesto", () => {
    const r = liveView(voci, { attivo: 1, in_corso: 5, in_attesa: null });
    expect([r.current?.nome, r.next, r.loading]).toEqual(["C", null, true]);
    expect(liveView(voci, { attivo: 1, in_corso: 5, in_attesa: 2 }).current?.nome).toBe("B");
  });

  it("senza attivo: niente al centro, il primo come successivo", () => {
    const r = liveView(voci, { attivo: null, in_corso: null, in_attesa: null });
    expect([r.current, r.prev, r.next?.nome]).toEqual([null, null, "A"]);
  });
});
