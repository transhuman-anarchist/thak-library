import { describe, expect, it } from "vitest";
import { describeAddFx, statusLabel } from "./bridge";

describe("statusLabel", () => {
  it("distingue collegato e non collegato", () => {
    expect(statusLabel({ connected: true, age_s: 0.5, reaper: "7.82/x64" })).toBe("REAPER · COLLEGATO");
    expect(statusLabel({ connected: false, age_s: 9, reaper: null })).toBe("REAPER · NON COLLEGATO");
    expect(statusLabel(null)).toBe("REAPER · NON COLLEGATO");
  });
});

describe("describeAddFx", () => {
  it("riporta FX caricato, conteggio e tempo", () => {
    const text = describeAddFx({
      ms: 104.4,
      resp: {
        id: "1",
        ok: true,
        data: {
          track_guid: "{T}",
          track_created: false,
          fx_guid: "{F}",
          added: [{ guid: "{F}", name: "VST: ReaEQ (Cockos)" }],
          fx_count: 3,
        },
      },
    });
    expect(text).toBe("Caricato VST: ReaEQ (Cockos) · 3 FX sulla traccia · 104 ms");
  });

  it("riporta l'errore esatto del ponte", () => {
    expect(describeAddFx({ ms: 30, resp: { id: "2", ok: false, error: "argomento 'fx' mancante" } })).toBe(
      "Errore: argomento 'fx' mancante",
    );
  });
});
