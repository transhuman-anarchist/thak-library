import { describe, expect, it } from "vitest";
import { attention, formatBytes, ignoreKey, projectDir, projectName, type Report } from "./health";

describe("salute", () => {
  it("dimensioni leggibili", () => {
    expect(formatBytes(null)).toBe("—");
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(57513736)).toBe("54,8 MB");
    expect(formatBytes(239582208)).toBe("228 MB");
  });

  it("nome e cartella del progetto", () => {
    const p = String.raw`C:\Users\x\Documents\mixing\mao\hh\hh.rpp`;
    expect(projectName(p)).toBe("hh");
    expect(projectName("secondo progetto_1.RPP")).toBe("secondo progetto_1");
    expect(projectDir(p, [String.raw`C:\Users\x\Documents`])).toBe(String.raw`Documents\mixing\mao\hh`);
    expect(projectDir(p, [String.raw`C:\Users\x\Documents`, String.raw`C:\Users\x\Documents\mixing`])).toBe(String.raw`mixing\mao\hh`);
    expect(projectDir(p, [])).toBe(String.raw`C:\Users\x\Documents\mixing\mao\hh`);
  });

  it("voci da guardare: gli ignorati non contano", () => {
    expect(attention(null)).toBe(0);
    const u = { file: "a", percorso: "C:\a.dll", dimensione: 1, fonte: "reaper" as const, motivo: "", plugin_id: null, ignorato: false };
    const r = {
      duplicati_formati: [{}], duplicati_cartelle: [], mancanti: [{}, {}],
      non_caricabili: [u, { ...u, percorso: "C:\b.dll", ignorato: true }],
    } as unknown as Report;
    expect(attention(r)).toBe(4);
    expect(ignoreKey(u)).toBe("C:\a.dll");
    expect(ignoreKey({ ...u, fonte: "cattura", plugin_id: 7 })).toBe("plugin:7");
  });
});
