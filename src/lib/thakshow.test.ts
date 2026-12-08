import { describe, expect, it } from "vitest";
import js from "../../show/jsfx/thak_show.jsfx?raw";
import { TS_TIPI, TS_TLIB, cueAttorno, indirizzi, nomeScena, sceneInTimeline, sovrapposti, tempoScena, type TsFaro } from "./thakshow";

const faro = (n: number, indirizzo: number, canali: number, attivo = true, universo = 1): TsFaro =>
  ({ n, attivo, universo, indirizzo, tipo: 6, intensita: 70, canali, colore: [0, 0, 0] });

describe("Thak Show", () => {
  it("tipi dei fari uguali al JSFX", () => {
    const riga = js.split("\n").find((l) => l.startsWith("slider103:"))!;
    const voci = riga.slice(riga.indexOf("{") + 1, riga.indexOf("}")).split(",");
    expect(voci).toHaveLength(TS_TIPI.length);
    expect(voci[TS_TLIB]).toBe("Dalla libreria");
    expect(voci[13]).toMatch(/^Testa mobile/);
    // il parametro del tipo del faro 1 è il 63 (il ponte conta su Faro 1: attivo = 60)
    const sliders = js.split("\n").filter((l) => /^slider\d+:/.test(l)).map((l) => Number(l.slice(6, l.indexOf(":"))));
    expect(sliders.indexOf(100)).toBe(60);
    expect(sliders.indexOf(103 + 15 * 4)).toBe(123);
  });

  it("nomi, tempi, indirizzi", () => {
    expect(nomeScena({ n: 3 })).toBe("Scena 3");
    expect(nomeScena({ n: 3, nome: " Strofa " })).toBe("Strofa");
    expect(tempoScena({ n: 1, tempo: -0.1, segue: 0 }, 1)).toBe("1.0 s (generale)");
    expect(tempoScena({ n: 1, tempo: 0, segue: 0 }, 1)).toBe("0.0 s");
    expect(indirizzi(faro(9, 100, 7))).toBe("U1 · 100–106");
    expect(indirizzi(faro(1, 1, 1))).toBe("U1 · 1");
  });

  it("fari sovrapposti solo se accesi e nello stesso universo", () => {
    expect([...sovrapposti([faro(1, 1, 4), faro(2, 4, 4), faro(3, 8, 4)])].sort()).toEqual([1, 2]);
    expect(sovrapposti([faro(1, 1, 4), faro(2, 4, 4, false)]).size).toBe(0);
    expect(sovrapposti([faro(1, 1, 4), faro(2, 4, 4, true, 2)]).size).toBe(0);
  });

  it("cue sulla timeline", () => {
    const cue = [{ t: 8, scena: 2 }, { t: 0, scena: 1 }, { t: 16, scena: 3 }];
    expect([...sceneInTimeline(cue)].sort()).toEqual([1, 2, 3]);
    expect(cueAttorno(cue, 8)).toEqual({ prima: { t: 8, scena: 2 }, dopo: { t: 16, scena: 3 } });
    expect(cueAttorno(cue, 20).dopo).toBeUndefined();
    expect(cueAttorno([], 1)).toEqual({ prima: undefined, dopo: undefined });
  });
});
