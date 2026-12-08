import { describe, expect, it } from "vitest";
import { P, PARAMS } from "./jsfx";
import { STRUMENTI_BASE, contaBase, nomeFile, noteBase, tempoProgetto, tratto, type Analisi, type BaseInfo } from "./base";
import { SORGENTI_COLPO } from "./show";

const base: BaseInfo = { guid: "{I}", nome: "Base", traccia: "Basi", file: "C:\\basi\\canzone.wav", pos: 10, len: 20, offs: 5, rate: 1, stretch: false };

describe("analisi delle basi", () => {
  it("strumenti come Thak Colpo e General MIDI", () => {
    expect(STRUMENTI_BASE.map((s) => SORGENTI_COLPO[s.src])).toEqual(["cassa", "rullante", "charleston"]);
    expect(STRUMENTI_BASE.map((s) => s.nota)).toEqual([36, 38, 42]);
  });

  it("tratto del file e tempi del progetto", () => {
    expect(tratto(base)).toEqual({ da: 5, durata: 20 });
    expect(tempoProgetto(base, 5)).toBe(10);
    // item a velocità doppia: 20 s di progetto sono 40 s di file
    const veloce = { ...base, rate: 2 };
    expect(tratto(veloce)).toEqual({ da: 5, durata: 40 });
    expect(tempoProgetto(veloce, 9)).toBe(12);
    // item che comincia prima del file (silenzio davanti)
    expect(tratto({ ...base, offs: -2 })).toEqual({ da: 0, durata: 18 });
  });

  it("note solo degli strumenti scelti e dentro l'item", () => {
    const a: Analisi = { durata: 20, frequenza: 44100, colpi: [
      { t: 4, k: 0, v: 100 }, // prima dell'item
      { t: 5.5, k: 0, v: 100 },
      { t: 6, k: 1, v: 140 },
      { t: 7, k: 2, v: 0 },
      { t: 25, k: 1, v: 90 }, // alla fine dell'item: fuori
    ] };
    expect(noteBase(base, a, [true, true, true])).toEqual([[10.5, 36, 100], [11, 38, 127], [12, 42, 1]]);
    expect(noteBase(base, a, [false, true, false])).toEqual([[11, 38, 127]]);
    expect(contaBase(a)).toEqual([2, 2, 1]);
    expect(nomeFile(base.file)).toBe("canzone.wav");
  });

  it("parametri di Thak Kit e Thak Note", () => {
    const k = PARAMS["Thak Kit"];
    expect(k[P.kit.impara].scelte).toEqual(["Niente", "Rullante", "Cassa", "Charleston", "Tom", "Piatti", "Percussioni"]);
    // "impara" e "ultimo" valgono strumento + 1, con l'ordine di Thak Colpo
    expect(k[P.kit.impara].scelte!.slice(1).map((s) => s.toLowerCase())).toEqual(SORGENTI_COLPO.slice(0, 6));
    expect(k[P.kit.esempi].nome).toBe("Esempi rullante");
    expect(k[P.kit.esempi + 5].nome).toBe("Esempi percussioni");
    expect(k[P.kit.ultimo].scelte).toEqual(k[P.kit.impara].scelte);
    expect(k[P.kit.distanza].unita).toBe("dB");
    expect(k[P.kit.dimentica].scelte).toHaveLength(3);
    expect(k).toHaveLength(16);
    expect(PARAMS["Thak Note"][P.note.canale].scelte?.[0]).toBe("Tutti");
  });
});
