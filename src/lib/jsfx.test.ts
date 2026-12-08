import { describe, expect, it } from "vitest";
import { P, PARAMS, PROFILI, coloreFaro, formatParam, fromHex, parseSliders, quantize, toHex } from "./jsfx";

describe("slider dei JSFX", () => {
  it("legge nome, unità, intervallo e scelte", () => {
    const p = parseSliders("desc:x\nslider2:9<3,24,0.5>Salto per il colpo (dB)\nslider1:0<0,2,1{A,B,C}>Modo\nslider3:4<1,16,1>Ogni quanti");
    expect(p.map((x) => x.i)).toEqual([0, 1, 2]);
    expect(p[0]).toMatchObject({ nome: "Modo", scelte: ["A", "B", "C"] });
    expect(p[1]).toMatchObject({ nome: "Salto per il colpo", unita: "dB", def: 9, min: 3, max: 24, passo: 0.5 });
    expect(p[2]).toMatchObject({ nome: "Ogni quanti", unita: "" });
  });

  it("indici del rack coerenti con i file veri", () => {
    expect(PARAMS["Thak Colpo"]).toHaveLength(10);
    expect(PARAMS["Thak Colpo"][P.colpo.selettivita].nome).toBe("Selettività");
    expect(PARAMS["Thak Colpo"][P.colpo.soglia].unita).toBe("dB");
    expect(PARAMS["Thak Luce"]).toHaveLength(58);
    expect(PARAMS["Thak Luce"][P.luce.tipo].scelte).toHaveLength(PROFILI.length);
    expect(PARAMS["Thak Luce"][P.luce.effetto].scelte?.[7]).toBe("Rincorsa");
    expect(PARAMS["Thak Luce"][P.luce.intensita].unita).toBe("%");
    expect(PARAMS["Thak Canali"]).toHaveLength(20);
    expect(PARAMS["Thak Uscita"][P.uscita.master].nome).toBe("Master luci");
  });

  it("formato e passo", () => {
    const salto = PARAMS["Thak Colpo"][P.colpo.salto];
    expect(formatParam(salto, 9)).toBe("9.0 dB");
    expect(quantize(salto, 9.3)).toBe(9.5);
    expect(quantize(salto, 100)).toBe(24);
    expect(formatParam(PARAMS["Thak Colpo"][0], 1)).toBe("Cassa");
  });
});

describe("colore dei fari", () => {
  it("RGB e dimmer", () => {
    expect(coloreFaro(1, [255, 0, 0])).toEqual([1, 0, 0]);
    expect(coloreFaro(6, [0, 255, 255, 255])).toEqual([0, 0, 0]);
    const c = coloreFaro(6, [128, 0, 0, 255]);
    expect(c[2]).toBeCloseTo(128 / 255);
  });
  it("il bianco schiarisce", () => {
    expect(coloreFaro(2, [0, 0, 0, 255])).toEqual([1, 1, 1]);
  });
  it("esadecimale", () => {
    expect(toHex(255, 64, 0)).toBe("#ff4000");
    expect(fromHex("#ff4000")).toEqual([255, 64, 0]);
  });
});
