import { describe, expect, it } from "vitest";
import { P, PARAMS } from "./jsfx";
import { MODI, codice, conta, etichetta, formatCodice, giorno } from "./timecode";

const DF = 2;

describe("timecode", () => {
  it("modi uguali alle scelte del JSFX", () => {
    const p = PARAMS["Thak Timecode"][P.timecode.fps];
    expect(p.scelte).toHaveLength(MODI.length);
    expect(p.scelte?.[DF]).toBe("29.97 drop frame");
    expect(PARAMS["Thak Timecode"][P.timecode.canale].nome).toBe("Canale delle note");
    expect(PARAMS["Thak Timecode"][P.timecode.livello].unita).toBe("dB");
  });

  it("non drop", () => {
    expect(formatCodice(1, etichetta(1, 25 * 3600 + 24))).toBe("01:00:00:24");
    expect(formatCodice(0, codice(0, 1500, { h: 1, m: 0, s: 0, f: 0 }))).toBe("01:00:01:12");
    expect(etichetta(4, giorno(4) + 5)).toEqual({ h: 0, m: 0, s: 0, f: 5 });
    expect(etichetta(4, -1)).toEqual({ h: 23, m: 59, s: 59, f: 29 });
  });

  it("drop frame: salta 0 e 1 a ogni minuto tranne i decimi", () => {
    expect(formatCodice(DF, etichetta(DF, 1799))).toBe("00:00:59;29");
    expect(formatCodice(DF, etichetta(DF, 1800))).toBe("00:01:00;02");
    expect(formatCodice(DF, etichetta(DF, 17981))).toBe("00:09:59;29");
    expect(formatCodice(DF, etichetta(DF, 17982))).toBe("00:10:00;00");
    expect(formatCodice(DF, etichetta(DF, 17982 + 1800))).toBe("00:11:00;02");
    // un'ora di 29.97 DF è 107892 fotogrammi
    expect(conta(DF, { h: 1, m: 0, s: 0, f: 0 })).toBe(107892);
    for (const fc of [0, 1, 1799, 1800, 3598, 17982, 50000, 107891, 2589407]) {
      expect(conta(DF, etichetta(DF, fc))).toBe(fc);
    }
  });

  it("drop frame resta col tempo vero", () => {
    // dopo un'ora reale 29.97 DF segna 01:00:00;00 a meno di un fotogramma
    const e = codice(DF, 3_600_000, { h: 0, m: 0, s: 0, f: 0 });
    expect(e.h * 3600 + e.m * 60 + e.s).toBeGreaterThanOrEqual(3599);
    expect(formatCodice(DF, e)).toMatch(/^(00:59:59;29|01:00:00;0[01])$/);
  });
});
