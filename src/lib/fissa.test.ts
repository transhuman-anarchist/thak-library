import { describe, expect, it } from "vitest";
import { P, PARAMS } from "./jsfx";
import { aspetto, carico, chiave, contaRitocchi, cueVicino, reazioni, scala, tempo, type Ritocchi, type Timeline } from "./fissa";
import type { FxValori } from "./show";

const luce = (guid: string, valori: Partial<Record<number, number>> = {}): FxValori => ({
  guid, nome: guid, fx: "Thak Luce", acceso: true, aperto: false,
  valori: PARAMS["Thak Luce"].map((p) => valori[p.i] ?? p.def),
});
const canali = (guid: string, quanti: number): FxValori => ({
  guid, nome: guid, fx: "Thak Canali", acceso: true, aperto: false,
  valori: PARAMS["Thak Canali"].map((p) => (p.i === P.canali.quanti ? quanti : p.def)),
});

describe("fissa sulla timeline", () => {
  it("indici uguali agli slider dei JSFX", () => {
    const l = PARAMS["Thak Luce"];
    expect(l[P.luce.intensita].nome).toBe("Intensità");
    expect(l[P.luce.intensita].unita).toBe("%");
    expect(l[P.luce.strobo].nome).toMatch(/^Canale strobo/);
    expect(l[P.luce.reagisce].scelte).not.toBeNull();
    expect(l[P.luce.stroboHz].nome).toMatch(/^Strobo/);
    expect(PARAMS["Thak Canali"][P.canali.primoValore].nome).toBe("Canale 1");
  });

  it("aspetto e reazioni non toccano indirizzo, profilo e rincorsa", () => {
    const a = aspetto(luce("a"));
    expect(a).toEqual([3, 4, 5, 6, 7, 8, 9, 10]);
    const r = reazioni(luce("a"));
    expect(r[0]).toBe(P.luce.reagisce);
    expect(r).not.toContain(P.luce.gruppo);
    expect(aspetto(canali("c", 3))).toEqual([4, 5, 6]);
    expect(reazioni(canali("c", 3))).toEqual([]);
  });

  it("ritocchi: solo i parametri mossi, con il valore di prima", () => {
    const x = luce("a", { [P.luce.r]: 10, [P.luce.reagisce]: 3 });
    const rit: Ritocchi = new Map([[chiave("a", "Thak Luce"), new Map([[P.luce.r, 255], [P.luce.reagisce, 1], [P.luce.indirizzo, 1]])]]);
    const c = carico([x, luce("b")], "ritocchi", rit);
    expect(c).toHaveLength(1);
    expect(c[0].params).toEqual([[P.luce.r, 10, 255], [P.luce.reagisce, 3, 1, 1]]);
    expect(contaRitocchi([x], rit)).toBe(2);
  });

  it("aspetto intero per tutti i fari, ritocchi compresi", () => {
    const rit: Ritocchi = new Map([[chiave("a", "Thak Luce"), new Map([[P.luce.durata, 100]])]]);
    const c = carico([luce("a"), canali("c", 2)], "aspetto", rit);
    expect(c.map((l) => l.params.map((p) => p[0]))).toEqual([[3, 4, 5, 6, 7, 8, 9, 10, P.luce.durata], [4, 5]]);
    const t = carico([luce("a")], "tutto", new Map());
    expect(t[0].params.length).toBe(8 + reazioni(luce("a")).length);
    // i menu passano come discreti (cambiano di colpo anche con la sfumatura)
    expect(t[0].params.find((p) => p[0] === P.luce.effetto)?.[3]).toBe(1);
  });

  it("scala, tempo e cue vicino", () => {
    const tl: Timeline = { lunghezza: 0, cursore: 6, ora: 6, play: false, cue: [{ t: 0, fari: [] }, { t: 40, fine: 42, fari: [] }], marker: [] };
    expect(scala(tl)).toBe(50);
    expect(scala({ ...tl, cue: [] })).toBe(30);
    expect(tempo(83.25)).toBe("1:23.3");
    expect(tempo(5)).toBe("0:05.0");
    expect(cueVicino(tl.cue, 41, 0.5)?.t).toBe(40);
    expect(cueVicino(tl.cue, 43, 0.5)).toBeNull();
    expect(cueVicino(tl.cue, 0.3, 0.5)?.t).toBe(0);
  });
});
